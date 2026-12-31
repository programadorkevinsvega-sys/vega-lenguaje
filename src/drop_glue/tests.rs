use super::{
    AllocationId, ContainerKind, DropGluePlan, DropPathDestination, DropRuntime, DropValue,
    DynamicDropElement, DynamicElementId, RuntimeAllocation,
};
use crate::frontend_model::FrontendFunction;
use crate::frontend_model::{
    DestructorContract, FrontendTypeLayout, FrontendTypeLayoutKind, LayoutField,
    LayoutGenericParameter, LayoutType, LayoutVariant, LocalId,
};
use std::collections::BTreeMap;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

fn field(name: &str, ty: LayoutType) -> LayoutField {
    LayoutField {
        name: name.into(),
        ty,
    }
}

fn opaque(name: &str, symbol: &str) -> FrontendTypeLayout {
    FrontendTypeLayout {
        name: name.into(),
        generic_params: Vec::new(),
        derives_copy: false,
        kind: FrontendTypeLayoutKind::Opaque {
            destructor: DestructorContract::C {
                symbol: symbol.into(),
            },
        },
    }
}

fn layouts_fixture() -> Vec<FrontendTypeLayout> {
    vec![
        opaque("probe.Token", "vega_probe_Token_drop"),
        FrontendTypeLayout {
            name: "Inner".into(),
            generic_params: Vec::new(),
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Struct {
                fields: vec![
                    field(
                        "token",
                        LayoutType::Named {
                            name: "probe.Token".into(),
                            args: vec![],
                        },
                    ),
                    field("text", LayoutType::String),
                ],
            },
        },
        FrontendTypeLayout {
            name: "Envelope".into(),
            generic_params: Vec::new(),
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Enum {
                variants: vec![
                    LayoutVariant {
                        name: "Data".into(),
                        fields: vec![
                            field(
                                "inner",
                                LayoutType::Named {
                                    name: "Inner".into(),
                                    args: vec![],
                                },
                            ),
                            field(
                                "second",
                                LayoutType::Named {
                                    name: "probe.Token".into(),
                                    args: vec![],
                                },
                            ),
                        ],
                    },
                    LayoutVariant {
                        name: "Failed".into(),
                        fields: vec![field(
                            "error",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        )],
                    },
                    LayoutVariant {
                        name: "Empty".into(),
                        fields: vec![],
                    },
                ],
            },
        },
    ]
}

#[derive(Clone)]
struct CountingRuntime {
    external_drops: Arc<AtomicUsize>,
    strings_dropped: Arc<AtomicUsize>,
    released_lists: Arc<AtomicUsize>,
    order: Vec<u64>,
}

impl DropRuntime for CountingRuntime {
    fn drop_string(&mut self, value: String) {
        self.strings_dropped.fetch_add(1, Ordering::SeqCst);
        drop(value);
    }

    fn drop_external(&mut self, symbol: &str, handle: u64) {
        assert_eq!(symbol, "vega_probe_Token_drop");
        self.external_drops.fetch_add(1, Ordering::SeqCst);
        self.order.push(handle);
    }

    fn drop_rust_native(&mut self, type_path: &str, _handle: u64) {
        panic!("destructor Rust inesperado en fixture C: {type_path}");
    }

    fn drop_builtin_handle(&mut self, name: &str, _handle: u64) {
        panic!("handle builtin inesperado en fixture: {name}");
    }

    fn release_container(&mut self, kind: ContainerKind, elements: usize) {
        if kind == ContainerKind::List {
            self.released_lists.fetch_add(elements, Ordering::SeqCst);
        }
    }
}

fn struct_value(entries: Vec<(&str, DropValue)>) -> DropValue {
    DropValue::Struct(
        entries
            .into_iter()
            .map(|(name, value)| (name.into(), Some(Box::new(value))))
            .collect(),
    )
}

fn drop_path_function(
    resource_type: crate::frontend_model::Type,
    ownership_cfg: crate::ownership_cfg::OwnershipCfg,
) -> FrontendFunction {
    use crate::frontend_model::{
        FrontendAccess, FrontendExpression, FrontendExpressionKind, FrontendLocal,
        FrontendParameter, FrontendStatement, ParamMode, Type, ValueId,
    };
    FrontendFunction {
        name: "drop_path_fixture".into(),
        params: vec![
            FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Read,
            },
            FrontendParameter {
                local: LocalId(1),
                mode: ParamMode::Own,
            },
        ],
        generic_params: Vec::new(),
        generic_bounds: Vec::new(),
        attributes: Vec::new(),
        is_async: false,
        return_type: Type::Unit,
        return_origin: None,
        locals: vec![
            FrontendLocal {
                id: LocalId(0),
                name: "condition".into(),
                ty: Type::Bool,
                mutable: false,
                parameter: Some(ParamMode::Read),
            },
            FrontendLocal {
                id: LocalId(1),
                name: "owner".into(),
                ty: resource_type,
                mutable: true,
                parameter: Some(ParamMode::Own),
            },
        ],
        expressions: vec![FrontendExpression {
            id: ValueId(0),
            ty: Type::Bool,
            access: FrontendAccess::Read,
            kind: FrontendExpressionKind::Local(LocalId(0)),
        }],
        temporary_values: Vec::new(),
        body: vec![FrontendStatement {
            kind: crate::frontend_model::FrontendStatementKind::Return(None),
        }],
        ownership_cfg,
        ownership_checked: true,
    }
}

fn pair_value(left: Option<DropValue>, right: Option<DropValue>) -> DropValue {
    DropValue::Struct(BTreeMap::from([
        ("left".into(), left.map(Box::new)),
        ("right".into(), right.map(Box::new)),
    ]))
}

fn counting_runtime() -> CountingRuntime {
    CountingRuntime {
        external_drops: Arc::new(AtomicUsize::new(0)),
        strings_dropped: Arc::new(AtomicUsize::new(0)),
        released_lists: Arc::new(AtomicUsize::new(0)),
        order: Vec::new(),
    }
}

#[derive(Default)]
struct PhysicalRuntime {
    events: Vec<String>,
}

impl DropRuntime for PhysicalRuntime {
    fn drop_string(&mut self, _value: String) {
        panic!("String instrumentado no esperado en prueba física");
    }
    fn drop_external(&mut self, _symbol: &str, _handle: u64) {
        panic!("destructor externo no esperado en prueba física");
    }
    fn drop_rust_native(&mut self, _type_path: &str, _handle: u64) {
        panic!("destructor Rust no esperado en prueba física");
    }
    fn drop_builtin_handle(&mut self, _name: &str, _handle: u64) {
        panic!("handle builtin no esperado en prueba física");
    }
    fn release_container(&mut self, kind: ContainerKind, elements: usize) {
        self.events.push(format!("container:{kind:?}:{elements}"));
    }
    fn release_allocation(&mut self, allocation: RuntimeAllocation) -> Result<(), String> {
        self.events.push(format!("free:{}", allocation.id.0));
        Ok(())
    }
    fn retire_dynamic_id(&mut self, id: DynamicElementId) -> Result<(), String> {
        self.events.push(format!("retire:{}", id.0));
        Ok(())
    }
}

#[path = "tests/cases_01.rs"]
mod cases_01;
#[path = "tests/cases_02.rs"]
mod cases_02;
#[path = "tests/cases_03.rs"]
mod cases_03;
#[path = "tests/cases_04.rs"]
mod cases_04;
#[path = "tests/cases_05.rs"]
mod cases_05;
#[path = "tests/cases_06.rs"]
mod cases_06;
#[path = "tests/cases_07.rs"]
mod cases_07;
#[path = "tests/cases_08.rs"]
mod cases_08;
#[path = "tests/cases_09.rs"]
mod cases_09;
#[path = "tests/cases_10.rs"]
mod cases_10;
#[path = "tests/runtime_model_cases.rs"]
mod runtime_model_cases;
