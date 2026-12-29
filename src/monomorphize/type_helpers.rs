use crate::verified_ir::Type;

pub(super) fn runtime_concrete_type(
    ty: &Type,
) -> Result<crate::runtime_semantics::ConcreteType, String> {
    use crate::runtime_semantics::ConcreteType;
    use crate::verified_ir::BorrowKind;

    match ty {
        Type::Unit => Ok(ConcreteType::Unit),
        Type::Bool => Ok(ConcreteType::Bool),
        Type::I64 => Ok(ConcreteType::I64),
        Type::F64 => Ok(ConcreteType::F64),
        Type::String => Ok(ConcreteType::String),
        Type::Resource(path) => Ok(ConcreteType::Named {
            path: path.clone(),
            args: Vec::new(),
        }),
        Type::Vega { head, args, .. } => Ok(ConcreteType::Named {
            path: head.clone(),
            args: args
                .iter()
                .map(runtime_concrete_type)
                .collect::<Result<Vec<_>, _>>()?,
        }),
        Type::Ref { kind, pointee } => Ok(ConcreteType::Ref {
            mutable: *kind == BorrowKind::Mutable,
            pointee: Box::new(runtime_concrete_type(pointee)?),
        }),
        Type::Function { .. } => Err(format!(
            "tipo función {:?} todavía no tiene identidad de layout monomorfizado",
            ty
        )),
        Type::Unknown(name) => Err(format!("tipo desconocido '{}' en instancia concreta", name)),
        Type::AnyRead => Err("AnyRead no puede ser argumento genérico concreto".into()),
    }
}

pub(super) fn stable_fingerprint<T: std::fmt::Debug>(value: &T) -> String {
    let encoded = format!("{value:?}");
    let mut hash = 0xcbf29ce484222325u64;
    for byte in encoded.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("vega-fnv1a64-{hash:016x}")
}

pub(super) fn mangle_concrete_type(ty: &Type) -> Result<String, Vec<String>> {
    let clean = |name: &str| {
        name.chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() || character == '_' {
                    character
                } else {
                    '_'
                }
            })
            .collect::<String>()
    };
    match ty {
        Type::Unit => Ok("Unit".into()),
        Type::Bool => Ok("Bool".into()),
        Type::I64 => Ok("Int".into()),
        Type::F64 => Ok("Float".into()),
        Type::String => Ok("Str".into()),
        Type::Resource(name) => Ok(clean(name)),
        Type::Vega { head, args, .. } => {
            let head = clean(head);
            if args.is_empty() {
                Ok(head)
            } else {
                let args = args
                    .iter()
                    .map(mangle_concrete_type)
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(format!("{}_{}", head, args.join("_")))
            }
        }
        Type::Ref { kind, pointee } => {
            Ok(format!("Ref_{:?}_{}", kind, mangle_concrete_type(pointee)?))
        }
        Type::Function { .. } | Type::Unknown(_) | Type::AnyRead => Err(vec![format!(
            "el tipo {:?} no puede formar parte de un nombre de especialización",
            ty
        )]),
    }
}
