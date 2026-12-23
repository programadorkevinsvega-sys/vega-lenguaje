use std::collections::BTreeMap;

use crate::verified_ir::Type;

use super::{owner_id, FlowState, OwnerDefinition, OwnerId, OwnerIdentityKind, OwnerLocation};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum DynamicOwnerKey {
    Phi {
        function: u32,
        block: u32,
        location: OwnerLocation,
    },
    Projection {
        parent: OwnerId,
        variant: String,
        index: u32,
    },
}

#[derive(Clone, Debug, Default)]
pub(super) struct OwnerIdentityRegistry {
    identities: BTreeMap<DynamicOwnerKey, OwnerId>,
    pub(super) types: BTreeMap<OwnerId, Type>,
    next_phi: u32,
    next_projection: u32,
}

impl OwnerIdentityRegistry {
    pub(super) fn from_definitions(definitions: &[OwnerDefinition]) -> Result<Self, String> {
        let mut registry = Self::default();
        for definition in definitions {
            if registry
                .types
                .insert(definition.id, definition.ty.clone())
                .is_some()
            {
                return Err(format!(
                    "identidad duplicada en el registro: {:?}",
                    definition.id
                ));
            }
        }
        Ok(registry)
    }

    pub(super) fn allocate(
        &mut self,
        function: u32,
        kind: OwnerIdentityKind,
    ) -> Result<OwnerId, String> {
        let mut index = match kind {
            OwnerIdentityKind::Phi => self.next_phi,
            OwnerIdentityKind::Projection => self.next_projection,
            _ => return Err("el registro dinámico no puede asignar identidades estáticas".into()),
        };
        loop {
            let next = index.checked_add(1).ok_or_else(|| {
                format!(
                    "se agotaron las identidades {:?} de la función {function}",
                    kind
                )
            })?;
            let id = owner_id(function, index, kind);
            if !self.types.contains_key(&id) {
                match kind {
                    OwnerIdentityKind::Phi => self.next_phi = next,
                    OwnerIdentityKind::Projection => self.next_projection = next,
                    _ => unreachable!(),
                }
                return Ok(id);
            }
            index = next;
        }
    }

    pub(super) fn verify_type(&self, owner: OwnerId, expected: &Type) -> Result<(), String> {
        match self.types.get(&owner) {
            Some(actual) if actual == expected => Ok(()),
            Some(actual) => Err(format!(
                "identidad {owner:?} tiene tipo {actual:?}, se esperaba {expected:?}"
            )),
            None => Err(format!("identidad {owner:?} sin tipo registrado")),
        }
    }

    pub(super) fn phi(
        &mut self,
        function: u32,
        block: u32,
        location: &OwnerLocation,
        incoming: [Option<OwnerId>; 2],
    ) -> Result<OwnerId, String> {
        if incoming
            .into_iter()
            .flatten()
            .any(|owner| owner.function != function)
        {
            return Err(format!(
                "Phi en función {function} recibe propietario de otro espacio de identidades"
            ));
        }
        let key = DynamicOwnerKey::Phi {
            function,
            block,
            location: location.clone(),
        };
        let ty = incoming
            .into_iter()
            .flatten()
            .try_fold(None, |known, owner| {
                let candidate = self.types.get(&owner).ok_or_else(|| {
                    format!("la identidad entrante {owner:?} no tiene tipo registrado")
                })?;
                if known.as_ref().is_some_and(|previous| previous != candidate) {
                    return Err(format!(
                        "Phi mezcla tipos propietarios incompatibles en {location:?}"
                    ));
                }
                Ok::<_, String>(Some(candidate.clone()))
            })?
            .ok_or_else(|| format!("Phi sin propietarios entrantes en {location:?}"))?;
        if let Some(id) = self.identities.get(&key).copied() {
            if self.types.get(&id) != Some(&ty) {
                return Err(format!(
                    "Phi reutilizado con tipo incompatible en {location:?}"
                ));
            }
            return Ok(id);
        }
        let id = self.allocate(function, OwnerIdentityKind::Phi)?;
        self.types.insert(id, ty);
        self.identities.insert(key, id);
        Ok(id)
    }

    pub(super) fn projection(
        &mut self,
        parent: OwnerId,
        variant: &str,
        index: u32,
        ty: &Type,
    ) -> Result<OwnerId, String> {
        let parent_type = self.types.get(&parent).ok_or_else(|| {
            format!("proyección {variant}[{index}] referencia propietario padre inexistente: {parent:?}")
        })?;
        if !parent_type.is_resource() {
            return Err(format!(
                "proyección {variant}[{index}] tiene padre no propietario {parent_type:?}"
            ));
        }
        let key = DynamicOwnerKey::Projection {
            parent,
            variant: variant.to_string(),
            index,
        };
        if let Some(id) = self.identities.get(&key).copied() {
            if self.types.get(&id) != Some(ty) {
                return Err(format!(
                    "proyección {variant}[{index}] reutilizada con tipo incompatible"
                ));
            }
            return Ok(id);
        }
        if !ty.is_resource() {
            return Err(format!(
                "proyección propietaria {variant}[{index}] tiene tipo no propietario {ty:?}"
            ));
        }
        let id = self.allocate(parent.function, OwnerIdentityKind::Projection)?;
        self.types.insert(id, ty.clone());
        self.identities.insert(key, id);
        Ok(id)
    }

    pub(super) fn verify_known_types(
        &self,
        state: &FlowState,
        function: u32,
    ) -> Result<(), String> {
        for owner in state
            .states
            .keys()
            .chain(state.locations.values())
            .chain(state.transit.values())
        {
            if owner.function != function {
                return Err(format!(
                    "identidad activa {owner:?} pertenece a otra función, se esperaba {function}"
                ));
            }
            if !self.types.contains_key(owner) {
                return Err(format!("identidad activa sin definición tipada: {owner:?}"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exhausted_dynamic_identity_space_fails_closed() {
        let mut phi_registry = OwnerIdentityRegistry {
            next_phi: u32::MAX,
            ..OwnerIdentityRegistry::default()
        };
        assert!(phi_registry.allocate(0, OwnerIdentityKind::Phi).is_err());

        let mut projection_registry = OwnerIdentityRegistry {
            next_projection: u32::MAX,
            ..OwnerIdentityRegistry::default()
        };
        assert!(projection_registry
            .allocate(0, OwnerIdentityKind::Projection)
            .is_err());
    }

    #[test]
    fn projection_rejects_missing_or_non_owner_parent() {
        let mut registry = OwnerIdentityRegistry::default();
        let missing = OwnerId {
            function: 0,
            index: 9,
            kind: OwnerIdentityKind::SsaValue,
        };
        assert!(registry
            .projection(missing, "Some", 0, &Type::String)
            .is_err());

        let scalar_parent = OwnerId {
            function: 0,
            index: 10,
            kind: OwnerIdentityKind::SsaValue,
        };
        registry.types.insert(scalar_parent, Type::I64);
        assert!(registry
            .projection(scalar_parent, "Some", 0, &Type::String)
            .is_err());
    }
}
