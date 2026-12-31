use super::imports::{
    is_cloneable_map_type, is_supported_list_type, is_supported_map_type, is_supported_option_type,
    is_supported_result_type, is_supported_struct_type, map_types, BTreeMap, LayoutType,
    OwnershipTerminator, ResourceInstruction, ResourceInstructionKind, Type,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AsmCapability {
    Supported,
    Unsupported(&'static str),
}

pub(super) fn classify_resource_instruction(instruction: &ResourceInstruction) -> AsmCapability {
    use ResourceInstructionKind as I;
    match &instruction.kind {
        I::Allocate {
            kind: crate::resource_ir::ContainerKind::List | crate::resource_ir::ContainerKind::Map,
            ..
        }
        | I::AllocateString { .. }
        | I::ConstructStruct { .. }
        | I::ConstructResult { .. }
        | I::ListInsert { .. }
        | I::ListClone { .. }
        | I::MapClone { .. }
        | I::MapInsert { .. }
        | I::MapRead { .. }
        | I::ListMutate { .. }
        | I::ListRead { .. }
        | I::MapMutate { .. }
        | I::InitializeOwner { .. }
        | I::ReadOwner { .. }
        | I::MoveOwner { .. }
        | I::BorrowOwner { .. }
        | I::EndResourceBorrow { .. }
        | I::DropOwner { .. }
        | I::AssignOwner { .. }
        | I::AssignLocal { .. }
        | I::AssignPlace { .. }
        | I::BindPattern { .. }
        | I::Invoke { .. }
        | I::Evaluate(_)
        | I::AssumeVariant { .. } => AsmCapability::Supported,
    }
}

pub(super) fn classify_resource_value(value: &crate::resource_ir::ResourceValue) -> AsmCapability {
    use crate::resource_ir::ResourceValueOperation as V;
    match &value.kind {
        V::Bool(_)
        | V::I64(_)
        | V::String(_)
        | V::Local(_)
        | V::Unary { .. }
        | V::Binary { .. }
        | V::Call { .. }
        | V::Field { .. }
        | V::Index { .. }
        | V::Try(_)
        | V::List(_)
        | V::Map(_) => AsmCapability::Supported,
        V::Symbol(name) if name == "None" && is_supported_option_type(&value.ty) => {
            AsmCapability::Supported
        }
        V::Symbol(name) if name == "unit" && value.ty == Type::Unit => AsmCapability::Supported,
        V::Symbol(_) => AsmCapability::Unsupported("símbolo sin lowering Resource ASM"),
        V::F64Bits(_) => AsmCapability::Unsupported("Float no tiene representación ASM verificada"),
        V::Await(_) => AsmCapability::Unsupported("Await no tiene lowering ASM"),
        V::Lambda { .. } => AsmCapability::Unsupported("Lambda no tiene lowering ASM"),
    }
}

pub(super) fn classify_resource_terminator(terminator: &OwnershipTerminator) -> AsmCapability {
    match terminator {
        OwnershipTerminator::Jump(_)
        | OwnershipTerminator::Branch { .. }
        | OwnershipTerminator::Match { .. }
        | OwnershipTerminator::ForNext { .. }
        | OwnershipTerminator::Try { .. }
        | OwnershipTerminator::Return(_)
        | OwnershipTerminator::Propagate { .. }
        | OwnershipTerminator::Unreachable => AsmCapability::Supported,
    }
}

pub(super) fn classify_asm_type(
    ty: &Type,
    drop_plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> AsmCapability {
    match ty {
        Type::Unit | Type::Bool | Type::I64 | Type::String => AsmCapability::Supported,
        Type::F64 => AsmCapability::Unsupported("Float no tiene lowering ASM String"),
        Type::Resource(name) if name == "Error" => AsmCapability::Supported,
        Type::Resource(_) => AsmCapability::Unsupported("recurso sin layout ASM concreto"),
        Type::Vega { head, args, .. }
            if args.is_empty()
                && matches!(head.as_str(), "Unit" | "Bool" | "Int" | "String" | "Error") =>
        {
            AsmCapability::Supported
        }
        Type::Vega { head, .. } if head == "List" => {
            if is_supported_list_type(ty) {
                AsmCapability::Supported
            } else {
                AsmCapability::Unsupported("List sin especialización física ASM")
            }
        }
        Type::Vega { head, .. } if head == "Map" => {
            if is_supported_map_type(ty) {
                AsmCapability::Supported
            } else if map_types(ty).is_some_and(|(key, _)| !matches!(key, Type::I64 | Type::String))
            {
                AsmCapability::Unsupported("Hash/Eq ASM no está verificado para la clave Bool")
            } else {
                AsmCapability::Unsupported("Map sin especialización física ASM")
            }
        }
        Type::Vega { head, .. } if head == "Option" => {
            if is_supported_option_type(ty) {
                AsmCapability::Supported
            } else {
                AsmCapability::Unsupported("Option sin payload ASM soportado")
            }
        }
        Type::Vega { head, .. } if head == "Result" => {
            if is_supported_result_type(ty, drop_plans) {
                AsmCapability::Supported
            } else {
                AsmCapability::Unsupported("Result sin layout o Drop ASM verificado")
            }
        }
        Type::Vega { .. } => {
            if is_supported_struct_type(ty, drop_plans) {
                AsmCapability::Supported
            } else {
                AsmCapability::Unsupported("tipo nominal sin layout y Drop ASM verificados")
            }
        }
        Type::Function { .. } => AsmCapability::Unsupported("tipo Function sin representación ASM"),
        Type::Unknown(_) => AsmCapability::Unsupported("tipo Unknown no puede llegar a ASM"),
        Type::AnyRead => AsmCapability::Unsupported("AnyRead sin representación Resource ASM"),
        Type::Ref { .. } => AsmCapability::Unsupported("préstamo sin representación ASM"),
    }
}

pub(super) fn validate_asm_capability_inventory(
    resources: &crate::resource_ir::ResourceSsaModule,
    drop_plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    for function in &resources.functions {
        for ty in std::iter::once(&function.return_type)
            .chain(function.locals.iter().map(|local| &local.1))
            .chain(function.values.iter().map(|value| &value.ty))
        {
            if let AsmCapability::Unsupported(reason) = classify_asm_type(ty, drop_plans) {
                errors.push(format!(
                    "backend ASM: {} tipo {:?} sin capacidad: {reason}",
                    function.name, ty
                ));
            }
        }
        for value in &function.values {
            if let AsmCapability::Unsupported(reason) = classify_resource_value(value) {
                errors.push(format!(
                    "backend ASM: {} ValueId {} sin capacidad: {reason}",
                    function.name, value.id.0
                ));
            }
        }
        for block in &function.blocks {
            for (index, instruction) in block.instructions.iter().enumerate() {
                if let AsmCapability::Unsupported(reason) =
                    classify_resource_instruction(instruction)
                {
                    errors.push(format!(
                        "backend ASM: {} bloque {} instrucción {} sin capacidad: {reason}",
                        function.name, block.id, index
                    ));
                }
                if let ResourceInstructionKind::MapClone { call, source, .. } = &instruction.kind {
                    let call_value = function.values.iter().find(|value| value.id == *call);
                    let source_value = function.values.iter().find(|value| value.id == *source);
                    if !call_value
                        .zip(source_value)
                        .is_some_and(|(call, source)| {
                            call.ty == source.ty
                                && is_cloneable_map_type(&call.ty)
                                && matches!(
                                    &call.kind,
                                    crate::resource_ir::ResourceValueOperation::Call {
                                        callee: crate::resource_ir::ResourceCallable::Method {
                                            receiver,
                                            name,
                                        },
                                        arguments,
                                        receiver_mode: Some(crate::verified_ir::ParamMode::Read),
                                        ..
                                    } if *receiver == source.id && name == "clone" && arguments.is_empty()
                                )
                        })
                    {
                        errors.push(format!(
                            "backend ASM: {} MapClone no tiene clonación profunda verificada para la especialización",
                            function.name
                        ));
                    }
                }
            }
            if let AsmCapability::Unsupported(reason) =
                classify_resource_terminator(&block.terminator)
            {
                errors.push(format!(
                    "backend ASM: {} bloque {} terminador sin capacidad: {reason}",
                    function.name, block.id
                ));
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}
