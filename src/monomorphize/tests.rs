use super::*;
use crate::verified_ir::{
    FrontendAccess, FrontendCallable, FrontendExpression, FrontendExpressionKind, FrontendLocal,
    FrontendParameter, FrontendStatementKind, LocalId, ParamMode, ValueId, ValueOwnership,
};

fn local(id: u32, name: &str, ty: Type, mode: Option<ParamMode>) -> FrontendLocal {
    FrontendLocal {
        id: LocalId(id),
        name: name.into(),
        ty,
        mutable: false,
        parameter: mode,
    }
}

#[test]
fn specializes_generic_function_for_distinct_concrete_types() {
    let mut template = FrontendFunction {
        name: "identity".into(),
        params: vec![FrontendParameter {
            local: LocalId(0),
            mode: ParamMode::Own,
        }],
        generic_params: vec!["T".into()],
        generic_bounds: vec![("T".into(), vec![])],
        attributes: vec![],
        is_async: false,
        return_type: Type::Vega {
            head: "T".into(),
            args: vec![],
            ownership: ValueOwnership::Owned,
        },
        return_origin: None,
        locals: vec![local(
            0,
            "value",
            Type::Vega {
                head: "T".into(),
                args: vec![],
                ownership: ValueOwnership::Owned,
            },
            Some(ParamMode::Own),
        )],
        expressions: vec![FrontendExpression {
            id: ValueId(0),
            ty: Type::Vega {
                head: "T".into(),
                args: vec![],
                ownership: ValueOwnership::Owned,
            },
            access: FrontendAccess::Own,
            kind: FrontendExpressionKind::Local(LocalId(0)),
        }],
        temporary_values: vec![],
        body: vec![crate::verified_ir::FrontendStatement {
            kind: FrontendStatementKind::Return(Some(ValueId(0))),
        }],
        ownership_cfg: crate::ownership_cfg::OwnershipCfg::default(),
        ownership_checked: true,
    };
    let call = |value_id: u32, ty: Type| FrontendExpression {
        id: ValueId(value_id),
        ty: ty.clone(),
        access: FrontendAccess::Read,
        kind: FrontendExpressionKind::Call {
            callee: FrontendCallable::Named("identity".into()),
            arguments: vec![ValueId(value_id - 1)],
            argument_modes: vec![ParamMode::Own],
            expected_argument_types: vec![ty],
            receiver_mode: None,
        },
    };
    let mut caller = FrontendFunction {
        name: "main".into(),
        params: vec![],
        generic_params: vec![],
        generic_bounds: vec![],
        attributes: vec![],
        is_async: false,
        return_type: Type::Unit,
        return_origin: None,
        locals: vec![
            local(0, "number", Type::I64, None),
            local(1, "text", Type::String, None),
        ],
        expressions: vec![
            FrontendExpression {
                id: ValueId(0),
                ty: Type::I64,
                access: FrontendAccess::Read,
                kind: FrontendExpressionKind::Local(LocalId(0)),
            },
            call(1, Type::I64),
            FrontendExpression {
                id: ValueId(2),
                ty: Type::String,
                access: FrontendAccess::Read,
                kind: FrontendExpressionKind::Local(LocalId(1)),
            },
            call(3, Type::String),
        ],
        temporary_values: vec![],
        body: vec![],
        ownership_cfg: crate::ownership_cfg::OwnershipCfg::default(),
        ownership_checked: true,
    };

    // Fix IDs in the template/caller expressions are dense by construction.
    template.expressions[0].id = ValueId(0);
    let specialized = specialize_functions(vec![template, caller.clone()]).unwrap();
    assert_eq!(specialized.len(), 3);
    assert!(specialized
        .iter()
        .any(|function| function.name == "identity__Int"
            && function.return_type == Type::I64
            && function.generic_params.is_empty()));
    assert!(specialized
        .iter()
        .any(|function| function.name == "identity__Str"
            && function.return_type == Type::String
            && function.generic_params.is_empty()));
    caller = specialized
        .iter()
        .find(|function| function.name == "main")
        .unwrap()
        .clone();
    assert!(matches!(
        &caller.expressions[1].kind,
        FrontendExpressionKind::Call { callee: FrontendCallable::Named(name), .. }
            if name == "identity__Int"
    ));
    assert!(matches!(
        &caller.expressions[3].kind,
        FrontendExpressionKind::Call { callee: FrontendCallable::Named(name), .. }
            if name == "identity__Str"
    ));
}

#[test]
fn rejects_copy_bound_violation_at_specialization() {
    let template = FrontendFunction {
        name: "copy_only".into(),
        params: vec![FrontendParameter {
            local: LocalId(0),
            mode: ParamMode::Read,
        }],
        generic_params: vec!["T".into()],
        generic_bounds: vec![("T".into(), vec!["Copy".into()])],
        attributes: vec![],
        is_async: false,
        return_type: Type::Unit,
        return_origin: None,
        locals: vec![local(
            0,
            "value",
            Type::Vega {
                head: "T".into(),
                args: vec![],
                ownership: ValueOwnership::Copy,
            },
            Some(ParamMode::Read),
        )],
        expressions: vec![],
        temporary_values: vec![],
        body: vec![],
        ownership_cfg: crate::ownership_cfg::OwnershipCfg::default(),
        ownership_checked: true,
    };
    let caller = FrontendFunction {
        name: "main".into(),
        params: vec![],
        generic_params: vec![],
        generic_bounds: vec![],
        attributes: vec![],
        is_async: false,
        return_type: Type::Unit,
        return_origin: None,
        locals: vec![local(0, "text", Type::String, None)],
        expressions: vec![
            FrontendExpression {
                id: ValueId(0),
                ty: Type::String,
                access: FrontendAccess::Read,
                kind: FrontendExpressionKind::Local(LocalId(0)),
            },
            FrontendExpression {
                id: ValueId(1),
                ty: Type::Unit,
                access: FrontendAccess::Read,
                kind: FrontendExpressionKind::Call {
                    callee: FrontendCallable::Named("copy_only".into()),
                    arguments: vec![ValueId(0)],
                    argument_modes: vec![ParamMode::Read],
                    expected_argument_types: vec![Type::String],
                    receiver_mode: None,
                },
            },
        ],
        temporary_values: vec![],
        body: vec![],
        ownership_cfg: crate::ownership_cfg::OwnershipCfg::default(),
        ownership_checked: true,
    };
    assert!(specialize_functions(vec![template, caller]).unwrap_err()[0].contains("Copy"));
}
