use serde_json::{json, Value};

use super::snapshot;

pub(crate) fn symbols(program: &crate::ast::Program, _source: &std::path::Path) -> Value {
    use crate::ast::{FnDecl, Item, Mode};
    use sha2::{Digest, Sha256};

    fn add_function(symbols: &mut Vec<Value>, name: String, kind: &str, function: &FnDecl) {
        let parameters = function
            .params
            .iter()
            .map(|parameter| {
                let mode = match parameter.mode {
                    Mode::Read => "read",
                    Mode::Mut => "mut",
                    Mode::Own => "own",
                };
                json!({
                    "name": parameter.name,
                    "type": parameter.ty.as_ref().map_or_else(|| "<inferred>".to_owned(), |ty| ty.identity_key()),
                    "mode": mode
                })
            })
            .collect::<Vec<_>>();
        let mut signature = json!({
            "generic_parameters": function.generics.iter().map(|generic| generic.name.clone()).collect::<Vec<_>>(),
            "parameters": parameters,
            "return_type": function.ret.as_ref().map_or_else(|| "Unit".to_owned(), |ty| ty.identity_key()),
            "effects": if function.is_async { vec!["async"] } else { Vec::<&str>::new() },
            "contracts": []
        });
        if let Some(origin) = &function.from {
            signature["return_origin"] = json!(origin);
        }
        let identity = format!("{kind}:{name}:{signature}");
        let symbol_id = Sha256::digest(identity.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        symbols.push(json!({
            "symbol_id": format!("vega:{kind}:{symbol_id}"),
            "name": name,
            "kind": kind,
            "signature": signature,
            "status": "frontend_recognized"
        }));
    }

    let mut entries = Vec::new();
    for item in &program.items {
        match item {
            Item::Fn(function) => {
                add_function(&mut entries, function.name.clone(), "function", function)
            }
            Item::Struct(declaration) => entries.push(json!({
                "symbol_id": format!("vega:type:{}", declaration.name),
                "name": declaration.name,
                "kind": "type",
                "status": "frontend_recognized"
            })),
            Item::Enum(declaration) => entries.push(json!({
                "symbol_id": format!("vega:type:{}", declaration.name),
                "name": declaration.name,
                "kind": "type",
                "status": "frontend_recognized"
            })),
            Item::Trait(declaration) => entries.push(json!({
                "symbol_id": format!("vega:trait:{}", declaration.name),
                "name": declaration.name,
                "kind": "trait",
                "status": "frontend_recognized"
            })),
            Item::Impl(implementation) => {
                for function in &implementation.fns {
                    add_function(
                        &mut entries,
                        implementation.method_identity(function),
                        "method",
                        function,
                    );
                }
            }
            Item::Import(_) | Item::Extern(_) => {}
        }
    }
    entries.sort_by(|left, right| left["symbol_id"].as_str().cmp(&right["symbol_id"].as_str()));
    json!({
        "schema": "vega.symbol-signature.v1",
        "snapshot": snapshot(),
        "symbols": entries
    })
}
