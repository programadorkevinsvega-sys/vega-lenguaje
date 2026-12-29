use std::env;

#[derive(Debug)]
pub(crate) struct CliOptions {
    pub(crate) path: Option<String>,
    pub(crate) salida: Option<String>,
    pub(crate) solo_tokens: bool,
    pub(crate) solo_ast: bool,
    pub(crate) emitir_c: bool,
    pub(crate) emitir_asm: bool,
    pub(crate) backend: Option<String>,
    pub(crate) emitir_rust: bool,
    pub(crate) emitir_ffi_header: bool,
    pub(crate) compilar: bool,
    pub(crate) explicit_build: bool,
    pub(crate) test_mode: bool,
    pub(crate) link_args: Vec<String>,
    pub(crate) manifest_path: Option<String>,
    pub(crate) seal_manifest_path: Option<String>,
    pub(crate) c_compiler: Option<String>,
    pub(crate) cargo_manifest_path: Option<String>,
    pub(crate) show_rust_toolchain: bool,
    pub(crate) rustc_override: Option<String>,
    pub(crate) cargo_override: Option<String>,
    pub(crate) json_format: bool,
    pub(crate) show_capabilities: bool,
    pub(crate) show_agent_context: bool,
    pub(crate) show_symbols: bool,
    pub(crate) show_proof_status: bool,
    pub(crate) run_mcp_server: bool,
    pub(crate) diagnostic_schema: Option<u8>,
}

impl CliOptions {
    pub(crate) fn parse() -> Self {
        let mut options = Self {
            path: None,
            salida: None,
            solo_tokens: false,
            solo_ast: false,
            emitir_c: false,
            emitir_asm: false,
            backend: None,
            emitir_rust: false,
            emitir_ffi_header: false,
            compilar: false,
            explicit_build: false,
            test_mode: false,
            link_args: Vec::new(),
            manifest_path: None,
            seal_manifest_path: None,
            c_compiler: None,
            cargo_manifest_path: None,
            show_rust_toolchain: false,
            rustc_override: None,
            cargo_override: None,
            json_format: false,
            show_capabilities: false,
            show_agent_context: false,
            show_symbols: false,
            show_proof_status: false,
            run_mcp_server: false,
            diagnostic_schema: None,
        };
        let mut args = env::args().skip(1);
        while let Some(argument) = args.next() {
            match argument.as_str() {
                "--format=json" => options.json_format = true,
                "--tokens" => options.solo_tokens = true,
                "--ast" => options.solo_ast = true,
                "--emit-c" => options.emitir_c = true,
                "--emit-asm" => options.emitir_asm = true,
                "--backend" => {
                    options.backend = Some(crate::required_arg(&mut args, "--backend"));
                }
                value if value.starts_with("--backend=") => {
                    options.backend = Some(value[10..].to_string());
                }
                "--emit-rust" => options.emitir_rust = true,
                "--emit-ffi-header" => options.emitir_ffi_header = true,
                "--build" => {
                    options.explicit_build = true;
                    options.compilar = true;
                }
                "--test" => {
                    options.test_mode = true;
                    options.compilar = true;
                }
                "--rust-toolchain" => options.show_rust_toolchain = true,
                "--format" => {
                    let format = crate::required_arg(&mut args, "--format");
                    if format != "json" {
                        eprintln!("formato no soportado: {format}");
                        std::process::exit(2);
                    }
                    options.json_format = true;
                }
                "--capabilities" => options.show_capabilities = true,
                "--agent-context" => options.show_agent_context = true,
                "--symbols" => options.show_symbols = true,
                "--proof-status" => options.show_proof_status = true,
                "--mcp-server" => options.run_mcp_server = true,
                "--diagnostic-schema" => {
                    options.diagnostic_schema = Some(
                        match crate::required_arg(&mut args, "--diagnostic-schema").as_str() {
                            "v1" => 1,
                            "v2" => 2,
                            other => {
                                eprintln!("schema de diagnóstico no soportado: {other}");
                                std::process::exit(2);
                            }
                        },
                    );
                }
                "--rustc" => {
                    options.rustc_override = Some(crate::required_arg(&mut args, "--rustc"));
                }
                "--cargo" => {
                    options.cargo_override = Some(crate::required_arg(&mut args, "--cargo"));
                }
                "-o" => options.salida = args.next(),
                "--check-ffi-manifest" => {
                    options.manifest_path =
                        Some(crate::required_arg(&mut args, "--check-ffi-manifest"));
                }
                "--seal-ffi-manifest" => {
                    options.seal_manifest_path =
                        Some(crate::required_arg(&mut args, "--seal-ffi-manifest"));
                }
                "--cc" => {
                    options.c_compiler = Some(crate::required_arg(&mut args, "--cc"));
                }
                "--cargo-manifest" => {
                    options.cargo_manifest_path =
                        Some(crate::required_arg(&mut args, "--cargo-manifest"));
                }
                "--link-arg" => match args.next() {
                    Some(argument) => options.link_args.push(argument),
                    None => {
                        eprintln!("falta el argumento de --link-arg\n{}", crate::USO);
                        std::process::exit(2);
                    }
                },
                value if value.starts_with("--") => {
                    eprintln!("opción desconocida: {}\n{}", value, crate::USO);
                    std::process::exit(2);
                }
                positional => options.path = Some(positional.to_string()),
            }
        }
        options
    }
}
