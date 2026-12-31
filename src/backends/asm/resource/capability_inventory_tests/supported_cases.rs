use super::super::capability_inventory::{
    classify_asm_type, classify_resource_instruction, classify_resource_terminator,
    classify_resource_value, AsmCapability,
};
use super::{
    fixture_resources, instruction_mentions_type, instruction_tag, terminator_tag, type_key,
    value_tag,
};

#[test]
fn supported_inventory_cases_are_bound_to_lowered_specializations() {
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string("tests/seguridad/asm-supported-execution-v1.json")
            .expect("ASM execution inventory"),
    )
    .expect("valid ASM execution inventory JSON");
    assert_eq!(manifest["schema"], "vega.asm-supported-execution.v1");
    let cases = manifest["cases"].as_array().expect("case array");
    let mut covered =
        std::collections::BTreeMap::<String, std::collections::BTreeSet<String>>::new();
    for case in cases {
        let kind = case["kind"].as_str().unwrap_or("instruction");
        let variant = case["variant"].as_str().expect("variant");
        let fixture_name = case["fixture"].as_str().expect("fixture");
        let specialization = case["specialization"].as_str().expect("specialization");
        let path = std::path::Path::new("tests/seguridad/positivos").join(fixture_name);
        let resources = fixture_resources(&path);
        let mut observed_variant = false;
        let mut specialization_type = None;
        for function in &resources.functions {
            if type_key(&function.return_type) == specialization {
                specialization_type = Some(&function.return_type);
            }
            for (_, ty, _) in &function.locals {
                if type_key(ty) == specialization {
                    specialization_type = Some(ty);
                }
            }
            for value in &function.values {
                if type_key(&value.ty) == specialization {
                    specialization_type = Some(&value.ty);
                }
            }
            if kind == "value" {
                for value in &function.values {
                    if value_tag(value) == variant && type_key(&value.ty) == specialization {
                        assert_eq!(
                                classify_resource_value(value),
                                AsmCapability::Supported,
                                "manifest claims unsupported value lowering: {variant} in {fixture_name}"
                            );
                        observed_variant = true;
                    }
                }
            }
            for block in &function.blocks {
                match kind {
                    "instruction" => {
                        for instruction in &block.instructions {
                            if instruction_tag(&instruction.kind) == variant
                                && instruction_mentions_type(
                                    &instruction.kind,
                                    function,
                                    specialization,
                                )
                            {
                                assert_eq!(
                                        classify_resource_instruction(instruction),
                                        AsmCapability::Supported,
                                        "manifest claims unsupported lowering: {variant} in {fixture_name}"
                                    );
                                observed_variant = true;
                            }
                        }
                    }
                    "terminator" if terminator_tag(&block.terminator) == variant => {
                        assert_eq!(
                                classify_resource_terminator(&block.terminator),
                                AsmCapability::Supported,
                                "manifest claims unsupported terminator lowering: {variant} in {fixture_name}"
                            );
                        observed_variant = true;
                    }
                    "type" => {}
                    "value" => {}
                    "terminator" => {}
                    other => panic!("unknown ASM inventory category {other}"),
                }
            }
        }
        if kind == "type" {
            observed_variant = specialization_type.is_some();
            assert_eq!(
                variant,
                format!("Type.{specialization}"),
                "type case must identify the exact specialization"
            );
        }
        assert!(
            observed_variant,
            "{fixture_name} does not lower {kind} {variant}"
        );
        let specialization_type = specialization_type.unwrap_or_else(|| {
            panic!("{fixture_name} does not contain declared specialization {specialization}")
        });
        let drop_plans = crate::drop_glue::build_resource_module_drop_plans(
            &resources,
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .expect("fixture layouts and Drop plans");
        assert_eq!(
            classify_asm_type(specialization_type, &drop_plans),
            AsmCapability::Supported,
            "{fixture_name} does not contain declared specialization {specialization}"
        );
        assert!(
            covered
                .entry(kind.to_owned())
                .or_default()
                .insert(variant.to_owned()),
            "duplicate {kind} inventory entry for {variant}"
        );
    }
    let expected = [
        (
            "instruction",
            [
                "Allocate.List",
                "Allocate.Map",
                "AllocateString",
                "ConstructStruct",
                "ConstructResult",
                "ListInsert",
                "ListClone",
                "MapClone",
                "MapInsert",
                "MapRead",
                "ListMutate",
                "ListRead",
                "MapMutate",
                "InitializeOwner",
                "ReadOwner",
                "MoveOwner",
                "BorrowOwner",
                "EndResourceBorrow",
                "DropOwner",
                "AssignOwner",
                "AssignLocal",
                "AssignPlace",
                "BindPattern",
                "Invoke",
                "Evaluate",
                "AssumeVariant",
            ]
            .as_slice(),
        ),
        (
            "value",
            [
                "Value.Bool",
                "Value.I64",
                "Value.String",
                "Value.Local",
                "Value.Symbol.None",
                "Value.Symbol.unit",
                "Value.Unary",
                "Value.Binary",
                "Value.Call",
                "Value.Field",
                "Value.Index",
                "Value.Try",
                "Value.List",
                "Value.Map",
            ]
            .as_slice(),
        ),
        (
            "terminator",
            [
                "Terminator.Jump",
                "Terminator.Branch",
                "Terminator.Match",
                "Terminator.ForNext",
                "Terminator.Try",
                "Terminator.Return",
                "Terminator.Propagate",
                "Terminator.Unreachable",
            ]
            .as_slice(),
        ),
        (
            "type",
            [
                "Type.Unit",
                "Type.Bool",
                "Type.Int",
                "Type.String",
                "Type.Error",
                "Type.List[Int]",
                "Type.Map[String, Int]",
                "Type.Envelope",
                "Type.Result[Int, Error]",
                "Type.List[Envelope]",
                "Type.Map[String, String]",
                "Type.Map[Int, Int]",
                "Type.Option[Int]",
                "Type.Pair",
                "Type.Result[Unit, SourceError]",
                "Type.Result[Unit, ApiError]",
                "Type.List[Bool]",
                "Type.Map[Int, String]",
            ]
            .as_slice(),
        ),
    ];
    for (kind, variants) in expected {
        for variant in variants {
            assert!(
                covered
                    .get(kind)
                    .is_some_and(|items| items.contains(*variant)),
                "Supported {kind} variant lacks an execution case: {variant}"
            );
        }
    }
}
