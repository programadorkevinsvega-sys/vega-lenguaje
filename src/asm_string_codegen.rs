use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::ownership_cfg::OwnershipTerminator;
use crate::resource_ir::{AllocationId, ResourceInstruction, ResourceSsaFunction};
use crate::verified_ir::{FrontendBinaryOp, LayoutType, LocalId, ParamMode, Type, ValueId};

const STRING_WORDS: usize = 7;
const STRING_PTR: usize = 0;
const STRING_LEN: usize = 1;
const STRING_HEAP: usize = 2;
const STRING_OWNER_FUNCTION: usize = 3;
const STRING_OWNER_INDEX: usize = 4;
const STRING_OWNER_KIND: usize = 5;
const STRING_ACTIVE: usize = 6;
const MAP_I64_WORDS: usize = 9;
const MAP_I64_LEN: usize = 1;
const MAP_I64_ACTIVE: usize = 7;
const LIST_I64_WORDS: usize = 8;
const LIST_I64_LEN: usize = 2;
const LIST_I64_CAP: usize = 3;
const LIST_I64_ACTIVE: usize = 7;
const STRUCT_HEADER_WORDS: usize = 4;

#[derive(Clone)]
struct Literal {
    label: String,
    bytes: Vec<u8>,
}

fn is_map_i64_i64(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        } if head == "Map" && args.as_slice() == [Type::I64, Type::I64]
    )
}

fn map_types(ty: &Type) -> Option<(&Type, &Type)> {
    match ty {
        Type::Vega { head, args, .. } if head == "Map" && args.len() == 2 => {
            Some((&args[0], &args[1]))
        }
        _ => None,
    }
}

fn list_element_type(ty: &Type) -> Option<&Type> {
    match ty {
        Type::Vega { head, args, .. } if head == "List" && args.len() == 1 => args.first(),
        _ => None,
    }
}

fn is_map_type(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            ownership: crate::verified_ir::ValueOwnership::Owned,
            ..
        } if head == "Map"
    )
}

fn is_list_type(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            ownership: crate::verified_ir::ValueOwnership::Owned,
            ..
        } if head == "List"
    )
}

fn is_list_i64(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        } if head == "List" && args.as_slice() == [Type::I64]
    )
}

fn type_suffix(ty: &Type) -> Option<String> {
    match ty {
        Type::I64 => Some("i64".into()),
        Type::Bool => Some("bool".into()),
        Type::String => Some("string".into()),
        ty if is_list_type(ty) => Some(format!("list_{}", type_suffix(list_element_type(ty)?)?)),
        ty if is_map_type(ty) => {
            let (key, value) = map_types(ty)?;
            Some(format!("map_{}_{}", type_suffix(key)?, type_suffix(value)?))
        }
        Type::Vega { head, args, .. }
            if !matches!(head.as_str(), "Option" | "Result" | "Error" | "Set") =>
        {
            let name = head
                .chars()
                .map(|ch| {
                    if ch.is_ascii_alphanumeric() {
                        ch.to_ascii_lowercase()
                    } else {
                        '_'
                    }
                })
                .collect::<String>();
            let arguments = args.iter().map(type_suffix).collect::<Option<Vec<_>>>()?;
            Some(if arguments.is_empty() {
                format!("struct_{name}")
            } else {
                format!("struct_{name}_{}", arguments.join("_"))
            })
        }
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AsmCapability {
    Supported,
    Unsupported(&'static str),
}

fn classify_resource_instruction(instruction: &ResourceInstruction) -> AsmCapability {
    use crate::verified_ir::InstructionKind as I;
    match instruction {
        I::Allocate {
            kind: crate::resource_ir::ContainerKind::List | crate::resource_ir::ContainerKind::Map,
            ..
        }
        | I::AllocateString { .. }
        | I::ConstructStruct { .. }
        | I::ConstructResult { .. }
        | I::ListInsert { .. }
        | I::ListClone { .. }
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
        I::MapClone { .. } => AsmCapability::Unsupported("MapClone no tiene lowering ASM"),
        I::Const { .. }
        | I::LoadCopy { .. }
        | I::Store { .. }
        | I::MoveOut { .. }
        | I::Borrow { .. }
        | I::EndBorrow { .. }
        | I::Unary { .. }
        | I::Binary { .. }
        | I::Call { .. }
        | I::Print { .. }
        | I::Drop { .. } => {
            AsmCapability::Unsupported("instrucción scalar fuera del dispatch Resource ASM")
        }
    }
}

fn classify_resource_value(value: &crate::resource_ir::ResourceValue) -> AsmCapability {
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

fn classify_resource_terminator(terminator: &OwnershipTerminator) -> AsmCapability {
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

fn classify_asm_type(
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

fn validate_asm_capability_inventory(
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

fn map_runtime_name(ty: &Type) -> Option<String> {
    if is_map_i64_i64(ty) {
        Some("lg_map_i64".into())
    } else {
        is_supported_map_type(ty).then(|| format!("lg_{}", type_suffix(ty).unwrap()))
    }
}

fn list_runtime_name(ty: &Type) -> Option<String> {
    is_supported_list_type(ty).then(|| format!("lg_{}", type_suffix(ty).unwrap()))
}

fn record_words(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<usize> {
    match ty {
        Type::I64 | Type::Bool => Some(1),
        Type::String => Some(STRING_WORDS),
        ty if is_list_type(ty) => Some(LIST_I64_WORDS),
        ty if is_map_type(ty) => Some(MAP_I64_WORDS),
        _ => layout_type(ty).and_then(|layout| layout_words(&layout, plans)),
    }
}

fn is_nominal_struct_type(ty: &Type) -> bool {
    matches!(ty, Type::Vega { head, .. } if !matches!(head.as_str(), "List" | "Map" | "Option" | "Result" | "Error" | "Set"))
}

fn drop_body_for_layout<'a>(
    layout: &LayoutType,
    plans: &'a BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<&'a crate::drop_glue::DropGlueBody> {
    plans.values().find_map(|plan| plan.functions.get(layout))
}

fn layout_words(
    layout: &LayoutType,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<usize> {
    use crate::drop_glue::DropGlueBody;
    match layout {
        LayoutType::Bool
        | LayoutType::I8
        | LayoutType::I16
        | LayoutType::I32
        | LayoutType::I64
        | LayoutType::U8
        | LayoutType::U16
        | LayoutType::U32
        | LayoutType::U64
        | LayoutType::F32
        | LayoutType::F64
        | LayoutType::Char => Some(1),
        LayoutType::String => Some(STRING_WORDS),
        LayoutType::Named { name, args } if name == "List" => Some(LIST_I64_WORDS),
        LayoutType::Named { name, args } if name == "Map" => Some(MAP_I64_WORDS),
        LayoutType::Named { name, args } if name == "Option" && args.len() == 1 => {
            Some(1 + layout_words(&args[0], plans)?)
        }
        LayoutType::Named { name, args } if name == "Result" && args.len() == 2 => {
            Some(1 + layout_words(&args[0], plans)?.max(layout_words(&args[1], plans)?))
        }
        LayoutType::Named { name, .. } => match drop_body_for_layout(layout, plans)? {
            DropGlueBody::Struct { fields } => {
                fields.iter().try_fold(STRUCT_HEADER_WORDS, |words, field| {
                    words.checked_add(layout_words(&field.ty, plans)?)
                })
            }
            _ if name == "Error" => Some(STRING_WORDS),
            _ => None,
        },
        LayoutType::Unit => Some(0),
        LayoutType::Parameter(_) | LayoutType::View => None,
    }
}

fn struct_fields_for_type<'a>(
    ty: &Type,
    plans: &'a BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<&'a [crate::drop_glue::DropFieldCall]> {
    let layout = layout_type(ty)?;
    match drop_body_for_layout(&layout, plans)? {
        crate::drop_glue::DropGlueBody::Struct { fields } => Some(fields),
        _ => None,
    }
}

fn is_supported_struct_type(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> bool {
    struct_fields_for_type(ty, plans).is_some_and(|fields| {
        fields.iter().all(|field| match &field.ty {
            LayoutType::String | LayoutType::Bool | LayoutType::I64 => true,
            LayoutType::Named { name, args } if name == "List" && args.len() == 1 => {
                let Some(element) = type_from_layout(&args[0]) else {
                    return false;
                };
                is_supported_list_type(&Type::Vega {
                    head: "List".into(),
                    args: vec![element],
                    ownership: crate::verified_ir::ValueOwnership::Owned,
                })
            }
            LayoutType::Named { name, args } if name == "Map" && args.len() == 2 => {
                let (Some(key), Some(value)) =
                    (type_from_layout(&args[0]), type_from_layout(&args[1]))
                else {
                    return false;
                };
                is_supported_map_type(&Type::Vega {
                    head: "Map".into(),
                    args: vec![key, value],
                    ownership: crate::verified_ir::ValueOwnership::Owned,
                })
            }
            LayoutType::Named { .. } => matches!(
                drop_body_for_layout(&field.ty, plans),
                Some(crate::drop_glue::DropGlueBody::Struct { .. })
            ),
            _ => false,
        })
    })
}

fn struct_field_offset(
    ty: &Type,
    name: &str,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<(usize, LayoutType)> {
    let fields = struct_fields_for_type(ty, plans)?;
    let mut offset = STRUCT_HEADER_WORDS;
    for candidate in fields {
        if candidate.name == name {
            return Some((offset, candidate.ty.clone()));
        }
        offset = offset.checked_add(layout_words(&candidate.ty, plans)?)?;
    }
    None
}

fn type_from_layout(layout: &LayoutType) -> Option<Type> {
    match layout {
        LayoutType::Unit => Some(Type::Unit),
        LayoutType::Bool => Some(Type::Bool),
        LayoutType::I64 => Some(Type::I64),
        LayoutType::String => Some(Type::String),
        LayoutType::Named { name, args } if name == "Error" && args.is_empty() => {
            Some(Type::Resource("Error".into()))
        }
        LayoutType::Named { name, args } => Some(Type::Vega {
            head: name.clone(),
            args: args
                .iter()
                .map(type_from_layout)
                .collect::<Option<Vec<_>>>()?,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        }),
        _ => None,
    }
}

fn record_bytes(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<usize> {
    record_words(ty, plans)?.checked_mul(8)
}

fn is_owner_type(ty: &Type) -> bool {
    *ty == Type::String || is_map_type(ty) || is_list_type(ty) || is_nominal_struct_type(ty)
}

fn drop_runtime_name(ty: &Type) -> Option<String> {
    if *ty == Type::String {
        Some("lg_string_drop".into())
    } else if is_supported_map_type(ty) {
        Some(format!(
            "{}_drop",
            map_runtime_name(ty).expect("supported Map runtime")
        ))
    } else if is_supported_list_type(ty) {
        Some(format!(
            "{}_drop",
            list_runtime_name(ty).expect("supported List runtime")
        ))
    } else if is_nominal_struct_type(ty) {
        Some(format!("lg_{}_drop", type_suffix(ty)?))
    } else {
        None
    }
}

fn clone_runtime_name(ty: &Type) -> Option<String> {
    if *ty == Type::String {
        Some("lg_string_clone".into())
    } else if is_supported_map_type(ty) {
        Some(format!(
            "{}_clone",
            map_runtime_name(ty).expect("supported Map runtime")
        ))
    } else if is_supported_list_type(ty) {
        Some(format!(
            "{}_clone",
            list_runtime_name(ty).expect("supported List runtime")
        ))
    } else {
        None
    }
}

fn is_supported_list_type(ty: &Type) -> bool {
    let Some(element) = list_element_type(ty) else {
        return false;
    };
    match element {
        Type::I64 | Type::Bool | Type::String => true,
        ty if is_nominal_struct_type(ty) => true,
        ty if is_list_type(ty) => is_supported_list_type(ty),
        ty if is_map_type(ty) => is_supported_map_type(ty),
        _ => false,
    }
}

fn is_supported_map_type(ty: &Type) -> bool {
    let Some((key, value)) = map_types(ty) else {
        return false;
    };
    is_map_type(ty)
        && matches!(key, Type::I64 | Type::String)
        && match value {
            Type::I64 | Type::Bool | Type::String => true,
            ty if is_list_type(ty) => is_supported_list_type(ty),
            ty if is_map_type(ty) => is_supported_map_type(ty),
            _ => false,
        }
}

fn option_payload_type(ty: &Type) -> Option<&Type> {
    match ty {
        Type::Vega { head, args, .. } if head == "Option" && args.len() == 1 => args.first(),
        _ => None,
    }
}

fn result_types(ty: &Type) -> Option<(&Type, &Type)> {
    match ty {
        Type::Vega { head, args, .. } if head == "Result" && args.len() == 2 => {
            Some((&args[0], &args[1]))
        }
        _ => None,
    }
}

fn is_error_type(ty: &Type) -> bool {
    matches!(ty, Type::Resource(name) if name == "Error")
        || matches!(ty, Type::Vega { head, args, .. } if head == "Error" && args.is_empty())
}

fn result_payload_supported(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> bool {
    ty == &Type::Unit
        || matches!(ty, Type::I64 | Type::Bool | Type::String)
        || is_error_type(ty)
        || is_supported_map_type(ty)
        || is_supported_list_type(ty)
        || is_supported_option_type(ty)
        || is_supported_struct_type(ty, plans)
        || result_types(ty).is_some_and(|(ok, error)| {
            result_payload_supported(ok, plans) && result_payload_supported(error, plans)
        })
}

fn is_supported_result_type(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> bool {
    result_types(ty).is_some_and(|(ok, error)| {
        let Some(layout) = layout_type(ty) else {
            return false;
        };
        result_payload_supported(ok, plans)
            && result_payload_supported(error, plans)
            && matches!(
                drop_body_for_layout(&layout, plans),
                Some(crate::drop_glue::DropGlueBody::Result { .. })
            )
            && layout_words(&layout, plans).is_some()
    })
}

fn is_supported_option_type(ty: &Type) -> bool {
    option_payload_type(ty).is_some_and(|payload| {
        matches!(payload, Type::I64 | Type::Bool)
            || *payload == Type::String
            || is_supported_list_type(payload)
            || is_supported_map_type(payload)
    })
}

fn frame_width(
    ty: &Type,
    mode: Option<ParamMode>,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> usize {
    if ty == &Type::String {
        if mode == Some(ParamMode::Read) {
            2
        } else {
            STRING_WORDS
        }
    } else if is_supported_map_type(ty) {
        MAP_I64_WORDS
    } else if is_supported_list_type(ty) {
        LIST_I64_WORDS
    } else if let Some(payload) = option_payload_type(ty).filter(|_| is_supported_option_type(ty)) {
        1 + record_words(payload, plans).unwrap_or(1)
    } else if result_types(ty).is_some() {
        layout_type(ty)
            .and_then(|layout| layout_words(&layout, plans))
            .unwrap_or(1)
    } else if let Some(layout) = layout_type(ty) {
        layout_words(&layout, plans).unwrap_or(1)
    } else {
        1
    }
}

fn result_payload_words(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<usize> {
    if ty == &Type::Unit {
        return Some(0);
    }
    layout_words(&layout_type(ty)?, plans)
}

fn layout_type(ty: &Type) -> Option<LayoutType> {
    match ty {
        Type::Bool => Some(LayoutType::Bool),
        Type::I64 => Some(LayoutType::I64),
        Type::String => Some(LayoutType::String),
        Type::Unit => Some(LayoutType::Unit),
        Type::Resource(name) => Some(LayoutType::Named {
            name: name.clone(),
            args: Vec::new(),
        }),
        Type::Vega { head, args, .. } => Some(LayoutType::Named {
            name: head.clone(),
            args: args.iter().map(layout_type).collect::<Option<Vec<_>>>()?,
        }),
        _ => None,
    }
}

fn list_type_for(element: &Type) -> Type {
    Type::Vega {
        head: "List".into(),
        args: vec![element.clone()],
        ownership: crate::verified_ir::ValueOwnership::Owned,
    }
}

fn collect_runtime_types(
    ty: &Type,
    maps: &mut BTreeSet<Type>,
    lists: &mut BTreeSet<Type>,
    has_string: &mut bool,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) {
    if *ty == Type::String {
        *has_string = true;
        return;
    }
    if let Some(element) = list_element_type(ty) {
        if is_supported_list_type(ty) {
            lists.insert(ty.clone());
            collect_runtime_types(element, maps, lists, has_string, plans);
        }
        return;
    }
    if let Some((key, value)) = map_types(ty) {
        if is_supported_map_type(ty) {
            maps.insert(ty.clone());
            for element in [key, value] {
                let list_ty = list_type_for(element);
                if is_supported_list_type(&list_ty) {
                    lists.insert(list_ty);
                }
                collect_runtime_types(element, maps, lists, has_string, plans);
            }
        }
        return;
    }
    if let Some(payload) = option_payload_type(ty) {
        collect_runtime_types(payload, maps, lists, has_string, plans);
        return;
    }
    if is_nominal_struct_type(ty) {
        if let Some(fields) = struct_fields_for_type(ty, plans) {
            for field in fields {
                if let Some(field_ty) = type_from_layout(&field.ty) {
                    collect_runtime_types(&field_ty, maps, lists, has_string, plans);
                }
            }
        }
    }
}

fn map_i64_runtime() -> &'static str {
    r#"
.pushsection .data
.balign 8
.Lvega_map_next_id:
    .quad 1
.popsection
.pushsection .bss
.balign 8
.Lvega_map_ids_created:
    .quad 0
.Lvega_map_ids_retired:
    .quad 0
.popsection

.type lg_map_i64_next_id, @function
lg_map_i64_next_id:
    movq $1, %rax
    lock xaddq %rax, .Lvega_map_next_id(%rip)
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    lock incq .Lvega_map_ids_created(%rip)
    ret
.size lg_map_i64_next_id, .-lg_map_i64_next_id

.type lg_map_i64_retire_id, @function
lg_map_i64_retire_id:
    movq (%rdi), %rax
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq $0, (%rdi)
    lock incq .Lvega_map_ids_retired(%rip)
    ret
.size lg_map_i64_retire_id, .-lg_map_i64_retire_id

.type lg_map_i64_verify_ids, @function
lg_map_i64_verify_ids:
    movq .Lvega_map_ids_created(%rip), %rax
    cmpq .Lvega_map_ids_retired(%rip), %rax
    jne .Lvega_map_ids_mismatch
    xorl %eax, %eax
    ret
.size lg_map_i64_verify_ids, .-lg_map_i64_verify_ids

.type lg_map_i64_init, @function
lg_map_i64_init:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    cmpq $0, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq $8, %rax
.Lvega_map_init_capacity:
    cmpq -16(%rbp), %rax
    jae .Lvega_map_init_allocate
    shlq $1, %rax
    jo .Lvega_map_runtime_failure
    jmp .Lvega_map_init_capacity
.Lvega_map_init_allocate:
    movabsq $0x0555555555555555, %rcx
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    movq %rax, -48(%rbp)
    movq %rax, %rdi
    movq $48, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -56(%rbp)
    movq -8(%rbp), %r10
    movq %rax, 0(%r10)
    movq $0, 8(%r10)
    movq -48(%rbp), %rax
    movq %rax, 16(%r10)
    movq -24(%rbp), %rax
    movq %rax, 32(%r10)
    movq -32(%rbp), %rax
    movq %rax, 40(%r10)
    movq -56(%rbp), %rax
    movq %rax, 48(%r10)
    movq $0, 64(%r10)
    leaq 24(%r10), %rdi
    movq $8, %rsi
    xorl %edx, %edx
    call getrandom@PLT
    cmpq $8, %rax
    jne .Lvega_map_init_random_failure
    movq -8(%rbp), %r10
    movq $1, 56(%r10)
    leave
    ret
.Lvega_map_init_random_failure:
    movq -56(%rbp), %rdi
    call free@PLT
    jmp .Lvega_map_runtime_failure
.size lg_map_i64_init, .-lg_map_i64_init

.type lg_map_i64_find, @function
lg_map_i64_find:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 0(%rdi), %rax
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -24(%rbp)
    movq 24(%rdi), %rax
    xorq -16(%rbp), %rax
    movq %rax, %rdx
    shrq $30, %rdx
    xorq %rdx, %rax
    movabsq $0xbf58476d1ce4e5b9, %rcx
    imulq %rcx, %rax
    movq %rax, %rdx
    shrq $27, %rdx
    xorq %rdx, %rax
    movabsq $0x94d049bb133111eb, %rcx
    imulq %rcx, %rax
    movq %rax, %rdx
    shrq $31, %rdx
    xorq %rdx, %rax
    movq -24(%rbp), %rcx
    decq %rcx
    andq %rcx, %rax
    movq %rax, -32(%rbp)
    movq $0, -40(%rbp)
    movq $0, -48(%rbp)
    movq $0, -56(%rbp)
.Lvega_map_find_loop:
    movq -32(%rbp), %rax
    leaq (%rax,%rax,2), %rcx
    shlq $4, %rcx
    addq 0(%rdi), %rcx
    movq %rcx, -56(%rbp)
    movq 0(%rcx), %rdx
    cmpq $0, %rdx
    je .Lvega_map_find_empty
    cmpq $2, %rdx
    je .Lvega_map_find_tombstone
    cmpq $1, %rdx
    jne .Lvega_map_runtime_failure
    movq 8(%rcx), %rdx
    cmpq -16(%rbp), %rdx
    je .Lvega_map_find_found
    jmp .Lvega_map_find_next
.Lvega_map_find_empty:
    movq -48(%rbp), %rax
    testq %rax, %rax
    cmovneq %rax, %rcx
    movq %rcx, %rax
    xorl %edx, %edx
    leave
    ret
.Lvega_map_find_tombstone:
    cmpq $0, -48(%rbp)
    jne .Lvega_map_find_next
    movq -56(%rbp), %rax
    movq %rax, -48(%rbp)
.Lvega_map_find_next:
    incq -40(%rbp)
    movq -40(%rbp), %rax
    cmpq -24(%rbp), %rax
    jae .Lvega_map_find_exhausted
    incq -32(%rbp)
    movq -24(%rbp), %rax
    decq %rax
    andq %rax, -32(%rbp)
    movq -8(%rbp), %rdi
    jmp .Lvega_map_find_loop
.Lvega_map_find_found:
    movq -56(%rbp), %rax
    movq $1, %rdx
    leave
    ret
.Lvega_map_find_exhausted:
    movq -48(%rbp), %rax
    xorl %edx, %edx
    leave
    ret
.size lg_map_i64_find, .-lg_map_i64_find

.type lg_map_i64_set, @function
lg_map_i64_set:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
.Lvega_map_set_find:
    movq -8(%rbp), %rdi
    movq -16(%rbp), %rsi
    call lg_map_i64_find
    testq %rax, %rax
    je .Lvega_map_set_grow
    movq %rax, -32(%rbp)
    cmpq $1, %rdx
    je .Lvega_map_set_update
    movq -8(%rbp), %rcx
    cmpq $-1, 64(%rcx)
    je .Lvega_map_runtime_failure
    movq -32(%rbp), %rax
    movq $1, 0(%rax)
    movq -16(%rbp), %rcx
    movq %rcx, 8(%rax)
    movq -24(%rbp), %rcx
    movq %rcx, 16(%rax)
    call lg_map_i64_next_id
    movq -32(%rbp), %rcx
    movq %rax, 24(%rcx)
    call lg_map_i64_next_id
    movq -32(%rbp), %rcx
    movq %rax, 32(%rcx)
    movq -8(%rbp), %rcx
    movq 64(%rcx), %rdx
    movq -32(%rbp), %rcx
    movq %rdx, 40(%rcx)
    movq -8(%rbp), %rcx
    incq 64(%rcx)
    movq -8(%rbp), %rcx
    incq 8(%rcx)
    leave
    ret
.Lvega_map_set_update:
    leaq 32(%rax), %rdi
    call lg_map_i64_retire_id
    call lg_map_i64_next_id
    movq -32(%rbp), %rcx
    movq %rax, 32(%rcx)
    movq -32(%rbp), %rdx
    movq -24(%rbp), %rcx
    movq %rcx, 16(%rdx)
    leave
    ret
.Lvega_map_set_grow:
    movq -8(%rbp), %rdi
    call lg_map_i64_resize
    jmp .Lvega_map_set_find
.size lg_map_i64_set, .-lg_map_i64_set

.type lg_map_i64_resize, @function
lg_map_i64_resize:
    pushq %rbp
    movq %rsp, %rbp
    subq $96, %rsp
    movq %rdi, -8(%rbp)
    movq 0(%rdi), %rax
    movq %rax, -16(%rbp)
    movq 16(%rdi), %rax
    movabsq $0x02aaaaaaaaaaaaaa, %rcx
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    movq %rax, -40(%rbp)
    shlq $1, %rax
    movq %rax, -24(%rbp)
    movq %rax, %rdi
    movq $48, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -32(%rbp)
    movq -8(%rbp), %r10
    movq %rax, 0(%r10)
    movq -24(%rbp), %rax
    movq %rax, 16(%r10)
    movq $0, 8(%r10)
    movq $0, -48(%rbp)
.Lvega_map_resize_loop:
    movq -48(%rbp), %rax
    cmpq -40(%rbp), %rax
    jge .Lvega_map_resize_done
    movq -48(%rbp), %rax
    leaq (%rax,%rax,2), %rcx
    shlq $4, %rcx
    addq -16(%rbp), %rcx
    movq %rcx, -56(%rbp)
    cmpq $1, 0(%rcx)
    jne .Lvega_map_resize_next
    movq 8(%rcx), %rsi
    movq -8(%rbp), %rdi
    call lg_map_i64_find
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -64(%rbp)
    movq -56(%rbp), %rcx
    movq -64(%rbp), %rdx
    movq 0(%rcx), %rax
    movq %rax, 0(%rdx)
    movq 8(%rcx), %rax
    movq %rax, 8(%rdx)
    movq 16(%rcx), %rax
    movq %rax, 16(%rdx)
    movq 24(%rcx), %rax
    movq %rax, 24(%rdx)
    movq 32(%rcx), %rax
    movq %rax, 32(%rdx)
    movq 40(%rcx), %rax
    movq %rax, 40(%rdx)
    movq -8(%rbp), %rax
    incq 8(%rax)
.Lvega_map_resize_next:
    incq -48(%rbp)
    jmp .Lvega_map_resize_loop
.Lvega_map_resize_done:
    movq -16(%rbp), %rdi
    call free@PLT
    leave
    ret
.size lg_map_i64_resize, .-lg_map_i64_resize

.type lg_map_i64_get, @function
lg_map_i64_get:
    pushq %rbp
    movq %rsp, %rbp
    subq $32, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq $0, 0(%rdx)
    movq $0, 8(%rdx)
    call lg_map_i64_find
    cmpq $1, %rdx
    jne .Lvega_map_get_done
    movq -24(%rbp), %rcx
    movq $1, 0(%rcx)
    movq 16(%rax), %rdx
    movq %rdx, 8(%rcx)
.Lvega_map_get_done:
    leave
    ret
.size lg_map_i64_get, .-lg_map_i64_get

.type lg_map_i64_contains, @function
lg_map_i64_contains:
    pushq %rbp
    movq %rsp, %rbp
    subq $16, %rsp
    call lg_map_i64_find
    movq %rdx, %rax
    leave
    ret
.size lg_map_i64_contains, .-lg_map_i64_contains

.type lg_map_i64_remove, @function
lg_map_i64_remove:
    pushq %rbp
    movq %rsp, %rbp
    subq $32, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq $0, 0(%rdx)
    movq $0, 8(%rdx)
    call lg_map_i64_find
    cmpq $1, %rdx
    jne .Lvega_map_remove_done
    movq %rax, -32(%rbp)
    movq -24(%rbp), %rcx
    movq $1, 0(%rcx)
    movq -32(%rbp), %rax
    movq 16(%rax), %rdx
    movq %rdx, 8(%rcx)
    leaq 24(%rax), %rdi
    call lg_map_i64_retire_id
    movq -32(%rbp), %rax
    leaq 32(%rax), %rdi
    call lg_map_i64_retire_id
    movq -32(%rbp), %rax
    movq $2, 0(%rax)
    movq $0, 8(%rax)
    movq $0, 16(%rax)
    movq $0, 24(%rax)
    movq $0, 32(%rax)
    movq $0, 40(%rax)
    movq -8(%rbp), %rcx
    decq 8(%rcx)
.Lvega_map_remove_done:
    leave
    ret
.size lg_map_i64_remove, .-lg_map_i64_remove

.type lg_map_i64_clear, @function
lg_map_i64_clear:
    pushq %rbp
    movq %rsp, %rbp
    subq $32, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq $0, -16(%rbp)
.Lvega_map_clear_loop:
    movq -16(%rbp), %rax
    movq -8(%rbp), %rcx
    cmpq 16(%rcx), %rax
    jae .Lvega_map_clear_done
    leaq (%rax,%rax,2), %rdx
    shlq $4, %rdx
    movq -8(%rbp), %rcx
    addq 0(%rcx), %rdx
    movq %rdx, -24(%rbp)
    cmpq $1, 0(%rdx)
    je .Lvega_map_clear_live
    cmpq $0, 0(%rdx)
    je .Lvega_map_clear_reset
    cmpq $2, 0(%rdx)
    jne .Lvega_map_runtime_failure
    jmp .Lvega_map_clear_reset
.Lvega_map_clear_live:
    movq -24(%rbp), %rax
    leaq 24(%rax), %rdi
    call lg_map_i64_retire_id
    movq -24(%rbp), %rax
    leaq 32(%rax), %rdi
    call lg_map_i64_retire_id
.Lvega_map_clear_reset:
    movq -24(%rbp), %rcx
    movq $0, 0(%rcx)
    movq $0, 8(%rcx)
    movq $0, 16(%rcx)
    movq $0, 24(%rcx)
    movq $0, 32(%rcx)
    movq $0, 40(%rcx)
    incq -16(%rbp)
    movq -8(%rbp), %rdi
    jmp .Lvega_map_clear_loop
.Lvega_map_clear_done:
    movq $0, 8(%rdi)
    movq $0, 64(%rdi)
    leave
    ret
.size lg_map_i64_clear, .-lg_map_i64_clear

.type lg_map_i64_drop, @function
lg_map_i64_drop:
    pushq %rbp
    movq %rsp, %rbp
    subq $16, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    call lg_map_i64_clear
    movq -8(%rbp), %rax
    movq 0(%rax), %rdi
    testq %rdi, %rdi
    je .Lvega_map_drop_clear
    call free@PLT
.Lvega_map_drop_clear:
    movq -8(%rbp), %rdi
    movq $0, 0(%rdi)
    movq $0, 8(%rdi)
    movq $0, 16(%rdi)
    movq $0, 24(%rdi)
    movq $0, 32(%rdi)
    movq $0, 40(%rdi)
    movq $0, 48(%rdi)
    movq $0, 56(%rdi)
    movq $0, 64(%rdi)
    leave
    ret
.size lg_map_i64_drop, .-lg_map_i64_drop
"#
}

fn map_i64_projection_runtime() -> &'static str {
    r#"
.type lg_map_i64_project, @function
lg_map_i64_project:
    pushq %rbp
    movq %rsp, %rbp
    subq $112, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    movq %r9, -48(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    cmpq $0, 56(%rsi)
    jne .Lvega_map_runtime_failure
    movq 8(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    movq %rax, -56(%rbp)
    movq 16(%rdi), %rcx
    testq %rcx, %rcx
    je .Lvega_map_runtime_failure
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    movq 0(%rdi), %rcx
    testq %rcx, %rcx
    je .Lvega_map_runtime_failure
    movabsq $0x1fffffffffffffff, %rcx
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    movq %rax, 16(%rsi)
    movq %rax, 24(%rsi)
    movq -24(%rbp), %rax
    movq %rax, 32(%rsi)
    movq -32(%rbp), %rax
    movq %rax, 40(%rsi)
    movq -40(%rbp), %rax
    movq %rax, 48(%rsi)
    movq -56(%rbp), %rax
    testq %rax, %rax
    je .Lvega_map_project_empty
    movq %rax, %rdi
    movq $8, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq -16(%rbp), %rcx
    movq %rax, 0(%rcx)
    movq -56(%rbp), %rdi
    movq $8, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .Lvega_map_project_alloc_ids_failed
    movq -16(%rbp), %rcx
    movq %rax, 8(%rcx)
    movq $0, -64(%rbp)
    movq $0, -72(%rbp)
    movq $0, -104(%rbp)
.Lvega_map_project_next:
    movq -64(%rbp), %rax
    cmpq -56(%rbp), %rax
    jae .Lvega_map_project_done
    movq $0, -80(%rbp)
    movq $-1, -88(%rbp)
    movq $0, -96(%rbp)
.Lvega_map_project_scan:
    movq -96(%rbp), %rax
    movq -8(%rbp), %rcx
    cmpq 16(%rcx), %rax
    jae .Lvega_map_project_select
    leaq (%rax,%rax,2), %rdx
    shlq $4, %rdx
    addq 0(%rcx), %rdx
    cmpq $1, 0(%rdx)
    je .Lvega_map_project_live
    cmpq $0, 0(%rdx)
    je .Lvega_map_project_scan_next
    cmpq $2, 0(%rdx)
    jne .Lvega_map_runtime_failure
    jmp .Lvega_map_project_scan_next
.Lvega_map_project_live:
    cmpq $0, 24(%rdx)
    je .Lvega_map_runtime_failure
    cmpq $0, 32(%rdx)
    je .Lvega_map_runtime_failure
    movq 40(%rdx), %r8
    cmpq $0, -104(%rbp)
    je .Lvega_map_project_candidate
    cmpq -72(%rbp), %r8
    jbe .Lvega_map_project_scan_next
.Lvega_map_project_candidate:
    cmpq -88(%rbp), %r8
    jae .Lvega_map_project_scan_next
    movq %r8, -88(%rbp)
    movq %rdx, -80(%rbp)
.Lvega_map_project_scan_next:
    incq -96(%rbp)
    jmp .Lvega_map_project_scan
.Lvega_map_project_select:
    movq -80(%rbp), %rcx
    testq %rcx, %rcx
    je .Lvega_map_runtime_failure
    movq -48(%rbp), %rax
    cmpq $0, %rax
    jne .Lvega_map_project_value
    movq 8(%rcx), %rax
    jmp .Lvega_map_project_store
.Lvega_map_project_value:
    movq 16(%rcx), %rax
.Lvega_map_project_store:
    movq -16(%rbp), %rcx
    movq 0(%rcx), %rdx
    movq -64(%rbp), %rsi
    movq %rax, (%rdx,%rsi,8)
    leaq 8(%rcx), %rdi
    movq (%rdi), %rdx
    leaq (%rdx,%rsi,8), %rdi
    call lg_map_i64_next_id
    movq -16(%rbp), %rcx
    movq 8(%rcx), %rdx
    movq -64(%rbp), %rsi
    movq %rax, (%rdx,%rsi,8)
    movq -88(%rbp), %rax
    movq %rax, -72(%rbp)
    movq $1, -104(%rbp)
    incq -64(%rbp)
    jmp .Lvega_map_project_next
.Lvega_map_project_done:
    movq -16(%rbp), %rax
    movq $1, 56(%rax)
    leave
    ret
.Lvega_map_project_empty:
    movq -16(%rbp), %rax
    movq $0, 0(%rax)
    movq $0, 8(%rax)
    movq $1, 56(%rax)
    leave
    ret
.Lvega_map_project_alloc_ids_failed:
    movq -16(%rbp), %rax
    movq 0(%rax), %rdi
    call free@PLT
    jmp .Lvega_map_runtime_failure
.size lg_map_i64_project, .-lg_map_i64_project

.type lg_list_i64_at, @function
lg_list_i64_at:
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    testq %rsi, %rsi
    js .Lvega_map_runtime_failure
    cmpq 16(%rdi), %rsi
    jae .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    cmpq 24(%rdi), %rax
    ja .Lvega_map_runtime_failure
    movq 0(%rdi), %rax
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq 8(%rdi), %rdx
    testq %rdx, %rdx
    je .Lvega_map_runtime_failure
    cmpq $0, (%rdx,%rsi,8)
    je .Lvega_map_runtime_failure
    movq (%rax,%rsi,8), %rax
    ret
.size lg_list_i64_at, .-lg_list_i64_at

.type lg_list_i64_clear, @function
lg_list_i64_clear:
    pushq %rbp
    movq %rsp, %rbp
    subq $48, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    movq %rax, -16(%rbp)
    cmpq 24(%rdi), %rax
    ja .Lvega_map_runtime_failure
    movq 0(%rdi), %rax
    movq %rax, -24(%rbp)
    movq 8(%rdi), %rax
    movq %rax, -32(%rbp)
    cmpq $0, -16(%rbp)
    je .Lvega_list_i64_clear_done
    cmpq $0, -24(%rbp)
    je .Lvega_map_runtime_failure
    cmpq $0, -32(%rbp)
    je .Lvega_map_runtime_failure
    movq $0, -40(%rbp)
.Lvega_list_i64_clear_loop:
    movq -40(%rbp), %rax
    cmpq -16(%rbp), %rax
    jae .Lvega_list_i64_clear_done
    movq -32(%rbp), %rcx
    leaq (%rcx,%rax,8), %rdi
    call lg_map_i64_retire_id
    movq -40(%rbp), %rax
    movq -24(%rbp), %rcx
    movq $0, (%rcx,%rax,8)
    incq -40(%rbp)
    jmp .Lvega_list_i64_clear_loop
.Lvega_list_i64_clear_done:
    movq -8(%rbp), %rax
    movq $0, 16(%rax)
    leave
    ret
.size lg_list_i64_clear, .-lg_list_i64_clear

.type lg_list_i64_pop, @function
lg_list_i64_pop:
    pushq %rbp
    movq %rsp, %rbp
    subq $48, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    cmpq 24(%rdi), %rax
    ja .Lvega_map_runtime_failure
    testq %rax, %rax
    je .Lvega_list_i64_pop_none
    decq %rax
    movq %rax, -24(%rbp)
    movq 0(%rdi), %rcx
    testq %rcx, %rcx
    je .Lvega_map_runtime_failure
    movq 8(%rdi), %rdx
    testq %rdx, %rdx
    je .Lvega_map_runtime_failure
    movq (%rcx,%rax,8), %r8
    movq %r8, -32(%rbp)
    leaq (%rdx,%rax,8), %rdi
    call lg_map_i64_retire_id
    movq -8(%rbp), %rcx
    movq -24(%rbp), %rax
    movq 0(%rcx), %rdx
    movq $0, (%rdx,%rax,8)
    movq %rax, 16(%rcx)
    movq -16(%rbp), %rdx
    movq $1, 0(%rdx)
    movq -32(%rbp), %rax
    movq %rax, 8(%rdx)
    leave
    ret
.Lvega_list_i64_pop_none:
    movq -16(%rbp), %rdx
    movq $0, 0(%rdx)
    movq $0, 8(%rdx)
    leave
    ret
.size lg_list_i64_pop, .-lg_list_i64_pop

.type lg_list_i64_drop, @function
lg_list_i64_drop:
    pushq %rbp
    movq %rsp, %rbp
    subq $48, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    movq %rax, -16(%rbp)
    cmpq 24(%rdi), %rax
    ja .Lvega_map_runtime_failure
    movq 24(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    movq %rax, -48(%rbp)
    movq 0(%rdi), %rax
    movq %rax, -24(%rbp)
    movq 8(%rdi), %rax
    movq %rax, -32(%rbp)
    cmpq $0, -48(%rbp)
    jne .Lvega_list_drop_has_capacity
    cmpq $0, -16(%rbp)
    jne .Lvega_map_runtime_failure
    cmpq $0, -24(%rbp)
    jne .Lvega_map_runtime_failure
    cmpq $0, -32(%rbp)
    jne .Lvega_map_runtime_failure
    jmp .Lvega_list_drop_release
.Lvega_list_drop_has_capacity:
    cmpq $0, -24(%rbp)
    je .Lvega_map_runtime_failure
    cmpq $0, -32(%rbp)
    je .Lvega_map_runtime_failure
    movq $0, -40(%rbp)
.Lvega_list_drop_loop:
    movq -40(%rbp), %rax
    cmpq -16(%rbp), %rax
    jae .Lvega_list_drop_release
    movq -32(%rbp), %rcx
    leaq (%rcx,%rax,8), %rdi
    call lg_map_i64_retire_id
    movq -40(%rbp), %rax
    movq -24(%rbp), %rcx
    movq $0, (%rcx,%rax,8)
    incq -40(%rbp)
    jmp .Lvega_list_drop_loop
.Lvega_list_drop_release:
    movq -24(%rbp), %rdi
    testq %rdi, %rdi
    je .Lvega_list_drop_free_ids
    call free@PLT
.Lvega_list_drop_free_ids:
    movq -32(%rbp), %rdi
    testq %rdi, %rdi
    je .Lvega_list_drop_clear
    call free@PLT
.Lvega_list_drop_clear:
    movq -8(%rbp), %rdi
    movq $0, 0(%rdi)
    movq $0, 8(%rdi)
    movq $0, 16(%rdi)
    movq $0, 24(%rdi)
    movq $0, 32(%rdi)
    movq $0, 40(%rdi)
    movq $0, 48(%rdi)
    movq $0, 56(%rdi)
    leave
    ret
.size lg_list_i64_drop, .-lg_list_i64_drop
"#
}

fn string_runtime() -> &'static str {
    r#"
.type lg_string_drop, @function
lg_string_drop:
    pushq %rbp
    movq %rsp, %rbp
    subq $16, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 48(%rdi)
    jne .Lvega_string_invalid_owner
    cmpq $0, 16(%rdi)
    je .Lvega_string_drop_clear
    cmpq $1, 16(%rdi)
    jne .Lvega_string_invalid_owner
    movq 0(%rdi), %rdi
    testq %rdi, %rdi
    je .Lvega_string_invalid_owner
    call free@PLT
.Lvega_string_drop_clear:
    movq -8(%rbp), %rdi
    movq $0, 0(%rdi)
    movq $0, 8(%rdi)
    movq $0, 16(%rdi)
    movq $0, 24(%rdi)
    movq $0, 32(%rdi)
    movq $0, 40(%rdi)
    movq $0, 48(%rdi)
    leave
    ret
.size lg_string_drop, .-lg_string_drop

.type lg_string_clone, @function
lg_string_clone:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    cmpq $1, 48(%rdi)
    jne .Lvega_string_invalid_owner
    movq 8(%rdi), %rax
    testq %rax, %rax
    js .Lvega_string_invalid_owner
    movq %rax, -48(%rbp)
    movq 16(%rdi), %rax
    cmpq $1, %rax
    ja .Lvega_string_invalid_owner
    movq %rax, -56(%rbp)
    movq -8(%rbp), %rsi
    movq -16(%rbp), %rdi
    movq $7, %rcx
    rep movsq
    movq -16(%rbp), %r10
    movq -24(%rbp), %rax
    movq %rax, 24(%r10)
    movq -32(%rbp), %rax
    movq %rax, 32(%r10)
    movq -40(%rbp), %rax
    movq %rax, 40(%r10)
    movq $1, 48(%r10)
    cmpq $0, -56(%rbp)
    je .Lvega_string_clone_done
    movq -48(%rbp), %rax
    movabsq $0x7ffffffffffffffe, %rcx
    cmpq %rcx, %rax
    ja .Lvega_string_runtime_failure
    leaq 1(%rax), %rdi
    call malloc@PLT
    testq %rax, %rax
    je .Lvega_string_runtime_failure
    movq %rax, -64(%rbp)
    movq -8(%rbp), %rsi
    movq 0(%rsi), %rsi
    movq -64(%rbp), %rdi
    movq -48(%rbp), %rcx
    rep movsb
    movq $0, (%rdi)
    movq -16(%rbp), %r10
    movq -64(%rbp), %rax
    movq %rax, 0(%r10)
    movq $1, 16(%r10)
.Lvega_string_clone_done:
    leave
    ret
.size lg_string_clone, .-lg_string_clone

.type lg_string_from_i64, @function
lg_string_from_i64:
    pushq %rbp
    movq %rsp, %rbp
    subq $80, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    leaq -72(%rbp), %rdi
    movq $64, %rsi
    leaq .Lvega_fmt_i64_raw(%rip), %rdx
    movq -16(%rbp), %rcx
    xorl %eax, %eax
    call snprintf@PLT
    testl %eax, %eax
    js .Lvega_string_runtime_failure
    movq %rax, -48(%rbp)
    leaq 1(%rax), %rdi
    call malloc@PLT
    testq %rax, %rax
    je .Lvega_string_runtime_failure
    movq %rax, -56(%rbp)
    movq %rax, %rdi
    leaq -72(%rbp), %rsi
    movq -48(%rbp), %rdx
    incq %rdx
    call memcpy@PLT
    movq -8(%rbp), %r10
    movq -56(%rbp), %rax
    movq %rax, 0(%r10)
    movq -48(%rbp), %rax
    movq %rax, 8(%r10)
    movq $1, 16(%r10)
    movq -24(%rbp), %rax
    movq %rax, 24(%r10)
    movq -32(%rbp), %rax
    movq %rax, 32(%r10)
    movq -40(%rbp), %rax
    movq %rax, 40(%r10)
    movq $1, 48(%r10)
    leave
    ret
.size lg_string_from_i64, .-lg_string_from_i64

.type lg_string_from_bool, @function
lg_string_from_bool:
    pushq %rbp
    movq %rsp, %rbp
    subq $48, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    testq %rsi, %rsi
    je .Lvega_string_from_bool_false
    movq $5, %rdi
    call malloc@PLT
    testq %rax, %rax
    je .Lvega_string_runtime_failure
    movl $0x65757274, (%rax)
    movb $0, 4(%rax)
    movq $4, %rcx
    jmp .Lvega_string_from_bool_finish
.Lvega_string_from_bool_false:
    movq $6, %rdi
    call malloc@PLT
    testq %rax, %rax
    je .Lvega_string_runtime_failure
    movl $0x736c6166, (%rax)
    movw $0x0065, 4(%rax)
    movq $5, %rcx
.Lvega_string_from_bool_finish:
    movq -8(%rbp), %r10
    movq %rax, 0(%r10)
    movq %rcx, 8(%r10)
    movq $1, 16(%r10)
    movq -24(%rbp), %rax
    movq %rax, 24(%r10)
    movq -32(%rbp), %rax
    movq %rax, 32(%r10)
    movq -40(%rbp), %rax
    movq %rax, 40(%r10)
    movq $1, 48(%r10)
    leave
    ret
.size lg_string_from_bool, .-lg_string_from_bool
"#
}

fn struct_drop_runtime_for(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<String> {
    let layout = layout_type(ty)?;
    let crate::drop_glue::DropGlueBody::Struct { fields } = drop_body_for_layout(&layout, plans)?
    else {
        return None;
    };
    let width = layout_words(&layout, plans)?;
    let name = drop_runtime_name(ty)?;
    let mut body = format!(
        ".type {name}, @function\n{name}:\n    pushq %rbp\n    movq %rsp, %rbp\n    subq $16, %rsp\n    movq %rdi, -8(%rbp)\n    cmpq $1, 24(%rdi)\n    jne .Lvega_string_invalid_owner\n"
    );
    let mut offset = STRUCT_HEADER_WORDS;
    for field in fields {
        let field_ty = type_from_layout(&field.ty)?;
        if let Some(drop) = drop_runtime_name(&field_ty) {
            body.push_str(&format!(
                "    movq -8(%rbp), %r10\n    leaq {}(%r10), %rdi\n    call {drop}\n",
                offset * 8
            ));
        }
        offset = offset.checked_add(layout_words(&field.ty, plans)?)?;
    }
    body.push_str("    movq -8(%rbp), %r10\n");
    for index in 0..width {
        body.push_str(&format!("    movq $0, {}(%r10)\n", index * 8));
    }
    body.push_str("    leave\n    ret\n");
    body.push_str(&format!(".size {name}, .-{name}\n"));
    Some(body)
}

fn list_runtime_for(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<String> {
    let element = list_element_type(ty)?;
    if !is_supported_list_type(ty) {
        return None;
    }
    let name = list_runtime_name(ty)?;
    let size = record_bytes(element, plans)?;
    let words = record_words(element, plans)?;
    let owned = is_owner_type(element);
    let temp_offset = size + 64;
    let move_clear = if owned {
        format!(
            "    movq -16(%rbp), %rdi\n    movq ${words}, %rcx\n    xorl %eax, %eax\n    rep stosq\n"
        )
    } else {
        String::new()
    };
    let clone_element = if let Some(symbol) = clone_runtime_name(element) {
        format!("    call {symbol}\n")
    } else {
        format!(
            "    movq -16(%rbp), %rsi\n    leaq -{temp_offset}(%rbp), %rdi\n    movq ${size}, %rcx\n    rep movsb\n"
        )
    };
    let clear_element_drop = drop_runtime_name(element)
        .filter(|_| is_owner_type(element))
        .map(|symbol| format!("    movq %rax, %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let mut output = format!(
        r#"
.type {name}_init, @function
{name}_init:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    cmpq $4, -16(%rbp)
    jae .L{name}_init_capacity
    movq $4, -16(%rbp)
.L{name}_init_capacity:
    movq -16(%rbp), %rax
    movabsq ${max_capacity}, %rcx
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    imulq ${size}, %rax
    jo .Lvega_map_runtime_failure
    movq %rax, %rdi
    movq $1, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -48(%rbp)
    movq -16(%rbp), %rdi
    movq $8, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .L{name}_init_ids_failed
    movq -8(%rbp), %r10
    movq -48(%rbp), %rcx
    movq %rcx, 0(%r10)
    movq %rax, 8(%r10)
    movq $0, 16(%r10)
    movq -16(%rbp), %rcx
    movq %rcx, 24(%r10)
    movq -24(%rbp), %rcx
    movq %rcx, 32(%r10)
    movq -32(%rbp), %rcx
    movq %rcx, 40(%r10)
    movq -40(%rbp), %rcx
    movq %rcx, 48(%r10)
    movq $1, 56(%r10)
    leave
    ret
.L{name}_init_ids_failed:
    movq -48(%rbp), %rdi
    call free@PLT
    jmp .Lvega_map_runtime_failure
.size {name}_init, .-{name}_init

.type {name}_push, @function
{name}_push:
    pushq %rbp
    movq %rsp, %rbp
    subq $80, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    movq %rax, -24(%rbp)
    movq 24(%rdi), %rcx
    testq %rcx, %rcx
    je .Lvega_map_runtime_failure
    cmpq %rcx, %rax
    jb .L{name}_push_store
    movq %rcx, %rax
    movabsq ${max_capacity}, %rdx
    cmpq %rdx, %rax
    jae .Lvega_map_runtime_failure
    shlq $1, %rax
    jo .Lvega_map_runtime_failure
    movq %rax, -32(%rbp)
    imulq ${size}, %rax
    jo .Lvega_map_runtime_failure
    movq %rax, %rsi
    movq 0(%rdi), %rdi
    call realloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq -8(%rbp), %r10
    movq %rax, 0(%r10)
    movq -32(%rbp), %rax
    movq %rax, %rsi
    shlq $3, %rsi
    movq 8(%r10), %rdi
    call realloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq -8(%rbp), %r10
    movq %rax, 8(%r10)
    movq -32(%rbp), %rax
    movq %rax, 24(%r10)
.L{name}_push_store:
    movq -8(%rbp), %r10
    movq -24(%rbp), %rax
    imulq ${size}, %rax
    jo .Lvega_map_runtime_failure
    addq 0(%r10), %rax
    movq %rax, -40(%rbp)
    movq -16(%rbp), %rsi
    movq %rax, %rdi
    movq ${size}, %rcx
    rep movsb
{move_clear}    call lg_map_i64_next_id
    movq -8(%rbp), %r10
    movq -24(%rbp), %rdx
    movq 8(%r10), %rcx
    movq %rax, (%rcx,%rdx,8)
    incq 16(%r10)
    leave
    ret
.size {name}_push, .-{name}_push

.type {name}_push_clone, @function
{name}_push_clone:
    pushq %rbp
    movq %rsp, %rbp
    subq $(({temp_bytes} + 64 + 15) / 16 * 16), %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    leaq -{temp_offset}(%rbp), %rdi
    xorl %eax, %eax
    movq ${words}, %rcx
    rep stosq
    movq -8(%rbp), %r10
    movq -16(%rbp), %rdi
    leaq -{temp_offset}(%rbp), %rsi
    movq 32(%r10), %rdx
    movq 40(%r10), %rcx
    movq 48(%r10), %r8
{clone_element}    movq -8(%rbp), %rdi
    leaq -{temp_offset}(%rbp), %rsi
    call {name}_push
    leave
    ret
.size {name}_push_clone, .-{name}_push_clone

.type {name}_clone, @function
{name}_clone:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 16(%rdi), %rsi
    movq %rsi, -48(%rbp)
    movq -16(%rbp), %rdi
    movq -24(%rbp), %rdx
    movq -32(%rbp), %rcx
    movq -40(%rbp), %r8
    call {name}_init
    movq $0, -56(%rbp)
.L{name}_clone_loop:
    movq -56(%rbp), %rax
    cmpq -48(%rbp), %rax
    jae .L{name}_clone_done
    movq -8(%rbp), %r10
    imulq ${size}, %rax
    jo .Lvega_map_runtime_failure
    addq 0(%r10), %rax
    movq -16(%rbp), %rdi
    movq %rax, %rsi
    call {name}_push_clone
    incq -56(%rbp)
    jmp .L{name}_clone_loop
.L{name}_clone_done:
    leave
    ret
.size {name}_clone, .-{name}_clone
"#,
        max_capacity = 0x7fffffffffffffffu64 / size as u64,
        temp_bytes = size,
        temp_offset = temp_offset,
    );
    if *element != Type::I64 {
        let clear_body = format!(
            r#"
.type {name}_clear, @function
{name}_clear:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    movq %rax, -16(%rbp)
    movq 24(%rdi), %rcx
    testq %rcx, %rcx
    je .Lvega_map_runtime_failure
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    movq 0(%rdi), %rax
    movq %rax, -24(%rbp)
    movq 8(%rdi), %rax
    movq %rax, -32(%rbp)
    cmpq $0, -16(%rbp)
    je .L{name}_clear_done
    cmpq $0, -24(%rbp)
    je .Lvega_map_runtime_failure
    cmpq $0, -32(%rbp)
    je .Lvega_map_runtime_failure
    movq $0, -40(%rbp)
.L{name}_clear_loop:
    movq -40(%rbp), %rax
    cmpq -16(%rbp), %rax
    jae .L{name}_clear_done
    imulq ${size}, %rax
    jo .Lvega_map_runtime_failure
    addq -24(%rbp), %rax
{clear_element_drop}    movq -40(%rbp), %rax
    movq -32(%rbp), %rcx
    leaq (%rcx,%rax,8), %rdi
    call lg_map_i64_retire_id
    movq -40(%rbp), %rax
    imulq ${size}, %rax
    jo .Lvega_map_runtime_failure
    addq -24(%rbp), %rax
    movq ${words}, %rcx
    movq %rax, %rdi
    xorl %eax, %eax
    rep stosq
    incq -40(%rbp)
    jmp .L{name}_clear_loop
.L{name}_clear_done:
    movq -8(%rbp), %rax
    movq $0, 16(%rax)
    leave
    ret
.size {name}_clear, .-{name}_clear
"#,
            size = size,
            words = words,
        );
        output.push_str(&clear_body);
        let drop_body = format!(
            r#"
.type {name}_drop, @function
{name}_drop:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    movq %rax, -16(%rbp)
    movq 24(%rdi), %rax
    testq %rax, %rax
    js .Lvega_map_runtime_failure
    cmpq %rax, -16(%rbp)
    ja .Lvega_map_runtime_failure
    movq 0(%rdi), %rax
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -24(%rbp)
    movq 8(%rdi), %rax
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -32(%rbp)
    movq $0, -40(%rbp)
.L{name}_drop_loop:
    movq -40(%rbp), %rax
    cmpq -16(%rbp), %rax
    jae .L{name}_drop_release
    imulq ${size}, %rax
    jo .Lvega_map_runtime_failure
    addq -24(%rbp), %rax
{drop_body}    movq -40(%rbp), %rax
    movq -32(%rbp), %rcx
    leaq (%rcx,%rax,8), %rdi
    call lg_map_i64_retire_id
    movq -40(%rbp), %rax
    imulq ${size}, %rax
    jo .Lvega_map_runtime_failure
    addq -24(%rbp), %rax
    movq ${words}, %rcx
    movq %rax, %rdi
    xorl %eax, %eax
    rep stosq
    incq -40(%rbp)
    jmp .L{name}_drop_loop
.L{name}_drop_release:
    movq -24(%rbp), %rdi
    call free@PLT
    movq -32(%rbp), %rdi
    call free@PLT
    movq -8(%rbp), %rdi
    movq $0, 0(%rdi)
    movq $0, 8(%rdi)
    movq $0, 16(%rdi)
    movq $0, 24(%rdi)
    movq $0, 32(%rdi)
    movq $0, 40(%rdi)
    movq $0, 48(%rdi)
    movq $0, 56(%rdi)
    leave
    ret
.size {name}_drop, .-{name}_drop
"#,
            drop_body = drop_runtime_name(element)
                .map(|symbol| format!("    movq %rax, %rdi\n    call {symbol}\n"))
                .unwrap_or_default(),
        );
        output.push_str(&drop_body);
    }
    Some(output)
}

fn map_runtime_for(
    ty: &Type,
    plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Option<String> {
    let (key_type, value_type) = map_types(ty)?;
    if !is_supported_map_type(ty) || is_map_i64_i64(ty) {
        return None;
    }
    let name = map_runtime_name(ty)?;
    let key_bytes = record_bytes(key_type, plans)?;
    let value_bytes = record_bytes(value_type, plans)?;
    let value_words = record_words(value_type, plans)?;
    let key_offset = 128usize;
    let value_offset = key_offset + key_bytes + value_bytes + 8;
    let clone_stack = (value_offset + value_bytes + 64).div_ceil(16) * 16;
    let option_words = value_words + 1;
    let key_move_clear = if is_owner_type(key_type) {
        format!(
            "    movq -16(%rbp), %rdi\n    movq ${}, %rcx\n    xorl %eax, %eax\n    rep stosq\n",
            record_words(key_type, plans)?
        )
    } else {
        String::new()
    };
    let value_move_clear = if is_owner_type(value_type) {
        format!("    movq -24(%rbp), %rdi\n    movq ${value_words}, %rcx\n    xorl %eax, %eax\n    rep stosq\n")
    } else {
        String::new()
    };
    let clone_key_for_copy = if let Some(symbol) = clone_runtime_name(key_type) {
        format!(
            "    movq 40(%r10), %rdi\n    leaq -{key_offset}(%rbp), %rsi\n    movq -24(%rbp), %rdx\n    movq -32(%rbp), %rcx\n    movq -40(%rbp), %r8\n    call {symbol}\n"
        )
    } else {
        format!(
            "    movq 40(%r10), %rsi\n    leaq -{key_offset}(%rbp), %rdi\n    movq ${key_bytes}, %rcx\n    rep movsb\n"
        )
    };
    let clone_value_for_copy = if let Some(symbol) = clone_runtime_name(value_type) {
        format!(
            "    movq -56(%rbp), %r10\n    movq 48(%r10), %rdi\n    leaq -{value_offset}(%rbp), %rsi\n    movq -24(%rbp), %rdx\n    movq -32(%rbp), %rcx\n    movq -40(%rbp), %r8\n    call {symbol}\n"
        )
    } else {
        format!(
            "    movq -56(%rbp), %r10\n    movq 48(%r10), %rsi\n    leaq -{value_offset}(%rbp), %rdi\n    movq ${value_bytes}, %rcx\n    rep movsb\n"
        )
    };
    let clone_get_value = if let Some(symbol) = clone_runtime_name(value_type) {
        format!(
            "    movq 48(%r10), %rdi\n    leaq 8(%r11), %rsi\n    movq -32(%rbp), %rdx\n    movq -40(%rbp), %rcx\n    movq -48(%rbp), %r8\n    call {symbol}\n"
        )
    } else {
        format!(
            "    movq 48(%r10), %rsi\n    leaq 8(%r11), %rdi\n    movq ${value_bytes}, %rcx\n    rep movsb\n"
        )
    };
    let key_drop_incoming = drop_runtime_name(key_type)
        .map(|symbol| format!("    movq -16(%rbp), %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let value_drop_stored = drop_runtime_name(value_type)
        .map(|symbol| format!("    movq 48(%r10), %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let key_drop_stored = drop_runtime_name(key_type)
        .map(|symbol| format!("    movq 40(%r10), %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let value_drop_clear = drop_runtime_name(value_type)
        .map(|symbol| format!("    movq -48(%rbp), %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let key_drop_clear = drop_runtime_name(key_type)
        .map(|symbol| format!("    movq -40(%rbp), %rdi\n    call {symbol}\n"))
        .unwrap_or_default();
    let hash_body = if *key_type == Type::I64 {
        r#"
    movq (%rdi), %rax
    xorq %rsi, %rax
    movq %rax, %rdx
    shrq $30, %rdx
    xorq %rdx, %rax
    movabsq $0xbf58476d1ce4e5b9, %rcx
    imulq %rcx, %rax
    movq %rax, %rdx
    shrq $27, %rdx
    xorq %rdx, %rax
    movabsq $0x94d049bb133111eb, %rcx
    imulq %rcx, %rax
    movq %rax, %rdx
    shrq $31, %rdx
    xorq %rdx, %rax
    ret
"#
    } else {
        r#"
    pushq %rbp
    movq %rsp, %rbp
    subq $32, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq 8(%rdi), %rcx
    testq %rcx, %rcx
    js .Lvega_map_runtime_failure
    movq 0(%rdi), %rdx
    testq %rdx, %rdx
    jne .L@NAME@_hash_string_ptr
    testq %rcx, %rcx
    jne .Lvega_map_runtime_failure
.L@NAME@_hash_string_ptr:
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movabsq $0xcbf29ce484222325, %rax
    xorq -16(%rbp), %rax
.L@NAME@_hash_loop:
    cmpq $0, -32(%rbp)
    je .L@NAME@_hash_finish
    movq -24(%rbp), %rcx
    movzbq (%rcx), %rdx
    xorq %rdx, %rax
    movabsq $0x100000001b3, %rcx
    imulq %rcx, %rax
    incq -24(%rbp)
    decq -32(%rbp)
    jmp .L@NAME@_hash_loop
.L@NAME@_hash_finish:
    movq %rax, %rdx
    shrq $30, %rdx
    xorq %rdx, %rax
    movabsq $0xbf58476d1ce4e5b9, %rcx
    imulq %rcx, %rax
    movq %rax, %rdx
    shrq $27, %rdx
    xorq %rdx, %rax
    movabsq $0x94d049bb133111eb, %rcx
    imulq %rcx, %rax
    movq %rax, %rdx
    shrq $31, %rdx
    xorq %rdx, %rax
    leave
    ret
"#
    };
    let eq_body = if *key_type == Type::I64 {
        "    movq (%rdi), %rax\n    cmpq (%rsi), %rax\n    sete %al\n    movzbq %al, %rax\n    ret\n".to_string()
    } else {
        r#"
    pushq %rbp
    movq %rsp, %rbp
    subq $32, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq 8(%rdi), %rax
    cmpq 8(%rsi), %rax
    jne .L@NAME@_eq_false
    testq %rax, %rax
    je .L@NAME@_eq_true
    movq 0(%rdi), %rdi
    testq %rdi, %rdi
    je .Lvega_map_runtime_failure
    movq 0(%rsi), %rsi
    testq %rsi, %rsi
    je .Lvega_map_runtime_failure
    movq -8(%rbp), %rdx
    movq 8(%rdx), %rdx
    call memcmp@PLT
    testl %eax, %eax
    sete %al
    movzbq %al, %rax
    leave
    ret
.L@NAME@_eq_false:
    xorl %eax, %eax
    leave
    ret
.L@NAME@_eq_true:
    movq $1, %rax
    leave
    ret
"#
        .to_string()
    };
    let projection_list_key = list_type_for(key_type);
    let projection_list_value = list_type_for(value_type);
    let option_clear = (0..option_words)
        .map(|word| format!("    movq $0, {}(%r11)\n", word * 8))
        .collect::<String>();
    let key_move_clear_set = if is_owner_type(key_type) {
        key_move_clear.clone()
    } else {
        String::new()
    };
    let value_move_clear_set = value_move_clear.clone();
    let mut output = format!(
        r#"
.type {name}_hash_key, @function
{name}_hash_key:
{hash_body}
.size {name}_hash_key, .-{name}_hash_key

.type {name}_key_eq, @function
{name}_key_eq:
{eq_body}
.size {name}_key_eq, .-{name}_key_eq

.type {name}_init, @function
{name}_init:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    cmpq $0, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq $8, %rax
.L@NAME@_init_capacity:
    cmpq -16(%rbp), %rax
    jae .L@NAME@_init_allocate
    shlq $1, %rax
    jo .Lvega_map_runtime_failure
    jmp .L@NAME@_init_capacity
.L@NAME@_init_allocate:
    movabsq $0x07ffffffffffffff, %rcx
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    movq %rax, -48(%rbp)
    movq %rax, %rdi
    movq $64, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq -8(%rbp), %r10
    movq %rax, 0(%r10)
    movq $0, 8(%r10)
    movq -48(%rbp), %rax
    movq %rax, 16(%r10)
    movq -24(%rbp), %rax
    movq %rax, 32(%r10)
    movq -32(%rbp), %rax
    movq %rax, 40(%r10)
    movq -40(%rbp), %rax
    movq %rax, 48(%r10)
    movq $1, 56(%r10)
    movq $0, 64(%r10)
    leaq 24(%r10), %rdi
    movq $8, %rsi
    xorl %edx, %edx
    call getrandom@PLT
    cmpq $8, %rax
    jne .Lvega_map_runtime_failure
    movq -8(%rbp), %r10
    movq $1, 56(%r10)
    leave
    ret
.size {name}_init, .-{name}_init

.type {name}_find, @function
{name}_find:
    pushq %rbp
    movq %rsp, %rbp
    subq $80, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 0(%rdi), %rax
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq 16(%rdi), %rax
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -24(%rbp)
    movq -16(%rbp), %rdi
    movq -8(%rbp), %r10
    movq 24(%r10), %rsi
    call {name}_hash_key
    movq %rax, -32(%rbp)
    movq -24(%rbp), %rcx
    decq %rcx
    andq %rcx, %rax
    movq %rax, -40(%rbp)
    movq $0, -48(%rbp)
    movq $0, -56(%rbp)
.L@NAME@_find_loop:
    movq -8(%rbp), %rdi
    movq -40(%rbp), %rax
    shlq $6, %rax
    addq 0(%rdi), %rax
    movq %rax, -64(%rbp)
    movq 0(%rax), %rdx
    testq %rdx, %rdx
    je .L@NAME@_find_empty
    cmpq $2, %rdx
    je .L@NAME@_find_tombstone
    cmpq $1, %rdx
    jne .Lvega_map_runtime_failure
    movq -64(%rbp), %r10
    movq 8(%r10), %rax
    cmpq -32(%rbp), %rax
    jne .L@NAME@_find_next
    movq 40(%r10), %rdi
    movq -16(%rbp), %rsi
    call {name}_key_eq
    testq %rax, %rax
    jne .L@NAME@_find_found
    movq -8(%rbp), %rdi
    jmp .L@NAME@_find_next
.L@NAME@_find_empty:
    movq -48(%rbp), %rax
    testq %rax, %rax
    jne .L@NAME@_find_return_empty
    movq -64(%rbp), %rax
.L@NAME@_find_return_empty:
    xorl %edx, %edx
    leave
    ret
.L@NAME@_find_tombstone:
    cmpq $0, -48(%rbp)
    jne .L@NAME@_find_next
    movq -64(%rbp), %rax
    movq %rax, -48(%rbp)
.L@NAME@_find_next:
    incq -56(%rbp)
    movq -56(%rbp), %rax
    cmpq -24(%rbp), %rax
    jae .L@NAME@_find_exhausted
    incq -40(%rbp)
    movq -24(%rbp), %rax
    decq %rax
    andq %rax, -40(%rbp)
    movq -8(%rbp), %rdi
    jmp .L@NAME@_find_loop
.L@NAME@_find_found:
    movq -64(%rbp), %rax
    movq $1, %rdx
    leave
    ret
.L@NAME@_find_exhausted:
    movq -48(%rbp), %rax
    testq %rax, %rax
    jne .L@NAME@_find_exhausted_return
    xorl %eax, %eax
    xorl %edx, %edx
    leave
    ret
.L@NAME@_find_exhausted_return:
    xorl %edx, %edx
    leave
    ret
.size {name}_find, .-{name}_find
"#,
        name = name,
        hash_body = hash_body.replace("@NAME@", &name),
        eq_body = eq_body.replace("@NAME@", &name),
    );
    output = output.replace("@NAME@", &name);
    output.push_str(&format!(
        r#"
.type {name}_resize, @function
{name}_resize:
    pushq %rbp
    movq %rsp, %rbp
    subq $80, %rsp
    movq %rdi, -8(%rbp)
    movq 0(%rdi), %rax
    movq %rax, -16(%rbp)
    movq 16(%rdi), %rax
    movabsq $0x03ffffffffffffff, %rcx
    cmpq %rcx, %rax
    ja .Lvega_map_runtime_failure
    movq %rax, -24(%rbp)
    shlq $1, %rax
    jo .Lvega_map_runtime_failure
    movq %rax, -32(%rbp)
    movq %rax, %rdi
    movq $64, %rsi
    call calloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -40(%rbp)
    movq -8(%rbp), %r10
    movq %rax, 0(%r10)
    movq -32(%rbp), %rax
    movq %rax, 16(%r10)
    movq $0, 8(%r10)
    movq $0, -48(%rbp)
.L{name}_resize_loop:
    movq -48(%rbp), %rax
    cmpq -24(%rbp), %rax
    jae .L{name}_resize_done
    shlq $6, %rax
    addq -16(%rbp), %rax
    movq %rax, -56(%rbp)
    cmpq $1, 0(%rax)
    jne .L{name}_resize_next
    movq 8(%rax), %rcx
    movq -32(%rbp), %rdx
    decq %rdx
    andq %rdx, %rcx
.L{name}_resize_probe:
    movq %rcx, %rdx
    shlq $6, %rdx
    addq -40(%rbp), %rdx
    cmpq $0, 0(%rdx)
    je .L{name}_resize_place
    incq %rcx
    movq -32(%rbp), %rdx
    decq %rdx
    andq %rdx, %rcx
    jmp .L{name}_resize_probe
.L{name}_resize_place:
    movq -56(%rbp), %rsi
    movq %rdx, %rdi
    movq $8, %rcx
    rep movsq
    movq -8(%rbp), %r10
    incq 8(%r10)
.L{name}_resize_next:
    incq -48(%rbp)
    jmp .L{name}_resize_loop
.L{name}_resize_done:
    movq -16(%rbp), %rdi
    call free@PLT
    leave
    ret
.size {name}_resize, .-{name}_resize

.type {name}_set, @function
{name}_set:
    pushq %rbp
    movq %rsp, %rbp
    subq $96, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
.L{name}_set_find:
    movq -8(%rbp), %rdi
    movq -16(%rbp), %rsi
    call {name}_find
    testq %rax, %rax
    je .L{name}_set_resize
    movq %rax, -32(%rbp)
    cmpq $1, %rdx
    je .L{name}_set_update
    movq -8(%rbp), %r10
    movq 8(%r10), %rax
    movq 16(%r10), %rcx
    cmpq %rcx, %rax
    jae .L{name}_set_resize
    movq ${key_bytes}, %rdi
    call malloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -40(%rbp)
    movq ${value_bytes}, %rdi
    call malloc@PLT
    testq %rax, %rax
    je .L{name}_set_free_key
    movq %rax, -48(%rbp)
    movq -16(%rbp), %rsi
    movq -40(%rbp), %rdi
    movq ${key_bytes}, %rcx
    rep movsb
{key_move_clear_set}    movq -24(%rbp), %rsi
    movq -48(%rbp), %rdi
    movq ${value_bytes}, %rcx
    rep movsb
{value_move_clear_set}    movq -32(%rbp), %r10
    movq $1, 0(%r10)
    movq -8(%rbp), %r10
    movq 24(%r10), %rsi
    movq -40(%rbp), %rdi
    call {name}_hash_key
    movq -32(%rbp), %r10
    movq %rax, 8(%r10)
    movq -8(%rbp), %r10
    movq 64(%r10), %rax
    cmpq $-1, %rax
    je .Lvega_map_runtime_failure
    movq -32(%rbp), %r10
    movq %rax, 16(%r10)
    movq -40(%rbp), %rax
    movq %rax, 40(%r10)
    movq -48(%rbp), %rax
    movq %rax, 48(%r10)
    movq -8(%rbp), %r10
    incq 64(%r10)
    movq -32(%rbp), %r10
    call lg_map_i64_next_id
    movq -32(%rbp), %r10
    movq %rax, 24(%r10)
    call lg_map_i64_next_id
    movq -32(%rbp), %r10
    movq %rax, 32(%r10)
    movq -8(%rbp), %r10
    incq 8(%r10)
    movq -32(%rbp), %rax
    leave
    ret
.L{name}_set_update:
{key_drop_incoming}    movq -32(%rbp), %r10
{value_drop_stored}    movq -32(%rbp), %r10
    movq 48(%r10), %rdi
    call free@PLT
    movq -32(%rbp), %r10
    leaq 32(%r10), %rdi
    call lg_map_i64_retire_id
    movq ${value_bytes}, %rdi
    call malloc@PLT
    testq %rax, %rax
    je .Lvega_map_runtime_failure
    movq %rax, -48(%rbp)
    movq -24(%rbp), %rsi
    movq %rax, %rdi
    movq ${value_bytes}, %rcx
    rep movsb
{value_move_clear_set}    movq -32(%rbp), %r10
    movq -48(%rbp), %rax
    movq %rax, 48(%r10)
    leaq 32(%r10), %rdi
    call lg_map_i64_next_id
    movq -32(%rbp), %r10
    movq %rax, 32(%r10)
    movq -32(%rbp), %rax
    leave
    ret
.L{name}_set_free_key:
    movq -40(%rbp), %rdi
    call free@PLT
    jmp .Lvega_map_runtime_failure
.L{name}_set_resize:
    movq -8(%rbp), %rdi
    call {name}_resize
    jmp .L{name}_set_find
.size {name}_set, .-{name}_set
"#,
        key_move_clear_set = key_move_clear_set,
        value_move_clear_set = value_move_clear_set,
        key_drop_incoming = key_drop_incoming,
        value_drop_stored = value_drop_stored,
    ));
    output.push_str(&format!(
        r#"
.type {name}_get, @function
{name}_get:
    pushq %rbp
    movq %rsp, %rbp
    subq $96, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    movq %r9, -48(%rbp)
    movq -24(%rbp), %r11
{option_clear}    movq -8(%rbp), %rdi
    movq -16(%rbp), %rsi
    call {name}_find
    cmpq $1, %rdx
    jne .L{name}_get_done
    movq %rax, -56(%rbp)
    movq -56(%rbp), %r10
    movq 48(%r10), %rdi
    movq -24(%rbp), %r11
    leaq 8(%r11), %rsi
    movq -32(%rbp), %rdx
    movq -40(%rbp), %rcx
    movq -48(%rbp), %r8
{clone_get_value}
    movq -24(%rbp), %r11
    movq $1, 0(%r11)
.L{name}_get_done:
    leave
    ret
.size {name}_get, .-{name}_get

.type {name}_contains, @function
{name}_contains:
    pushq %rbp
    movq %rsp, %rbp
    subq $16, %rsp
    call {name}_find
    movq %rdx, %rax
    leave
    ret
.size {name}_contains, .-{name}_contains

.type {name}_remove, @function
{name}_remove:
    pushq %rbp
    movq %rsp, %rbp
    subq $96, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    movq %r9, -48(%rbp)
    movq -24(%rbp), %r11
{option_clear}    movq -8(%rbp), %rdi
    movq -16(%rbp), %rsi
    call {name}_find
    cmpq $1, %rdx
    jne .L{name}_remove_done
    movq %rax, -56(%rbp)
    movq -56(%rbp), %r10
    movq 48(%r10), %rsi
    movq -24(%rbp), %r11
    leaq 8(%r11), %rdi
    movq ${value_bytes}, %rcx
    rep movsb
    movq -56(%rbp), %r10
{key_drop_stored}    movq -56(%rbp), %r10
    movq 40(%r10), %rdi
    call free@PLT
    movq -56(%rbp), %r10
    movq 48(%r10), %rdi
    call free@PLT
    movq -56(%rbp), %r10
    leaq 24(%r10), %rdi
    call lg_map_i64_retire_id
    movq -56(%rbp), %r10
    leaq 32(%r10), %rdi
    call lg_map_i64_retire_id
    movq -56(%rbp), %r10
    movq $2, 0(%r10)
    movq $0, 8(%r10)
    movq $0, 16(%r10)
    movq $0, 24(%r10)
    movq $0, 32(%r10)
    movq $0, 40(%r10)
    movq $0, 48(%r10)
    movq -8(%rbp), %r10
    decq 8(%r10)
    movq -24(%rbp), %r11
    movq $1, 0(%r11)
.L{name}_remove_done:
    leave
    ret
.size {name}_remove, .-{name}_remove

.type {name}_clear, @function
{name}_clear:
    pushq %rbp
    movq %rsp, %rbp
    subq $64, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq $0, -16(%rbp)
.L{name}_clear_loop:
    movq -16(%rbp), %rax
    movq -8(%rbp), %r10
    cmpq 16(%r10), %rax
    jae .L{name}_clear_done
    shlq $6, %rax
    addq 0(%r10), %rax
    movq %rax, -24(%rbp)
    cmpq $1, 0(%rax)
    jne .L{name}_clear_reset
    movq 40(%rax), %rax
    movq %rax, -40(%rbp)
    movq -24(%rbp), %r10
    movq 48(%r10), %rax
    movq %rax, -48(%rbp)
{key_drop_clear}{value_drop_clear}    movq -40(%rbp), %rdi
    call free@PLT
    movq -48(%rbp), %rdi
    call free@PLT
    movq -24(%rbp), %r10
    leaq 24(%r10), %rdi
    call lg_map_i64_retire_id
    movq -24(%rbp), %r10
    leaq 32(%r10), %rdi
    call lg_map_i64_retire_id
.L{name}_clear_reset:
    movq -24(%rbp), %rdi
    movq $8, %rcx
    xorl %eax, %eax
    rep stosq
    incq -16(%rbp)
    jmp .L{name}_clear_loop
.L{name}_clear_done:
    movq -8(%rbp), %r10
    movq $0, 8(%r10)
    movq $0, 64(%r10)
    leave
    ret
.size {name}_clear, .-{name}_clear

.type {name}_drop, @function
{name}_drop:
    pushq %rbp
    movq %rsp, %rbp
    subq $16, %rsp
    movq %rdi, -8(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    call {name}_clear
    movq -8(%rbp), %rax
    movq 0(%rax), %rdi
    call free@PLT
    movq -8(%rbp), %rdi
    movq $0, 0(%rdi)
    movq $0, 8(%rdi)
    movq $0, 16(%rdi)
    movq $0, 24(%rdi)
    movq $0, 32(%rdi)
    movq $0, 40(%rdi)
    movq $0, 48(%rdi)
    movq $0, 56(%rdi)
    movq $0, 64(%rdi)
    leave
    ret
.size {name}_drop, .-{name}_drop

.type {name}_project, @function
{name}_project:
    pushq %rbp
    movq %rsp, %rbp
    subq $128, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    movq %r9, -48(%rbp)
    movq 8(%rdi), %rsi
    movq %rsi, -56(%rbp)
    movq -48(%rbp), %rax
    testq %rax, %rax
    jne .L{name}_project_init_values
    movq -16(%rbp), %rdi
    movq -24(%rbp), %rdx
    movq -32(%rbp), %rcx
    movq -40(%rbp), %r8
    call {key_list_name}_init
    jmp .L{name}_project_init_done
.L{name}_project_init_values:
    movq -16(%rbp), %rdi
    movq -24(%rbp), %rdx
    movq -32(%rbp), %rcx
    movq -40(%rbp), %r8
    call {value_list_name}_init
.L{name}_project_init_done:
    movq $0, -64(%rbp)
    movq $0, -72(%rbp)
.L{name}_project_output:
    movq -64(%rbp), %rax
    cmpq -56(%rbp), %rax
    jae .L{name}_project_done
    movq $0, -80(%rbp)
    movq $0, -88(%rbp)
    movq $-1, -96(%rbp)
    movq $0, -104(%rbp)
.L{name}_project_scan:
    movq -104(%rbp), %rax
    movq -8(%rbp), %r10
    cmpq 16(%r10), %rax
    jae .L{name}_project_select
    shlq $6, %rax
    addq 0(%r10), %rax
    cmpq $1, 0(%rax)
    jne .L{name}_project_next
    movq 16(%rax), %rcx
    cmpq $0, -72(%rbp)
    je .L{name}_project_candidate
    cmpq -80(%rbp), %rcx
    jbe .L{name}_project_next
.L{name}_project_candidate:
    cmpq -96(%rbp), %rcx
    jae .L{name}_project_next
    movq %rcx, -96(%rbp)
    movq %rax, -88(%rbp)
.L{name}_project_next:
    incq -104(%rbp)
    jmp .L{name}_project_scan
.L{name}_project_select:
    movq -88(%rbp), %r10
    testq %r10, %r10
    je .Lvega_map_runtime_failure
    movq -48(%rbp), %rax
    cmpq $0, %rax
    jne .L{name}_project_value
    movq 40(%r10), %rsi
    jmp .L{name}_project_push
.L{name}_project_value:
    movq 48(%r10), %rsi
.L{name}_project_push:
    movq -48(%rbp), %rax
    testq %rax, %rax
    jne .L{name}_project_push_value
    movq -16(%rbp), %rdi
    call {key_list_name}_push_clone
    jmp .L{name}_project_push_done
.L{name}_project_push_value:
    movq -16(%rbp), %rdi
    call {value_list_name}_push_clone
.L{name}_project_push_done:
    movq -96(%rbp), %rax
    movq %rax, -80(%rbp)
    movq $1, -72(%rbp)
    incq -64(%rbp)
    jmp .L{name}_project_output
.L{name}_project_done:
    leave
    ret
.size {name}_project, .-{name}_project

.type {name}_keys, @function
{name}_keys:
    movq $0, %r9
    jmp {name}_project
.size {name}_keys, .-{name}_keys

.type {name}_values, @function
{name}_values:
    movq $1, %r9
    jmp {name}_project
.size {name}_values, .-{name}_values
"#,
        key_drop_clear = key_drop_clear,
        value_drop_clear = value_drop_clear,
        key_drop_stored = key_drop_stored,
        option_clear = option_clear,
        clone_get_value = clone_get_value,
        key_list_name = list_runtime_name(&projection_list_key)?,
        value_list_name = list_runtime_name(&projection_list_value)?,
    ));
    output.push_str(&format!(
        r#"
.type {name}_clone, @function
{name}_clone:
    pushq %rbp
    movq %rsp, %rbp
    subq ${clone_stack}, %rsp
    movq %rdi, -8(%rbp)
    movq %rsi, -16(%rbp)
    movq %rdx, -24(%rbp)
    movq %rcx, -32(%rbp)
    movq %r8, -40(%rbp)
    cmpq $1, 56(%rdi)
    jne .Lvega_map_runtime_failure
    movq 8(%rdi), %rsi
    movq -16(%rbp), %rdi
    movq -24(%rbp), %rdx
    movq -32(%rbp), %rcx
    movq -40(%rbp), %r8
    call {name}_init
    movq $0, -48(%rbp)
.L{name}_clone_loop:
    movq -48(%rbp), %rax
    movq -8(%rbp), %r10
    cmpq 16(%r10), %rax
    jae .L{name}_clone_done
    shlq $6, %rax
    addq 0(%r10), %rax
    movq %rax, -56(%rbp)
    cmpq $1, 0(%rax)
    jne .L{name}_clone_next
    movq -56(%rbp), %r10
{clone_key_for_copy}{clone_value_for_copy}    movq -16(%rbp), %rdi
    leaq -{key_offset}(%rbp), %rsi
    leaq -{value_offset}(%rbp), %rdx
    call {name}_set
    movq -56(%rbp), %r10
    movq 16(%r10), %rdx
    movq %rdx, 16(%rax)
.L{name}_clone_next:
    incq -48(%rbp)
    jmp .L{name}_clone_loop
.L{name}_clone_done:
    movq -8(%rbp), %r10
    movq 64(%r10), %rax
    movq -16(%rbp), %r10
    movq %rax, 64(%r10)
    leave
    ret
.size {name}_clone, .-{name}_clone
"#,
        clone_key_for_copy = clone_key_for_copy,
        clone_value_for_copy = clone_value_for_copy,
    ));
    output = output.replace("@NAME@", &name);
    Some(output)
}

#[derive(Clone)]
struct Frame {
    locals: Vec<isize>,
    values: Vec<isize>,
    string_return_pointer: Option<isize>,
    map_return_pointer: Option<isize>,
    list_return_pointer: Option<isize>,
    option_return_pointer: Option<isize>,
    struct_return_pointer: Option<isize>,
    result_return_pointer: Option<isize>,
    for_indices: BTreeMap<u32, isize>,
    frame_bytes: usize,
}

impl Frame {
    fn new(
        function: &ResourceSsaFunction,
        drop_plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
    ) -> Result<Self, String> {
        let mut next_slot = 0usize;
        let mut allocate = |width: usize| -> Result<isize, String> {
            next_slot = next_slot
                .checked_add(width)
                .ok_or_else(|| "tamaño de frame fuera de rango".to_string())?;
            isize::try_from(next_slot)
                .ok()
                .and_then(|slot| slot.checked_mul(-8))
                .ok_or_else(|| "offset de frame fuera de rango".to_string())
        };
        let mut locals = Vec::with_capacity(function.locals.len());
        for (_, ty, parameter) in &function.locals {
            locals.push(allocate(frame_width(ty, *parameter, drop_plans))?);
        }
        let mut values = Vec::with_capacity(function.values.len());
        for expression in &function.values {
            values.push(allocate(frame_width(&expression.ty, None, drop_plans))?);
        }
        let mut for_indices = BTreeMap::new();
        for block in &function.blocks {
            if matches!(block.terminator, OwnershipTerminator::ForNext { .. }) {
                for_indices.insert(block.id, allocate(1)?);
            }
        }
        let string_return_pointer = if function.return_type == Type::String {
            Some(allocate(1)?)
        } else {
            None
        };
        let map_return_pointer = if is_supported_map_type(&function.return_type) {
            Some(allocate(1)?)
        } else {
            None
        };
        let list_return_pointer = if is_supported_list_type(&function.return_type) {
            Some(allocate(1)?)
        } else {
            None
        };
        let option_return_pointer = if is_supported_option_type(&function.return_type) {
            Some(allocate(1)?)
        } else {
            None
        };
        let struct_return_pointer = if is_supported_struct_type(&function.return_type, drop_plans) {
            Some(allocate(1)?)
        } else {
            None
        };
        let result_return_pointer = if is_supported_result_type(&function.return_type, drop_plans) {
            Some(allocate(1)?)
        } else {
            None
        };
        let bytes = next_slot
            .checked_mul(8)
            .ok_or_else(|| "tamaño de frame fuera de rango".to_string())?;
        let frame_bytes = bytes.div_ceil(16) * 16;
        Ok(Self {
            locals,
            values,
            string_return_pointer,
            map_return_pointer,
            list_return_pointer,
            option_return_pointer,
            struct_return_pointer,
            result_return_pointer,
            for_indices,
            frame_bytes,
        })
    }

    fn local(&self, local: LocalId) -> Result<isize, String> {
        self.locals
            .get(local.0 as usize)
            .copied()
            .ok_or_else(|| format!("LocalId {} fuera del frame", local.0))
    }

    fn value(&self, value: ValueId) -> Result<isize, String> {
        self.values
            .get(value.0 as usize)
            .copied()
            .ok_or_else(|| format!("ValueId {} fuera del frame", value.0))
    }
}

fn field(base: isize, index: usize) -> String {
    format!("{}(%rbp)", base + 8 * index as isize)
}

fn fail(function: &ResourceSsaFunction, message: impl Into<String>) -> String {
    format!("backend ASM String: {}: {}", function.name, message.into())
}

fn owner_kind(kind: crate::owner_model::OwnerIdentityKind) -> u32 {
    match kind {
        crate::owner_model::OwnerIdentityKind::Parameter => 0,
        crate::owner_model::OwnerIdentityKind::SsaValue => 1,
        crate::owner_model::OwnerIdentityKind::Projection => 2,
        crate::owner_model::OwnerIdentityKind::Phi => 3,
        crate::owner_model::OwnerIdentityKind::LocalStorage => 4,
    }
}

pub(crate) fn generate(
    low_level: &crate::verified_ir::ResourceLowLevelModule,
    drop_plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Result<String, Vec<String>> {
    let resources = crate::resource_ir::from_low_level(low_level)
        .map_err(|message| vec![format!("backend ASM String: {message}")])?;
    for function in &resources.functions {
        for value in &function.values {
            let crate::resource_ir::ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Named(name),
                arguments,
                ..
            } = &value.kind
            else {
                continue;
            };
            if name == "to_string" {
                let argument_type = (arguments.len() == 1)
                    .then(|| {
                        function
                            .values
                            .iter()
                            .find(|candidate| candidate.id == arguments[0])
                            .map(|argument| &argument.ty)
                    })
                    .flatten();
                if value.ty != Type::String
                    || (argument_type != Some(&Type::I64) && argument_type != Some(&Type::Bool))
                {
                    return Err(vec![format!(
                        "backend ASM: to_string solo tiene lowering verificado para Int y Bool; en '{}' ValueId {} contiene {:?} -> {:?}",
                        function.name, value.id.0, argument_type, value.ty
                    )]);
                }
            }
        }
    }
    validate_asm_capability_inventory(&resources, drop_plans)?;
    if resources.metadata.declarations.iter().any(|declaration| {
        !matches!(
            declaration.kind,
            crate::resource_ir::ResourceDeclarationKind::Struct
                | crate::resource_ir::ResourceDeclarationKind::Impl
        )
    }) || !resources.metadata.borrow_contracts.is_empty()
    {
        return Err(vec![
            "backend ASM Resource solo admite Struct e implementaciones Vega verificadas; FFI y retornos prestados no tienen lowering".into(),
        ]);
    }
    let mut symbols = HashMap::new();
    let mut used_symbols = BTreeSet::new();
    let mut literals = HashMap::<AllocationId, Literal>::new();
    let mut contains_string = false;
    let mut contains_map = false;
    let mut contains_list = false;
    let mut contains_struct = false;
    let mut contains_result = false;
    let mut runtime_maps = BTreeSet::new();
    let mut runtime_lists = BTreeSet::new();
    for function in &resources.functions {
        let resource_function = function;
        let assembly_symbol = crate::asm_codegen::symbol(&function.name);
        if symbols
            .insert(function.name.clone(), assembly_symbol.clone())
            .is_some()
            || !used_symbols.insert(assembly_symbol)
        {
            return Err(vec![fail(function, "colisión de símbolo")]);
        }
        if !function.generic_params.is_empty()
            || !function.generic_bounds.is_empty()
            || function.is_async
            || !function.attributes.is_empty()
            || function.return_origin.is_some()
        {
            return Err(vec![fail(
                function,
                "firma, atributos o ejecución async sin lowering String nativo",
            )]);
        }
        if !matches!(
            function.return_type,
            Type::Unit | Type::Bool | Type::I64 | Type::String
        ) && !is_supported_map_type(&function.return_type)
            && !is_supported_list_type(&function.return_type)
            && !is_supported_option_type(&function.return_type)
            && !is_supported_struct_type(&function.return_type, drop_plans)
            && !is_supported_result_type(&function.return_type, drop_plans)
            && !is_error_type(&function.return_type)
        {
            let message = match &function.return_type {
                Type::Vega { head, .. } if head == "Map" => format!(
                    "Map ASM no tiene representación verificada para {:?}",
                    function.return_type
                ),
                Type::Vega { head, .. } if head == "List" => format!(
                    "List ASM no tiene representación verificada para {:?}",
                    function.return_type
                ),
                _ => "tipo de retorno no soportado por ASM Resource".into(),
            };
            return Err(vec![fail(function, message)]);
        }
        for (_, local_ty, local_parameter) in &function.locals {
            if !matches!(local_ty, Type::Unit | Type::Bool | Type::I64 | Type::String)
                && !is_supported_map_type(local_ty)
                && !is_supported_list_type(local_ty)
                && !is_supported_option_type(local_ty)
                && !is_supported_struct_type(local_ty, drop_plans)
                && !is_supported_result_type(local_ty, drop_plans)
                && !is_error_type(local_ty)
            {
                let message = if matches!(
                    local_ty,
                    Type::Vega { head, .. } if head == "Map"
                ) {
                    if map_types(local_ty)
                        .is_some_and(|(key, _)| !matches!(key, Type::I64 | Type::String))
                    {
                        format!(
                            "Hash/Eq ASM no está verificado para la clave {:?}",
                            map_types(local_ty).unwrap().0
                        )
                    } else {
                        format!(
                            "Map ASM no tiene representación verificada para {:?}",
                            local_ty
                        )
                    }
                } else if matches!(
                    local_ty,
                    Type::Vega { head, .. } if head == "List"
                ) {
                    format!(
                        "List ASM no implementado para la representación verificada {:?}",
                        local_ty
                    )
                } else {
                    format!("tipo local no soportado: {:?}", local_ty)
                };
                return Err(vec![fail(function, message)]);
            }
            if *local_parameter == Some(ParamMode::Mut) {
                return Err(vec![fail(
                    function,
                    "parámetros mut no tienen ABI String nativo",
                )]);
            }
            if is_supported_map_type(local_ty) && *local_parameter == Some(ParamMode::Mut) {
                return Err(vec![fail(function, "parámetro Map mut no soportado")]);
            }
            contains_string |= *local_ty == Type::String;
            contains_map |= is_supported_map_type(local_ty);
            contains_list |= is_supported_list_type(local_ty);
            contains_struct |= is_supported_struct_type(local_ty, drop_plans);
            contains_result |= is_supported_result_type(local_ty, drop_plans);
            contains_string |= is_supported_result_type(local_ty, drop_plans)
                && result_types(local_ty).is_some_and(|(ok, error)| {
                    *ok == Type::String || *error == Type::String || is_error_type(error)
                });
            if is_supported_struct_type(local_ty, drop_plans) {
                contains_string |=
                    struct_fields_for_type(local_ty, drop_plans).is_some_and(|fields| {
                        fields.iter().any(|field| field.ty == LayoutType::String)
                    });
            }
            collect_runtime_types(
                local_ty,
                &mut runtime_maps,
                &mut runtime_lists,
                &mut contains_string,
                drop_plans,
            );
        }
        contains_string |= function.return_type == Type::String;
        contains_map |= is_supported_map_type(&function.return_type);
        contains_list |= is_supported_list_type(&function.return_type);
        contains_struct |= is_supported_struct_type(&function.return_type, drop_plans);
        contains_result |= is_supported_result_type(&function.return_type, drop_plans);
        contains_string |= is_supported_result_type(&function.return_type, drop_plans)
            && result_types(&function.return_type).is_some_and(|(ok, error)| {
                *ok == Type::String || *error == Type::String || is_error_type(error)
            });
        contains_string |= resource_function
            .values
            .iter()
            .any(|expression| expression.ty == Type::String);
        contains_map |= resource_function
            .values
            .iter()
            .any(|expression| is_supported_map_type(&expression.ty));
        contains_list |= resource_function
            .values
            .iter()
            .any(|expression| is_supported_list_type(&expression.ty));
        contains_struct |= resource_function
            .values
            .iter()
            .any(|expression| is_supported_struct_type(&expression.ty, drop_plans));
        contains_result |= resource_function
            .values
            .iter()
            .any(|expression| is_supported_result_type(&expression.ty, drop_plans));
        contains_string |= resource_function.values.iter().any(|expression| {
            is_supported_result_type(&expression.ty, drop_plans)
                && result_types(&expression.ty).is_some_and(|(ok, error)| {
                    *ok == Type::String || *error == Type::String || is_error_type(error)
                })
        });
        collect_runtime_types(
            &function.return_type,
            &mut runtime_maps,
            &mut runtime_lists,
            &mut contains_string,
            drop_plans,
        );
        for expression in &resource_function.values {
            collect_runtime_types(
                &expression.ty,
                &mut runtime_maps,
                &mut runtime_lists,
                &mut contains_string,
                drop_plans,
            );
        }
        if resource_function
            .owner_model
            .definitions
            .iter()
            .any(|definition| {
                definition.ty != Type::String
                    && !is_supported_map_type(&definition.ty)
                    && !is_supported_list_type(&definition.ty)
                    && !is_supported_option_type(&definition.ty)
                    && !is_supported_struct_type(&definition.ty, drop_plans)
                    && !is_supported_result_type(&definition.ty, drop_plans)
                    && !is_error_type(&definition.ty)
            })
        {
            return Err(vec![fail(
                function,
                "Resource SSA contiene propietarios sin representación ASM",
            )]);
        }
        for block in &resource_function.blocks {
            for instruction in &block.instructions {
                if let ResourceInstruction::AllocateString {
                    allocation, bytes, ..
                } = instruction
                {
                    let label = format!(".Lvega_string_{}", allocation.0);
                    if literals
                        .insert(
                            *allocation,
                            Literal {
                                label,
                                bytes: bytes.clone(),
                            },
                        )
                        .is_some()
                    {
                        return Err(vec![fail(function, "AllocationId String duplicado")]);
                    }
                }
            }
        }
    }
    let supported_layouts = resources
        .functions
        .iter()
        .flat_map(|function| {
            function
                .locals
                .iter()
                .map(|(_, ty, _)| ty)
                .chain(function.values.iter().map(|expression| &expression.ty))
                .chain(std::iter::once(&function.return_type))
        })
        .filter_map(|ty| {
            (ty == &Type::String
                || is_error_type(ty)
                || is_supported_map_type(ty)
                || is_supported_list_type(ty)
                || is_supported_option_type(ty)
                || is_supported_struct_type(ty, drop_plans)
                || is_supported_result_type(ty, drop_plans))
            .then(|| layout_type(ty))
            .flatten()
        })
        .collect::<BTreeSet<_>>();
    if drop_plans
        .values()
        .any(|plan| plan.root != LayoutType::String && !supported_layouts.contains(&plan.root))
    {
        return Err(vec![
            "backend ASM Resource no tiene Drop glue para el tipo propietario solicitado".into(),
        ]);
    }
    if !contains_string && !contains_map && !contains_list && !contains_struct && !contains_result {
        return Err(vec![
            "backend ASM Resource se invocó sin recursos String o Map compatibles".into(),
        ]);
    }
    if !symbols.contains_key("main") {
        return Err(vec!["backend ASM: falta fn main()".into()]);
    }
    let main = resources
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("symbol table contains main");
    if !main.params.is_empty() || !matches!(main.return_type, Type::Unit | Type::I64) {
        return Err(vec![
            "backend ASM: main debe recibir cero parámetros y retornar Unit o Int".into(),
        ]);
    }

    let mut output = String::from(
        "        .section .rodata\n.Lvega_fmt_int:\n    .string \"%ld\\n\"\n.Lvega_fmt_i64_raw:\n    .string \"%ld\"\n.Lvega_true:\n    .string \"true\"\n.Lvega_false:\n    .string \"false\"\n.Lvega_alloc_error:\n    .ascii \"panic: fallo al concatenar String\\n\"\n.Lvega_overflow_error:\n    .ascii \"panic: String demasiado grande para concatenar\\n\"\n.Lvega_owner_error:\n    .ascii \"panic: estado de String propietario invalido\\n\"\n.Lvega_map_error:\n            .ascii \"panic: estado o asignacion de Map invalido\\n\"\n.Lvega_map_ids_error:\n    .ascii \"panic: Map element identity leak\\n\"\n.Lvega_option_error:\n    .ascii \"panic: unwrap de Option[Int] sin valor\\n\"\n",
    );
    for literal in literals.values() {
        output.push_str(&format!("{}:\n", literal.label));
        if literal.bytes.is_empty() {
            output.push_str("    .byte 0\n");
        } else {
            for chunk in literal.bytes.chunks(16) {
                output.push_str("    .byte ");
                for (index, byte) in chunk.iter().enumerate() {
                    if index > 0 {
                        output.push_str(", ");
                    }
                    output.push_str(&format!("{byte}"));
                }
                output.push('\n');
            }
            output.push_str("    .byte 0\n");
        }
    }
    if resources.functions.iter().any(|function| {
        function.values.iter().any(|value| {
            matches!(
                &value.kind,
                crate::resource_ir::ResourceValueOperation::Call {
                    callee: crate::resource_ir::ResourceCallable::Method { name, .. },
                    ..
                } if name == "to_int"
            )
        })
    }) {
        output.push_str(".Lvega_parse_error:\n    .string \"texto no es un entero valido\"\n");
    }
    output.push_str(".text\n");

    for (index, function) in resources.functions.iter().enumerate() {
        let mut emitter = FunctionEmitter::new(
            function,
            function,
            &resources.functions,
            drop_plans,
            &symbols,
            &literals,
            index,
        )
        .map_err(|error| vec![error])?;
        output.push_str(&emitter.emit().map_err(|error| vec![error])?);
    }
    if contains_string {
        output.push_str(string_runtime());
    }
    let mut runtime_structs = BTreeSet::new();
    for plan in drop_plans.values() {
        for (layout, body) in &plan.functions {
            if matches!(body, crate::drop_glue::DropGlueBody::Struct { .. }) {
                if let Some(ty) = type_from_layout(layout).filter(is_nominal_struct_type) {
                    runtime_structs.insert(ty);
                }
            }
        }
    }
    for ty in runtime_structs {
        if let Some(runtime) = struct_drop_runtime_for(&ty, drop_plans) {
            output.push_str(&runtime);
        }
    }
    if contains_map || !runtime_lists.is_empty() {
        output.push_str(map_i64_runtime());
        output.push_str(map_i64_projection_runtime());
    }
    for list_type in &runtime_lists {
        if let Some(runtime) = list_runtime_for(list_type, drop_plans) {
            output.push_str(&runtime);
        }
    }
    for map_type in &runtime_maps {
        if let Some(runtime) = map_runtime_for(map_type, drop_plans) {
            output.push_str(&runtime);
        }
    }
    output.push_str(
        r#"
.Lvega_string_alloc_failure:
    movq $2, %rdi
    leaq .Lvega_alloc_error(%rip), %rsi
    movq $34, %rdx
    jmp .Lvega_string_exit
.Lvega_string_overflow:
    movq $2, %rdi
    leaq .Lvega_overflow_error(%rip), %rsi
    movq $47, %rdx
    jmp .Lvega_string_exit
.Lvega_string_invalid_owner:
.Lvega_string_runtime_failure:
    movq $2, %rdi
    leaq .Lvega_owner_error(%rip), %rsi
    movq $44, %rdx
    jmp .Lvega_string_exit
.Lvega_map_runtime_failure:
    movq $2, %rdi
    leaq .Lvega_map_error(%rip), %rsi
    movq $43, %rdx
    jmp .Lvega_string_exit
.Lvega_map_ids_mismatch:
    movq $2, %rdi
    leaq .Lvega_map_ids_error(%rip), %rsi
    movq $33, %rdx
    jmp .Lvega_string_exit
.Lvega_option_unwrap_failure:
    movq $2, %rdi
    leaq .Lvega_option_error(%rip), %rsi
    movq $39, %rdx
.Lvega_string_exit:
    call write@PLT
    movq $101, %rdi
    call exit@PLT
.Lvega_integer_overflow:
    ud2
.section .note.GNU-stack,"",@progbits
"#,
    );
    Ok(output)
}

struct FunctionEmitter<'a> {
    function: &'a ResourceSsaFunction,
    resources: &'a ResourceSsaFunction,
    module: &'a [ResourceSsaFunction],
    drop_plans: &'a BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
    symbols: &'a HashMap<String, String>,
    literals: &'a HashMap<AllocationId, Literal>,
    value_slots: HashMap<ValueId, LocalId>,
    frame: Frame,
    function_index: usize,
    emitted: BTreeSet<ValueId>,
    allocated_literals: BTreeSet<ValueId>,
    allocated_maps: BTreeSet<ValueId>,
    allocated_lists: BTreeSet<ValueId>,
    body: String,
    next_label: usize,
}

impl<'a> FunctionEmitter<'a> {
    fn new(
        function: &'a ResourceSsaFunction,
        resources: &'a ResourceSsaFunction,
        module: &'a [ResourceSsaFunction],
        drop_plans: &'a BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
        symbols: &'a HashMap<String, String>,
        literals: &'a HashMap<AllocationId, Literal>,
        function_index: usize,
    ) -> Result<Self, String> {
        if function.blocks.is_empty() {
            return Err(fail(function, "falta CFG de ownership"));
        }
        let mut value_slots = resources
            .owner_model
            .temporary_values
            .iter()
            .copied()
            .collect::<HashMap<_, _>>();
        for block in &resources.blocks {
            for instruction in &block.instructions {
                if let ResourceInstruction::AllocateString {
                    value,
                    owner_slot: Some(local),
                    ..
                } = instruction
                {
                    value_slots.insert(*value, *local);
                } else if let ResourceInstruction::Allocate {
                    value,
                    owner_slot: Some(local),
                    kind: crate::resource_ir::ContainerKind::Map,
                    ..
                } = instruction
                {
                    value_slots.insert(*value, *local);
                }
            }
        }
        Ok(Self {
            function,
            resources,
            module,
            drop_plans,
            symbols,
            literals,
            value_slots,
            frame: Frame::new(resources, drop_plans).map_err(|error| fail(function, error))?,
            function_index,
            emitted: BTreeSet::new(),
            allocated_literals: BTreeSet::new(),
            allocated_maps: BTreeSet::new(),
            allocated_lists: BTreeSet::new(),
            body: String::new(),
            next_label: 0,
        })
    }

    fn line(&mut self, value: impl AsRef<str>) {
        self.body.push_str("    ");
        self.body.push_str(value.as_ref());
        self.body.push('\n');
    }

    fn label(&mut self, value: impl AsRef<str>) {
        self.body.push_str(value.as_ref());
        self.body.push_str(":\n");
    }

    fn fresh_label(&mut self, suffix: &str) -> String {
        let label = format!(
            ".Lvega_{}_{}_{}",
            self.function_index, suffix, self.next_label
        );
        self.next_label += 1;
        label
    }

    fn expression(&self, id: ValueId) -> Result<&crate::resource_ir::ResourceValue, String> {
        self.resources
            .values
            .get(id.0 as usize)
            .filter(|expression| expression.id == id)
            .ok_or_else(|| fail(self.function, format!("ValueId {} inexistente", id.0)))
    }

    fn local_type(&self, id: LocalId) -> Result<&(LocalId, Type, Option<ParamMode>), String> {
        self.resources
            .locals
            .get(id.0 as usize)
            .filter(|local| local.0 == id)
            .ok_or_else(|| fail(self.function, format!("LocalId {} inexistente", id.0)))
    }

    fn local_field_location(&self, id: ValueId) -> Result<(LocalId, isize, Type), String> {
        let mut current = id;
        let mut projections = Vec::new();
        let local = loop {
            let expression = self.expression(current)?;
            match &expression.kind {
                crate::resource_ir::ResourceValueOperation::Field { base, name } => {
                    projections.push((name.clone(), expression.ty.clone()));
                    current = *base;
                }
                crate::resource_ir::ResourceValueOperation::Local(local) => break *local,
                _ => {
                    return Err(fail(
                        self.function,
                        "proyección Struct no parte de un local",
                    ))
                }
            }
        };
        let mut ty = self.local_type(local)?.1.clone();
        let mut offset = 0usize;
        for (name, projected_ty) in projections.iter().rev() {
            let (field_offset, field_layout) = struct_field_offset(&ty, name, self.drop_plans)
                .ok_or_else(|| {
                    fail(self.function, format!("campo Struct no verificado: {name}"))
                })?;
            let expected = layout_type(projected_ty)
                .ok_or_else(|| fail(self.function, "tipo de proyección sin layout ASM"))?;
            if expected != field_layout {
                return Err(fail(
                    self.function,
                    "tipo de proyección difiere del layout Struct",
                ));
            }
            offset = offset
                .checked_add(field_offset)
                .ok_or_else(|| fail(self.function, "overflow en offset de campo Struct"))?;
            ty = projected_ty.clone();
        }
        let byte_offset = isize::try_from(offset)
            .ok()
            .and_then(|words| words.checked_mul(8))
            .ok_or_else(|| fail(self.function, "offset de campo Struct fuera de rango"))?;
        Ok((local, byte_offset, ty))
    }

    fn local_place_location(
        &self,
        local: LocalId,
        projections: &[crate::ownership_cfg::Projection],
    ) -> Result<(isize, Type), String> {
        let mut ty = self.local_type(local)?.1.clone();
        let mut offset = 0usize;
        for projection in projections {
            match projection {
                crate::ownership_cfg::Projection::Field(name) => {
                    let (field_offset, field_layout) =
                        struct_field_offset(&ty, name, self.drop_plans).ok_or_else(|| {
                            fail(self.function, format!("campo Struct no verificado: {name}"))
                        })?;
                    offset = offset
                        .checked_add(field_offset)
                        .ok_or_else(|| fail(self.function, "overflow en offset de campo Struct"))?;
                    ty = type_from_layout(&field_layout).ok_or_else(|| {
                        fail(self.function, "tipo de campo Struct sin representación ASM")
                    })?;
                }
                crate::ownership_cfg::Projection::VariantField { variant, index } => {
                    let (ok_ty, err_ty) = result_types(&ty)
                        .filter(|_| is_supported_result_type(&ty, self.drop_plans))
                        .ok_or_else(|| fail(self.function, "payload variante sin Result ASM"))?;
                    if *index != 0 {
                        return Err(fail(self.function, "payload Result solo admite índice 0"));
                    }
                    ty = match variant.as_str() {
                        "Ok" => ok_ty.clone(),
                        "Err" => err_ty.clone(),
                        _ => return Err(fail(self.function, "variante Result desconocida")),
                    };
                    offset = offset.checked_add(1).ok_or_else(|| {
                        fail(self.function, "overflow en offset de payload Result")
                    })?;
                }
                crate::ownership_cfg::Projection::DynamicIndex => {
                    return Err(fail(
                        self.function,
                        "proyección de índice dinámico no tiene layout ASM propietario",
                    ));
                }
            }
        }
        let byte_offset = isize::try_from(offset)
            .ok()
            .and_then(|words| words.checked_mul(8))
            .ok_or_else(|| fail(self.function, "offset de campo Struct fuera de rango"))?;
        Ok((byte_offset, ty))
    }

    fn value_storage(&self, id: ValueId) -> Result<isize, String> {
        if let Some(local) = self.value_slots.get(&id) {
            return self.frame.local(*local);
        }
        self.frame.value(id)
    }

    fn map_storage(&self, id: ValueId) -> Result<isize, String> {
        let expression = self.expression(id)?;
        if !is_supported_map_type(&expression.ty) {
            return Err(fail(
                self.function,
                format!("Map no soportado: {:?}", expression.ty),
            ));
        }
        if let crate::resource_ir::ResourceValueOperation::Local(local) = &expression.kind {
            if !is_supported_map_type(&self.local_type(*local)?.1) {
                return Err(fail(self.function, "local Map con tipo incoherente"));
            }
            return self.frame.local(*local);
        }
        self.value_storage(id)
    }

    fn list_storage(&self, id: ValueId) -> Result<isize, String> {
        let expression = self.expression(id)?;
        if !is_supported_list_type(&expression.ty) {
            return Err(fail(
                self.function,
                format!("List no soportada: {:?}", expression.ty),
            ));
        }
        if let crate::resource_ir::ResourceValueOperation::Local(local) = &expression.kind {
            if !is_supported_list_type(&self.local_type(*local)?.1) {
                return Err(fail(self.function, "local List con tipo incoherente"));
            }
            return self.frame.local(*local);
        }
        self.value_storage(id)
    }

    fn owner_for(&self, value: ValueId) -> Result<crate::owner_model::OwnerId, String> {
        let ty = &self.expression(value)?.ty;
        self.resources
            .owner_model
            .value_bindings
            .iter()
            .find(|binding| binding.value == value && &binding.ty == ty)
            .and_then(|binding| binding.owner)
            .ok_or_else(|| {
                fail(
                    self.function,
                    format!("ValueId {} sin OwnerId verificado", value.0),
                )
            })
    }

    fn block_label(&self, id: u32) -> String {
        format!(".Lvega_{}_block_{}", self.function_index, id)
    }

    fn emit(&mut self) -> Result<String, String> {
        self.emit_prologue()?;
        self.line(format!("jmp {}", self.block_label(self.resources.entry)));
        for block_index in 0..self.resources.blocks.len() {
            let block = self.resources.blocks[block_index].clone();
            self.label(self.block_label(block.id));
            let mut pending_moves = BTreeSet::new();
            for (instruction_index, instruction) in block.instructions.iter().enumerate() {
                self.emit_instruction(
                    instruction,
                    &block.terminator,
                    &mut pending_moves,
                    block.id,
                    instruction_index,
                )?;
            }
            self.emit_terminator(block.id, &block.terminator, &mut pending_moves)?;
        }
        let return_label = format!(".Lvega_{}_return", self.function_index);
        self.label(return_label);
        self.line("leave");
        self.line("ret");
        let name = self.symbols[&self.resources.name].clone();
        Ok(format!(
            "\n.globl {name}\n.type {name}, @function\n{name}:\n{} .size {name}, .-{name}\n",
            self.body
        ))
    }

    fn emit_prologue(&mut self) -> Result<(), String> {
        self.line("pushq %rbp");
        self.line("movq %rsp, %rbp");
        if self.frame.frame_bytes > 0 {
            self.line(format!("subq ${}, %rsp", self.frame.frame_bytes));
        }
        for (index, (_, local_type, parameter)) in self.resources.locals.iter().enumerate() {
            if *local_type == Type::String {
                let width = if *parameter == Some(ParamMode::Read) {
                    2
                } else {
                    STRING_WORDS
                };
                let base = self.frame.locals[index];
                for field_index in 0..width {
                    self.line(format!("movq $0, {}", field(base, field_index)));
                }
            } else if is_supported_map_type(local_type)
                || is_supported_list_type(local_type)
                || is_supported_option_type(local_type)
                || is_supported_struct_type(local_type, self.drop_plans)
                || is_supported_result_type(local_type, self.drop_plans)
            {
                let base = self.frame.locals[index];
                for field_index in 0..frame_width(local_type, *parameter, self.drop_plans) {
                    self.line(format!("movq $0, {}", field(base, field_index)));
                }
            }
        }
        let for_index_slots = self.frame.for_indices.values().copied().collect::<Vec<_>>();
        for index_slot in for_index_slots {
            self.line(format!("movq $-1, {}", field(index_slot, 0)));
        }
        for expression in &self.resources.values {
            if expression.ty == Type::String {
                let base = self.frame.value(expression.id)?;
                for field_index in 0..STRING_WORDS {
                    self.line(format!("movq $0, {}", field(base, field_index)));
                }
            } else if is_supported_map_type(&expression.ty)
                || is_supported_list_type(&expression.ty)
                || is_supported_option_type(&expression.ty)
                || is_supported_struct_type(&expression.ty, self.drop_plans)
                || is_supported_result_type(&expression.ty, self.drop_plans)
            {
                let base = self.frame.value(expression.id)?;
                for field_index in 0..frame_width(&expression.ty, None, self.drop_plans) {
                    self.line(format!("movq $0, {}", field(base, field_index)));
                }
            }
        }
        let mut register = 0usize;
        if self.resources.return_type == Type::String {
            let return_slot = self
                .frame
                .string_return_pointer
                .ok_or_else(|| fail(self.function, "falta slot de retorno String"))?;
            self.line(format!("movq %rdi, {}", field(return_slot, 0)));
            register = 1;
        } else if is_supported_map_type(&self.resources.return_type) {
            let return_slot = self
                .frame
                .map_return_pointer
                .ok_or_else(|| fail(self.function, "falta slot de retorno Map"))?;
            self.line(format!("movq %rdi, {}", field(return_slot, 0)));
            register = 1;
        } else if is_supported_list_type(&self.resources.return_type) {
            let return_slot = self
                .frame
                .list_return_pointer
                .ok_or_else(|| fail(self.function, "falta slot de retorno List"))?;
            self.line(format!("movq %rdi, {}", field(return_slot, 0)));
            register = 1;
        } else if is_supported_option_type(&self.resources.return_type) {
            let return_slot = self
                .frame
                .option_return_pointer
                .ok_or_else(|| fail(self.function, "falta slot sret Option"))?;
            self.line(format!("movq %rdi, {}", field(return_slot, 0)));
            register = 1;
        } else if is_supported_struct_type(&self.resources.return_type, self.drop_plans) {
            let return_slot = self
                .frame
                .struct_return_pointer
                .ok_or_else(|| fail(self.function, "falta slot sret Struct"))?;
            self.line(format!("movq %rdi, {}", field(return_slot, 0)));
            register = 1;
        } else if is_supported_result_type(&self.resources.return_type, self.drop_plans) {
            let return_slot = self
                .frame
                .result_return_pointer
                .ok_or_else(|| fail(self.function, "falta slot sret Result"))?;
            self.line(format!("movq %rdi, {}", field(return_slot, 0)));
            register = 1;
        }
        for parameter in &self.resources.params {
            let local = self.local_type(parameter.local)?;
            let base = self.frame.local(parameter.local)?;
            if local.1 == Type::String {
                match parameter.mode {
                    ParamMode::Read => {
                        if register + 1 >= 6 {
                            return Err(fail(self.function, "ABI String excede seis registros"));
                        }
                        self.line(format!(
                            "movq {}, {}",
                            crate::asm_codegen::ARG_REGS[register],
                            field(base, STRING_PTR)
                        ));
                        self.line(format!(
                            "movq {}, {}",
                            crate::asm_codegen::ARG_REGS[register + 1],
                            field(base, STRING_LEN)
                        ));
                        register += 2;
                    }
                    ParamMode::Own => {
                        if register >= 6 {
                            return Err(fail(self.function, "ABI String excede seis registros"));
                        }
                        self.move_from_pointer(crate::asm_codegen::ARG_REGS[register], base, true);
                        register += 1;
                    }
                    ParamMode::Mut => {
                        return Err(fail(self.function, "parámetro String mut no soportado"))
                    }
                }
            } else if is_supported_map_type(&local.1) {
                if register >= 6 {
                    return Err(fail(self.function, "ABI Map excede seis registros"));
                }
                let source_register = crate::asm_codegen::ARG_REGS[register];
                match parameter.mode {
                    ParamMode::Read => {
                        self.copy_map_from_pointer(source_register, base);
                    }
                    ParamMode::Own => {
                        self.move_map_from_pointer(source_register, base);
                    }
                    ParamMode::Mut => {
                        return Err(fail(self.function, "parámetro Map mut no soportado"));
                    }
                }
                register += 1;
            } else if is_supported_list_type(&local.1) {
                if register >= 6 {
                    return Err(fail(self.function, "ABI List excede seis registros"));
                }
                let source_register = crate::asm_codegen::ARG_REGS[register];
                match parameter.mode {
                    ParamMode::Read => self.copy_list_from_pointer(source_register, base),
                    ParamMode::Own => self.move_list_from_pointer(source_register, base),
                    ParamMode::Mut => {
                        return Err(fail(self.function, "parámetro List mut no soportado"));
                    }
                }
                register += 1;
            } else if is_supported_struct_type(&local.1, self.drop_plans) {
                if register >= 6 {
                    return Err(fail(
                        self.function,
                        "parámetro Struct excede los registros ABI",
                    ));
                }
                if parameter.mode == ParamMode::Own {
                    let ty = local.1.clone();
                    self.move_aggregate_from_pointer(
                        crate::asm_codegen::ARG_REGS[register],
                        base,
                        &ty,
                    )?;
                } else if parameter.mode == ParamMode::Read {
                    let width = frame_width(&local.1, Some(ParamMode::Read), self.drop_plans);
                    for index in 0..width {
                        self.line(format!(
                            "movq {}({}), %rax",
                            index * 8,
                            crate::asm_codegen::ARG_REGS[register]
                        ));
                        self.line(format!("movq %rax, {}", field(base, index)));
                    }
                } else {
                    return Err(fail(self.function, "parámetro Struct mut no soportado"));
                }
                register += 1;
            } else if is_supported_result_type(&local.1, self.drop_plans) {
                if parameter.mode != ParamMode::Own || register >= 6 {
                    return Err(fail(
                        self.function,
                        "Result ASM requiere parámetro own y un registro ABI",
                    ));
                }
                let source_register = crate::asm_codegen::ARG_REGS[register];
                let width = frame_width(&local.1, None, self.drop_plans);
                self.line(format!("movq {}, %r10", source_register));
                self.line("testq %r10, %r10");
                self.line("je .Lvega_string_invalid_owner");
                for index in 0..width {
                    self.line(format!("movq {}(%r10), %rax", index * 8));
                    self.line(format!("movq %rax, {}", field(base, index)));
                    self.line(format!("movq $0, {}(%r10)", index * 8));
                }
                self.line("movq $2, (%r10)");
                register += 1;
            } else {
                if register >= 6 {
                    return Err(fail(self.function, "ABI scalar excede seis registros"));
                }
                self.line(format!(
                    "movq {}, {}",
                    crate::asm_codegen::ARG_REGS[register],
                    field(base, 0)
                ));
                register += 1;
            }
        }
        Ok(())
    }

    fn move_from_pointer(&mut self, source_register: &str, destination: isize, check: bool) {
        self.line(format!("movq {}, %r10", source_register));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        if check {
            self.line(format!("cmpq $1, {}(%r10)", STRING_ACTIVE * 8));
            self.line("jne .Lvega_string_invalid_owner");
        }
        for index in 0..STRING_WORDS {
            self.line(format!("movq {}(%r10), %rax", index * 8));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..STRING_WORDS {
            self.line(format!("movq $0, {}(%r10)", index * 8));
        }
    }

    fn move_record(&mut self, source: isize, destination: isize) {
        if source == destination {
            return;
        }
        self.line(format!("cmpq $1, {}", field(source, STRING_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..STRING_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..STRING_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    fn move_record_to_pointer(&mut self, source: isize, pointer_slot: isize) {
        self.line(format!("cmpq $1, {}", field(source, STRING_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        self.line(format!("movq {}, %r10", field(pointer_slot, 0)));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        for index in 0..STRING_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}(%r10)", index * 8));
        }
        for index in 0..STRING_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    fn emit_drop(&mut self, base: isize, block: u32, instruction: usize, conditional: bool) {
        let _ = (block, instruction);
        let done = self.fresh_label("drop_done");
        let active = self.fresh_label("drop_active");
        let skip_free = self.fresh_label("drop_clear");
        self.line(format!("cmpq $1, {}", field(base, STRING_ACTIVE)));
        self.line(format!("je {active}"));
        self.line(format!("cmpq $0, {}", field(base, STRING_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        if !conditional {
            self.line("jmp .Lvega_string_invalid_owner");
        }
        self.line(format!("jmp {done}"));
        self.label(active);
        self.line(format!("cmpq $0, {}", field(base, STRING_HEAP)));
        self.line(format!("je {skip_free}"));
        self.line(format!("cmpq $1, {}", field(base, STRING_HEAP)));
        self.line("jne .Lvega_string_invalid_owner");
        self.line(format!("movq {}, %rdi", field(base, STRING_PTR)));
        self.line("testq %rdi, %rdi");
        self.line("je .Lvega_string_invalid_owner");
        self.line("call free@PLT");
        self.label(skip_free);
        for index in 0..STRING_WORDS {
            self.line(format!("movq $0, {}", field(base, index)));
        }
        self.label(done);
    }

    fn emit_move_aggregate(
        &mut self,
        source: isize,
        destination: isize,
        ty: &Type,
    ) -> Result<(), String> {
        let width = frame_width(ty, None, self.drop_plans);
        if source == destination {
            return Ok(());
        }
        if width < STRUCT_HEADER_WORDS {
            return Err(fail(self.function, "Struct ASM sin header de ownership"));
        }
        self.line(format!("cmpq $1, {}", field(source, 3)));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..width {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..width {
            self.line(format!("movq $0, {}", field(source, index)));
        }
        Ok(())
    }

    fn move_aggregate_from_pointer(
        &mut self,
        source_register: &str,
        destination: isize,
        ty: &Type,
    ) -> Result<(), String> {
        let width = frame_width(ty, None, self.drop_plans);
        self.line(format!("movq {}, %r10", source_register));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        self.line(format!("cmpq $1, {}(%r10)", 3 * 8));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..width {
            self.line(format!("movq {}(%r10), %rax", index * 8));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..width {
            self.line(format!("movq $0, {}(%r10)", index * 8));
        }
        Ok(())
    }

    fn move_aggregate_to_pointer(
        &mut self,
        source: isize,
        pointer_slot: isize,
        ty: &Type,
    ) -> Result<(), String> {
        let width = frame_width(ty, None, self.drop_plans);
        self.line(format!("movq {}, %r10", field(pointer_slot, 0)));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        self.line(format!("cmpq $1, {}", field(source, 3)));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..width {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}(%r10)", index * 8));
        }
        for index in 0..width {
            self.line(format!("movq $0, {}", field(source, index)));
        }
        Ok(())
    }

    fn move_result_to_pointer(
        &mut self,
        source: isize,
        pointer_slot: isize,
        ty: &Type,
    ) -> Result<(), String> {
        if !is_supported_result_type(ty, self.drop_plans) {
            return Err(fail(
                self.function,
                "retorno Result carece de layout/Drop verificado",
            ));
        }
        let width = frame_width(ty, None, self.drop_plans);
        let valid = self.fresh_label("result_return_valid");
        self.line(format!("cmpq $0, {}", field(source, 0)));
        self.line(format!("je {valid}"));
        self.line(format!("cmpq $1, {}", field(source, 0)));
        self.line("jne .Lvega_string_invalid_owner");
        self.label(valid);
        self.line(format!("movq {}, %r10", field(pointer_slot, 0)));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        for index in 0..width {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}(%r10)", index * 8));
            self.line(format!("movq $0, {}", field(source, index)));
        }
        self.line(format!("movq $2, {}", field(source, 0)));
        Ok(())
    }

    fn emit_struct_drop_layout(
        &mut self,
        base: isize,
        layout: &LayoutType,
        block: u32,
        instruction: usize,
        conditional: bool,
    ) -> Result<(), String> {
        let crate::drop_glue::DropGlueBody::Struct { fields } =
            drop_body_for_layout(layout, self.drop_plans).ok_or_else(|| {
                fail(
                    self.function,
                    format!("Drop glue Struct no encontrado: {layout:?}"),
                )
            })?
        else {
            return Err(fail(
                self.function,
                format!("Drop glue no es Struct: {layout:?}"),
            ));
        };
        let done = self.fresh_label("struct_drop_done");
        let active = self.fresh_label("struct_drop_active");
        self.line(format!("cmpq $1, {}", field(base, 3)));
        self.line(format!("je {active}"));
        self.line(format!("cmpq $0, {}", field(base, 3)));
        self.line("jne .Lvega_string_invalid_owner");
        if !conditional {
            self.line("jmp .Lvega_string_invalid_owner");
        }
        self.line(format!("jmp {done}"));
        self.label(active);
        let mut offset = STRUCT_HEADER_WORDS;
        for (field_index, field_layout) in fields.iter().enumerate() {
            let field_base = base + (offset as isize) * 8;
            match &field_layout.ty {
                LayoutType::String => {
                    self.emit_drop(field_base, block, instruction + field_index + 1, true);
                }
                LayoutType::Named { .. }
                    if matches!(
                        drop_body_for_layout(&field_layout.ty, self.drop_plans),
                        Some(crate::drop_glue::DropGlueBody::Struct { .. })
                    ) =>
                {
                    self.emit_struct_drop_layout(
                        field_base,
                        &field_layout.ty,
                        block,
                        instruction + field_index + 1,
                        true,
                    )?;
                }
                LayoutType::Named { name, args } if name == "List" && args.len() == 1 => {
                    let field_ty = type_from_layout(&field_layout.ty)
                        .ok_or_else(|| fail(self.function, "campo List sin tipo ASM"))?;
                    let runtime = list_runtime_name(&field_ty)
                        .ok_or_else(|| fail(self.function, "List de campo sin runtime ASM"))?;
                    self.line(format!("leaq {}(%rbp), %rdi", field_base));
                    self.line(format!("call {runtime}_drop"));
                }
                LayoutType::Named { name, args } if name == "Map" && args.len() == 2 => {
                    let field_ty = type_from_layout(&field_layout.ty)
                        .ok_or_else(|| fail(self.function, "campo Map sin tipo ASM"))?;
                    let runtime = map_runtime_name(&field_ty)
                        .ok_or_else(|| fail(self.function, "Map de campo sin runtime ASM"))?;
                    self.line(format!("leaq {}(%rbp), %rdi", field_base));
                    self.line(format!("call {runtime}_drop"));
                }
                LayoutType::I64 | LayoutType::Bool => {}
                other => {
                    return Err(fail(
                        self.function,
                        format!("Drop de campo Struct ASM no soportado: {other:?}"),
                    ));
                }
            }
            offset =
                offset
                    .checked_add(layout_words(&field_layout.ty, self.drop_plans).ok_or_else(
                        || fail(self.function, "tamaño de campo Struct no verificado"),
                    )?)
                    .ok_or_else(|| fail(self.function, "overflow en layout Struct"))?;
        }
        let width = layout_words(layout, self.drop_plans)
            .ok_or_else(|| fail(self.function, "tamaño de Struct no verificado"))?;
        for index in 0..width {
            self.line(format!("movq $0, {}", field(base, index)));
        }
        self.label(done);
        Ok(())
    }

    fn emit_struct_constructor(
        &mut self,
        value: ValueId,
        ty: &Type,
        arguments: &[ValueId],
        owner_slot: Option<LocalId>,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let layout = layout_type(ty).ok_or_else(|| fail(self.function, "Struct sin layout"))?;
        let fields = struct_fields_for_type(ty, self.drop_plans).ok_or_else(|| {
            fail(
                self.function,
                format!("Struct sin Drop/layout verificado: {ty:?}"),
            )
        })?;
        if fields.len() != arguments.len() {
            return Err(fail(
                self.function,
                "aridad ConstructStruct no coincide con layout",
            ));
        }
        if let Some(slot) = owner_slot {
            self.value_slots.insert(value, slot);
        }
        let destination = self.value_storage(value)?;
        let owner = self.owner_for(value)?;
        for index in 0..STRUCT_HEADER_WORDS {
            self.line(format!("movq $0, {}", field(destination, index)));
        }
        self.line(format!(
            "movq ${}, {}",
            owner.function,
            field(destination, 0)
        ));
        self.line(format!("movq ${}, {}", owner.index, field(destination, 1)));
        self.line(format!(
            "movq ${}, {}",
            owner_kind(owner.kind),
            field(destination, 2)
        ));
        self.line(format!("movq $1, {}", field(destination, 3)));

        let mut offset = STRUCT_HEADER_WORDS;
        for (field_layout, argument) in fields.iter().zip(arguments) {
            let actual = self.expression(*argument)?.ty.clone();
            let field_base = destination + (offset as isize) * 8;
            let expected_layout = layout_type(&actual)
                .ok_or_else(|| fail(self.function, "tipo de campo sin representación ASM"))?;
            if expected_layout != field_layout.ty {
                return Err(fail(
                    self.function,
                    format!(
                        "ConstructStruct field '{}' no coincide con tipo concreto",
                        field_layout.name
                    ),
                ));
            }
            if actual == Type::String {
                self.emit_owned_expression(*argument, pending_moves)?;
                self.move_record(self.value_storage(*argument)?, field_base);
            } else if is_supported_list_type(&actual) {
                self.emit_owned_expression(*argument, pending_moves)?;
                self.move_list_record(self.value_storage(*argument)?, field_base);
            } else if is_supported_map_type(&actual) {
                self.emit_owned_expression(*argument, pending_moves)?;
                self.move_map_record(self.value_storage(*argument)?, field_base);
            } else if is_supported_struct_type(&actual, self.drop_plans) {
                self.emit_owned_expression(*argument, pending_moves)?;
                self.emit_move_aggregate(self.value_storage(*argument)?, field_base, &actual)?;
            } else if matches!(actual, Type::I64 | Type::Bool) {
                self.emit_expression(*argument, pending_moves)?;
                self.line(format!(
                    "movq {}, %rax",
                    field(self.value_storage(*argument)?, 0)
                ));
                self.line(format!("movq %rax, {}", field(field_base, 0)));
            } else {
                return Err(fail(
                    self.function,
                    format!("campo Struct ASM no soportado: {actual:?}"),
                ));
            }
            offset += layout_words(&field_layout.ty, self.drop_plans)
                .ok_or_else(|| fail(self.function, "tamaño de campo Struct no verificado"))?;
        }
        let _ = layout;
        self.emitted.insert(value);
        Ok(())
    }

    fn emit_construct_result(
        &mut self,
        value: ValueId,
        variant: &str,
        payload: ValueId,
        owner_slot: Option<LocalId>,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let result_ty = self.expression(value)?.ty.clone();
        let (ok_ty, err_ty) = result_types(&result_ty)
            .filter(|_| is_supported_result_type(&result_ty, self.drop_plans))
            .ok_or_else(|| {
                fail(
                    self.function,
                    format!("ConstructResult no soportado: {result_ty:?}"),
                )
            })?;
        let payload_ty = match variant {
            "Ok" => ok_ty,
            "Err" => err_ty,
            _ => {
                return Err(fail(
                    self.function,
                    format!("variante Result desconocida: {variant}"),
                ))
            }
        };
        if self.expression(payload)?.ty != *payload_ty {
            return Err(fail(
                self.function,
                "payload ConstructResult no coincide con tipo verificado",
            ));
        }
        if payload_ty.is_resource() {
            self.emit_owned_expression(payload, pending_moves)?;
        } else if *payload_ty != Type::Unit {
            self.emit_expression(payload, pending_moves)?;
        }
        if let Some(slot) = owner_slot {
            self.value_slots.insert(value, slot);
        }
        let destination = self.value_storage(value)?;
        for index in 0..frame_width(&result_ty, None, self.drop_plans) {
            self.line(format!("movq $0, {}", field(destination, index)));
        }
        self.line(format!(
            "movq ${}, {}",
            i32::from(variant == "Ok"),
            field(destination, 0)
        ));
        if *payload_ty != Type::Unit {
            let source = self.value_storage(payload)?;
            let width = result_payload_words(payload_ty, self.drop_plans)
                .ok_or_else(|| fail(self.function, "payload Result sin layout"))?;
            for index in 0..width {
                self.line(format!("movq {}, %rax", field(source, index)));
                self.line(format!("movq %rax, {}", field(destination + 8, index)));
                if payload_ty.is_resource() {
                    self.line(format!("movq $0, {}", field(source, index)));
                }
            }
        }
        self.emitted.insert(value);
        Ok(())
    }

    fn move_map_record(&mut self, source: isize, destination: isize) {
        if source == destination {
            return;
        }
        self.line(format!("cmpq $1, {}", field(source, MAP_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    fn copy_map_from_pointer(&mut self, source_register: &str, destination: isize) {
        self.line(format!("movq {}, %r10", source_register));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        self.line(format!("cmpq $1, {}(%r10)", MAP_I64_ACTIVE * 8));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq {}(%r10), %rax", index * 8));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
    }

    fn move_map_from_pointer(&mut self, source_register: &str, destination: isize) {
        self.copy_map_from_pointer(source_register, destination);
        self.line(format!("movq {}, %r10", source_register));
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq $0, {}(%r10)", index * 8));
        }
    }

    fn move_map_record_to_pointer(&mut self, source: isize, pointer_slot: isize) {
        self.line(format!("cmpq $1, {}", field(source, MAP_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        self.line(format!("movq {}, %r10", field(pointer_slot, 0)));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}(%r10)", index * 8));
        }
        for index in 0..MAP_I64_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    fn move_list_record(&mut self, source: isize, destination: isize) {
        if source == destination {
            return;
        }
        self.line(format!("cmpq $1, {}", field(source, LIST_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    fn copy_list_from_pointer(&mut self, source_register: &str, destination: isize) {
        self.line(format!("movq {}, %r10", source_register));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        self.line(format!("cmpq $1, {}(%r10)", LIST_I64_ACTIVE * 8));
        self.line("jne .Lvega_string_invalid_owner");
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq {}(%r10), %rax", index * 8));
            self.line(format!("movq %rax, {}", field(destination, index)));
        }
    }

    fn move_list_from_pointer(&mut self, source_register: &str, destination: isize) {
        self.copy_list_from_pointer(source_register, destination);
        self.line(format!("movq {}, %r10", source_register));
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq $0, {}(%r10)", index * 8));
        }
    }

    fn move_list_record_to_pointer(&mut self, source: isize, pointer_slot: isize) {
        self.line(format!("cmpq $1, {}", field(source, LIST_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        self.line(format!("movq {}, %r10", field(pointer_slot, 0)));
        self.line("testq %r10, %r10");
        self.line("je .Lvega_string_invalid_owner");
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq {}, %rax", field(source, index)));
            self.line(format!("movq %rax, {}(%r10)", index * 8));
        }
        for index in 0..LIST_I64_WORDS {
            self.line(format!("movq $0, {}", field(source, index)));
        }
    }

    fn emit_map_drop(
        &mut self,
        base: isize,
        ty: &Type,
        block: u32,
        instruction: usize,
        conditional: bool,
    ) {
        let done = format!(
            ".Lvega_{}_map_drop_{}_{}_done",
            self.function_index, block, instruction
        );
        let runtime = map_runtime_name(ty).expect("supported Map runtime");
        let active = format!(
            ".Lvega_{}_map_drop_{}_{}_active",
            self.function_index, block, instruction
        );
        self.line(format!("cmpq $1, {}", field(base, MAP_I64_ACTIVE)));
        self.line(format!("je {active}"));
        self.line(format!("cmpq $0, {}", field(base, MAP_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        if !conditional {
            self.line("jmp .Lvega_string_invalid_owner");
        }
        self.line(format!("jmp {done}"));
        self.label(active);
        self.line(format!("leaq {}(%rbp), %rdi", base));
        self.line(format!("call {runtime}_drop"));
        self.label(done);
    }

    fn emit_list_drop(
        &mut self,
        base: isize,
        ty: &Type,
        block: u32,
        instruction: usize,
        conditional: bool,
    ) {
        let done = format!(
            ".Lvega_{}_list_drop_{}_{}_done",
            self.function_index, block, instruction
        );
        let runtime = list_runtime_name(ty).expect("supported List runtime");
        let active = format!(
            ".Lvega_{}_list_drop_{}_{}_active",
            self.function_index, block, instruction
        );
        self.line(format!("cmpq $1, {}", field(base, LIST_I64_ACTIVE)));
        self.line(format!("je {active}"));
        self.line(format!("cmpq $0, {}", field(base, LIST_I64_ACTIVE)));
        self.line("jne .Lvega_string_invalid_owner");
        if !conditional {
            self.line("jmp .Lvega_string_invalid_owner");
        }
        self.line(format!("jmp {done}"));
        self.label(active);
        self.line(format!("leaq {}(%rbp), %rdi", base));
        self.line(format!("call {runtime}_drop"));
        self.label(done);
    }

    fn emit_option_drop(
        &mut self,
        base: isize,
        ty: &Type,
        block: u32,
        instruction: usize,
        conditional: bool,
    ) -> Result<(), String> {
        let payload = option_payload_type(ty)
            .filter(|_| is_supported_option_type(ty))
            .ok_or_else(|| fail(self.function, format!("Option sin Drop ASM: {ty:?}")))?;
        let done = format!(
            ".Lvega_{}_option_drop_{}_{}_done",
            self.function_index, block, instruction
        );
        let present = format!(
            ".Lvega_{}_option_drop_{}_{}_present",
            self.function_index, block, instruction
        );
        self.line(format!("cmpq $0, {}", field(base, 0)));
        self.line(format!("je {done}"));
        self.line(format!("cmpq $1, {}", field(base, 0)));
        self.line(format!("je {present}"));
        self.line("jmp .Lvega_string_invalid_owner");
        self.label(present);
        let payload_base = base + 8;
        if *payload == Type::String {
            self.emit_drop(payload_base, block, instruction, true);
        } else if is_supported_map_type(payload) {
            self.emit_map_drop(payload_base, payload, block, instruction, true);
        } else if is_supported_list_type(payload) {
            self.emit_list_drop(payload_base, payload, block, instruction, true);
        } else if !matches!(payload, Type::I64 | Type::Bool) {
            return Err(fail(
                self.function,
                format!("Drop de Option no soportado: {ty:?}"),
            ));
        }
        for index in 0..frame_width(ty, None, self.drop_plans) {
            self.line(format!("movq $0, {}", field(base, index)));
        }
        self.label(done);
        if !conditional {
            self.line(format!("cmpq $0, {}", field(base, 0)));
            self.line("jne .Lvega_string_invalid_owner");
        }
        Ok(())
    }

    fn emit_result_drop(
        &mut self,
        base: isize,
        ty: &Type,
        block: u32,
        instruction: usize,
        conditional: bool,
    ) -> Result<(), String> {
        let (ok_type, error_type) = result_types(ty)
            .filter(|_| is_supported_result_type(ty, self.drop_plans))
            .ok_or_else(|| fail(self.function, format!("Result sin Drop ASM: {ty:?}")))?;
        let inactive = self.fresh_label("result_drop_inactive");
        let ok = self.fresh_label("result_drop_ok");
        let done = self.fresh_label("result_drop_done");
        self.line(format!("cmpq $2, {}", field(base, 0)));
        self.line(format!("je {inactive}"));
        self.line(format!("cmpq $1, {}", field(base, 0)));
        self.line(format!("je {ok}"));
        self.line(format!("cmpq $0, {}", field(base, 0)));
        self.line(format!("jne {}", ".Lvega_string_invalid_owner"));
        self.emit_result_payload_drop(base + 8, error_type, block, instruction)?;
        self.line(format!("jmp {done}"));
        self.label(ok);
        self.emit_result_payload_drop(base + 8, ok_type, block, instruction)?;
        self.line(format!("jmp {done}"));
        self.label(inactive);
        if !conditional {
            self.line("jmp .Lvega_string_invalid_owner");
        } else {
            self.line(format!("jmp {done}"));
        }
        self.label(done);
        for index in 0..frame_width(ty, None, self.drop_plans) {
            self.line(format!("movq $0, {}", field(base, index)));
        }
        Ok(())
    }

    fn emit_result_payload_drop(
        &mut self,
        base: isize,
        payload: &Type,
        block: u32,
        instruction: usize,
    ) -> Result<(), String> {
        if payload == &Type::Unit || matches!(payload, Type::I64 | Type::Bool) {
            return Ok(());
        }
        if payload == &Type::String || is_error_type(payload) {
            self.emit_drop(base, block, instruction, true);
        } else if is_supported_map_type(payload) {
            self.emit_map_drop(base, payload, block, instruction, true);
        } else if is_supported_list_type(payload) {
            self.emit_list_drop(base, payload, block, instruction, true);
        } else if is_supported_option_type(payload) {
            self.emit_option_drop(base, payload, block, instruction, true)?;
        } else if is_supported_result_type(payload, self.drop_plans) {
            self.emit_result_drop(base, payload, block, instruction, true)?;
        } else if is_supported_struct_type(payload, self.drop_plans) {
            let layout = layout_type(payload)
                .ok_or_else(|| fail(self.function, "payload Struct de Result sin layout"))?;
            self.emit_struct_drop_layout(base, &layout, block, instruction, true)?;
        } else {
            return Err(fail(
                self.function,
                format!("payload Result sin Drop ASM: {payload:?}"),
            ));
        }
        Ok(())
    }

    fn returns_from_local(&self, value: ValueId, local: LocalId) -> bool {
        if self.value_slots.get(&value) == Some(&local) {
            return true;
        }
        self.expression(value).is_ok_and(|expression| {
            matches!(expression.kind, crate::resource_ir::ResourceValueOperation::Local(source) if source == local)
        })
    }

    fn emit_instruction(
        &mut self,
        instruction: &ResourceInstruction,
        terminator: &OwnershipTerminator,
        pending_moves: &mut BTreeSet<LocalId>,
        block: u32,
        instruction_index: usize,
    ) -> Result<(), String> {
        match instruction {
            ResourceInstruction::AllocateString {
                allocation,
                value,
                owner_slot,
                owner,
                byte_len,
                ..
            } => {
                let literal = self
                    .literals
                    .get(allocation)
                    .ok_or_else(|| fail(self.function, "literal String sin datos"))?;
                let destination = if let Some(local) = owner_slot {
                    self.frame.local(*local)?
                } else {
                    self.value_storage(*value)?
                };
                self.line(format!("leaq {}(%rip), %rax", literal.label));
                self.line(format!("movq %rax, {}", field(destination, STRING_PTR)));
                self.line(format!(
                    "movq ${}, {}",
                    byte_len,
                    field(destination, STRING_LEN)
                ));
                self.line(format!("movq $0, {}", field(destination, STRING_HEAP)));
                self.line(format!(
                    "movq ${}, {}",
                    owner.function,
                    field(destination, STRING_OWNER_FUNCTION)
                ));
                self.line(format!(
                    "movq ${}, {}",
                    owner.index,
                    field(destination, STRING_OWNER_INDEX)
                ));
                self.line(format!(
                    "movq ${}, {}",
                    owner_kind(owner.kind),
                    field(destination, STRING_OWNER_KIND)
                ));
                self.line(format!("movq $1, {}", field(destination, STRING_ACTIVE)));
                self.allocated_literals.insert(*value);
            }
            ResourceInstruction::Allocate {
                value,
                owner_slot,
                kind: crate::resource_ir::ContainerKind::Map,
                capacity,
                ..
            } => {
                let map_type = self.expression(*value)?.ty.clone();
                if !is_supported_map_type(&map_type) {
                    return Err(fail(
                        self.function,
                        format!("Allocate Map ASM no soportado: {map_type:?}"),
                    ));
                }
                let owner = self.owner_for(*value)?;
                let destination = owner_slot
                    .map(|local| self.frame.local(local))
                    .transpose()?
                    .unwrap_or(self.value_storage(*value)?);
                self.line(format!("leaq {}(%rbp), %rdi", destination));
                self.line(format!("movq ${capacity}, %rsi"));
                self.line(format!("movq ${}, %rdx", owner.function));
                self.line(format!("movq ${}, %rcx", owner.index));
                self.line(format!("movq ${}, %r8", owner_kind(owner.kind)));
                let runtime = map_runtime_name(&map_type).expect("supported Map runtime");
                self.line(format!("call {runtime}_init"));
                self.allocated_maps.insert(*value);
            }
            ResourceInstruction::Allocate {
                kind: crate::resource_ir::ContainerKind::List,
                value,
                owner_slot,
                capacity,
                ..
            } => {
                let list_type = self.expression(*value)?.ty.clone();
                if !is_supported_list_type(&list_type) {
                    return Err(fail(
                        self.function,
                        format!("Allocate List ASM no soportado: {list_type:?}"),
                    ));
                }
                let owner = self.owner_for(*value)?;
                let destination = owner_slot
                    .map(|local| self.frame.local(local))
                    .transpose()?
                    .unwrap_or(self.value_storage(*value)?);
                let runtime = list_runtime_name(&list_type).expect("supported List runtime");
                self.line(format!("leaq {}(%rbp), %rdi", destination));
                self.line(format!("movq ${capacity}, %rsi"));
                self.line(format!("movq ${}, %rdx", owner.function));
                self.line(format!("movq ${}, %rcx", owner.index));
                self.line(format!("movq ${}, %r8", owner_kind(owner.kind)));
                self.line(format!("call {runtime}_init"));
                self.allocated_lists.insert(*value);
            }
            ResourceInstruction::ConstructStruct {
                value,
                arguments,
                owner_slot,
                ..
            } => {
                let ty = self.expression(*value)?.ty.clone();
                if !is_supported_struct_type(&ty, self.drop_plans) {
                    return Err(fail(
                        self.function,
                        format!("ConstructStruct ASM no soportado: {ty:?}"),
                    ));
                }
                self.emit_struct_constructor(*value, &ty, arguments, *owner_slot, pending_moves)?;
            }
            ResourceInstruction::ConstructResult {
                value,
                variant,
                payload,
                owner_slot,
            } => {
                self.emit_construct_result(*value, variant, *payload, *owner_slot, pending_moves)?
            }
            ResourceInstruction::MapInsert {
                container,
                key,
                value,
                key_id,
                value_id,
            } => {
                self.emit_map_insert(*container, *key, *value, *key_id, *value_id, pending_moves)?
            }
            ResourceInstruction::MapRead {
                call,
                container,
                operation,
                arguments,
            } => self.emit_map_read(*call, *container, *operation, arguments)?,
            ResourceInstruction::ListRead {
                call,
                container,
                operation,
                arguments,
                signature,
            } => self.emit_list_read(*call, *container, *operation, arguments, signature)?,
            ResourceInstruction::ListClone {
                call,
                source,
                owner_slot,
            } => self.emit_list_clone(*call, *source, *owner_slot)?,
            ResourceInstruction::MapClone { .. } => {
                return Err(fail(self.function, "MapClone no tiene lowering ASM"));
            }
            ResourceInstruction::MapMutate {
                call,
                container,
                operation,
                arguments,
                inserted_key_id,
                inserted_value_id,
            } => self.emit_map_mutate(
                *call,
                *container,
                *operation,
                arguments,
                (*inserted_key_id, *inserted_value_id),
                pending_moves,
            )?,
            ResourceInstruction::ListMutate {
                call,
                container,
                operation,
                arguments,
                inserted_id,
            } => self.emit_list_mutate(
                *call,
                *container,
                *operation,
                arguments,
                *inserted_id,
                pending_moves,
            )?,
            ResourceInstruction::ListInsert {
                container,
                element,
                id,
            } => self.emit_list_insert(*container, *element, *id, pending_moves)?,
            ResourceInstruction::MoveOwner { place } => {
                let ty = &self.local_type(place.local)?.1;
                let projected_struct_field = !place.projections.is_empty()
                    && (is_supported_struct_type(ty, self.drop_plans)
                        || is_supported_result_type(ty, self.drop_plans))
                    && self
                        .local_place_location(place.local, &place.projections)
                        .is_ok();
                if (!place.projections.is_empty() && !projected_struct_field)
                    || (place.projections.is_empty()
                        && ty != &Type::String
                        && !is_error_type(ty)
                        && !is_supported_map_type(ty)
                        && !is_supported_list_type(ty)
                        && !is_supported_option_type(ty)
                        && !is_supported_result_type(ty, self.drop_plans)
                        && !is_supported_struct_type(ty, self.drop_plans))
                {
                    return Err(fail(
                        self.function,
                        "MoveOwner ASM no tiene layout para esta raíz o proyección",
                    ));
                }
                if self.local_type(place.local)?.2 == Some(ParamMode::Read) {
                    return Err(fail(self.function, "no se puede mover un parámetro read"));
                }
                if place.projections.is_empty() {
                    pending_moves.insert(place.local);
                }
            }
            ResourceInstruction::DropOwner {
                place,
                ty,
                conditional,
            } => {
                let (field_offset, field_ty) = if place.projections.is_empty() {
                    (0, ty.clone())
                } else {
                    self.local_place_location(place.local, &place.projections)?
                };
                let projected_struct_field = !place.projections.is_empty();
                if (projected_struct_field && field_ty != *ty)
                    || (place.projections.is_empty()
                        && *ty != Type::String
                        && !is_error_type(ty)
                        && !is_supported_map_type(ty)
                        && !is_supported_list_type(ty)
                        && !is_supported_option_type(ty)
                        && !is_supported_result_type(ty, self.drop_plans)
                        && !is_supported_struct_type(ty, self.drop_plans))
                {
                    return Err(fail(
                        self.function,
                        "DropOwner ASM no tiene layout para esta raíz o proyección",
                    ));
                }
                if matches!(terminator, OwnershipTerminator::Return(Some(value)) if self.returns_from_local(*value, place.local))
                    || matches!(terminator, OwnershipTerminator::Propagate { operand, .. } if self.returns_from_local(*operand, place.local))
                {
                    return Ok(());
                }
                let base = self.frame.local(place.local)? + field_offset;
                if *ty == Type::String || is_error_type(ty) {
                    self.emit_drop(base, block, instruction_index, *conditional);
                } else if is_supported_map_type(ty) {
                    self.emit_map_drop(base, ty, block, instruction_index, *conditional);
                } else if is_supported_list_type(ty) {
                    self.emit_list_drop(base, ty, block, instruction_index, *conditional);
                } else if is_supported_struct_type(ty, self.drop_plans) {
                    let layout = layout_type(ty)
                        .ok_or_else(|| fail(self.function, "Struct Drop sin layout"))?;
                    self.emit_struct_drop_layout(
                        base,
                        &layout,
                        block,
                        instruction_index,
                        *conditional,
                    )?;
                } else if is_supported_result_type(ty, self.drop_plans) {
                    self.emit_result_drop(base, ty, block, instruction_index, *conditional)?;
                } else {
                    self.emit_option_drop(base, ty, block, instruction_index, *conditional)?;
                }
            }
            ResourceInstruction::AssignOwner {
                local,
                value,
                replaces_owner,
            } => {
                let local_ty = self.local_type(*local)?.1.clone();
                let value_ty = &self.expression(*value)?.ty;
                if &local_ty != value_ty
                    || self.local_type(*local)?.2 == Some(ParamMode::Read)
                    || (!local_ty.is_resource()
                        && !matches!(&local_ty, Type::I64 | Type::Bool)
                        && !is_supported_option_type(&local_ty))
                    || (local_ty.is_resource()
                        && local_ty != Type::String
                        && !is_error_type(&local_ty)
                        && !is_supported_map_type(&local_ty)
                        && !is_supported_list_type(&local_ty)
                        && !is_supported_option_type(&local_ty)
                        && !is_supported_result_type(&local_ty, self.drop_plans)
                        && !is_supported_struct_type(&local_ty, self.drop_plans))
                {
                    return Err(fail(
                        self.function,
                        format!(
                            "AssignOwner no soportado o incompatible, obtuvo local {local_ty:?} y valor {value_ty:?}"
                        ),
                    ));
                }
                if !local_ty.is_resource() {
                    self.emit_expression(*value, pending_moves)?;
                    for index in 0..frame_width(&local_ty, None, self.drop_plans) {
                        self.line(format!(
                            "movq {}, %rax",
                            field(self.value_storage(*value)?, index)
                        ));
                        self.line(format!(
                            "movq %rax, {}",
                            field(self.frame.local(*local)?, index)
                        ));
                    }
                    return Ok(());
                }
                if is_supported_map_type(&local_ty) {
                    let destination = self.frame.local(*local)?;
                    let source = self.map_storage(*value)?;
                    if source == destination {
                        return Ok(());
                    }
                    self.emit_owned_expression(*value, pending_moves)?;
                    if *replaces_owner {
                        self.emit_map_drop(destination, &local_ty, block, instruction_index, true);
                    } else {
                        self.line(format!("cmpq $0, {}", field(destination, MAP_I64_ACTIVE)));
                        self.line("jne .Lvega_string_invalid_owner");
                    }
                    self.move_map_record(source, destination);
                    return Ok(());
                }
                if is_supported_list_type(&local_ty) {
                    let destination = self.frame.local(*local)?;
                    let source = self.list_storage(*value)?;
                    if source == destination {
                        return Ok(());
                    }
                    self.emit_owned_expression(*value, pending_moves)?;
                    if *replaces_owner {
                        self.emit_list_drop(destination, &local_ty, block, instruction_index, true);
                    } else {
                        self.line(format!("cmpq $0, {}", field(destination, LIST_I64_ACTIVE)));
                        self.line("jne .Lvega_string_invalid_owner");
                    }
                    self.move_list_record(source, destination);
                    return Ok(());
                }
                if is_supported_option_type(&local_ty) {
                    let destination = self.frame.local(*local)?;
                    let source = self.value_storage(*value)?;
                    if source == destination {
                        return Ok(());
                    }
                    self.emit_owned_expression(*value, pending_moves)?;
                    if *replaces_owner {
                        self.emit_option_drop(
                            destination,
                            &local_ty,
                            block,
                            instruction_index,
                            true,
                        )?;
                    }
                    for index in 0..frame_width(&local_ty, None, self.drop_plans) {
                        self.line(format!("movq {}, %rax", field(source, index)));
                        self.line(format!("movq %rax, {}", field(destination, index)));
                        self.line(format!("movq $0, {}", field(source, index)));
                    }
                    return Ok(());
                }
                if is_supported_result_type(&local_ty, self.drop_plans) {
                    let destination = self.frame.local(*local)?;
                    let source = self.value_storage(*value)?;
                    self.emit_owned_expression(*value, pending_moves)?;
                    if *replaces_owner {
                        self.emit_result_drop(
                            destination,
                            &local_ty,
                            block,
                            instruction_index,
                            true,
                        )?;
                    }
                    let width = frame_width(&local_ty, None, self.drop_plans);
                    for index in 0..width {
                        self.line(format!("movq {}, %rax", field(source, index)));
                        self.line(format!("movq %rax, {}", field(destination, index)));
                        self.line(format!("movq $0, {}", field(source, index)));
                    }
                    self.line(format!("movq $2, {}", field(source, 0)));
                    return Ok(());
                }
                if is_supported_struct_type(&local_ty, self.drop_plans) {
                    let destination = self.frame.local(*local)?;
                    let source = self.value_storage(*value)?;
                    self.emit_owned_expression(*value, pending_moves)?;
                    if *replaces_owner {
                        let layout = layout_type(&local_ty)
                            .ok_or_else(|| fail(self.function, "Struct assignment sin layout"))?;
                        self.emit_struct_drop_layout(
                            destination,
                            &layout,
                            block,
                            instruction_index,
                            true,
                        )?;
                    }
                    self.emit_move_aggregate(source, destination, &local_ty)?;
                    return Ok(());
                }
                self.emit_owned_expression(*value, pending_moves)?;
                let destination = self.frame.local(*local)?;
                if *replaces_owner {
                    self.emit_drop(destination, block, instruction_index, true);
                } else {
                    self.line(format!("cmpq $0, {}", field(destination, STRING_ACTIVE)));
                    self.line("jne .Lvega_string_invalid_owner");
                }
                let source = self.value_storage(*value)?;
                self.move_record(source, destination);
            }
            ResourceInstruction::AssignLocal { local, value } => {
                let local_ty = self.local_type(*local)?.1.clone();
                if (!matches!(local_ty, Type::I64 | Type::Bool)
                    && !is_supported_option_type(&local_ty))
                    || self.expression(*value)?.ty != local_ty
                {
                    return Err(fail(
                        self.function,
                        "AssignLocal solo admite Int, Bool y Option[Int]",
                    ));
                }
                self.emit_expression(*value, pending_moves)?;
                let width = frame_width(&local_ty, None, self.drop_plans);
                for index in 0..width {
                    self.line(format!(
                        "movq {}, %rax",
                        field(self.value_storage(*value)?, index)
                    ));
                    self.line(format!(
                        "movq %rax, {}",
                        field(self.frame.local(*local)?, index)
                    ));
                }
            }
            ResourceInstruction::AssignPlace { target, value } => {
                let target_expression = self.expression(*target)?.clone();
                if let crate::resource_ir::ResourceValueOperation::Index { base, index } =
                    target_expression.kind
                {
                    let list_type = self.expression(base)?.ty.clone();
                    let value_type = self.expression(*value)?.ty.clone();
                    if !is_list_i64(&list_type)
                        || target_expression.ty != Type::I64
                        || value_type != Type::I64
                    {
                        return Err(fail(
                            self.function,
                            "AssignPlace indexado ASM solo admite List[Int] con valor Int",
                        ));
                    }
                    self.emit_expression(index, pending_moves)?;
                    self.emit_expression(*value, pending_moves)?;
                    let list = self.list_storage(base)?;
                    let index_slot = self.value_storage(index)?;
                    self.line(format!("cmpq $1, {}", field(list, LIST_I64_ACTIVE)));
                    self.line("jne .Lvega_string_invalid_owner");
                    self.line(format!("movq {}, %rcx", field(index_slot, 0)));
                    self.line("testq %rcx, %rcx");
                    self.line("js .Lvega_string_invalid_owner");
                    self.line(format!("cmpq {}, %rcx", field(list, LIST_I64_LEN)));
                    self.line("jae .Lvega_string_invalid_owner");
                    self.line(format!("movq {}, %rax", field(list, LIST_I64_LEN)));
                    self.line("testq %rax, %rax");
                    self.line("js .Lvega_string_invalid_owner");
                    self.line(format!("cmpq {}, %rax", field(list, LIST_I64_CAP)));
                    self.line("ja .Lvega_string_invalid_owner");
                    self.line(format!("movq {}, %r10", field(list, 0)));
                    self.line("testq %r10, %r10");
                    self.line("je .Lvega_string_invalid_owner");
                    self.line(format!(
                        "movq {}, %rax",
                        field(self.value_storage(*value)?, 0)
                    ));
                    self.line("movq %rax, (%r10,%rcx,8)");
                    self.emitted.insert(*target);
                    return Ok(());
                }
                let crate::resource_ir::ResourceValueOperation::Field { .. } =
                    target_expression.kind
                else {
                    return Err(fail(
                        self.function,
                        "AssignPlace ASM requiere un campo Struct",
                    ));
                };
                let (local, offset, target_ty) = self.local_field_location(*target)?;
                let value_ty = self.expression(*value)?.ty.clone();
                if target_ty != value_ty {
                    return Err(fail(
                        self.function,
                        "AssignPlace cambia el tipo concreto del campo",
                    ));
                }
                let destination = self.frame.local(local)? + offset;
                if value_ty == Type::String {
                    self.emit_owned_expression(*value, pending_moves)?;
                    self.move_record(self.value_storage(*value)?, destination);
                } else if is_supported_struct_type(&value_ty, self.drop_plans) {
                    self.emit_owned_expression(*value, pending_moves)?;
                    self.emit_move_aggregate(self.value_storage(*value)?, destination, &value_ty)?;
                } else if matches!(value_ty, Type::I64 | Type::Bool) {
                    self.emit_expression(*value, pending_moves)?;
                    self.line(format!(
                        "movq {}, %rax",
                        field(self.value_storage(*value)?, 0)
                    ));
                    self.line(format!("movq %rax, {}", field(destination, 0)));
                } else {
                    return Err(fail(
                        self.function,
                        format!("AssignPlace Struct ASM no soportado: {value_ty:?}"),
                    ));
                }
            }
            ResourceInstruction::AssumeVariant { place, variant } => {
                let owner_ty = &self.local_type(place.local)?.1;
                let (ok_ty, error_ty) = result_types(owner_ty)
                    .filter(|_| is_supported_result_type(owner_ty, self.drop_plans))
                    .ok_or_else(|| fail(self.function, "AssumeVariant ASM requiere Result"))?;
                if !place.projections.is_empty() {
                    return Err(fail(self.function, "AssumeVariant solo admite Result raíz"));
                }
                let expected = match variant.as_str() {
                    "Ok" => {
                        let _ = ok_ty;
                        1
                    }
                    "Err" => {
                        let _ = error_ty;
                        0
                    }
                    _ => return Err(fail(self.function, "variante Result desconocida")),
                };
                let source = self.frame.local(place.local)?;
                self.line(format!("cmpq ${expected}, {}", field(source, 0)));
                self.line("jne .Lvega_string_invalid_owner");
            }
            ResourceInstruction::BindPattern { source, local } => {
                let [crate::ownership_cfg::Projection::VariantField { variant, index: 0 }] =
                    source.projections.as_slice()
                else {
                    return Err(fail(
                        self.function,
                        "BindPattern ASM requiere payload VariantField[0]",
                    ));
                };
                let source_ty = &self.local_type(source.local)?.1;
                let (payload_ty, consumes_payload, consumed_tag) = if let Some(payload) =
                    option_payload_type(source_ty).filter(|_| is_supported_option_type(source_ty))
                {
                    if variant != "Some" {
                        return Err(fail(self.function, "BindPattern Option requiere Some"));
                    }
                    (payload, payload.is_resource(), 0)
                } else {
                    let (ok_ty, err_ty) = result_types(source_ty)
                        .filter(|_| is_supported_result_type(source_ty, self.drop_plans))
                        .ok_or_else(|| {
                            fail(self.function, "BindPattern ASM requiere Result u Option")
                        })?;
                    let payload_ty = match variant.as_str() {
                        "Ok" => ok_ty,
                        "Err" => err_ty,
                        _ => {
                            return Err(fail(self.function, "BindPattern Result variante inválida"))
                        }
                    };
                    (payload_ty, true, 2)
                };
                let binding_ty = self.local_type(*local)?.1.clone();
                if binding_ty != *payload_ty || binding_ty == Type::Unit {
                    return Err(fail(
                        self.function,
                        "binding Result ASM incompatible con payload",
                    ));
                }
                let source_base = self.frame.local(source.local)? + 8;
                let destination = self.frame.local(*local)?;
                let width = result_payload_words(payload_ty, self.drop_plans)
                    .ok_or_else(|| fail(self.function, "payload BindPattern sin layout"))?;
                for index in 0..width {
                    self.line(format!("movq {}, %rax", field(source_base, index)));
                    self.line(format!("movq %rax, {}", field(destination, index)));
                    if consumes_payload {
                        self.line(format!("movq $0, {}", field(source_base, index)));
                    }
                }
                if consumes_payload {
                    self.line(format!(
                        "movq ${}, {}",
                        consumed_tag,
                        field(self.frame.local(source.local)?, 0)
                    ));
                }
            }
            ResourceInstruction::Invoke { call } | ResourceInstruction::Evaluate(call) => {
                self.emit_expression(*call, pending_moves)?;
            }
            ResourceInstruction::InitializeOwner { .. }
            | ResourceInstruction::ReadOwner { .. }
            | ResourceInstruction::BorrowOwner { .. }
            | ResourceInstruction::EndResourceBorrow { .. } => {}
            ResourceInstruction::Const { .. }
            | ResourceInstruction::LoadCopy { .. }
            | ResourceInstruction::Store { .. }
            | ResourceInstruction::MoveOut { .. }
            | ResourceInstruction::Borrow { .. }
            | ResourceInstruction::EndBorrow { .. }
            | ResourceInstruction::Unary { .. }
            | ResourceInstruction::Binary { .. }
            | ResourceInstruction::Call { .. }
            | ResourceInstruction::Print { .. }
            | ResourceInstruction::Drop { .. } => {
                return Err(fail(
                    self.function,
                    format!("instrucción scalar fuera del dispatch Resource ASM: {instruction:?}"),
                ))
            }
        }
        Ok(())
    }

    fn emit_map_insert(
        &mut self,
        container: ValueId,
        key: ValueId,
        value: ValueId,
        key_id: crate::resource_ir::DynamicElementId,
        value_id: crate::resource_ir::DynamicElementId,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let map_type = self.expression(container)?.ty.clone();
        let (key_type, value_type) = map_types(&map_type)
            .ok_or_else(|| fail(self.function, "MapInsert no contiene un Map tipado"))?;
        if !is_supported_map_type(&map_type)
            || self.expression(key)?.ty != *key_type
            || self.expression(value)?.ty != *value_type
            || key_id.container != container
            || key_id.role != crate::resource_ir::ElementRole::MapKey
            || value_id.container != container
            || value_id.role != crate::resource_ir::ElementRole::MapValue
            || key_id == value_id
        {
            return Err(fail(
                self.function,
                "MapInsert no conserva tipos o identidades independientes",
            ));
        }
        if key_type.is_resource() {
            self.emit_owned_expression(key, pending_moves)?;
        } else {
            self.emit_expression(key, pending_moves)?;
        }
        if value_type.is_resource() {
            self.emit_owned_expression(value, pending_moves)?;
        } else {
            self.emit_expression(value, pending_moves)?;
        }
        let map = self.map_storage(container)?;
        let runtime = map_runtime_name(&map_type).expect("supported Map runtime");
        self.line(format!("leaq {}(%rbp), %rdi", map));
        if is_map_i64_i64(&map_type) {
            self.line(format!("movq {}, %rsi", field(self.value_storage(key)?, 0)));
            self.line(format!(
                "movq {}, %rdx",
                field(self.value_storage(value)?, 0)
            ));
        } else {
            self.line(format!("leaq {}(%rbp), %rsi", self.value_storage(key)?));
            self.line(format!("leaq {}(%rbp), %rdx", self.value_storage(value)?));
        }
        self.line(format!("call {runtime}_set"));
        Ok(())
    }

    fn emit_map_read(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::MapReadOperation,
        arguments: &[ValueId],
    ) -> Result<(), String> {
        let expression = self.expression(call)?.clone();
        let crate::resource_ir::ResourceValueOperation::Call {
            callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
            arguments: call_arguments,
            ..
        } = expression.kind
        else {
            return Err(fail(
                self.function,
                format!("MapRead ValueId {} no referencia una llamada", call.0),
            ));
        };
        let map_type = self.expression(container)?.ty.clone();
        let (key_type, value_type) = map_types(&map_type)
            .ok_or_else(|| fail(self.function, "MapRead no contiene un Map tipado"))?;
        if receiver != container || call_arguments != arguments || !is_supported_map_type(&map_type)
        {
            return Err(fail(
                self.function,
                "MapRead no coincide con su receptor, tipo o argumentos",
            ));
        }
        let map = self.map_storage(container)?;
        let runtime = map_runtime_name(&map_type).expect("supported Map runtime");
        match operation {
            crate::resource_ir::MapReadOperation::Get
                if name == "get"
                    && arguments.len() == 1
                    && self.expression(arguments[0])?.ty == *key_type
                    && option_payload_type(&expression.ty) == Some(value_type) =>
            {
                let key = arguments[0];
                self.emit_expression(key, &mut BTreeSet::new())?;
                let owner = value_type
                    .is_resource()
                    .then(|| self.owner_for(call))
                    .transpose()?;
                self.line(format!("leaq {}(%rbp), %rdi", map));
                if is_map_i64_i64(&map_type) {
                    self.line(format!("movq {}, %rsi", field(self.value_storage(key)?, 0)));
                    self.line(format!("leaq {}(%rbp), %rdx", self.value_storage(call)?));
                } else if let Some(owner) = owner {
                    self.line(format!("leaq {}(%rbp), %rsi", self.value_storage(key)?));
                    self.line(format!("leaq {}(%rbp), %rdx", self.value_storage(call)?));
                    self.line(format!("movq ${}, %rcx", owner.function));
                    self.line(format!("movq ${}, %r8", owner.index));
                    self.line(format!("movq ${}, %r9", owner_kind(owner.kind)));
                } else {
                    self.line(format!("leaq {}(%rbp), %rsi", self.value_storage(key)?));
                    self.line(format!("leaq {}(%rbp), %rdx", self.value_storage(call)?));
                }
                self.line(format!("call {runtime}_get"));
            }
            crate::resource_ir::MapReadOperation::ContainsKey
                if name == "contains_key"
                    && arguments.len() == 1
                    && self.expression(arguments[0])?.ty == *key_type
                    && expression.ty == Type::Bool =>
            {
                let key = arguments[0];
                self.emit_expression(key, &mut BTreeSet::new())?;
                self.line(format!("leaq {}(%rbp), %rdi", map));
                if is_map_i64_i64(&map_type) {
                    self.line(format!("movq {}, %rsi", field(self.value_storage(key)?, 0)));
                } else {
                    self.line(format!("leaq {}(%rbp), %rsi", self.value_storage(key)?));
                }
                self.line(format!("call {runtime}_contains"));
                self.line(format!(
                    "movq %rax, {}",
                    field(self.value_storage(call)?, 0)
                ));
            }
            crate::resource_ir::MapReadOperation::Len
                if name == "len" && arguments.is_empty() && expression.ty == Type::I64 =>
            {
                self.line(format!("movq {}, %rax", field(map, MAP_I64_LEN)));
                self.line(format!(
                    "movq %rax, {}",
                    field(self.value_storage(call)?, 0)
                ));
            }
            crate::resource_ir::MapReadOperation::IsEmpty
                if name == "is_empty" && arguments.is_empty() && expression.ty == Type::Bool =>
            {
                self.line(format!("cmpq $0, {}", field(map, MAP_I64_LEN)));
                self.line("sete %al");
                self.line("movzbq %al, %rax");
                self.line(format!(
                    "movq %rax, {}",
                    field(self.value_storage(call)?, 0)
                ));
            }
            crate::resource_ir::MapReadOperation::Keys
                if name == "keys"
                    && arguments.is_empty()
                    && is_supported_list_type(&expression.ty)
                    && list_element_type(&expression.ty) == Some(key_type) =>
            {
                let owner = self.owner_for(call)?;
                let result = self.list_storage(call)?;
                self.line(format!("leaq {}(%rbp), %rdi", map));
                self.line(format!("leaq {}(%rbp), %rsi", result));
                self.line(format!("movq ${}, %rdx", owner.function));
                self.line(format!("movq ${}, %rcx", owner.index));
                self.line(format!("movq ${}, %r8", owner_kind(owner.kind)));
                if is_map_i64_i64(&map_type) {
                    self.line("movq $0, %r9");
                    self.line("call lg_map_i64_project");
                } else {
                    self.line(format!("call {runtime}_keys"));
                }
            }
            crate::resource_ir::MapReadOperation::Values
                if name == "values"
                    && arguments.is_empty()
                    && is_supported_list_type(&expression.ty)
                    && list_element_type(&expression.ty) == Some(value_type) =>
            {
                let owner = self.owner_for(call)?;
                let result = self.list_storage(call)?;
                self.line(format!("leaq {}(%rbp), %rdi", map));
                self.line(format!("leaq {}(%rbp), %rsi", result));
                self.line(format!("movq ${}, %rdx", owner.function));
                self.line(format!("movq ${}, %rcx", owner.index));
                self.line(format!("movq ${}, %r8", owner_kind(owner.kind)));
                if is_map_i64_i64(&map_type) {
                    self.line("movq $1, %r9");
                    self.line("call lg_map_i64_project");
                } else {
                    self.line(format!("call {runtime}_values"));
                }
            }
            _ => {
                return Err(fail(
                    self.function,
                    format!("MapRead {operation:?} no soportado o incoherente para `{name}`"),
                ));
            }
        }
        self.emitted.insert(call);
        Ok(())
    }

    fn emit_map_mutate(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::MapOperation,
        arguments: &[ValueId],
        inserted_ids: (
            Option<crate::resource_ir::DynamicElementId>,
            Option<crate::resource_ir::DynamicElementId>,
        ),
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let (inserted_key_id, inserted_value_id) = inserted_ids;
        let expression = self.expression(call)?.clone();
        let crate::resource_ir::ResourceValueOperation::Call {
            callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
            arguments: call_arguments,
            argument_modes,
            ..
        } = expression.kind
        else {
            return Err(fail(
                self.function,
                format!("MapMutate ValueId {} no referencia una llamada", call.0),
            ));
        };
        let map_type = self.expression(container)?.ty.clone();
        let (key_type, value_type) = map_types(&map_type)
            .ok_or_else(|| fail(self.function, "MapMutate no contiene un Map tipado"))?;
        if receiver != container || call_arguments != arguments || !is_supported_map_type(&map_type)
        {
            return Err(fail(
                self.function,
                "MapMutate no coincide con su receptor, tipo o argumentos",
            ));
        }
        let map = self.map_storage(container)?;
        let runtime = map_runtime_name(&map_type).expect("supported Map runtime");
        match operation {
            crate::resource_ir::MapOperation::Insert
                if name == "insert"
                    && arguments.len() == 2
                    && self.expression(arguments[0])?.ty == *key_type
                    && self.expression(arguments[1])?.ty == *value_type
                    && expression.ty == Type::Unit
                    && argument_modes.as_slice() == [ParamMode::Own, ParamMode::Own]
                    && inserted_key_id.is_some_and(|id| {
                        id.container == container
                            && id.role == crate::resource_ir::ElementRole::MapKey
                    })
                    && inserted_value_id.is_some_and(|id| {
                        id.container == container
                            && id.role == crate::resource_ir::ElementRole::MapValue
                    })
                    && inserted_key_id != inserted_value_id =>
            {
                let key = arguments[0];
                let value = arguments[1];
                if key_type.is_resource() {
                    self.emit_owned_expression(key, pending_moves)?;
                } else {
                    self.emit_expression(key, pending_moves)?;
                }
                if value_type.is_resource() {
                    self.emit_owned_expression(value, pending_moves)?;
                } else {
                    self.emit_expression(value, pending_moves)?;
                }
                self.line(format!("leaq {}(%rbp), %rdi", map));
                if is_map_i64_i64(&map_type) {
                    self.line(format!("movq {}, %rsi", field(self.value_storage(key)?, 0)));
                    self.line(format!(
                        "movq {}, %rdx",
                        field(self.value_storage(value)?, 0)
                    ));
                } else {
                    self.line(format!("leaq {}(%rbp), %rsi", self.value_storage(key)?));
                    self.line(format!("leaq {}(%rbp), %rdx", self.value_storage(value)?));
                }
                self.line(format!("call {runtime}_set"));
            }
            crate::resource_ir::MapOperation::Remove
                if name == "remove"
                    && arguments.len() == 1
                    && self.expression(arguments[0])?.ty == *key_type
                    && option_payload_type(&expression.ty) == Some(value_type)
                    && inserted_key_id.is_none()
                    && inserted_value_id.is_none() =>
            {
                let key = arguments[0];
                self.emit_expression(key, &mut BTreeSet::new())?;
                self.line(format!("leaq {}(%rbp), %rdi", map));
                if is_map_i64_i64(&map_type) {
                    self.line(format!("movq {}, %rsi", field(self.value_storage(key)?, 0)));
                    self.line(format!("leaq {}(%rbp), %rdx", self.value_storage(call)?));
                } else {
                    self.line(format!("leaq {}(%rbp), %rsi", self.value_storage(key)?));
                    self.line(format!("leaq {}(%rbp), %rdx", self.value_storage(call)?));
                }
                self.line(format!("call {runtime}_remove"));
            }
            crate::resource_ir::MapOperation::Clear
                if name == "clear"
                    && arguments.is_empty()
                    && expression.ty == Type::Unit
                    && inserted_key_id.is_none()
                    && inserted_value_id.is_none() =>
            {
                self.line(format!("leaq {}(%rbp), %rdi", map));
                self.line(format!("call {runtime}_clear"));
            }
            _ => {
                return Err(fail(
                    self.function,
                    format!("MapMutate {operation:?} no soportado o incoherente para `{name}`"),
                ));
            }
        }
        self.emitted.insert(call);
        Ok(())
    }

    fn emit_list_insert(
        &mut self,
        container: ValueId,
        element: ValueId,
        id: crate::resource_ir::DynamicElementId,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let list_type = self.expression(container)?.ty.clone();
        let element_type = list_element_type(&list_type)
            .ok_or_else(|| fail(self.function, "ListInsert no contiene una List tipada"))?;
        if !is_supported_list_type(&list_type)
            || self.expression(element)?.ty != *element_type
            || id.container != container
            || id.role != crate::resource_ir::ElementRole::ListValue
        {
            return Err(fail(
                self.function,
                "ListInsert no conserva tipo o identidad de elemento",
            ));
        }
        if is_owner_type(element_type) {
            self.emit_owned_expression(element, pending_moves)?;
        } else {
            self.emit_expression(element, pending_moves)?;
        }
        let list = self.list_storage(container)?;
        let runtime = list_runtime_name(&list_type).expect("supported List runtime");
        self.line(format!("leaq {}(%rbp), %rdi", list));
        self.line(format!("leaq {}(%rbp), %rsi", self.value_storage(element)?));
        self.line(format!("call {runtime}_push"));
        Ok(())
    }

    fn emit_list_clone(
        &mut self,
        call: ValueId,
        source: ValueId,
        owner_slot: Option<LocalId>,
    ) -> Result<(), String> {
        let list_type = self.expression(call)?.ty.clone();
        let call_is_verified_clone = matches!(
            &self.expression(call)?.kind,
            crate::resource_ir::ResourceValueOperation::Call {
                callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
                arguments,
                receiver_mode: Some(ParamMode::Read),
                ..
            } if *receiver == source && name == "clone" && arguments.is_empty()
        );
        if !is_supported_list_type(&list_type)
            || self.expression(source)?.ty != list_type
            || !call_is_verified_clone
        {
            return Err(fail(
                self.function,
                "ListClone requiere una llamada clone read de la misma especialización List",
            ));
        }
        let runtime = list_runtime_name(&list_type).expect("supported List runtime");
        let destination = owner_slot
            .map(|local| self.frame.local(local))
            .transpose()?
            .unwrap_or(self.value_storage(call)?);
        let owner = self.owner_for(call)?;
        self.line(format!("leaq {}(%rbp), %rdi", self.list_storage(source)?));
        self.line(format!("leaq {}(%rbp), %rsi", destination));
        self.line(format!("movq ${}, %rdx", owner.function));
        self.line(format!("movq ${}, %rcx", owner.index));
        self.line(format!("movq ${}, %r8", owner_kind(owner.kind)));
        self.line(format!("call {runtime}_clone"));
        self.emitted.insert(call);
        Ok(())
    }

    fn emit_list_read(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::ListReadOperation,
        arguments: &[ValueId],
        signature: &crate::resource_ir::ListReadSignature,
    ) -> Result<(), String> {
        if !is_list_i64(&signature.container_type)
            || signature.argument_types.len() != arguments.len()
        {
            return Err(fail(
                self.function,
                "ListRead no conserva el tipo de receptor o la aridad de argumentos",
            ));
        }
        let list = self.list_storage(container)?;
        let destination = self.value_storage(call)?;
        match operation {
            crate::resource_ir::ListReadOperation::Get
                if arguments.len() == 1
                    && signature.argument_types.len() == 1
                    && signature.argument_types[0] == Type::I64
                    && option_payload_type(&signature.result_type) == Some(&Type::I64) =>
            {
                let index = arguments[0];
                let none = self.fresh_label("list_get_none");
                let done = self.fresh_label("list_get_done");
                self.emit_expression(index, &mut BTreeSet::new())?;
                self.line(format!("cmpq $1, {}", field(list, LIST_I64_ACTIVE)));
                self.line("jne .Lvega_string_invalid_owner");
                self.line(format!(
                    "movq {}, %rax",
                    field(self.value_storage(index)?, 0)
                ));
                self.line("testq %rax, %rax");
                self.line(format!("js {none}"));
                self.line(format!("cmpq {}, %rax", field(list, LIST_I64_LEN)));
                self.line(format!("jae {none}"));
                self.line(format!("leaq {}(%rbp), %rdi", list));
                self.line(format!(
                    "movq {}, %rsi",
                    field(self.value_storage(index)?, 0)
                ));
                self.line("call lg_list_i64_at");
                self.line(format!("movq %rax, {}", field(destination, 1)));
                self.line(format!("movq $1, {}", field(destination, 0)));
                self.line(format!("jmp {done}"));
                self.label(none);
                self.line(format!("movq $0, {}", field(destination, 1)));
                self.line(format!("movq $0, {}", field(destination, 0)));
                self.label(done);
            }
            _ => {
                return Err(fail(
                    self.function,
                    format!("ListRead {operation:?} no soportado o incoherente"),
                ));
            }
        }
        self.emitted.insert(call);
        Ok(())
    }

    fn emit_list_mutate(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::ListOperation,
        arguments: &[ValueId],
        inserted_id: Option<crate::resource_ir::DynamicElementId>,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let expression = self.expression(call)?.clone();
        let crate::resource_ir::ResourceValueOperation::Call {
            callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
            arguments: call_arguments,
            argument_modes,
            ..
        } = expression.kind
        else {
            return Err(fail(
                self.function,
                format!("ListMutate ValueId {} no referencia una llamada", call.0),
            ));
        };
        let list_type = self.expression(container)?.ty.clone();
        let element_type = list_element_type(&list_type)
            .ok_or_else(|| fail(self.function, "ListMutate no contiene una List tipada"))?;
        let runtime = list_runtime_name(&list_type)
            .ok_or_else(|| fail(self.function, "ListMutate sin runtime de List verificado"))?;
        if receiver != container
            || call_arguments != arguments
            || !is_supported_list_type(&list_type)
        {
            return Err(fail(
                self.function,
                "ListMutate no coincide con su receptor, tipo o argumentos",
            ));
        }
        match operation {
            crate::resource_ir::ListOperation::Pop
                if name == "pop"
                    && is_list_i64(&list_type)
                    && arguments.is_empty()
                    && option_payload_type(&expression.ty) == Some(&Type::I64)
                    && argument_modes.is_empty()
                    && inserted_id.is_none() =>
            {
                self.line(format!(
                    "leaq {}(%rbp), %rdi",
                    self.list_storage(container)?
                ));
                self.line(format!("leaq {}(%rbp), %rsi", self.value_storage(call)?));
                self.line("call lg_list_i64_pop");
            }
            crate::resource_ir::ListOperation::Clear
                if name == "clear"
                    && arguments.is_empty()
                    && expression.ty == Type::Unit
                    && argument_modes.is_empty()
                    && inserted_id.is_none() =>
            {
                self.line(format!(
                    "leaq {}(%rbp), %rdi",
                    self.list_storage(container)?
                ));
                self.line(format!("call {runtime}_clear"));
            }
            crate::resource_ir::ListOperation::Push
                if name == "push"
                    && arguments.len() == 1
                    && self.expression(arguments[0])?.ty == *element_type
                    && expression.ty == Type::Unit
                    && argument_modes.as_slice() == [ParamMode::Own]
                    && inserted_id.is_some_and(|id| {
                        id.container == container
                            && id.role == crate::resource_ir::ElementRole::ListValue
                    }) =>
            {
                self.emit_list_insert(
                    container,
                    arguments[0],
                    inserted_id.unwrap(),
                    pending_moves,
                )?;
            }
            _ => {
                return Err(fail(
                    self.function,
                    format!("ListMutate {operation:?} no soportado o incoherente para `{name}`"),
                ));
            }
        }
        self.emitted.insert(call);
        Ok(())
    }

    fn emit_expression(
        &mut self,
        id: ValueId,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        if !self.emitted.insert(id) {
            return Ok(());
        }
        let expression = self.expression(id)?.clone();
        let destination = self.value_storage(id)?;
        match expression.kind {
            crate::resource_ir::ResourceValueOperation::String(_) => {
                if !self.allocated_literals.contains(&id) {
                    return Err(fail(
                        self.function,
                        format!("String ValueId {} carece de AllocateString", id.0),
                    ));
                }
            }
            crate::resource_ir::ResourceValueOperation::Map(_) => {
                if !self.allocated_maps.contains(&id) {
                    return Err(fail(
                        self.function,
                        format!("Map ValueId {} carece de Allocate verificado", id.0),
                    ));
                }
            }
            crate::resource_ir::ResourceValueOperation::F64Bits(_) => {
                return Err(fail(self.function, "Float no tiene lowering ASM String"));
            }
            crate::resource_ir::ResourceValueOperation::Bool(value) => {
                self.line(format!("movq ${}, %rax", i32::from(value)));
                self.line(format!("movq %rax, {}", field(destination, 0)));
            }
            crate::resource_ir::ResourceValueOperation::I64(value) => {
                self.line(format!("movabsq ${value}, %rax"));
                self.line(format!("movq %rax, {}", field(destination, 0)));
            }
            crate::resource_ir::ResourceValueOperation::Local(local) => {
                let source = self.frame.local(local)?;
                match expression.ty {
                    Type::String => {
                        self.line(format!("movq {}, %rax", field(source, STRING_PTR)));
                        self.line(format!("movq %rax, {}", field(destination, STRING_PTR)));
                        self.line(format!("movq {}, %rax", field(source, STRING_LEN)));
                        self.line(format!("movq %rax, {}", field(destination, STRING_LEN)));
                    }
                    Type::I64 | Type::Bool => {
                        self.line(format!("movq {}, %rax", field(source, 0)));
                        self.line(format!("movq %rax, {}", field(destination, 0)));
                    }
                    ty if is_supported_option_type(&ty) => {
                        for index in 0..frame_width(&ty, None, self.drop_plans) {
                            self.line(format!("movq {}, %rax", field(source, index)));
                            self.line(format!("movq %rax, {}", field(destination, index)));
                        }
                    }
                    ty if is_supported_result_type(&ty, self.drop_plans) => {
                        for index in 0..frame_width(&ty, None, self.drop_plans) {
                            self.line(format!("movq {}, %rax", field(source, index)));
                            self.line(format!("movq %rax, {}", field(destination, index)));
                        }
                    }
                    _ => return Err(fail(self.function, "lectura local no soportada")),
                }
            }
            crate::resource_ir::ResourceValueOperation::Unary { op, operand } => {
                self.emit_expression(operand, pending_moves)?;
                self.line(format!(
                    "movq {}, %rax",
                    field(self.value_storage(operand)?, 0)
                ));
                match op {
                    crate::verified_ir::UnaryOp::Not => {
                        self.line("testq %rax, %rax");
                        self.line("sete %al");
                        self.line("movzbq %al, %rax");
                    }
                    crate::verified_ir::UnaryOp::Negate => {
                        self.line("negq %rax");
                        self.line("jo .Lvega_integer_overflow");
                    }
                }
                self.line(format!("movq %rax, {}", field(destination, 0)));
            }
            crate::resource_ir::ResourceValueOperation::Binary { op, left, right } => {
                let left_type = self.expression(left)?.ty.clone();
                let right_type = self.expression(right)?.ty.clone();
                if expression.ty == Type::String
                    && left_type == Type::String
                    && right_type == Type::String
                    && op == FrontendBinaryOp::Add
                {
                    self.emit_expression(left, pending_moves)?;
                    self.emit_expression(right, pending_moves)?;
                    self.emit_concat(id, left, right, destination)?;
                } else if left_type == Type::String
                    && right_type == Type::String
                    && matches!(op, FrontendBinaryOp::Eq | FrontendBinaryOp::Ne)
                {
                    self.emit_expression(left, pending_moves)?;
                    self.emit_expression(right, pending_moves)?;
                    self.emit_string_comparison(op, left, right, destination)?;
                } else if matches!(op, FrontendBinaryOp::And | FrontendBinaryOp::Or) {
                    self.emit_boolean_binary(op, left, right, destination, pending_moves)?;
                } else {
                    self.emit_expression(left, pending_moves)?;
                    self.emit_expression(right, pending_moves)?;
                    self.emit_scalar_binary(op, left, right, destination)?;
                }
            }
            crate::resource_ir::ResourceValueOperation::Call {
                callee, arguments, ..
            } => self.emit_call(id, callee, &arguments, pending_moves)?,
            crate::resource_ir::ResourceValueOperation::Index { base, index } => {
                if !is_list_i64(&self.expression(base)?.ty)
                    || self.expression(index)?.ty != Type::I64
                    || expression.ty != Type::I64
                {
                    return Err(fail(
                        self.function,
                        "indexación auxiliar de Map requiere List[Int][Int]",
                    ));
                }
                self.emit_expression(index, pending_moves)?;
                self.line(format!("leaq {}(%rbp), %rdi", self.list_storage(base)?));
                self.line(format!(
                    "movq {}, %rsi",
                    field(self.value_storage(index)?, 0)
                ));
                self.line("call lg_list_i64_at");
                self.line(format!("movq %rax, {}", field(destination, 0)));
            }
            crate::resource_ir::ResourceValueOperation::Field { .. } => {
                let (local, offset, field_ty) = self.local_field_location(id)?;
                let source = self.frame.local(local)? + offset;
                if expression.access == crate::resource_ir::ResourceAccess::Own {
                    let destination = self.value_storage(id)?;
                    if field_ty == Type::String {
                        self.move_record(source, destination);
                    } else if is_supported_struct_type(&field_ty, self.drop_plans) {
                        self.emit_move_aggregate(source, destination, &field_ty)?;
                    } else {
                        return Err(fail(
                            self.function,
                            format!("movimiento de campo Struct ASM no soportado: {field_ty:?}"),
                        ));
                    }
                    self.emitted.insert(id);
                    return Ok(());
                }
                match field_ty {
                    Type::String
                        if expression.access == crate::resource_ir::ResourceAccess::Read =>
                    {
                        for index in [STRING_PTR, STRING_LEN] {
                            self.line(format!("movq {}, %rax", field(source, index)));
                            self.line(format!("movq %rax, {}", field(destination, index)));
                        }
                    }
                    Type::I64 | Type::Bool => {
                        self.line(format!("movq {}, %rax", field(source, 0)));
                        self.line(format!("movq %rax, {}", field(destination, 0)));
                    }
                    other => {
                        return Err(fail(
                            self.function,
                            format!("lectura de campo Struct ASM no soportada: {other:?}"),
                        ));
                    }
                }
            }
            crate::resource_ir::ResourceValueOperation::Symbol(name)
                if name == "None" && is_supported_option_type(&expression.ty) =>
            {
                for index in 0..frame_width(&expression.ty, None, self.drop_plans) {
                    self.line(format!("movq $0, {}", field(destination, index)));
                }
            }
            crate::resource_ir::ResourceValueOperation::Symbol(_)
            | crate::resource_ir::ResourceValueOperation::Try(_)
            | crate::resource_ir::ResourceValueOperation::Await(_)
            | crate::resource_ir::ResourceValueOperation::Lambda { .. } => {
                return Err(fail(
                    self.function,
                    format!("expresión ASM String no soportada: {:?}", expression.kind),
                ))
            }
            crate::resource_ir::ResourceValueOperation::List(_) => {
                if !is_supported_list_type(&expression.ty) || !self.allocated_lists.contains(&id) {
                    return Err(fail(
                        self.function,
                        "literal List sin Allocate verificado en Resource SSA",
                    ));
                }
                self.emitted.insert(id);
            }
        }
        Ok(())
    }

    fn emit_owned_expression(
        &mut self,
        id: ValueId,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let expression = self.expression(id)?.clone();
        if is_supported_struct_type(&expression.ty, self.drop_plans) {
            if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
                if self.local_type(local)?.2 == Some(ParamMode::Read) {
                    return Err(fail(self.function, "no se puede mover un Struct read"));
                }
                let source = self.frame.local(local)?;
                let destination = self.value_storage(id)?;
                self.emit_move_aggregate(source, destination, &expression.ty)?;
                pending_moves.remove(&local);
                self.emitted.insert(id);
                return Ok(());
            }
            return self.emit_expression(id, pending_moves);
        }
        if matches!(
            expression.kind,
            crate::resource_ir::ResourceValueOperation::Field { .. }
        ) && (expression.ty == Type::String
            || is_supported_struct_type(&expression.ty, self.drop_plans))
        {
            let (local, offset, field_ty) = self.local_field_location(id)?;
            let source = self.frame.local(local)? + offset;
            let destination = self.value_storage(id)?;
            if field_ty == Type::String {
                self.move_record(source, destination);
            } else {
                self.emit_move_aggregate(source, destination, &field_ty)?;
            }
            self.emitted.insert(id);
            return Ok(());
        }
        if is_supported_map_type(&expression.ty) {
            if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
                let source = self.frame.local(local)?;
                let destination = self.value_storage(id)?;
                self.move_map_record(source, destination);
                pending_moves.remove(&local);
                self.emitted.insert(id);
                return Ok(());
            }
            return self.emit_expression(id, pending_moves);
        }
        if is_supported_list_type(&expression.ty) {
            if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
                if self.local_type(local)?.2 == Some(ParamMode::Read) {
                    return Err(fail(self.function, "no se puede mover un parámetro read"));
                }
                let source = self.frame.local(local)?;
                let destination = self.value_storage(id)?;
                self.move_list_record(source, destination);
                pending_moves.remove(&local);
                self.emitted.insert(id);
                return Ok(());
            }
            return self.emit_expression(id, pending_moves);
        }
        if is_supported_option_type(&expression.ty) {
            if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
                if self.local_type(local)?.2 == Some(ParamMode::Read) {
                    return Err(fail(self.function, "no se puede mover un parámetro read"));
                }
                let source = self.frame.local(local)?;
                let destination = self.value_storage(id)?;
                for index in 0..frame_width(&expression.ty, None, self.drop_plans) {
                    self.line(format!("movq {}, %rax", field(source, index)));
                    self.line(format!("movq %rax, {}", field(destination, index)));
                    self.line(format!("movq $0, {}", field(source, index)));
                }
                pending_moves.remove(&local);
                self.emitted.insert(id);
                return Ok(());
            }
            return self.emit_expression(id, pending_moves);
        }
        if is_supported_result_type(&expression.ty, self.drop_plans) {
            if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
                if self.local_type(local)?.2 == Some(ParamMode::Read) {
                    return Err(fail(self.function, "no se puede mover un parámetro read"));
                }
                let source = self.frame.local(local)?;
                let destination = self.value_storage(id)?;
                if source == destination {
                    pending_moves.remove(&local);
                    self.emitted.insert(id);
                    return Ok(());
                }
                let width = frame_width(&expression.ty, None, self.drop_plans);
                for index in 0..width {
                    self.line(format!("movq {}, %rax", field(source, index)));
                    self.line(format!("movq %rax, {}", field(destination, index)));
                    self.line(format!("movq $0, {}", field(source, index)));
                }
                self.line(format!("movq $2, {}", field(source, 0)));
                pending_moves.remove(&local);
                self.emitted.insert(id);
                return Ok(());
            }
            return self.emit_expression(id, pending_moves);
        }
        if is_error_type(&expression.ty) {
            if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
                if self.local_type(local)?.2 == Some(ParamMode::Read) {
                    return Err(fail(self.function, "no se puede mover un Error read"));
                }
                self.move_record(self.frame.local(local)?, self.value_storage(id)?);
                pending_moves.remove(&local);
                self.emitted.insert(id);
                return Ok(());
            }
            return self.emit_expression(id, pending_moves);
        }
        if expression.ty != Type::String {
            return self.emit_expression(id, pending_moves);
        }
        if let crate::resource_ir::ResourceValueOperation::Local(local) = expression.kind {
            let local_info = self.local_type(local)?;
            if local_info.2 == Some(ParamMode::Read) {
                return Err(fail(self.function, "no se puede mover un parámetro read"));
            }
            let source = self.frame.local(local)?;
            let destination = self.value_storage(id)?;
            self.move_record(source, destination);
            pending_moves.remove(&local);
            self.emitted.insert(id);
            return Ok(());
        }
        self.emit_expression(id, pending_moves)
    }

    fn emit_concat(
        &mut self,
        value: ValueId,
        left: ValueId,
        right: ValueId,
        destination: isize,
    ) -> Result<(), String> {
        let owner = self
            .resources
            .owner_model
            .value_bindings
            .iter()
            .find(|binding| binding.value == value)
            .and_then(|binding| binding.owner)
            .ok_or_else(|| fail(self.function, "concatenación sin OwnerId verificado"))?;
        let left_slot = self.value_storage(left)?;
        let right_slot = self.value_storage(right)?;
        self.line(format!("movq {}, %rax", field(left_slot, STRING_LEN)));
        self.line(format!("addq {}, %rax", field(right_slot, STRING_LEN)));
        self.line("jo .Lvega_integer_overflow");
        self.line(format!("movq %rax, {}", field(destination, STRING_LEN)));
        self.line("addq $1, %rax");
        self.line("jo .Lvega_string_overflow");
        self.line("movq %rax, %rdi");
        self.line("call malloc@PLT");
        self.line("testq %rax, %rax");
        self.line("je .Lvega_string_alloc_failure");
        self.line(format!("movq %rax, {}", field(destination, STRING_PTR)));
        self.line(format!("movq $1, {}", field(destination, STRING_HEAP)));
        self.line(format!(
            "movq ${}, {}",
            owner.function,
            field(destination, STRING_OWNER_FUNCTION)
        ));
        self.line(format!(
            "movq ${}, {}",
            owner.index,
            field(destination, STRING_OWNER_INDEX)
        ));
        self.line(format!(
            "movq ${}, {}",
            owner_kind(owner.kind),
            field(destination, STRING_OWNER_KIND)
        ));
        let left_done = self.fresh_label("concat_left_done");
        self.line(format!("cmpq $0, {}", field(left_slot, STRING_LEN)));
        self.line(format!("je {left_done}"));
        self.line(format!("movq {}, %rdi", field(destination, STRING_PTR)));
        self.line(format!("movq {}, %rsi", field(left_slot, STRING_PTR)));
        self.line(format!("movq {}, %rdx", field(left_slot, STRING_LEN)));
        self.line("call memcpy@PLT");
        self.label(left_done);
        let right_done = self.fresh_label("concat_right_done");
        self.line(format!("cmpq $0, {}", field(right_slot, STRING_LEN)));
        self.line(format!("je {right_done}"));
        self.line(format!("movq {}, %rdi", field(destination, STRING_PTR)));
        self.line(format!("addq {}, %rdi", field(left_slot, STRING_LEN)));
        self.line(format!("movq {}, %rsi", field(right_slot, STRING_PTR)));
        self.line(format!("movq {}, %rdx", field(right_slot, STRING_LEN)));
        self.line("call memcpy@PLT");
        self.label(right_done);
        self.line(format!("movq {}, %rax", field(destination, STRING_PTR)));
        self.line(format!("movq {}, %rcx", field(destination, STRING_LEN)));
        self.line("movb $0, (%rax,%rcx)");
        self.line(format!("movq $1, {}", field(destination, STRING_ACTIVE)));
        Ok(())
    }

    fn emit_error_value(
        &mut self,
        call: ValueId,
        arguments: &[ValueId],
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        if arguments.len() != 1
            || !is_error_type(&self.expression(call)?.ty)
            || self.expression(arguments[0])?.ty != Type::String
        {
            return Err(fail(self.function, "error requiere String y produce Error"));
        }
        let owner = self.owner_for(call)?;
        self.emit_expression(arguments[0], pending_moves)?;
        let source = self.value_storage(arguments[0])?;
        let destination = self.value_storage(call)?;
        self.line(format!("movq {}, %rcx", field(source, STRING_LEN)));
        self.line(format!("movq %rcx, {}", field(destination, STRING_LEN)));
        self.line("testq %rcx, %rcx");
        let copy_done = self.fresh_label("error_empty_copy");
        self.line(format!("je {copy_done}"));
        self.line("movq %rcx, %rdi");
        self.line("addq $1, %rdi");
        self.line("jo .Lvega_string_overflow");
        self.line("call malloc@PLT");
        self.line("testq %rax, %rax");
        self.line("je .Lvega_string_alloc_failure");
        self.line(format!("movq %rax, {}", field(destination, STRING_PTR)));
        self.line(format!("movq $1, {}", field(destination, STRING_HEAP)));
        self.line(format!("movq {}, %rdx", field(source, STRING_LEN)));
        self.line(format!("movq {}, %rsi", field(source, STRING_PTR)));
        self.line("movq %rax, %rdi");
        self.line("call memcpy@PLT");
        self.line(format!("movq {}, %rax", field(destination, STRING_PTR)));
        self.line(format!("movq {}, %rcx", field(destination, STRING_LEN)));
        self.line("movb $0, (%rax,%rcx)");
        self.label(copy_done);
        self.line(format!("movq {}, %rax", field(source, STRING_LEN)));
        self.line(format!("movq %rax, {}", field(destination, STRING_LEN)));
        self.line(format!(
            "movq ${}, {}",
            owner.function,
            field(destination, STRING_OWNER_FUNCTION)
        ));
        self.line(format!(
            "movq ${}, {}",
            owner.index,
            field(destination, STRING_OWNER_INDEX)
        ));
        self.line(format!(
            "movq ${}, {}",
            owner_kind(owner.kind),
            field(destination, STRING_OWNER_KIND)
        ));
        self.line(format!("movq $1, {}", field(destination, STRING_ACTIVE)));
        self.emitted.insert(call);
        Ok(())
    }

    fn emit_string_comparison(
        &mut self,
        op: FrontendBinaryOp,
        left: ValueId,
        right: ValueId,
        destination: isize,
    ) -> Result<(), String> {
        let left = self.value_storage(left)?;
        let right = self.value_storage(right)?;
        let not_equal = self.fresh_label("string_not_equal");
        let done = self.fresh_label("string_compare_done");
        self.line(format!("movq {}, %rax", field(left, STRING_LEN)));
        self.line(format!("cmpq {}, %rax", field(right, STRING_LEN)));
        self.line(format!("jne {not_equal}"));
        self.line("testq %rax, %rax");
        self.line(format!("je {done}"));
        self.line(format!("movq {}, %rdi", field(left, STRING_PTR)));
        self.line(format!("movq {}, %rsi", field(right, STRING_PTR)));
        self.line(format!("movq {}, %rdx", field(left, STRING_LEN)));
        self.line("call memcmp@PLT");
        self.line("testl %eax, %eax");
        self.line(format!("je {done}"));
        self.label(not_equal);
        self.line("movq $0, %rax");
        let equal_done = self.fresh_label("string_compare_value");
        self.line(format!("jmp {equal_done}"));
        self.label(done);
        self.line("movq $1, %rax");
        self.label(equal_done);
        if op == FrontendBinaryOp::Ne {
            self.line("xorq $1, %rax");
        }
        self.line(format!("movq %rax, {}", field(destination, 0)));
        Ok(())
    }

    fn emit_boolean_binary(
        &mut self,
        op: FrontendBinaryOp,
        left: ValueId,
        right: ValueId,
        destination: isize,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        self.emit_expression(left, pending_moves)?;
        let short = self.fresh_label("boolean_short");
        let done = self.fresh_label("boolean_done");
        self.line(format!(
            "movq {}, %rax",
            field(self.value_storage(left)?, 0)
        ));
        self.line("testq %rax, %rax");
        match op {
            FrontendBinaryOp::And => self.line(format!("je {short}")),
            FrontendBinaryOp::Or => self.line(format!("jne {short}")),
            _ => return Err(fail(self.function, "operador booleano inválido")),
        }
        self.emit_expression(right, pending_moves)?;
        self.line(format!(
            "movq {}, %rax",
            field(self.value_storage(right)?, 0)
        ));
        self.line("testq %rax, %rax");
        self.line("setne %al");
        self.line("movzbq %al, %rax");
        self.line(format!("movq %rax, {}", field(destination, 0)));
        self.line(format!("jmp {done}"));
        self.label(short);
        self.line(format!(
            "movq ${}, {}",
            i32::from(op == FrontendBinaryOp::Or),
            field(destination, 0)
        ));
        self.label(done);
        Ok(())
    }

    fn emit_scalar_binary(
        &mut self,
        op: FrontendBinaryOp,
        left: ValueId,
        right: ValueId,
        destination: isize,
    ) -> Result<(), String> {
        let left = self.value_storage(left)?;
        let right = self.value_storage(right)?;
        self.line(format!("movq {}, %rax", field(left, 0)));
        self.line(format!("movq {}, %rcx", field(right, 0)));
        match op {
            FrontendBinaryOp::Add | FrontendBinaryOp::Sub | FrontendBinaryOp::Mul => {
                self.line(match op {
                    FrontendBinaryOp::Add => "addq %rcx, %rax",
                    FrontendBinaryOp::Sub => "subq %rcx, %rax",
                    FrontendBinaryOp::Mul => "imulq %rcx, %rax",
                    _ => unreachable!(),
                });
                self.line("jo .Lvega_string_overflow");
            }
            FrontendBinaryOp::Eq
            | FrontendBinaryOp::Ne
            | FrontendBinaryOp::Lt
            | FrontendBinaryOp::Le
            | FrontendBinaryOp::Gt
            | FrontendBinaryOp::Ge => {
                self.line("cmpq %rcx, %rax");
                let instruction = match op {
                    FrontendBinaryOp::Eq => "sete",
                    FrontendBinaryOp::Ne => "setne",
                    FrontendBinaryOp::Lt => "setl",
                    FrontendBinaryOp::Le => "setle",
                    FrontendBinaryOp::Gt => "setg",
                    FrontendBinaryOp::Ge => "setge",
                    _ => unreachable!(),
                };
                self.line(format!("{instruction} %al"));
                self.line("movzbq %al, %rax");
            }
            FrontendBinaryOp::Div | FrontendBinaryOp::Rem => {
                return Err(fail(
                    self.function,
                    "Div/Rem aún no tienen lowering ASM String verificado",
                ))
            }
            FrontendBinaryOp::And | FrontendBinaryOp::Or => {
                return Err(fail(self.function, "operador booleano no soportado"))
            }
        }
        self.line(format!("movq %rax, {}", field(destination, 0)));
        Ok(())
    }

    fn emit_string_to_int(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        arguments: &[ValueId],
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let result_type = self.expression(call)?.ty.clone();
        let receiver_type = self.expression(receiver)?.ty.clone();
        if receiver_type != Type::String
            || !arguments.is_empty()
            || !matches!(
                result_types(&result_type),
                Some((Type::I64, error)) if is_error_type(error)
            )
            || !is_supported_result_type(&result_type, self.drop_plans)
        {
            return Err(fail(
                self.function,
                "String.to_int requiere Result[Int, Error] con Drop ASM verificado",
            ));
        }
        self.emit_expression(receiver, pending_moves)?;
        let source = self.value_storage(receiver)?;
        let destination = self.value_storage(call)?;
        let parse_ok = self.fresh_label("to_int_ok");
        let parse_failed = self.fresh_label("to_int_failed");
        let complete = self.fresh_label("to_int_complete");
        let error_len = "texto no es un entero valido".len();
        self.line("subq $64, %rsp");
        self.line(format!("leaq {}(%rbp), %rax", destination));
        self.line("movq %rax, 0(%rsp)");
        self.line(format!("movq {}, %rax", field(source, STRING_PTR)));
        self.line("movq %rax, 24(%rsp)");
        self.line(format!("movq {}, %rax", field(source, STRING_LEN)));
        self.line("testq %rax, %rax");
        self.line("js .Lvega_string_invalid_owner");
        self.line("movq %rax, 32(%rsp)");
        self.line("addq $1, %rax");
        self.line("jo .Lvega_string_overflow");
        self.line("movq %rax, %rdi");
        self.line("call malloc@PLT");
        self.line("testq %rax, %rax");
        self.line("je .Lvega_string_alloc_failure");
        self.line("movq %rax, 8(%rsp)");
        self.line("movq 32(%rsp), %rdx");
        self.line("testq %rdx, %rdx");
        let copy_done = self.fresh_label("to_int_copy_done");
        self.line(format!("je {copy_done}"));
        self.line("movq 8(%rsp), %rdi");
        self.line("movq 24(%rsp), %rsi");
        self.line("call memcpy@PLT");
        self.label(copy_done);
        self.line("movq 8(%rsp), %rax");
        self.line("movq 32(%rsp), %rcx");
        self.line("movb $0, (%rax,%rcx)");
        self.line("call __errno_location@PLT");
        self.line("movl $0, (%rax)");
        self.line("movq 8(%rsp), %rdi");
        self.line("leaq 40(%rsp), %rsi");
        self.line("movl $10, %edx");
        self.line("call strtoll@PLT");
        self.line("movq %rax, 16(%rsp)");
        self.line("movq 40(%rsp), %rcx");
        self.line("cmpq 8(%rsp), %rcx");
        self.line(format!("je {parse_failed}"));
        self.line("cmpb $0, (%rcx)");
        self.line(format!("jne {parse_failed}"));
        self.line("call __errno_location@PLT");
        self.line("cmpl $34, (%rax)");
        self.line(format!("jne {parse_ok}"));
        self.line(format!("jmp {parse_failed}"));
        self.label(parse_ok);
        self.line("movq 0(%rsp), %r10");
        self.line("movq $1, 0(%r10)");
        self.line("movq 16(%rsp), %rax");
        self.line("movq %rax, 8(%r10)");
        self.line(format!("jmp {complete}"));
        self.label(parse_failed);
        self.line("movq 0(%rsp), %r10");
        for index in 0..frame_width(&result_type, None, self.drop_plans) {
            self.line(format!("movq $0, {}(%r10)", index * 8));
        }
        self.line("movq $0, 0(%r10)");
        self.line("leaq .Lvega_parse_error(%rip), %rax");
        self.line("movq %rax, 8(%r10)");
        self.line(format!("movq ${error_len}, 16(%r10)"));
        self.line("movq $0, 24(%r10)");
        self.line("movq $0, 32(%r10)");
        self.line("movq $0, 40(%r10)");
        self.line("movq $0, 48(%r10)");
        self.line("movq $1, 56(%r10)");
        self.label(complete);
        self.line("movq 8(%rsp), %rdi");
        self.line("call free@PLT");
        self.line("addq $64, %rsp");
        self.emitted.insert(call);
        Ok(())
    }

    fn emit_call(
        &mut self,
        call: ValueId,
        callee: crate::resource_ir::ResourceCallable,
        arguments: &[ValueId],
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        let expression = self.expression(call)?.clone();
        if matches!(&callee, crate::resource_ir::ResourceCallable::Named(name) if name == "to_string")
            && arguments.len() == 1
            && expression.ty == Type::String
            && matches!(&self.expression(arguments[0])?.ty, Type::I64 | Type::Bool)
        {
            let argument = arguments[0];
            self.emit_expression(argument, pending_moves)?;
            let owner = self.owner_for(call)?;
            self.line(format!("leaq {}(%rbp), %rdi", self.value_storage(call)?));
            self.line(format!(
                "movq {}, %rsi",
                field(self.value_storage(argument)?, 0)
            ));
            self.line(format!("movq ${}, %rdx", owner.function));
            self.line(format!("movq ${}, %rcx", owner.index));
            self.line(format!("movq ${}, %r8", owner_kind(owner.kind)));
            self.line(if self.expression(argument)?.ty == Type::I64 {
                "call lg_string_from_i64"
            } else {
                "call lg_string_from_bool"
            });
            self.emitted.insert(call);
            return Ok(());
        }
        if matches!(&callee, crate::resource_ir::ResourceCallable::Named(name) if name == "error") {
            return self.emit_error_value(call, arguments, pending_moves);
        }
        if let crate::resource_ir::ResourceCallable::Named(name) = &callee {
            if name == "Some" {
                let payload = option_payload_type(&expression.ty)
                    .filter(|_| is_supported_option_type(&expression.ty))
                    .ok_or_else(|| fail(self.function, "Some requiere Option con payload ASM"))?;
                if arguments.len() != 1 || self.expression(arguments[0])?.ty != *payload {
                    return Err(fail(
                        self.function,
                        "Some no coincide con el payload Option",
                    ));
                }
                let argument = arguments[0];
                self.emit_expression(argument, pending_moves)?;
                let destination = self.value_storage(call)?;
                self.line(format!("movq $1, {}", field(destination, 0)));
                for index in 0..record_words(payload, self.drop_plans)
                    .ok_or_else(|| fail(self.function, "payload Some sin layout"))?
                {
                    self.line(format!(
                        "movq {}, %rax",
                        field(self.value_storage(argument)?, index)
                    ));
                    self.line(format!("movq %rax, {}", field(destination, index + 1)));
                }
                return Ok(());
            }
            if name == "None" {
                if !arguments.is_empty()
                    || option_payload_type(&expression.ty)
                        .is_none_or(|_| !is_supported_option_type(&expression.ty))
                {
                    return Err(fail(self.function, "None requiere Option sin argumentos"));
                }
                let destination = self.value_storage(call)?;
                for index in 0..frame_width(&expression.ty, None, self.drop_plans) {
                    self.line(format!("movq $0, {}", field(destination, index)));
                }
                return Ok(());
            }
        }
        if let crate::resource_ir::ResourceCallable::Method { receiver, name } = &callee {
            if name == "to_int" {
                return self.emit_string_to_int(call, *receiver, arguments, pending_moves);
            }
            if name == "len"
                && arguments.is_empty()
                && self.expression(*receiver)?.ty == Type::String
                && expression.ty == Type::I64
            {
                self.emit_expression(*receiver, pending_moves)?;
                let source = self.value_storage(*receiver)?;
                let destination = self.value_storage(call)?;
                self.line(format!("movq {}, %rax", field(source, STRING_LEN)));
                self.line("testq %rax, %rax");
                self.line("js .Lvega_string_invalid_owner");
                self.line(format!("movq %rax, {}", field(destination, 0)));
                return Ok(());
            }
            let receiver_type = self.expression(*receiver)?.ty.clone();
            if matches!(name.as_str(), "is_some" | "is_none")
                && arguments.is_empty()
                && is_supported_option_type(&receiver_type)
                && expression.ty == Type::Bool
            {
                self.emit_expression(*receiver, pending_moves)?;
                let source = self.value_storage(*receiver)?;
                let destination = self.value_storage(call)?;
                self.line(format!("cmpq $0, {}", field(source, 0)));
                let none = self.fresh_label("option_predicate_none");
                let done = self.fresh_label("option_predicate_done");
                self.line(format!("je {none}"));
                self.line(format!("cmpq $1, {}", field(source, 0)));
                self.line("jne .Lvega_string_invalid_owner");
                self.line(format!(
                    "movq ${}, {}",
                    i32::from(name == "is_some"),
                    field(destination, 0)
                ));
                self.line(format!("jmp {done}"));
                self.label(none);
                self.line(format!(
                    "movq ${}, {}",
                    i32::from(name == "is_none"),
                    field(destination, 0)
                ));
                self.label(done);
                return Ok(());
            }
            if name == "is_empty"
                && arguments.is_empty()
                && is_supported_list_type(&receiver_type)
                && expression.ty == Type::Bool
            {
                let list = self.list_storage(*receiver)?;
                self.line(format!("cmpq $1, {}", field(list, LIST_I64_ACTIVE)));
                self.line("jne .Lvega_string_invalid_owner");
                self.line(format!("movq {}, %rax", field(list, LIST_I64_LEN)));
                self.line("testq %rax, %rax");
                self.line("js .Lvega_string_invalid_owner");
                self.line(format!("cmpq {}, %rax", field(list, LIST_I64_CAP)));
                self.line("ja .Lvega_string_invalid_owner");
                self.line("testq %rax, %rax");
                self.line("sete %al");
                self.line("movzbq %al, %rax");
                self.line(format!(
                    "movq %rax, {}",
                    field(self.value_storage(call)?, 0)
                ));
                return Ok(());
            }
            if name == "contains"
                && arguments.len() == 1
                && is_list_i64(&receiver_type)
                && self.expression(arguments[0])?.ty == Type::I64
                && expression.ty == Type::Bool
            {
                let list = self.list_storage(*receiver)?;
                let argument = arguments[0];
                self.emit_expression(argument, pending_moves)?;
                let needle = field(self.value_storage(argument)?, 0);
                let found = self.fresh_label("list_contains_found");
                let next = self.fresh_label("list_contains_next");
                let done = self.fresh_label("list_contains_done");
                self.line(format!("cmpq $1, {}", field(list, LIST_I64_ACTIVE)));
                self.line("jne .Lvega_string_invalid_owner");
                self.line(format!("movq {}, %rcx", field(list, LIST_I64_LEN)));
                self.line("testq %rcx, %rcx");
                self.line("js .Lvega_string_invalid_owner");
                self.line(format!("cmpq {}, %rcx", field(list, LIST_I64_CAP)));
                self.line("ja .Lvega_string_invalid_owner");
                self.line(format!("movq {}, %rsi", needle));
                self.line("xorq %rdx, %rdx");
                self.label(next.clone());
                self.line("cmpq %rcx, %rdx");
                self.line(format!("jae {done}"));
                self.line(format!("movq {}, %r10", field(list, 0)));
                self.line("testq %r10, %r10");
                self.line("je .Lvega_string_invalid_owner");
                self.line("cmpq (%r10,%rdx,8), %rsi");
                self.line(format!("je {found}"));
                self.line("incq %rdx");
                self.line(format!("jmp {next}"));
                self.label(found);
                self.line(format!("movq $1, {}", field(self.value_storage(call)?, 0)));
                self.line(format!("jmp {done}_store"));
                self.label(done.clone());
                self.line(format!("movq $0, {}", field(self.value_storage(call)?, 0)));
                self.label(format!("{done}_store"));
                return Ok(());
            }
            if matches!(name.as_str(), "is_ok" | "is_err")
                && arguments.is_empty()
                && expression.ty == Type::Bool
            {
                let receiver_ty = self.expression(*receiver)?.ty.clone();
                if is_supported_result_type(&receiver_ty, self.drop_plans) {
                    self.emit_expression(*receiver, pending_moves)?;
                    let source = self.value_storage(*receiver)?;
                    self.line(format!("cmpq $0, {}", field(source, 0)));
                    self.line("je 1f");
                    self.line(format!("cmpq $1, {}", field(source, 0)));
                    self.line("jne .Lvega_string_invalid_owner");
                    self.line(format!(
                        "movq ${}, {}",
                        i32::from(name == "is_ok"),
                        field(self.value_storage(call)?, 0)
                    ));
                    self.line("jmp 2f");
                    self.line("1:");
                    self.line(format!(
                        "movq ${}, {}",
                        i32::from(name == "is_err"),
                        field(self.value_storage(call)?, 0)
                    ));
                    self.line("2:");
                    return Ok(());
                }
            }
        }
        let name = match callee {
            crate::resource_ir::ResourceCallable::Method { receiver, name }
                if name == "unwrap"
                    && result_types(&self.expression(receiver)?.ty)
                        .is_some_and(|(ok, _)| ok == &expression.ty)
                    && is_supported_result_type(
                        &self.expression(receiver)?.ty,
                        self.drop_plans,
                    )
                    && arguments.is_empty() =>
            {
                self.emit_owned_expression(receiver, pending_moves)?;
                let source = self.value_storage(receiver)?;
                let destination = self.value_storage(call)?;
                self.line(format!("cmpq $1, {}", field(source, 0)));
                self.line("jne .Lvega_option_unwrap_failure");
                let width = result_payload_words(&expression.ty, self.drop_plans)
                    .ok_or_else(|| fail(self.function, "payload Ok sin layout"))?;
                for index in 0..width {
                    self.line(format!("movq {}, %rax", field(source + 8, index)));
                    self.line(format!("movq %rax, {}", field(destination, index)));
                    self.line(format!("movq $0, {}", field(source + 8, index)));
                }
                self.line(format!("movq $2, {}", field(source, 0)));
                self.emitted.insert(receiver);
                return Ok(());
            }
            crate::resource_ir::ResourceCallable::Method { receiver, name }
                if name == "unwrap"
                    && arguments.is_empty()
                    && option_payload_type(&self.expression(receiver)?.ty)
                        == Some(&expression.ty)
                    && is_supported_option_type(&self.expression(receiver)?.ty) =>
            {
                if let crate::resource_ir::ResourceValueOperation::Local(local) =
                    &self.expression(receiver)?.kind
                {
                    let local = *local;
                    if self.local_type(local)?.2 == Some(ParamMode::Read) {
                        return Err(fail(self.function, "no se puede mover un parámetro read"));
                    }
                    let source = self.frame.local(local)?;
                    let destination = self.value_storage(call)?;
                    self.line(format!("cmpq $1, {}", field(source, 0)));
                    self.line("jne .Lvega_option_unwrap_failure");
                    for index in 0..record_words(&expression.ty, self.drop_plans).unwrap_or(1) {
                        self.line(format!("movq {}, %rax", field(source, index + 1)));
                        self.line(format!("movq %rax, {}", field(destination, index)));
                        if !self.expression(receiver)?.ty.is_copy() {
                            self.line(format!("movq $0, {}", field(source, index + 1)));
                        }
                    }
                    if !self.expression(receiver)?.ty.is_copy() {
                        self.line(format!("movq $0, {}", field(source, 0)));
                        pending_moves.remove(&local);
                    }
                    self.emitted.insert(receiver);
                } else {
                    self.emit_expression(receiver, pending_moves)?;
                    let source = self.value_storage(receiver)?;
                    let destination = self.value_storage(call)?;
                    self.line(format!("cmpq $1, {}", field(source, 0)));
                    self.line("jne .Lvega_option_unwrap_failure");
                    for index in 0..record_words(&expression.ty, self.drop_plans).unwrap_or(1) {
                        self.line(format!("movq {}, %rax", field(source, index + 1)));
                        self.line(format!("movq %rax, {}", field(destination, index)));
                        if !self.expression(receiver)?.ty.is_copy() {
                            self.line(format!("movq $0, {}", field(source, index + 1)));
                        }
                    }
                    if !self.expression(receiver)?.ty.is_copy() {
                        self.line(format!("movq $0, {}", field(source, 0)));
                    }
                }
                return Ok(());
            }
            crate::resource_ir::ResourceCallable::Method { receiver, name }
                if name == "len"
                    && arguments.is_empty()
                    && is_supported_list_type(&self.expression(receiver)?.ty)
                    && expression.ty == Type::I64 =>
            {
                let list = self.list_storage(receiver)?;
                self.line(format!("cmpq $1, {}", field(list, LIST_I64_ACTIVE)));
                self.line("jne .Lvega_string_invalid_owner");
                self.line(format!("movq {}, %rax", field(list, LIST_I64_LEN)));
                self.line("testq %rax, %rax");
                self.line("js .Lvega_string_invalid_owner");
                self.line(format!("cmpq {}, %rax", field(list, LIST_I64_CAP)));
                self.line("ja .Lvega_string_invalid_owner");
                self.line(format!(
                    "movq %rax, {}",
                    field(self.value_storage(call)?, 0)
                ));
                return Ok(());
            }
            crate::resource_ir::ResourceCallable::Named(name) => name,
            _ => {
                return Err(fail(
                    self.function,
                    "llamada de método sin lowering ASM Resource",
                ))
            }
        };
        if name == "print" {
            if arguments.len() != 1 {
                return Err(fail(self.function, "print requiere un argumento"));
            }
            let argument = arguments[0];
            self.emit_expression(argument, pending_moves)?;
            match &self.expression(argument)?.ty {
                Type::String => {
                    let value = self.value_storage(argument)?;
                    let empty = self.fresh_label("print_string_empty");
                    self.line(format!("cmpq $0, {}", field(value, STRING_LEN)));
                    self.line(format!("je {empty}"));
                    self.line(format!("movq {}, %rdi", field(value, STRING_PTR)));
                    self.line("movq $1, %rsi");
                    self.line(format!("movq {}, %rdx", field(value, STRING_LEN)));
                    self.line("movq stdout@GOTPCREL(%rip), %rcx");
                    self.line("movq (%rcx), %rcx");
                    self.line("xorl %eax, %eax");
                    self.line("call fwrite@PLT");
                    self.label(empty);
                    self.line("movl $10, %edi");
                    self.line("call putchar@PLT");
                }
                Type::I64 => {
                    self.line(format!(
                        "movq {}, %rsi",
                        field(self.value_storage(argument)?, 0)
                    ));
                    self.line("leaq .Lvega_fmt_int(%rip), %rdi");
                    self.line("xorl %eax, %eax");
                    self.line("call printf@PLT");
                }
                Type::Bool => {
                    let is_true = self.fresh_label("print_true");
                    let done = self.fresh_label("print_bool_done");
                    self.line(format!(
                        "cmpq $0, {}",
                        field(self.value_storage(argument)?, 0)
                    ));
                    self.line(format!("jne {is_true}"));
                    self.line("leaq .Lvega_false(%rip), %rdi");
                    self.line("call puts@PLT");
                    self.line(format!("jmp {done}"));
                    self.label(is_true);
                    self.line("leaq .Lvega_true(%rip), %rdi");
                    self.line("call puts@PLT");
                    self.label(done);
                }
                other => return Err(fail(self.function, format!("print no soporta {:?}", other))),
            }
            return Ok(());
        }
        let callee_function = self
            .module
            .iter()
            .find(|candidate| candidate.name == name)
            .ok_or_else(|| {
                fail(
                    self.function,
                    format!("llamada externa no soportada: {name}"),
                )
            })?;
        if arguments.len() != callee_function.params.len() {
            return Err(fail(
                self.function,
                format!("aridad incompatible para {name}"),
            ));
        }
        for (argument, parameter) in arguments.iter().zip(&callee_function.params) {
            if parameter.mode == ParamMode::Own {
                self.emit_owned_expression(*argument, pending_moves)?;
            } else if parameter.mode == ParamMode::Read
                && is_supported_struct_type(&self.expression(*argument)?.ty, self.drop_plans)
            {
                // Struct read is passed by address below; materializing an
                // aggregate copy here would incorrectly imply ownership.
            } else if is_supported_map_type(&self.expression(*argument)?.ty) {
                self.map_storage(*argument)?;
            } else if is_supported_list_type(&self.expression(*argument)?.ty) {
                self.list_storage(*argument)?;
            } else {
                self.emit_expression(*argument, pending_moves)?;
            }
        }
        let mut register = 0usize;
        if callee_function.return_type == Type::String {
            if expression.ty != Type::String {
                return Err(fail(self.function, "tipo de retorno String incoherente"));
            }
            self.line(format!("leaq {}(%rbp), %rdi", self.value_storage(call)?));
            register = 1;
        } else if is_supported_map_type(&callee_function.return_type) {
            if !is_supported_map_type(&expression.ty) {
                return Err(fail(self.function, "tipo de retorno Map incoherente"));
            }
            self.line(format!("leaq {}(%rbp), %rdi", self.value_storage(call)?));
            register = 1;
        } else if is_supported_list_type(&callee_function.return_type) {
            if !is_supported_list_type(&expression.ty) {
                return Err(fail(self.function, "tipo de retorno List incoherente"));
            }
            self.line(format!("leaq {}(%rbp), %rdi", self.value_storage(call)?));
            register = 1;
        } else if is_supported_option_type(&callee_function.return_type) {
            if !is_supported_option_type(&expression.ty)
                || callee_function.return_type != expression.ty
            {
                return Err(fail(self.function, "tipo de retorno Option incoherente"));
            }
            self.line(format!("leaq {}(%rbp), %rdi", self.value_storage(call)?));
            register = 1;
        } else if is_supported_struct_type(&callee_function.return_type, self.drop_plans) {
            if !is_supported_struct_type(&expression.ty, self.drop_plans) {
                return Err(fail(self.function, "tipo de retorno Struct incoherente"));
            }
            self.line(format!("leaq {}(%rbp), %rdi", self.value_storage(call)?));
            register = 1;
        } else if is_supported_result_type(&callee_function.return_type, self.drop_plans) {
            if !is_supported_result_type(&expression.ty, self.drop_plans) {
                return Err(fail(self.function, "tipo de retorno Result incoherente"));
            }
            self.line(format!("leaq {}(%rbp), %rdi", self.value_storage(call)?));
            register = 1;
        }
        for (index, (argument, parameter)) in
            arguments.iter().zip(&callee_function.params).enumerate()
        {
            let local = callee_function
                .locals
                .get(parameter.local.0 as usize)
                .filter(|local| local.0 == parameter.local)
                .ok_or_else(|| {
                    fail(
                        self.function,
                        format!(
                            "parámetro LocalId {} inexistente en {name}",
                            parameter.local.0
                        ),
                    )
                })?;
            let argument_type = &self.expression(*argument)?.ty;
            if *argument_type != local.1 {
                return Err(fail(
                    self.function,
                    format!(
                        "argumento {} {:?} incompatible con parámetro LocalId {} {:?} en llamada a {name}",
                        index,
                        argument_type,
                        parameter.local.0,
                        local.1
                    ),
                ));
            }
            if local.1 == Type::String {
                match parameter.mode {
                    ParamMode::Read => {
                        if register + 1 >= 6 {
                            return Err(fail(self.function, "llamada excede registros ABI"));
                        }
                        let source = self.value_storage(*argument)?;
                        self.line(format!(
                            "movq {}, {}",
                            field(source, STRING_PTR),
                            crate::asm_codegen::ARG_REGS[register]
                        ));
                        self.line(format!(
                            "movq {}, {}",
                            field(source, STRING_LEN),
                            crate::asm_codegen::ARG_REGS[register + 1]
                        ));
                        register += 2;
                    }
                    ParamMode::Own => {
                        if register >= 6
                            || self.expression(*argument)?.access
                                != crate::resource_ir::ResourceAccess::Own
                        {
                            return Err(fail(
                                self.function,
                                "argumento String own no tiene transferencia verificada",
                            ));
                        }
                        self.line(format!(
                            "leaq {}(%rbp), {}",
                            self.value_storage(*argument)?,
                            crate::asm_codegen::ARG_REGS[register]
                        ));
                        register += 1;
                    }
                    ParamMode::Mut => {
                        return Err(fail(self.function, "parámetro String mut no soportado"))
                    }
                }
            } else if is_supported_map_type(&local.1) {
                if register >= 6 || self.expression(*argument)?.ty != local.1 {
                    return Err(fail(
                        self.function,
                        "argumento Map incompatible o ABI excedido",
                    ));
                }
                if parameter.mode == ParamMode::Own
                    && self.expression(*argument)?.access != crate::resource_ir::ResourceAccess::Own
                {
                    return Err(fail(
                        self.function,
                        "argumento Map own no tiene transferencia verificada",
                    ));
                }
                let source = if parameter.mode == ParamMode::Own {
                    self.value_storage(*argument)?
                } else {
                    self.map_storage(*argument)?
                };
                self.line(format!(
                    "leaq {}(%rbp), {}",
                    source,
                    crate::asm_codegen::ARG_REGS[register]
                ));
                register += 1;
            } else if is_supported_list_type(&local.1) {
                if register >= 6 || self.expression(*argument)?.ty != local.1 {
                    return Err(fail(
                        self.function,
                        "argumento List incompatible o ABI excedido",
                    ));
                }
                if parameter.mode == ParamMode::Own
                    && self.expression(*argument)?.access != crate::resource_ir::ResourceAccess::Own
                {
                    return Err(fail(
                        self.function,
                        "argumento List own no tiene transferencia verificada",
                    ));
                }
                if parameter.mode == ParamMode::Mut {
                    return Err(fail(self.function, "parámetro List mut no soportado"));
                }
                let source = if parameter.mode == ParamMode::Own {
                    self.value_storage(*argument)?
                } else {
                    self.list_storage(*argument)?
                };
                self.line(format!(
                    "leaq {}(%rbp), {}",
                    source,
                    crate::asm_codegen::ARG_REGS[register]
                ));
                register += 1;
            } else if is_supported_struct_type(&local.1, self.drop_plans) {
                if register >= 6 {
                    return Err(fail(
                        self.function,
                        "argumento Struct excede los registros ABI",
                    ));
                }
                if parameter.mode == ParamMode::Own {
                    if self.expression(*argument)?.access != crate::resource_ir::ResourceAccess::Own
                    {
                        return Err(fail(
                            self.function,
                            "argumento Struct own no tiene transferencia verificada",
                        ));
                    }
                    self.line(format!(
                        "leaq {}(%rbp), {}",
                        self.value_storage(*argument)?,
                        crate::asm_codegen::ARG_REGS[register]
                    ));
                } else if parameter.mode == ParamMode::Read {
                    let source = match self.expression(*argument)?.kind {
                        crate::resource_ir::ResourceValueOperation::Local(local) => {
                            self.frame.local(local)?
                        }
                        crate::resource_ir::ResourceValueOperation::Field { .. } => {
                            let (local, offset, field_ty) = self.local_field_location(*argument)?;
                            if field_ty != self.expression(*argument)?.ty {
                                return Err(fail(
                                    self.function,
                                    "lectura Struct de campo con tipo/layout incoherente",
                                ));
                            }
                            self.frame.local(local)? + offset
                        }
                        _ => {
                            return Err(fail(
                                self.function,
                                "Struct read debe provenir de un lugar verificado",
                            ))
                        }
                    };
                    self.line(format!(
                        "leaq {}(%rbp), {}",
                        source,
                        crate::asm_codegen::ARG_REGS[register]
                    ));
                } else {
                    return Err(fail(self.function, "parámetro Struct mut no soportado"));
                }
                register += 1;
            } else if is_supported_result_type(&local.1, self.drop_plans) {
                if parameter.mode != ParamMode::Own
                    || register >= 6
                    || self.expression(*argument)?.access != crate::resource_ir::ResourceAccess::Own
                {
                    return Err(fail(
                        self.function,
                        "argumento Result requiere transferencia own verificada",
                    ));
                }
                self.line(format!(
                    "leaq {}(%rbp), {}",
                    self.value_storage(*argument)?,
                    crate::asm_codegen::ARG_REGS[register]
                ));
                register += 1;
            } else {
                if register >= 6 {
                    return Err(fail(self.function, "llamada excede registros ABI"));
                }
                self.line(format!(
                    "movq {}, {}",
                    field(self.value_storage(*argument)?, 0),
                    crate::asm_codegen::ARG_REGS[register]
                ));
                register += 1;
            }
        }
        let target = self
            .symbols
            .get(&name)
            .ok_or_else(|| fail(self.function, format!("símbolo ausente para {name}")))?;
        self.line(format!("call {target}"));
        if expression.ty == Type::String {
            if callee_function.return_type != Type::String {
                return Err(fail(self.function, "retorno String incompatible"));
            }
        } else if is_supported_map_type(&expression.ty) {
            if !is_supported_map_type(&callee_function.return_type) {
                return Err(fail(self.function, "retorno Map incompatible"));
            }
        } else if is_supported_list_type(&expression.ty) {
            if !is_supported_list_type(&callee_function.return_type) {
                return Err(fail(self.function, "retorno List incompatible"));
            }
        } else if is_supported_option_type(&expression.ty) {
            if !is_supported_option_type(&callee_function.return_type)
                || callee_function.return_type != expression.ty
            {
                return Err(fail(self.function, "retorno Option incompatible"));
            }
        } else if is_supported_struct_type(&expression.ty, self.drop_plans) {
            if !is_supported_struct_type(&callee_function.return_type, self.drop_plans) {
                return Err(fail(self.function, "retorno Struct incompatible"));
            }
        } else if is_supported_result_type(&expression.ty, self.drop_plans) {
            if !is_supported_result_type(&callee_function.return_type, self.drop_plans) {
                return Err(fail(self.function, "retorno Result incompatible"));
            }
        } else if expression.ty != Type::Unit {
            self.line(format!(
                "movq %rax, {}",
                field(self.value_storage(call)?, 0)
            ));
        }
        Ok(())
    }

    fn emit_terminator(
        &mut self,
        block_id: u32,
        terminator: &OwnershipTerminator,
        pending_moves: &mut BTreeSet<LocalId>,
    ) -> Result<(), String> {
        match terminator {
            OwnershipTerminator::Jump(target) => {
                self.line(format!("jmp {}", self.block_label(*target)))
            }
            OwnershipTerminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                self.emit_expression(*condition, pending_moves)?;
                self.line(format!(
                    "cmpq $0, {}",
                    field(self.value_storage(*condition)?, 0)
                ));
                self.line(format!("jne {}", self.block_label(*then_block)));
                self.line(format!("jmp {}", self.block_label(*else_block)));
            }
            OwnershipTerminator::ForNext {
                iterable,
                pattern,
                mutable,
                body,
                exit,
            } => {
                let list_type = self.expression(*iterable)?.ty.clone();
                let element_type = list_element_type(&list_type)
                    .ok_or_else(|| fail(self.function, "ForNext requiere un List tipado"))?;
                let supported_element = element_type == &Type::I64
                    || is_supported_struct_type(element_type, self.drop_plans);
                if !is_supported_list_type(&list_type) || !supported_element || *mutable {
                    return Err(fail(
                        self.function,
                        format!("ForNext ASM requiere iteración read de List[Int] o List[Struct] verificado, recibió {list_type:?}"),
                    ));
                }
                let binding = match pattern {
                    crate::verified_ir::FrontendPattern::Bind(local)
                        if self.local_type(*local)?.1 == *element_type =>
                    {
                        Some(*local)
                    }
                    crate::verified_ir::FrontendPattern::Wildcard => None,
                    _ => {
                        return Err(fail(
                            self.function,
                            "patrón ForNext ASM incompatible con el elemento List",
                        ))
                    }
                };
                let list = self.list_storage(*iterable)?;
                let index_slot = *self.frame.for_indices.get(&block_id).ok_or_else(|| {
                    fail(
                        self.function,
                        "ForNext no tiene estado de iterador en el frame",
                    )
                })?;
                let initialize = self.fresh_label("for_next_initialize");
                let ready = self.fresh_label("for_next_ready");
                let done = self.fresh_label("for_next_done");
                self.line(format!("cmpq $1, {}", field(list, LIST_I64_ACTIVE)));
                self.line("jne .Lvega_string_invalid_owner");
                self.line(format!("movq {}, %rax", field(index_slot, 0)));
                self.line("testq %rax, %rax");
                self.line(format!("js {initialize}"));
                self.line(format!("jmp {ready}"));
                self.label(initialize);
                self.line(format!("movq $0, {}", field(index_slot, 0)));
                self.label(ready);
                self.line(format!("movq {}, %rax", field(index_slot, 0)));
                self.line("testq %rax, %rax");
                self.line("js .Lvega_string_invalid_owner");
                self.line(format!("movq {}, %rcx", field(list, LIST_I64_LEN)));
                self.line("testq %rcx, %rcx");
                self.line("js .Lvega_string_invalid_owner");
                self.line(format!("cmpq {}, %rcx", field(list, LIST_I64_CAP)));
                self.line("ja .Lvega_string_invalid_owner");
                self.line("cmpq %rcx, %rax");
                self.line(format!("jae {done}"));
                if let Some(local) = binding {
                    self.line(format!("movq {}, %rcx", field(list, 0)));
                    self.line("testq %rcx, %rcx");
                    self.line("je .Lvega_string_invalid_owner");
                    let destination = self.frame.local(local)?;
                    if element_type == &Type::I64 {
                        self.line("movq (%rcx,%rax,8), %rdx");
                        self.line(format!("movq %rdx, {}", field(destination, 0)));
                    } else {
                        let words = record_words(element_type, self.drop_plans)
                            .ok_or_else(|| fail(self.function, "elemento List sin layout"))?;
                        self.line(format!("imulq ${}, %rax", words * 8));
                        self.line("jo .Lvega_string_invalid_owner");
                        self.line("addq %rax, %rcx");
                        for index in STRUCT_HEADER_WORDS..words {
                            self.line(format!("movq {}(%rcx), %rdx", index * 8));
                            self.line(format!("movq %rdx, {}", field(destination, index)));
                        }
                    }
                }
                self.line(format!("incq {}", field(index_slot, 0)));
                self.line(format!("jmp {}", self.block_label(*body)));
                self.label(done);
                self.line(format!("movq $-1, {}", field(index_slot, 0)));
                self.line(format!("jmp {}", self.block_label(*exit)));
            }
            OwnershipTerminator::Match {
                scrutinee,
                arms,
                otherwise,
            } => {
                let ty = self.expression(*scrutinee)?.ty.clone();
                let result_match = is_supported_result_type(&ty, self.drop_plans);
                let option_match = is_supported_option_type(&ty);
                if !result_match && !option_match {
                    return Err(fail(
                        self.function,
                        "Match ASM requiere Result u Option con payload soportado",
                    ));
                }
                self.emit_expression(*scrutinee, pending_moves)?;
                let source = self.value_storage(*scrutinee)?;
                for (pattern, target) in arms {
                    let crate::verified_ir::FrontendPattern::Variant { name, args } = pattern
                    else {
                        return Err(fail(
                            self.function,
                            "Match Result ASM requiere patrones Ok/Err",
                        ));
                    };
                    let option_i64 = matches!(
                        &ty,
                        Type::Vega { head, args, .. }
                            if head == "Option" && args.as_slice() == [Type::I64]
                    );
                    if option_i64 && name == "Some" && args.len() == 1 {
                        let binding = match &args[0] {
                            crate::verified_ir::FrontendPattern::Bind(local)
                                if self.local_type(*local)?.1 == Type::I64 =>
                            {
                                Some(*local)
                            }
                            crate::verified_ir::FrontendPattern::Wildcard => None,
                            _ => {
                                return Err(fail(
                                    self.function,
                                    "Some de Option[Int] requiere binding Int o wildcard",
                                ))
                            }
                        };
                        let some = self.fresh_label("match_option_some");
                        let after_some = self.fresh_label("match_option_after_some");
                        self.line(format!("cmpq $1, {}", field(source, 0)));
                        self.line(format!("je {some}"));
                        self.line(format!("cmpq $0, {}", field(source, 0)));
                        self.line("jne .Lvega_string_invalid_owner");
                        self.line(format!("jmp {after_some}"));
                        self.label(some);
                        if let Some(local) = binding {
                            self.line(format!("movq {}, %rax", field(source, 1)));
                            self.line(format!("movq %rax, {}", field(self.frame.local(local)?, 0)));
                        }
                        self.line(format!("jmp {}", self.block_label(*target)));
                        self.label(after_some);
                        continue;
                    }
                    if option_i64 && name == "None" && args.is_empty() {
                        self.line(format!("cmpq $0, {}", field(source, 0)));
                        self.line(format!("je {}", self.block_label(*target)));
                        self.line(format!("cmpq $1, {}", field(source, 0)));
                        self.line("jne .Lvega_string_invalid_owner");
                        continue;
                    }
                    if option_i64 {
                        return Err(fail(
                            self.function,
                            "Match Option[Int] ASM solo admite Some(payload) y None",
                        ));
                    }
                    let expected = if result_match {
                        if args.len() > 1 || !matches!(name.as_str(), "Ok" | "Err") {
                            return Err(fail(self.function, "patrón Result ASM inválido"));
                        }
                        i32::from(name == "Ok")
                    } else {
                        if args.len() > 1 || !matches!(name.as_str(), "Some" | "None") {
                            return Err(fail(self.function, "patrón Option ASM inválido"));
                        }
                        i32::from(name == "Some")
                    };
                    self.line(format!("cmpq ${}, {}", expected, field(source, 0)));
                    if result_match {
                        let matched = self.fresh_label("match_result_payload");
                        let next_arm = self.fresh_label("match_result_next");
                        self.line(format!("je {matched}"));
                        self.line(format!("jmp {next_arm}"));
                        self.label(matched);
                        if let Some(crate::verified_ir::FrontendPattern::Bind(local)) = args.first()
                        {
                            let (ok_ty, err_ty) = result_types(&ty)
                                .ok_or_else(|| fail(self.function, "Result sin payloads"))?;
                            let payload_ty = if name == "Ok" { ok_ty } else { err_ty };
                            let binding_ty = &self.local_type(*local)?.1;
                            if binding_ty != payload_ty || payload_ty == &Type::Unit {
                                return Err(fail(
                                    self.function,
                                    "binding de variante Result no coincide con su payload",
                                ));
                            }
                            if payload_ty.is_copy() {
                                let width = result_payload_words(payload_ty, self.drop_plans)
                                    .ok_or_else(|| {
                                        fail(self.function, "payload Result sin layout verificado")
                                    })?;
                                let destination = self.frame.local(*local)?;
                                for index in 0..width {
                                    self.line(format!("movq {}, %rax", field(source + 8, index)));
                                    self.line(format!("movq %rax, {}", field(destination, index)));
                                }
                            }
                        } else if !matches!(
                            args.as_slice(),
                            [crate::verified_ir::FrontendPattern::Wildcard] | []
                        ) {
                            return Err(fail(
                                self.function,
                                "patrón Result ASM requiere binding o wildcard",
                            ));
                        }
                        self.line(format!("jmp {}", self.block_label(*target)));
                        self.label(next_arm);
                    } else {
                        self.line(format!("je {}", self.block_label(*target)));
                    }
                }
                self.line(format!("jmp {}", self.block_label(*otherwise)));
            }
            OwnershipTerminator::Try {
                operand,
                result: try_value,
                success,
                error,
                error_conversion,
            } => {
                let operand_ty = self.expression(*operand)?.ty.clone();
                if let Some(payload_ty) = option_payload_type(&operand_ty)
                    .filter(|_| is_supported_option_type(&operand_ty))
                {
                    let return_payload = option_payload_type(&self.resources.return_type)
                        .filter(|_| is_supported_option_type(&self.resources.return_type))
                        .ok_or_else(|| {
                            fail(self.function, "? de Option requiere retorno Option")
                        })?;
                    if payload_ty != return_payload
                        || self.expression(*try_value)?.ty != *payload_ty
                    {
                        return Err(fail(
                            self.function,
                            "? de Option requiere payload y retorno compatibles",
                        ));
                    }
                    self.emit_owned_expression(*operand, pending_moves)?;
                    let source = self.value_storage(*operand)?;
                    let success_label = self.fresh_label("try_option_some");
                    self.line(format!("cmpq $1, {}", field(source, 0)));
                    self.line(format!("je {success_label}"));
                    self.line(format!("cmpq $0, {}", field(source, 0)));
                    self.line("jne .Lvega_string_invalid_owner");
                    self.line(format!("jmp {}", self.block_label(*error)));
                    self.label(success_label);
                    let payload_width = record_words(payload_ty, self.drop_plans)
                        .ok_or_else(|| fail(self.function, "payload Option sin layout"))?;
                    let destination = self.value_storage(*try_value)?;
                    for index in 0..payload_width {
                        self.line(format!("movq {}, %rax", field(source + 8, index)));
                        self.line(format!("movq %rax, {}", field(destination, index)));
                        self.line(format!("movq $0, {}", field(source + 8, index)));
                    }
                    self.line(format!("movq $0, {}", field(source, 0)));
                    self.emitted.insert(*try_value);
                    self.line(format!("jmp {}", self.block_label(*success)));
                    return Ok(());
                }
                let (ok_ty, err_ty) = result_types(&operand_ty)
                    .filter(|_| is_supported_result_type(&operand_ty, self.drop_plans))
                    .ok_or_else(|| fail(self.function, "? requiere Result con layout/Drop ASM"))?;
                let (_, return_err) = result_types(&self.resources.return_type)
                    .filter(|_| {
                        is_supported_result_type(&self.resources.return_type, self.drop_plans)
                    })
                    .ok_or_else(|| fail(self.function, "la función con ? debe retornar Result"))?;
                let conversion = error_conversion.as_ref().filter(|conversion| {
                    conversion.source == *err_ty && conversion.destination == *return_err
                });
                if err_ty != return_err && conversion.is_none() {
                    return Err(fail(
                        self.function,
                        "? requiere un From resuelto y verificado en el IR",
                    ));
                }
                if self.expression(*try_value)?.ty != *ok_ty {
                    return Err(fail(
                        self.function,
                        "payload Ok de ? no coincide con el retorno",
                    ));
                }
                self.emit_owned_expression(*operand, pending_moves)?;
                let source = self.value_storage(*operand)?;
                let success_label = self.fresh_label("try_ok");
                self.line(format!("cmpq $1, {}", field(source, 0)));
                self.line(format!("je {success_label}"));
                self.line(format!("cmpq $0, {}", field(source, 0)));
                self.line("jne .Lvega_string_invalid_owner");
                self.line(format!("jmp {}", self.block_label(*error)));
                self.label(success_label);
                let payload_width = result_payload_words(ok_ty, self.drop_plans)
                    .ok_or_else(|| fail(self.function, "payload Ok sin layout ASM"))?;
                let destination = self.value_storage(*try_value)?;
                for index in 0..payload_width {
                    self.line(format!("movq {}, %rax", field(source + 8, index)));
                    self.line(format!("movq %rax, {}", field(destination, index)));
                    self.line(format!("movq $0, {}", field(source + 8, index)));
                }
                self.line(format!("movq $2, {}", field(source, 0)));
                self.emitted.insert(*try_value);
                self.line(format!("jmp {}", self.block_label(*success)));
            }
            OwnershipTerminator::Propagate {
                operand,
                result: _,
                error_conversion,
            } => {
                let operand_ty = self.expression(*operand)?.ty.clone();
                if let Some(payload_ty) = option_payload_type(&operand_ty)
                    .filter(|_| is_supported_option_type(&operand_ty))
                {
                    if option_payload_type(&self.resources.return_type)
                        .filter(|_| is_supported_option_type(&self.resources.return_type))
                        != Some(payload_ty)
                        || error_conversion.is_some()
                    {
                        return Err(fail(
                            self.function,
                            "propagación de Option requiere retorno Option del mismo payload",
                        ));
                    }
                    let return_slot = self
                        .frame
                        .option_return_pointer
                        .ok_or_else(|| fail(self.function, "falta slot sret Option"))?;
                    let width = frame_width(&self.resources.return_type, None, self.drop_plans);
                    self.line(format!("movq {}, %r10", field(return_slot, 0)));
                    self.line("testq %r10, %r10");
                    self.line("je .Lvega_string_invalid_owner");
                    for index in 0..width {
                        self.line(format!("movq $0, {}(%r10)", index * 8));
                    }
                    self.line(format!("jmp .Lvega_{}_return", self.function_index));
                    return Ok(());
                }
                let (_, err_ty) = result_types(&operand_ty)
                    .filter(|_| is_supported_result_type(&operand_ty, self.drop_plans))
                    .ok_or_else(|| fail(self.function, "propagación requiere Result"))?;
                let (_, return_err) = result_types(&self.resources.return_type)
                    .filter(|_| {
                        is_supported_result_type(&self.resources.return_type, self.drop_plans)
                    })
                    .ok_or_else(|| fail(self.function, "la función debe retornar Result"))?;
                let conversion = error_conversion.as_ref().filter(|conversion| {
                    conversion.source == *err_ty && conversion.destination == *return_err
                });
                if err_ty != return_err && conversion.is_none() {
                    return Err(fail(
                        self.function,
                        "propagación Result requiere un From resuelto y verificado",
                    ));
                }
                let source = self.value_storage(*operand)?;
                let return_slot = self
                    .frame
                    .result_return_pointer
                    .ok_or_else(|| fail(self.function, "falta slot sret para propagación"))?;
                let error_payload_width = result_payload_words(err_ty, self.drop_plans)
                    .ok_or_else(|| fail(self.function, "payload Err sin layout ASM"))?;
                let return_width = frame_width(&self.resources.return_type, None, self.drop_plans);
                let is_error = self.fresh_label("try_propagate_error");
                self.line(format!("cmpq $0, {}", field(source, 0)));
                self.line(format!("je {is_error}"));
                self.line("jmp .Lvega_string_invalid_owner");
                self.label(is_error);
                self.line(format!("movq {}, %r10", field(return_slot, 0)));
                self.line("testq %r10, %r10");
                self.line("je .Lvega_string_invalid_owner");
                if let Some(conversion) = conversion {
                    let destination_width = frame_width(return_err, None, self.drop_plans);
                    if destination_width > return_width.saturating_sub(1) {
                        return Err(fail(
                            self.function,
                            "payload convertido excede layout Result",
                        ));
                    }
                    self.line("movq $0, (%r10)");
                    self.line("leaq 8(%r10), %rdi");
                    let payload = source + 8;
                    let target_register = &crate::asm_codegen::ARG_REGS[1];
                    if *err_ty == Type::String && conversion.parameter_mode == ParamMode::Read {
                        self.line(format!("movq {}, %rsi", field(payload, STRING_PTR)));
                        self.line(format!("movq {}, %rdx", field(payload, STRING_LEN)));
                    } else if is_supported_struct_type(err_ty, self.drop_plans)
                        || *err_ty == Type::String
                        || is_error_type(err_ty)
                        || is_supported_map_type(err_ty)
                        || is_supported_list_type(err_ty)
                    {
                        self.line(format!("leaq {}(%rbp), {}", payload, target_register));
                    } else if error_payload_width == 1
                        && conversion.parameter_mode == ParamMode::Read
                    {
                        self.line(format!("movq {}, {}", field(payload, 0), target_register));
                    } else {
                        return Err(fail(
                            self.function,
                            "From ASM requiere payload propietario con ABI verificado",
                        ));
                    }
                    let target = self
                        .symbols
                        .get(&conversion.function)
                        .ok_or_else(|| fail(self.function, "símbolo ASM ausente para From"))?;
                    self.line(format!("call {target}"));
                    if conversion.parameter_mode == ParamMode::Own {
                        for index in 0..error_payload_width {
                            self.line(format!("movq $0, {}", field(payload, index)));
                        }
                        self.line(format!("movq $2, {}", field(source, 0)));
                    } else {
                        self.emit_result_drop(source, &operand_ty, 0, 0, true)?;
                    }
                } else {
                    self.line("movq $0, (%r10)");
                    for index in 0..return_width.saturating_sub(1).min(error_payload_width) {
                        self.line(format!("movq {}, %rax", field(source + 8, index)));
                        self.line(format!("movq %rax, {}(%r10)", 8 + index * 8));
                        self.line(format!("movq $0, {}", field(source + 8, index)));
                    }
                    self.line(format!("movq $2, {}", field(source, 0)));
                }
                self.line(format!("jmp .Lvega_{}_return", self.function_index));
            }
            OwnershipTerminator::Return(value) => {
                if let Some(value) = value {
                    match &self.resources.return_type {
                        Type::String => {
                            self.emit_owned_expression(*value, pending_moves)?;
                            self.move_record_to_pointer(
                                self.value_storage(*value)?,
                                self.frame
                                    .string_return_pointer
                                    .ok_or_else(|| fail(self.function, "falta slot sret"))?,
                            );
                        }
                        ty if is_supported_map_type(ty) => {
                            self.emit_owned_expression(*value, pending_moves)?;
                            self.move_map_record_to_pointer(
                                self.value_storage(*value)?,
                                self.frame.map_return_pointer.ok_or_else(|| {
                                    fail(self.function, "falta slot de retorno Map")
                                })?,
                            );
                        }
                        ty if is_supported_list_type(ty) => {
                            self.emit_owned_expression(*value, pending_moves)?;
                            self.move_list_record_to_pointer(
                                self.value_storage(*value)?,
                                self.frame.list_return_pointer.ok_or_else(|| {
                                    fail(self.function, "falta slot de retorno List")
                                })?,
                            );
                        }
                        ty if is_supported_option_type(ty) => {
                            self.emit_expression(*value, pending_moves)?;
                            let source = self.value_storage(*value)?;
                            let return_slot = self
                                .frame
                                .option_return_pointer
                                .ok_or_else(|| fail(self.function, "falta slot sret Option"))?;
                            self.line(format!("movq {}, %r10", field(return_slot, 0)));
                            self.line("testq %r10, %r10");
                            self.line("je .Lvega_string_invalid_owner");
                            for index in 0..frame_width(ty, None, self.drop_plans) {
                                self.line(format!("movq {}, %rax", field(source, index)));
                                self.line(format!("movq %rax, {}(%r10)", index * 8));
                                self.line(format!("movq $0, {}", field(source, index)));
                            }
                        }
                        ty if is_supported_struct_type(ty, self.drop_plans) => {
                            self.emit_owned_expression(*value, pending_moves)?;
                            self.move_aggregate_to_pointer(
                                self.value_storage(*value)?,
                                self.frame
                                    .struct_return_pointer
                                    .ok_or_else(|| fail(self.function, "falta slot sret Struct"))?,
                                ty,
                            )?;
                        }
                        ty if is_supported_result_type(ty, self.drop_plans) => {
                            self.emit_owned_expression(*value, pending_moves)?;
                            self.move_result_to_pointer(
                                self.value_storage(*value)?,
                                self.frame
                                    .result_return_pointer
                                    .ok_or_else(|| fail(self.function, "falta slot sret Result"))?,
                                ty,
                            )?;
                        }
                        Type::I64 | Type::Bool => {
                            self.emit_expression(*value, pending_moves)?;
                            self.line(format!(
                                "movq {}, %rax",
                                field(self.value_storage(*value)?, 0)
                            ));
                        }
                        _ => {
                            return Err(fail(
                                self.function,
                                "tipo de retorno no soportado por ASM String",
                            ))
                        }
                    }
                } else {
                    self.line("xorl %eax, %eax");
                }
                if self.resources.name == "main"
                    && self.module.iter().any(|function| {
                        function.locals.iter().any(|local| {
                            is_supported_map_type(&local.1) || is_supported_list_type(&local.1)
                        }) || function.values.iter().any(|expression| {
                            is_supported_map_type(&expression.ty)
                                || is_supported_list_type(&expression.ty)
                        })
                    })
                {
                    self.line("call lg_map_i64_verify_ids");
                }
                self.line(format!("jmp .Lvega_{}_return", self.function_index));
            }
            OwnershipTerminator::Unreachable => self.line("ud2"),
        }
        Ok(())
    }
}

#[cfg(test)]
mod capability_inventory_tests {
    use super::*;
    use crate::resource_ir::{ResourceAccess, ResourceValue, ResourceValueOperation};
    use crate::verified_ir::{Constant, InstructionKind};

    fn fixture_resources(path: &std::path::Path) -> crate::resource_ir::ResourceSsaModule {
        let source = std::fs::read_to_string(path).expect("read fixture");
        let tokens = crate::lexer::Lexer::new(&source)
            .tokenize()
            .expect("fixture tokens");
        let program = crate::parser::Parser::new(tokens)
            .parse_program()
            .expect("fixture AST");
        let contracts = std::fs::read_to_string("contracts/externals.vgc")
            .ok()
            .map(|text| crate::contracts::ContractRegistry::parse(&text).expect("contracts"))
            .unwrap_or_default();
        let (type_errors, facts) = crate::typeck::analyze_with_contracts(&program, contracts);
        assert!(type_errors.is_empty(), "{path:?}: {type_errors:#?}");
        let (ownership_errors, ownership_facts) =
            crate::checker::check_program_with_facts(&program, facts.clone());
        assert!(
            ownership_errors.is_empty(),
            "{path:?}: {ownership_errors:#?}"
        );
        crate::ir_lowering::lower(&program, &facts, &ownership_facts)
            .expect("verified IR")
            .resource_ssa
            .expect("Resource SSA")
    }

    fn instruction_tag(instruction: &InstructionKind) -> &'static str {
        use InstructionKind as I;
        match instruction {
            I::Allocate {
                kind: crate::resource_ir::ContainerKind::List,
                ..
            } => "Allocate.List",
            I::Allocate {
                kind: crate::resource_ir::ContainerKind::Map,
                ..
            } => "Allocate.Map",
            I::AllocateString { .. } => "AllocateString",
            I::ConstructStruct { .. } => "ConstructStruct",
            I::ConstructResult { .. } => "ConstructResult",
            I::ListInsert { .. } => "ListInsert",
            I::ListClone { .. } => "ListClone",
            I::MapInsert { .. } => "MapInsert",
            I::MapRead { .. } => "MapRead",
            I::ListMutate { .. } => "ListMutate",
            I::ListRead { .. } => "ListRead",
            I::MapMutate { .. } => "MapMutate",
            I::InitializeOwner { .. } => "InitializeOwner",
            I::ReadOwner { .. } => "ReadOwner",
            I::MoveOwner { .. } => "MoveOwner",
            I::BorrowOwner { .. } => "BorrowOwner",
            I::EndResourceBorrow { .. } => "EndResourceBorrow",
            I::DropOwner { .. } => "DropOwner",
            I::AssignOwner { .. } => "AssignOwner",
            I::AssignLocal { .. } => "AssignLocal",
            I::AssignPlace { .. } => "AssignPlace",
            I::BindPattern { .. } => "BindPattern",
            I::Invoke { .. } => "Invoke",
            I::Evaluate(_) => "Evaluate",
            I::AssumeVariant { .. } => "AssumeVariant",
            I::MapClone { .. } => "MapClone",
            I::Const { .. } => "Const",
            I::LoadCopy { .. } => "LoadCopy",
            I::Store { .. } => "Store",
            I::MoveOut { .. } => "MoveOut",
            I::Borrow { .. } => "Borrow",
            I::EndBorrow { .. } => "EndBorrow",
            I::Unary { .. } => "Unary",
            I::Binary { .. } => "Binary",
            I::Call { .. } => "Call",
            I::Print { .. } => "Print",
            I::Drop { .. } => "Drop",
        }
    }

    fn value_tag(value: &ResourceValue) -> String {
        use ResourceValueOperation as V;
        match &value.kind {
            V::Bool(_) => "Value.Bool".into(),
            V::I64(_) => "Value.I64".into(),
            V::F64Bits(_) => "Value.F64Bits".into(),
            V::String(_) => "Value.String".into(),
            V::Local(_) => "Value.Local".into(),
            V::Symbol(name) if name == "None" => "Value.Symbol.None".into(),
            V::Symbol(name) if name == "unit" => "Value.Symbol.unit".into(),
            V::Symbol(_) => "Value.Symbol.other".into(),
            V::Unary { .. } => "Value.Unary".into(),
            V::Binary { .. } => "Value.Binary".into(),
            V::Call { .. } => "Value.Call".into(),
            V::Field { .. } => "Value.Field".into(),
            V::Index { .. } => "Value.Index".into(),
            V::Try(_) => "Value.Try".into(),
            V::Await(_) => "Value.Await".into(),
            V::Lambda { .. } => "Value.Lambda".into(),
            V::List(_) => "Value.List".into(),
            V::Map(_) => "Value.Map".into(),
        }
    }

    fn terminator_tag(terminator: &OwnershipTerminator) -> &'static str {
        match terminator {
            OwnershipTerminator::Jump(_) => "Terminator.Jump",
            OwnershipTerminator::Branch { .. } => "Terminator.Branch",
            OwnershipTerminator::Match { .. } => "Terminator.Match",
            OwnershipTerminator::ForNext { .. } => "Terminator.ForNext",
            OwnershipTerminator::Try { .. } => "Terminator.Try",
            OwnershipTerminator::Return(_) => "Terminator.Return",
            OwnershipTerminator::Propagate { .. } => "Terminator.Propagate",
            OwnershipTerminator::Unreachable => "Terminator.Unreachable",
        }
    }

    fn instruction_mentions_type(
        instruction: &InstructionKind,
        function: &crate::resource_ir::ResourceSsaFunction,
        specialization: &str,
    ) -> bool {
        let value_has_type = |id: crate::verified_ir::ValueId| {
            function
                .values
                .iter()
                .find(|value| value.id == id)
                .is_some_and(|value| type_key(&value.ty) == specialization)
        };
        let local_has_type = |id: crate::verified_ir::LocalId| {
            function
                .locals
                .iter()
                .find(|(local, _, _)| *local == id)
                .is_some_and(|(_, ty, _)| type_key(ty) == specialization)
        };
        let function_has_type = function
            .locals
            .iter()
            .any(|(_, ty, _)| type_key(ty) == specialization)
            || function
                .values
                .iter()
                .any(|value| type_key(&value.ty) == specialization);
        use InstructionKind as I;
        match instruction {
            I::Allocate { value, .. } | I::AllocateString { value, .. } => value_has_type(*value),
            I::ConstructStruct {
                value, arguments, ..
            } => value_has_type(*value) || arguments.iter().copied().any(value_has_type),
            I::ConstructResult { value, payload, .. } => {
                value_has_type(*value) || value_has_type(*payload)
            }
            I::ListInsert {
                container, element, ..
            } => value_has_type(*container) || value_has_type(*element),
            I::ListClone { call, source, .. } | I::MapClone { call, source, .. } => {
                value_has_type(*call) || value_has_type(*source)
            }
            I::MapInsert {
                container,
                key,
                value,
                ..
            } => value_has_type(*container) || value_has_type(*key) || value_has_type(*value),
            I::MapRead {
                call,
                container,
                arguments,
                ..
            }
            | I::ListMutate {
                call,
                container,
                arguments,
                ..
            }
            | I::ListRead {
                call,
                container,
                arguments,
                ..
            }
            | I::MapMutate {
                call,
                container,
                arguments,
                ..
            } => {
                value_has_type(*call)
                    || value_has_type(*container)
                    || arguments.iter().copied().any(value_has_type)
            }
            I::InitializeOwner { place }
            | I::ReadOwner { place }
            | I::MoveOwner { place }
            | I::BorrowOwner { place, .. }
            | I::BindPattern { source: place, .. }
            | I::AssumeVariant { place, .. } => local_has_type(place.local) || function_has_type,
            I::EndResourceBorrow { .. } => function_has_type,
            I::DropOwner { ty, place, .. } => {
                type_key(ty) == specialization || local_has_type(place.local)
            }
            I::AssignOwner { local, value, .. } | I::AssignLocal { local, value } => {
                local_has_type(*local) || value_has_type(*value) || function_has_type
            }
            I::AssignPlace { target, value } => {
                value_has_type(*target) || value_has_type(*value) || function_has_type
            }
            I::Invoke { call } | I::Evaluate(call) => value_has_type(*call),
            I::Const { .. }
            | I::LoadCopy { .. }
            | I::Store { .. }
            | I::MoveOut { .. }
            | I::Borrow { .. }
            | I::EndBorrow { .. }
            | I::Unary { .. }
            | I::Binary { .. }
            | I::Call { .. }
            | I::Print { .. }
            | I::Drop { .. } => false,
        }
    }

    fn type_key(ty: &Type) -> String {
        match ty {
            Type::Unit => "Unit".into(),
            Type::Bool => "Bool".into(),
            Type::I64 => "Int".into(),
            Type::F64 => "Float".into(),
            Type::String => "String".into(),
            Type::Resource(name) => name.clone(),
            Type::Vega { head, args, .. } if args.is_empty() => head.clone(),
            Type::Vega { head, args, .. } => format!(
                "{}[{}]",
                head,
                args.iter().map(type_key).collect::<Vec<_>>().join(", ")
            ),
            other => format!("{other:?}"),
        }
    }

    fn option(inner: Type) -> Type {
        Type::Vega {
            head: "Option".into(),
            args: vec![inner],
            ownership: crate::verified_ir::ValueOwnership::Owned,
        }
    }

    #[test]
    fn symbol_inventory_matches_the_only_symbol_lowered_by_resource_asm() {
        let none = ResourceValue {
            id: crate::verified_ir::ValueId(0),
            ty: option(Type::I64),
            access: ResourceAccess::Own,
            kind: ResourceValueOperation::Symbol("None".into()),
        };
        assert_eq!(classify_resource_value(&none), AsmCapability::Supported);

        let named = ResourceValue {
            kind: ResourceValueOperation::Symbol("Some".into()),
            ..none.clone()
        };
        assert!(matches!(
            classify_resource_value(&named),
            AsmCapability::Unsupported(_)
        ));

        let unsupported_option = ResourceValue {
            ty: option(Type::F64),
            ..none
        };
        assert!(matches!(
            classify_resource_value(&unsupported_option),
            AsmCapability::Unsupported(_)
        ));
    }

    #[test]
    fn instruction_inventory_rejects_scalar_variants_outside_resource_dispatch() {
        assert!(matches!(
            classify_resource_instruction(&InstructionKind::Allocate {
                allocation: crate::resource_ir::AllocationId(0),
                value: crate::verified_ir::ValueId(0),
                owner_slot: None,
                kind: crate::resource_ir::ContainerKind::List,
                capacity: 0,
            }),
            AsmCapability::Supported
        ));
        assert!(matches!(
            classify_resource_instruction(&InstructionKind::Const {
                value: Constant::I64(1),
            }),
            AsmCapability::Unsupported(_)
        ));
    }

    #[test]
    fn type_inventory_covers_supported_and_rejected_type_variants() {
        use crate::verified_ir::BorrowKind;

        let plans = BTreeMap::new();
        let vega = |head: &str, args: Vec<Type>| Type::Vega {
            head: head.into(),
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        };
        let supported = [
            Type::Unit,
            Type::Bool,
            Type::I64,
            Type::String,
            Type::Resource("Error".into()),
            vega("Unit", vec![]),
            vega("Bool", vec![]),
            vega("Int", vec![]),
            vega("String", vec![]),
            vega("Error", vec![]),
            vega("List", vec![Type::I64]),
            vega("List", vec![Type::Bool]),
            vega("Map", vec![Type::I64, Type::String]),
            vega("Option", vec![Type::I64]),
        ];
        for ty in supported {
            assert_eq!(
                classify_asm_type(&ty, &plans),
                AsmCapability::Supported,
                "Type expected in Supported inventory: {ty:?}"
            );
        }

        let unsupported = [
            Type::F64,
            Type::Resource("Mutex".into()),
            vega("List", vec![Type::F64]),
            vega("Map", vec![Type::Bool, Type::I64]),
            vega("Option", vec![Type::F64]),
            vega("Result", vec![Type::I64, Type::Resource("Error".into())]),
            vega("Envelope", vec![]),
            Type::Function {
                params: vec![Type::I64],
                result: Box::new(Type::I64),
            },
            Type::Unknown("T".into()),
            Type::AnyRead,
            Type::Ref {
                kind: BorrowKind::Shared,
                pointee: Box::new(Type::I64),
            },
        ];
        for ty in unsupported {
            assert!(
                matches!(
                    classify_asm_type(&ty, &plans),
                    AsmCapability::Unsupported(_)
                ),
                "Type outside Supported inventory unexpectedly admitted: {ty:?}"
            );
        }
    }

    #[test]
    fn every_resource_instruction_variant_has_an_explicit_inventory_decision() {
        use crate::owner_model::{OwnerId, OwnerIdentityKind};
        use crate::ownership_cfg::{LoanId, OwnershipTerminator, PlacePath};
        use crate::resource_ir::{
            AllocationId, ContainerKind, DynamicElementId, ElementRole, ListOperation,
            ListReadOperation, ListReadSignature, MapOperation, MapReadOperation,
        };
        use crate::verified_ir::InstructionKind as I;
        use crate::verified_ir::{
            BinarySemantics, BorrowKind, FrontendPattern, OverflowMode, UnaryOp, ValueId,
        };

        let value = ValueId(0);
        let local = crate::verified_ir::LocalId(0);
        let place = PlacePath::root(local);
        let list_element = DynamicElementId {
            container: value,
            ordinal: 0,
            role: ElementRole::ListValue,
        };
        let map_key = DynamicElementId {
            container: value,
            ordinal: 0,
            role: ElementRole::MapKey,
        };
        let map_value = DynamicElementId {
            container: value,
            ordinal: 1,
            role: ElementRole::MapValue,
        };
        let owner = OwnerId {
            function: 0,
            index: 0,
            kind: OwnerIdentityKind::SsaValue,
        };
        let list_type = Type::Vega {
            head: "List".into(),
            args: vec![Type::I64],
            ownership: crate::verified_ir::ValueOwnership::Owned,
        };
        let result_signature = ListReadSignature {
            container_type: list_type,
            argument_types: vec![Type::I64],
            result_type: option(Type::I64),
        };
        let supported = [
            I::Allocate {
                allocation: AllocationId(0),
                value,
                owner_slot: Some(local),
                kind: ContainerKind::List,
                capacity: 4,
            },
            I::Allocate {
                allocation: AllocationId(1),
                value,
                owner_slot: Some(local),
                kind: ContainerKind::Map,
                capacity: 4,
            },
            I::AllocateString {
                allocation: AllocationId(2),
                value,
                owner_slot: Some(local),
                owner,
                bytes: vec![b'x'],
                byte_len: 1,
                capacity: 1,
            },
            I::ConstructStruct {
                value,
                name: "Envelope".into(),
                arguments: vec![value],
                owner_slot: Some(local),
            },
            I::ConstructResult {
                value,
                variant: "Ok".into(),
                payload: value,
                owner_slot: Some(local),
            },
            I::ListInsert {
                container: value,
                element: value,
                id: list_element,
            },
            I::ListClone {
                call: value,
                source: value,
                owner_slot: Some(local),
            },
            I::MapInsert {
                container: value,
                key: value,
                value,
                key_id: map_key,
                value_id: map_value,
            },
            I::MapRead {
                call: value,
                container: value,
                operation: MapReadOperation::Len,
                arguments: vec![],
            },
            I::ListMutate {
                call: value,
                container: value,
                operation: ListOperation::Push,
                arguments: vec![value],
                inserted_id: Some(list_element),
            },
            I::ListRead {
                call: value,
                container: value,
                operation: ListReadOperation::Get,
                arguments: vec![value],
                signature: result_signature,
            },
            I::MapMutate {
                call: value,
                container: value,
                operation: MapOperation::Clear,
                arguments: vec![],
                inserted_key_id: None,
                inserted_value_id: None,
            },
            I::InitializeOwner {
                place: place.clone(),
            },
            I::ReadOwner {
                place: place.clone(),
            },
            I::MoveOwner {
                place: place.clone(),
            },
            I::BorrowOwner {
                place: place.clone(),
                mutable: true,
            },
            I::EndResourceBorrow { loan: LoanId(0) },
            I::DropOwner {
                place: place.clone(),
                ty: Type::String,
                conditional: true,
            },
            I::AssignOwner {
                local,
                value,
                replaces_owner: true,
            },
            I::AssignLocal { local, value },
            I::BindPattern {
                source: place.clone(),
                local,
            },
            I::AssignPlace {
                target: value,
                value,
            },
            I::Invoke { call: value },
            I::Evaluate(value),
            I::AssumeVariant {
                place,
                variant: "Some".into(),
            },
        ];
        for instruction in supported {
            assert_eq!(
                classify_resource_instruction(&instruction),
                AsmCapability::Supported,
                "Resource instruction unexpectedly absent from Supported inventory: {instruction:?}"
            );
        }

        let unsupported = I::MapClone {
            call: value,
            source: value,
            owner_slot: Some(local),
        };
        assert!(matches!(
            classify_resource_instruction(&unsupported),
            AsmCapability::Unsupported(_)
        ));

        let scalar_unsupported = [
            I::Const {
                value: Constant::I64(1),
            },
            I::LoadCopy { local },
            I::Store { local, value },
            I::MoveOut { local },
            I::Borrow {
                local,
                kind: BorrowKind::Shared,
            },
            I::EndBorrow { borrow: value },
            I::Unary {
                op: UnaryOp::Negate,
                operand: value,
                integer_overflow: Some(OverflowMode::Checked),
            },
            I::Binary {
                op: crate::verified_ir::BinaryOp::Add,
                left: value,
                right: value,
                semantics: BinarySemantics::Integer {
                    overflow: OverflowMode::Checked,
                },
            },
            I::Call {
                callee: "f".into(),
                args: vec![value],
            },
            I::Print { value },
            I::Drop { local },
        ];
        for instruction in scalar_unsupported {
            assert!(
                matches!(
                    classify_resource_instruction(&instruction),
                    AsmCapability::Unsupported(_)
                ),
                "Scalar instruction must not be admitted through Resource inventory: {instruction:?}"
            );
        }

        let terminators = [
            OwnershipTerminator::Jump(0),
            OwnershipTerminator::Branch {
                condition: value,
                then_block: 0,
                else_block: 1,
            },
            OwnershipTerminator::Match {
                scrutinee: value,
                arms: vec![(FrontendPattern::Wildcard, 0)],
                otherwise: 1,
            },
            OwnershipTerminator::ForNext {
                iterable: value,
                pattern: FrontendPattern::Wildcard,
                mutable: false,
                body: 0,
                exit: 1,
            },
            OwnershipTerminator::Try {
                operand: value,
                result: value,
                error_conversion: None,
                success: 0,
                error: 1,
            },
            OwnershipTerminator::Return(Some(value)),
            OwnershipTerminator::Propagate {
                operand: value,
                result: value,
                error_conversion: None,
            },
            OwnershipTerminator::Unreachable,
        ];
        for terminator in terminators {
            assert_eq!(
                classify_resource_terminator(&terminator),
                AsmCapability::Supported,
                "CFG terminator unexpectedly absent from ASM inventory: {terminator:?}"
            );
        }
    }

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
                                if instruction_tag(instruction) == variant
                                    && instruction_mentions_type(
                                        instruction,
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
}
