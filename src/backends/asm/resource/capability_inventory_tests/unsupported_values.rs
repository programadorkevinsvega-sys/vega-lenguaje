use super::super::capability_inventory::{classify_resource_value, AsmCapability};
use super::super::imports::Type;
use super::option;
use crate::resource_ir::ResourceAccess;

#[test]
fn unsupported_resource_value_variants_are_never_admitted() {
    use crate::resource_ir::{ResourceValue, ResourceValueOperation as V};
    use crate::verified_ir::{FrontendBinaryOp, UnaryOp, ValueId};

    let id = ValueId(0);
    let owned = crate::verified_ir::ValueOwnership::Owned;
    let make = |ty: Type, kind: V| ResourceValue {
        id,
        ty,
        access: ResourceAccess::Own,
        kind,
    };
    let unsupported = [
        make(Type::F64, V::F64Bits(0)),
        make(Type::Unit, V::Await(id)),
        make(
            Type::Unit,
            V::Lambda {
                parameters: vec![],
                body: id,
            },
        ),
        make(Type::I64, V::Symbol("Some".into())),
        make(
            Type::Vega {
                head: "Option".into(),
                args: vec![Type::F64],
                ownership: owned,
            },
            V::Symbol("None".into()),
        ),
    ];
    for value in unsupported {
        assert!(
            matches!(
                classify_resource_value(&value),
                AsmCapability::Unsupported(_)
            ),
            "Unsupported Resource value unexpectedly admitted: {value:?}"
        );
    }

    let supported = [
        make(Type::Bool, V::Bool(true)),
        make(Type::I64, V::I64(1)),
        make(Type::String, V::String("x".into())),
        make(Type::I64, V::Local(crate::verified_ir::LocalId(0))),
        make(option(Type::I64), V::Symbol("None".into())),
        make(Type::Unit, V::Symbol("unit".into())),
        make(
            Type::I64,
            V::Unary {
                op: UnaryOp::Negate,
                operand: id,
            },
        ),
        make(
            Type::I64,
            V::Binary {
                op: FrontendBinaryOp::Add,
                left: id,
                right: id,
            },
        ),
        make(
            Type::I64,
            V::Call {
                callee: crate::resource_ir::ResourceCallable::Named("f".into()),
                arguments: vec![id],
                argument_modes: vec![crate::verified_ir::ParamMode::Read],
                expected_argument_types: vec![Type::I64],
                receiver_mode: None,
            },
        ),
        make(
            Type::I64,
            V::Field {
                base: id,
                name: "field".into(),
            },
        ),
        make(
            Type::I64,
            V::Index {
                base: id,
                index: id,
            },
        ),
        make(Type::I64, V::Try(id)),
        make(Type::I64, V::List(vec![id])),
        make(Type::I64, V::Map(vec![(id, id)])),
    ];
    for value in supported {
        assert_eq!(
            classify_resource_value(&value),
            AsmCapability::Supported,
            "Resource value expected in Supported inventory: {value:?}"
        );
    }
}
