use super::*;

#[test]
fn emits_from_verified_cfg_operations_and_block_terminators() {
    let source = "fn inc(x: Int) -> Int:\n    return x + 1\n\nfn main() -> Int:\n    var total = 0\n    var i = 0\n    while i < 4:\n        i = i + 1\n        if i == 2:\n            continue\n        total = total + inc(i)\n    print(total)\n    return 0\n";
    let module = lower_verified_source(source).unwrap();
    let frontend = &module;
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
    let low_level =
        crate::verified_ir::lower_scalar_frontend(frontend).expect("lowering escalar verificado");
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
        generate_verified_with_drop_plans(&low_level, &std::collections::BTreeMap::new()).unwrap();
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
    let low_level =
        crate::verified_ir::lower_scalar_frontend(&module).expect("lowering escalar verificado");
    let assembly =
        generate_verified_with_drop_plans(&low_level, &std::collections::BTreeMap::new()).unwrap();
    assert!(assembly.contains(".globl main"));
    assert!(assembly.contains("addq %rcx, %rax"));
    assert!(assembly.contains("call vega_add"));
    assert!(assembly.contains("call printf@PLT"));
    assert!(assembly.contains(".note.GNU-stack"));
}

#[test]
fn scalar_ir_preserves_float_bits_and_ieee_semantics_before_asm_rejection() {
    let module =
        lower_verified_source("fn calculate(value: Float) -> Float:\n    return -(value + 1.25)\n")
            .unwrap();
    let low_level =
        crate::verified_ir::lower_scalar_frontend(&module).expect("Float representable in IR");
    let instructions = low_level.functions[0]
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .collect::<Vec<_>>();

    assert!(instructions.iter().any(|instruction| matches!(
        instruction.kind,
        crate::verified_ir::InstructionKind::Const {
            value: crate::verified_ir::Constant::F64Bits(_)
        }
    )));
    assert!(instructions.iter().any(|instruction| matches!(
        instruction.kind,
        crate::verified_ir::InstructionKind::Binary {
            op: crate::verified_ir::BinaryOp::Add,
            semantics: crate::verified_ir::BinarySemantics::FloatIeee,
            ..
        }
    )));
    assert!(instructions.iter().any(|instruction| matches!(
        instruction.kind,
        crate::verified_ir::InstructionKind::Unary {
            op: crate::verified_ir::UnaryOp::Negate,
            integer_overflow: None,
            ..
        }
    )));
    assert!(
        generate_verified_with_drop_plans(&low_level, &std::collections::BTreeMap::new()).is_err()
    );
}

#[test]
fn emits_string_from_verified_resource_ssa() {
    let source = "fn main():\n    print(\"String ASM\")\n";
    let mut frontend = lower_verified_source(source).unwrap();
    let mut resources = crate::resource_ir::lower_and_verify(&frontend).unwrap();
    crate::ir_pipeline::attach_runtime_instances(&mut frontend, &mut resources).unwrap();
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    let plans = crate::drop_glue::build_resource_module_drop_plans(
        &resources,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .unwrap();
    let assembly = generate_verified_with_resources(&resources, &low_level, &plans).unwrap();
    assert!(
        assembly.contains("call fwrite@PLT"),
        "ASM debe imprimir String desde su representación nativa"
    );
}
