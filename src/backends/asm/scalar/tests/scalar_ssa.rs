use super::*;

#[test]
fn emits_from_verified_cfg_operations_and_block_terminators() {
    let source = "fn inc(x: Int) -> Int:\n    return x + 1\n\nfn main() -> Int:\n    var total = 0\n    var i = 0\n    while i < 4:\n        i = i + 1\n        if i == 2:\n            continue\n        total = total + inc(i)\n    print(total)\n    return 0\n";
    let module = lower_verified_source(source).unwrap();
    let frontend = module.frontend.as_ref().expect("frontend module");
    assert!(frontend.functions.iter().any(|function| {
        function.ownership_cfg.blocks.iter().any(|block| {
            block.operations().any(|operation| {
                matches!(
                    operation,
                    crate::ownership_cfg::OwnershipOperation::AssignLocal { .. }
                )
            })
        })
    }));
    let low_level = crate::verified_ir::lower_scalar_frontend(&module).unwrap();
    assert!(!low_level.functions.is_empty());
    assert!(low_level.functions.iter().any(|function| {
        function.blocks.iter().any(|block| {
            block.instructions.iter().any(|instruction| {
                matches!(
                    instruction.kind,
                    crate::verified_ir::InstructionKind::Print { .. }
                )
            })
        })
    }));
    let assembly =
        generate_verified_with_drop_plans(&module, &std::collections::BTreeMap::new()).unwrap();
    assert!(assembly.contains(".globl main"));
    assert!(assembly.contains("addq %rcx, %rax"));
    assert!(assembly.contains("call vega_inc"));
    assert!(assembly.contains("call printf@PLT"));
    assert!(assembly.contains("jne .Lvega_"));
    assert!(assembly.contains(".note.GNU-stack"));
}

#[test]
fn emits_assembly_from_the_common_verified_ssa_ir() {
    let source = "fn add(a: Int, b: Int) -> Int:\n    return a + b\n\nfn main() -> Int:\n    print(add(19, 23))\n    return 0\n";
    let module = lower_verified_source(source).unwrap();
    let assembly =
        generate_verified_with_drop_plans(&module, &std::collections::BTreeMap::new()).unwrap();
    assert!(assembly.contains(".globl main"));
    assert!(assembly.contains("addq %rcx, %rax"));
    assert!(assembly.contains("call vega_add"));
    assert!(assembly.contains("call printf@PLT"));
    assert!(assembly.contains(".note.GNU-stack"));
}

#[test]
fn emits_string_from_verified_resource_ssa() {
    let source = "fn main():\n    print(\"String ASM\")\n";
    let module = lower_verified_source(source).unwrap();
    let assembly =
        generate_verified_with_drop_plans(&module, &std::collections::BTreeMap::new()).unwrap();
    assert!(
        assembly.contains("call fwrite@PLT"),
        "ASM debe imprimir String desde su representación nativa"
    );
}
