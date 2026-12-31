use super::verify_type_layouts;
use super::{
    ContainerKind, DestructorContract, DropGluePlan, DropRuntime, FrontendTypeLayout,
    FrontendTypeLayoutKind, LayoutType,
};

#[derive(Default)]
pub(in crate::multi_function_drop) struct CountingRuntime {
    pub(crate) dropped: Vec<u64>,
}

impl DropRuntime for CountingRuntime {
    fn drop_string(&mut self, _value: String) {}
    fn drop_external(&mut self, symbol: &str, handle: u64) {
        assert_eq!(symbol, "vega_probe_Token_drop");
        self.dropped.push(handle);
    }
    fn drop_rust_native(&mut self, type_path: &str, _handle: u64) {
        panic!("destructor Rust inesperado: {type_path}");
    }
    fn drop_builtin_handle(&mut self, name: &str, _handle: u64) {
        panic!("handle builtin inesperado: {name}");
    }
    fn release_container(&mut self, _kind: ContainerKind, _elements: usize) {}
}

pub(in crate::multi_function_drop) fn token_layout() -> FrontendTypeLayout {
    FrontendTypeLayout {
        name: "Token".into(),
        generic_params: Vec::new(),
        derives_copy: false,
        kind: FrontendTypeLayoutKind::Opaque {
            destructor: DestructorContract::C {
                symbol: "vega_probe_Token_drop".into(),
            },
        },
    }
}

pub(in crate::multi_function_drop) fn token_plan() -> (LayoutType, DropGluePlan) {
    let verified = verify_type_layouts(&[token_layout()]).expect("layout Token verificable");
    let ty = LayoutType::Named {
        name: "Token".into(),
        args: Vec::new(),
    };
    let plan = DropGluePlan::build(&verified, ty.clone())
        .expect("plan construible")
        .expect("Token requiere Drop");
    (ty, plan)
}
