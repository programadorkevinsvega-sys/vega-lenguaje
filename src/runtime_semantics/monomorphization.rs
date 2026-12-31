#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ConcreteType {
    Unit,
    Bool,
    I64,
    F64,
    String,
    Ref {
        mutable: bool,
        pointee: Box<ConcreteType>,
    },
    Named {
        path: String,
        args: Vec<ConcreteType>,
    },
}

impl ConcreteType {
    pub(crate) fn verify_concrete(&self) -> Result<(), String> {
        match self {
            Self::Named { path, .. } if path.is_empty() => {
                Err("instancia monomorfizada con ruta de tipo vacía".into())
            }
            Self::Named { args, .. } => {
                for arg in args {
                    arg.verify_concrete()?;
                }
                Ok(())
            }
            Self::Ref { pointee, .. } => pointee.verify_concrete(),
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MonomorphizedInstance {
    pub(crate) function: String,
    pub(crate) type_args: Vec<ConcreteType>,
    pub(crate) layout_fingerprint: String,
    pub(crate) drop_fingerprint: Option<String>,
}

impl MonomorphizedInstance {
    pub(crate) fn verify(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        if self.function.is_empty() {
            errors.push("instancia monomorfizada sin nombre de función".into());
        }
        if self.layout_fingerprint.is_empty() {
            errors.push(format!(
                "instancia '{}' sin fingerprint de layout concreto",
                self.function
            ));
        }
        for ty in &self.type_args {
            if let Err(error) = ty.verify_concrete() {
                errors.push(format!("instancia '{}': {error}", self.function));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    pub(crate) fn requires_drop_glue(&self) -> bool {
        self.drop_fingerprint.is_some()
    }
}
