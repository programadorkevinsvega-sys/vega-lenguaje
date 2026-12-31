use crate::ownership_cfg::{lower_function, OwnershipCfg};
use crate::verified_ir::{verify_frontend, FrontendFunction, FrontendModule, Type};

fn frontend_module_with_functions() -> FrontendModule {
    let mut functions = ["first", "second"]
        .into_iter()
        .map(|name| FrontendFunction {
            name: name.into(),
            params: Vec::new(),
            generic_params: Vec::new(),
            generic_bounds: Vec::new(),
            attributes: Vec::new(),
            is_async: false,
            return_type: Type::Unit,
            return_origin: None,
            locals: Vec::new(),
            expressions: Vec::new(),
            temporary_values: Vec::new(),
            body: Vec::new(),
            ownership_cfg: OwnershipCfg::default(),
            ownership_checked: true,
        })
        .collect::<Vec<_>>();
    let signatures = functions.clone();
    for function in &mut functions {
        function.ownership_cfg =
            lower_function(function, &signatures, &[]).expect("CFG de ownership de la función");
    }

    FrontendModule {
        functions,
        declarations: Vec::new(),
        layouts: Vec::new(),
        borrow_contracts: Vec::new(),
        external_calls: Vec::new(),
        external_generics: Vec::new(),
        from_conversions: Vec::new(),
        monomorphized_instances: Vec::new(),
        specializations: Vec::new(),
    }
}

#[test]
fn verifies_ownership_cfgs_for_every_function_in_the_module() {
    let module = frontend_module_with_functions();

    verify_frontend(&module).expect("CFGs de todas las funciones del módulo son válidos");
}

#[test]
fn rejects_invalid_ownership_cfg_in_later_module_function() {
    let mut module = frontend_module_with_functions();
    module.functions[1].ownership_cfg.blocks.clear();

    let errors = verify_frontend(&module).expect_err("CFG inválido debe rechazar el módulo");
    assert!(errors
        .iter()
        .any(|error| { error.function == "second" && error.message.contains("CFG de ownership") }));
}
