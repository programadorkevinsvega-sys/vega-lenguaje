use super::super::lower_and_verify_source;
use super::super::ownership_pipeline_support::verified_resources;
use crate::resource_ir::ResourceInstructionKind;

#[test]
fn scalar_and_resource_operations_lower_to_their_canonical_ir_families() {
    let scalar_frontend =
        lower_and_verify_source("fn main() -> Int:\n    value = 20 + 22\n    return value\n")
            .expect("frontend escalar");
    let scalar = crate::verified_ir::lower_scalar_frontend(&scalar_frontend).expect("Scalar SSA");
    assert!(scalar.functions.iter().any(|function| {
        function
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .any(|instruction| {
                matches!(
                    instruction.kind,
                    crate::verified_ir::InstructionKind::Binary { .. }
                )
            })
    }));

    let (_, resources) =
        verified_resources("fn main():\n    text = \"owned\" + \" value\"\n    print(text)\n");
    assert!(resources.functions.iter().any(|function| {
        function
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .any(|instruction| {
                matches!(
                    instruction.kind,
                    ResourceInstructionKind::AllocateString { .. }
                )
            })
    }));
    assert!(resources.functions.iter().any(|function| {
        function
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .any(|instruction| {
                matches!(instruction.kind, ResourceInstructionKind::DropOwner { .. })
            })
    }));
}

#[test]
fn source_pipeline_rejects_unknown_external_calls() {
    let source = r#"
extern "C" unknown:
    fn call() -> Unit

fn main():
    unknown.call()
"#;
    let errors = lower_and_verify_source(source)
        .expect_err("la llamada externa no tiene contrato semántico verificado");
    assert!(
        errors
            .iter()
            .any(|error| error.contains("contrato") || error.contains("firma verificada")),
        "{errors:?}"
    );
}
