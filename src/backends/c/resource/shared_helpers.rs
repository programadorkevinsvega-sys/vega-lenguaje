use super::BTreeSet;
use super::HashMap;
use super::ResourceSsaFunction;
use super::Type;
use super::ValueId;

pub(super) fn local_name(local: crate::verified_ir::LocalId) -> String {
    format!("local_{}", local.0)
}

pub(super) fn collect_concrete_types(ty: &Type, output: &mut BTreeSet<Type>) {
    if let Type::Vega { head, args, .. } = ty {
        output.insert(ty.clone());
        for argument in args {
            collect_concrete_types(argument, output);
        }
        let _ = head;
    }
}

pub(super) fn type_to_layout(ty: &Type) -> Option<crate::verified_ir::LayoutType> {
    use crate::verified_ir::LayoutType;
    match ty {
        Type::Unit => Some(LayoutType::Unit),
        Type::Bool => Some(LayoutType::Bool),
        Type::I64 => Some(LayoutType::I64),
        Type::String => Some(LayoutType::String),
        Type::Resource(name) => Some(LayoutType::Named {
            name: name.clone(),
            args: Vec::new(),
        }),
        Type::Vega { head, args, .. } => Some(LayoutType::Named {
            name: head.clone(),
            args: args
                .iter()
                .map(type_to_layout)
                .collect::<Option<Vec<_>>>()?,
        }),
        Type::F64 | Type::Function { .. } | Type::Unknown(_) | Type::AnyRead | Type::Ref { .. } => {
            None
        }
    }
}

pub(super) fn substitute_layout_type(
    ty: &crate::verified_ir::LayoutType,
    substitutions: &HashMap<String, crate::verified_ir::LayoutType>,
) -> Option<crate::verified_ir::LayoutType> {
    use crate::verified_ir::LayoutType;
    match ty {
        LayoutType::Parameter(name) => substitutions.get(name).cloned(),
        LayoutType::Named { name, args } => Some(LayoutType::Named {
            name: name.clone(),
            args: args
                .iter()
                .map(|argument| substitute_layout_type(argument, substitutions))
                .collect::<Option<Vec<_>>>()?,
        }),
        LayoutType::View => Some(LayoutType::View),
        _ => Some(ty.clone()),
    }
}

pub(super) fn resource_layout_to_frontend(
    layout: &crate::resource_ir::ResourceTypeLayout,
) -> crate::verified_ir::FrontendTypeLayout {
    use crate::resource_ir::ResourceTypeLayoutKind as ResourceKind;
    use crate::verified_ir::FrontendTypeLayoutKind as FrontendKind;
    let kind = match &layout.kind {
        ResourceKind::Struct { fields } => FrontendKind::Struct {
            fields: fields.clone(),
        },
        ResourceKind::Enum { variants } => FrontendKind::Enum {
            variants: variants.clone(),
        },
        ResourceKind::Opaque { destructor } => FrontendKind::Opaque {
            destructor: destructor.clone(),
        },
    };
    crate::verified_ir::FrontendTypeLayout {
        name: layout.name.clone(),
        generic_params: layout.generic_params.clone(),
        derives_copy: layout.derives_copy,
        kind,
    }
}

pub(super) fn ssa_name(value: ValueId) -> String {
    format!("ssa_{}", value.0)
}

pub(super) fn is_external_record_type(ty: &Type) -> bool {
    matches!(ty, Type::Vega { head, ownership: crate::verified_ir::ValueOwnership::Owned, .. } if head.contains('.'))
}

pub(super) fn is_external_layout_name(name: &str) -> bool {
    name.contains('.') || name.starts_with("store_")
}

pub(super) fn resource_value_by_id(
    function: &ResourceSsaFunction,
    id: ValueId,
) -> Option<&crate::resource_ir::ResourceValue> {
    function
        .values
        .get(id.0 as usize)
        .filter(|value| value.id == id)
}
