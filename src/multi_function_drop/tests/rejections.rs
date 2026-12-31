use super::{
    function, local, module, selected_paths, FrontendAccess, FrontendExpression,
    FrontendExpressionKind, FrontendParameter, FrontendStatement, FrontendStatementKind, LocalId,
    ParamMode, Type, ValueId,
};
use super::{local_owner_expression, lower_all, token_plan, CountingRuntime, DropValue};
use crate::multi_function_drop::execute_verified_drop_program_path;
use std::collections::BTreeMap;

#[test]
fn generic_callee_is_rejected_until_its_layout_is_specialized() {
    let mut generic = function(
        "generic_consume",
        vec![FrontendParameter {
            local: LocalId(0),
            mode: ParamMode::Own,
        }],
        Type::Unit,
        vec![local(
            0,
            "value",
            Type::Resource("Token".into()),
            Some(ParamMode::Own),
        )],
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    generic.generic_params.push("T".into());

    let call = FrontendExpression {
        id: ValueId(1),
        ty: Type::Unit,
        access: FrontendAccess::Read,
        kind: FrontendExpressionKind::Call {
            callee: FrontendCallable::Named("generic_consume".into()),
            arguments: vec![ValueId(0)],
            argument_modes: vec![ParamMode::Own],
            expected_argument_types: vec![Type::Resource("Token".into())],
            receiver_mode: None,
        },
    };
    use crate::verified_ir::FrontendCallable;
    let caller = function(
        "entry",
        vec![FrontendParameter {
            local: LocalId(0),
            mode: ParamMode::Own,
        }],
        Type::Unit,
        vec![local(
            0,
            "token",
            Type::Resource("Token".into()),
            Some(ParamMode::Own),
        )],
        vec![local_owner_expression(0, 0), call],
        vec![FrontendStatement {
            kind: FrontendStatementKind::Evaluate(ValueId(1)),
        }],
        Vec::new(),
    );

    let functions = lower_all(vec![caller, generic]);
    let module = module(functions);
    let paths = selected_paths(&module.functions);
    let (token_type, token_glue) = token_plan();
    let plans = BTreeMap::from([(token_type, token_glue)]);
    let mut runtime = CountingRuntime::default();

    let error = execute_verified_drop_program_path(
        &module,
        "entry",
        BTreeMap::from([(LocalId(0), Some(DropValue::External(101)))]),
        &paths,
        &plans,
        &mut runtime,
    )
    .expect_err("no se debe adivinar una especialización genérica");
    assert!(error.contains("genéricos"));
    assert!(runtime.dropped.is_empty());
}
