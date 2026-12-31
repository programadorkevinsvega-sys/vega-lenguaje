use std::fs;
use std::path::Path;

use super::cli_options::CliOptions;

pub(crate) struct Compilation {
    pub(crate) program: crate::ast::Program,
    pub(crate) verified_backend: crate::verified_backend::VerifiedBackendModule,
    pub(crate) path: String,
}

pub(crate) fn run(path: &str, options: &CliOptions) {
    let src = match fs::read_to_string(path) {
        Ok(source) => source,
        Err(error) => {
            let message = format!("no pude leer {}: {}", path, error);
            crate::emit_check_failure(
                options.json_format,
                options.diagnostic_schema,
                options.compilar,
                options.backend.as_deref().unwrap_or("c"),
                vec![crate::dxax::diagnostic_v2(
                    "VEGA-E-PROJECT-001",
                    "project",
                    "No se pudo leer el archivo",
                    &message,
                    "project",
                    "source-loading",
                    None,
                )],
                vec![message],
            );
        }
    };
    let tokens = match crate::lexer::Lexer::new(&src).tokenize() {
        Ok(tokens) => tokens,
        Err(error) => {
            let message = error.to_string();
            crate::emit_check_failure(
                options.json_format,
                options.diagnostic_schema,
                options.compilar,
                options.backend.as_deref().unwrap_or("c"),
                vec![crate::dxax::diagnostic_v2_at(
                    "VEGA-E-SYNTAX-001",
                    "syntax",
                    "Error léxico",
                    &message,
                    "lexer",
                    "tokenization",
                    crate::dxax::DiagnosticSourceLocation {
                        file: Path::new(path),
                        source: &src,
                        line: error.line,
                        column: Some(error.col),
                    },
                )],
                vec![message],
            );
        }
    };
    if options.solo_tokens {
        for token in tokens {
            println!("{}:{}\t{:?}", token.line, token.col, token.kind);
        }
        return;
    }
    let program = match crate::parser::Parser::new(tokens).parse_program() {
        Ok(program) => program,
        Err(error) => {
            let message = error.to_string();
            crate::emit_check_failure(
                options.json_format,
                options.diagnostic_schema,
                options.compilar,
                options.backend.as_deref().unwrap_or("c"),
                vec![crate::dxax::diagnostic_v2_at(
                    "VEGA-E-SYNTAX-002",
                    "syntax",
                    "Error de sintaxis",
                    &message,
                    "parser",
                    "parsing",
                    crate::dxax::DiagnosticSourceLocation {
                        file: Path::new(path),
                        source: &src,
                        line: error.line,
                        column: None,
                    },
                )],
                vec![message],
            );
        }
    };
    if options.solo_ast {
        println!("{:#?}", program);
        return;
    }
    let contracts = match crate::load_contracts() {
        Ok(contracts) => contracts,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    let (type_errors, facts) = crate::typeck::analyze_with_contracts(&program, contracts);
    if !type_errors.is_empty() {
        let diagnostics = type_errors
            .iter()
            .map(|error| {
                crate::dxax::diagnostic_v2_at(
                    "VEGA-E-TYPE-004",
                    "type",
                    "Error de análisis de tipos",
                    &error.to_string(),
                    "typeck",
                    "type-analysis",
                    crate::dxax::DiagnosticSourceLocation {
                        file: Path::new(path),
                        source: &src,
                        line: error.line,
                        column: None,
                    },
                )
            })
            .collect();
        let legacy = type_errors.iter().map(ToString::to_string).collect();
        crate::emit_check_failure(
            options.json_format,
            options.diagnostic_schema,
            options.compilar,
            options.backend.as_deref().unwrap_or("c"),
            diagnostics,
            legacy,
        );
    }
    let (ownership_errors, ownership_facts) =
        crate::checker::check_program_with_facts(&program, facts.clone());
    if !ownership_errors.is_empty() {
        let diagnostics = ownership_errors
            .iter()
            .map(|error| {
                crate::dxax::diagnostic_v2_at(
                    "VEGA-E-OWN-003",
                    "ownership",
                    "Error de ownership",
                    &error.to_string(),
                    "ownership",
                    "ownership-check",
                    crate::dxax::DiagnosticSourceLocation {
                        file: Path::new(path),
                        source: &src,
                        line: error.line,
                        column: None,
                    },
                )
            })
            .collect();
        let legacy = ownership_errors.iter().map(ToString::to_string).collect();
        crate::emit_check_failure(
            options.json_format,
            options.diagnostic_schema,
            options.compilar,
            options.backend.as_deref().unwrap_or("c"),
            diagnostics,
            legacy,
        );
    }
    let lowered = match crate::ir_lowering::lower_for_backend(&program, &facts, &ownership_facts) {
        Ok(lowered) => lowered,
        Err(errors) => {
            report_ir_failure(
                options,
                "VEGA-E-IR-001",
                "Error al bajar a IR",
                "ir-lowering",
                "lowering",
                "error al bajar Vega a IR",
                errors.into_iter().map(|error| error.message).collect(),
            );
        }
    };
    let verified_backend =
        match crate::verified_backend::VerifiedBackendModule::lower_and_verify(lowered) {
            Ok(module) => module,
            Err(errors) => {
                report_ir_failure(
                    options,
                    "VEGA-E-IR-002",
                    "IR no verificada",
                    "verified-backend",
                    "verification",
                    "IR de backend no verificada",
                    errors,
                );
            }
        };
    if options.show_symbols {
        println!("{}", crate::dxax::symbols(&program, Path::new(path)));
        return;
    }
    if !options.emitir_c
        && !options.emitir_asm
        && !options.emitir_rust
        && !options.emitir_ffi_header
        && !options.compilar
    {
        if options.json_format {
            println!("{}", crate::dxax::check_result());
        } else {
            println!("ok: sin errores de tipos ni de ownership");
        }
        return;
    }
    let compilation = Compilation {
        program,
        verified_backend,
        path: path.to_string(),
    };
    super::cli_rust_backend::run(options, &compilation);
    super::cli_asm_backend::run(options, &compilation);
    super::cli_c_backend::run(options, &compilation);
}

fn report_ir_failure(
    options: &CliOptions,
    code: &str,
    title: &str,
    producer: &str,
    stage: &str,
    legacy_prefix: &str,
    errors: Vec<String>,
) -> ! {
    let diagnostics = errors
        .iter()
        .map(|error| crate::dxax::diagnostic_v2(code, "ir", title, error, producer, stage, None))
        .collect();
    let legacy = errors
        .into_iter()
        .map(|error| format!("{legacy_prefix}: {error}"))
        .collect();
    crate::emit_check_failure(
        options.json_format,
        options.diagnostic_schema,
        options.compilar,
        options.backend.as_deref().unwrap_or("c"),
        diagnostics,
        legacy,
    )
}
