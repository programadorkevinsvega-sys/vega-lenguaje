use super::*;
use crate::frontend_model::{FrontendAbi, LayoutType};
use crate::resource_ir::{ResourceDeclaration, ResourceDeclarationKind, ResourceTypeLayoutKind};

#[test]
fn relation_rejects_changed_layout_fields() {
    let backend = backend_for(
        "struct Boxed:\n    value: String\n\nfn main():\n    item = Boxed(\"owned\")\n    print(item.value)\n",
    );
    let mut low_level = backend.resource_low_level().clone();
    let layout = low_level
        .metadata
        .layouts
        .iter_mut()
        .find(|layout| layout.name == "Boxed")
        .expect("layout Boxed");
    let ResourceTypeLayoutKind::Struct { fields } = &mut layout.kind else {
        panic!("Boxed debe tener layout de struct");
    };
    fields[0].ty = LayoutType::Bool;

    rejects_low_level_change(&backend, &low_level, "layouts, representación");
}

#[test]
fn relation_rejects_an_unmatched_abi_declaration() {
    let backend = backend_for("fn main():\n    print(1)\n");
    let mut low_level = backend.resource_low_level().clone();
    low_level.metadata.declarations.push(ResourceDeclaration {
        kind: ResourceDeclarationKind::Extern,
        name: "unbound".into(),
        abi: Some(FrontendAbi::C),
    });

    rejects_low_level_change(&backend, &low_level, "declaraciones, ABI");
}
