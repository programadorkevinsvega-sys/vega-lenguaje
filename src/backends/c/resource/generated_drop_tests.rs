use super::emit_layout_drop_glue;
use super::emit_resources;
use super::generate_verified;
use super::FrontendModule;

use crate::verified_ir::{FrontendTypeLayout, FrontendTypeLayoutKind, LayoutField, LayoutType};

#[test]
pub(super) fn verified_resource_emission_is_independent_of_frontend_source() {
    let tokens = crate::lexer::Lexer::new(
        "fn main():\n    value = \"resource metadata\"\n    print(value)\n",
    )
    .tokenize()
    .expect("tokens");
    let program = crate::parser::Parser::new(tokens)
        .parse_program()
        .expect("program");
    let (type_errors, type_facts) = crate::typeck::analyze(&program);
    assert!(type_errors.is_empty(), "{type_errors:#?}");
    let (ownership_errors, ownership_facts) =
        crate::checker::check_program_with_facts(&program, type_facts.clone());
    assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");
    let module = crate::ir_lowering::lower(&program, &type_facts, &ownership_facts)
        .expect("verified frontend IR");
    let frontend = &module;
    let resources = crate::resource_ir::lower_and_verify(frontend).expect("verified Resource SSA");
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    let expected =
        generate_verified(&resources, &low_level).expect("C from canonical Resource SSA");

    crate::resource_ir::verify(&resources).expect("verify self-contained Resource module");
    let actual = emit_resources(&resources).expect("C emission without frontend source");
    assert_eq!(actual, expected);
}

#[test]
pub(super) fn struct_drop_clears_owner_before_recursively_dropping_fields() {
    let frontend = FrontendModule {
        functions: Vec::new(),
        declarations: Vec::new(),
        layouts: vec![
            FrontendTypeLayout {
                name: "Child".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Struct {
                    fields: vec![LayoutField {
                        name: "text".into(),
                        ty: LayoutType::String,
                    }],
                },
            },
            FrontendTypeLayout {
                name: "Parent".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Struct {
                    fields: vec![LayoutField {
                        name: "child".into(),
                        ty: LayoutType::Named {
                            name: "Child".into(),
                            args: Vec::new(),
                        },
                    }],
                },
            },
        ],
        borrow_contracts: Vec::new(),
        external_calls: Vec::new(),
        external_generics: Vec::new(),
        from_conversions: Vec::new(),
        monomorphized_instances: Vec::new(),
        specializations: Vec::new(),
    };

    let generated = emit_layout_drop_glue(&frontend.layouts).expect("Drop glue generation");
    let parent = generated
        .split("static inline void lg_drop_Parent(lg_Parent *value) {")
        .nth(1)
        .expect("Parent Drop implementation");

    let clear = parent
        .find("memset(value, 0, sizeof(*value));")
        .expect("owner is invalidated before field destruction");
    let child_drop = parent
        .find("lg_drop_Child(&remaining.f_child);")
        .expect("nested field uses its verified destructor");
    assert!(
        clear < child_drop,
        "owner invalidation must precede recursive Drop"
    );
}
