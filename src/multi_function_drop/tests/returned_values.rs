use super::{
    function, local, local_owner_expression, lower_all, module, selected_paths, token_plan,
    DropOwnerId, DropValue, FrontendParameter, FrontendStatement, FrontendStatementKind, LocalId,
    ParamMode, Type, ValueId,
};
use crate::drop_glue::DropPathExit;
use crate::multi_function_drop::execute_verified_drop_program_path;
use std::collections::BTreeMap;

#[test]
fn returned_owner_exposes_its_identity_and_runtime_value() {
    let entry = function(
        "entry",
        vec![FrontendParameter {
            local: LocalId(0),
            mode: ParamMode::Own,
        }],
        Type::Resource("Token".into()),
        vec![local(
            0,
            "token",
            Type::Resource("Token".into()),
            Some(ParamMode::Own),
        )],
        vec![local_owner_expression(0, 0)],
        vec![FrontendStatement {
            kind: FrontendStatementKind::Return(Some(ValueId(0))),
        }],
        Vec::new(),
    );
    let functions = lower_all(vec![entry]);
    let module = module(functions);
    let paths = selected_paths(&module.functions);
    let (token_type, token_glue) = token_plan();
    let plans = BTreeMap::from([(token_type, token_glue)]);
    let mut runtime = super::CountingRuntime::default();

    let result = execute_verified_drop_program_path(
        &module,
        "entry",
        BTreeMap::from([(LocalId(0), Some(DropValue::External(61)))]),
        &paths,
        &plans,
        &mut runtime,
    )
    .expect("transferir el propietario al caller");

    assert_eq!(result.exit, DropPathExit::Return);
    let returned = result.returned.expect("el caller recibe el recurso");
    assert_eq!(returned.identity, DropOwnerId(0));
    assert!(matches!(returned.value, DropValue::External(61)));
    assert!(returned.child_identities.is_empty());
    assert_eq!(result.destroyed_owners, Vec::<DropOwnerId>::new());
    assert!(runtime.dropped.is_empty());
}
