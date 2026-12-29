//! Lowering from the checked Vega AST and its existing semantic facts into
//! the AST-independent frontend portion of verified_ir::Module.

use std::collections::{HashMap, HashSet};

use crate::ast::{
    self, Expr, FnDecl, Item, Literal, Mode, Pattern, Program, Stmt, StmtKind, TypeRef,
};
use crate::checker::{OwnershipAccess, OwnershipFacts};
use crate::typeck::{Type as CheckedType, TypeFacts, VarKind};
use crate::verified_ir::{
    self, FrontendAccess, FrontendBinaryOp, FrontendCallable, FrontendExpression,
    FrontendExpressionKind, FrontendFunction, FrontendLocal, FrontendModule, FrontendParameter,
    FrontendPattern, FrontendStatement, FrontendStatementKind, LocalId, ParamMode, Type, ValueId,
    ValueOwnership,
};

include!("ir_lowering/expression_origins.rs");

include!("ir_lowering/module_lowering.rs");

include!("ir_lowering/declarations.rs");

include!("ir_lowering/external_metadata.rs");

include!("ir_lowering/type_layouts.rs");

include!("ir_lowering/borrow_contracts.rs");

include!("ir_lowering/type_support.rs");

struct FunctionLowerer<'a> {
    source: &'a FnDecl,
    label: String,
    owner_type: Option<&'a TypeRef>,
    type_facts: &'a TypeFacts,
    ownership_facts: &'a OwnershipFacts,
    copy_types: &'a HashSet<String>,
    module_names: HashSet<String>,
    copy_generics: HashSet<String>,
    scopes: Vec<HashMap<String, LocalId>>,
    locals: Vec<FrontendLocal>,
    params: Vec<FrontendParameter>,
    expressions: Vec<FrontendExpression>,
    temporary_values: Vec<(ValueId, LocalId)>,
    /// Clone -> nodo equivalente del AST original, para consultar los hechos
    /// efímeros de typeck/ownership sin perder su identidad.
    expression_origins: HashMap<usize, usize>,
    loop_depth: usize,
    errors: Vec<verified_ir::Diagnostic>,
}

include!("ir_lowering/function_setup.rs");
include!("ir_lowering/locals.rs");
include!("ir_lowering/type_facts.rs");
include!("ir_lowering/statements.rs");
include!("ir_lowering/expression_helpers.rs");
include!("ir_lowering/expressions.rs");
include!("ir_lowering/access_facts.rs");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{checker, lexer::Lexer, parser::Parser};

    fn lower_and_verify_source(source: &str) -> Result<verified_ir::Module, Vec<String>> {
        let tokens = Lexer::new(source)
            .tokenize()
            .map_err(|error| vec![error.to_string()])?;
        let program = Parser::new(tokens)
            .parse_program()
            .map_err(|error| vec![error.to_string()])?;

        let (type_errors, type_facts) = crate::typeck::analyze(&program);
        if !type_errors.is_empty() {
            return Err(type_errors.iter().map(ToString::to_string).collect());
        }
        let (ownership_errors, ownership_facts) =
            checker::check_program_with_facts(&program, type_facts.clone());
        if !ownership_errors.is_empty() {
            return Err(ownership_errors
                .into_iter()
                .map(|error| error.msg)
                .collect());
        }

        let module = lower(&program, &type_facts, &ownership_facts).map_err(|errors| {
            errors
                .into_iter()
                .map(|error| error.message)
                .collect::<Vec<String>>()
        })?;
        verified_ir::verify(&module).map_err(|errors| {
            errors
                .into_iter()
                .map(|error| error.message)
                .collect::<Vec<String>>()
        })?;
        Ok(module)
    }

    fn verify_source(source: &str) -> Result<(), Vec<String>> {
        lower_and_verify_source(source).map(|_| ())
    }

    fn compile_and_run_verified_c(
        c_source: &str,
        name: &str,
    ) -> Result<(String, String, bool), String> {
        static NEXT_TEMP_ID: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);

        let directory = std::env::temp_dir().join(format!(
            "vega_{name}_{}_{}",
            std::process::id(),
            NEXT_TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).map_err(|error| error.to_string())?;
        let result = (|| {
            let source_path = directory.join("generated.c");
            let executable = directory.join("generated");
            std::fs::write(&source_path, c_source).map_err(|error| error.to_string())?;
            let compile = std::process::Command::new("cc")
                .args(["-std=gnu11", "-g", "-fsanitize=address,undefined", "-o"])
                .arg(&executable)
                .arg(&source_path)
                .output()
                .map_err(|error| format!("no se pudo ejecutar cc: {error}"))?;
            if !compile.status.success() {
                return Err(format!(
                    "cc falló al compilar C generado:\n{}",
                    String::from_utf8_lossy(&compile.stderr)
                ));
            }
            let run = std::process::Command::new(&executable)
                .env("ASAN_OPTIONS", "detect_leaks=1")
                .env("UBSAN_OPTIONS", "halt_on_error=1")
                .output()
                .map_err(|error| format!("no se pudo ejecutar C generado: {error}"))?;
            Ok((
                String::from_utf8_lossy(&run.stdout).into_owned(),
                String::from_utf8_lossy(&run.stderr).into_owned(),
                run.status.success(),
            ))
        })();
        let cleanup = std::fs::remove_dir_all(&directory)
            .map_err(|error| format!("no se pudo limpiar {}: {error}", directory.display()));
        match (result, cleanup) {
            (Ok(output), Ok(())) => Ok(output),
            (Err(error), Ok(())) => Err(error),
            (Ok(_), Err(error)) => Err(error),
            (Err(error), Err(cleanup_error)) => Err(format!("{error}; además, {cleanup_error}")),
        }
    }

    include!("ir_lowering/tests_cases_1.rs");
    include!("ir_lowering/tests_cases_2.rs");
    include!("ir_lowering/tests_cases_3.rs");
    include!("ir_lowering/tests_cases_4.rs");
    include!("ir_lowering/tests_cases_5.rs");
}
