fn verify_owner_definitions(
    owner_function: &OwnerFunction,
) -> Result<BTreeMap<OwnerId, OwnerDefinition>, String> {
    let mut ids = BTreeSet::new();
    let mut definitions = BTreeMap::new();
    let mut next_ssa_identity = 0u32;
    let mut next_local_storage_identity = 0u32;
    let mut next_projection_identity = 0u32;
    for definition in &owner_function.definitions {
        if definition.id.function != owner_function.function_index || !ids.insert(definition.id) {
            return Err("identidad de propietario duplicada o perteneciente a otra función".into());
        }
        if !definition.ty.is_resource() {
            return Err(format!(
                "propietario {} asociado a tipo no propietario {:?}",
                definition.id.index, definition.ty
            ));
        }
        let expected_kind = expected_identity_kind(&definition.origin);
        if definition.id.kind != expected_kind {
            return Err(format!(
                "identidad {:?} no coincide con la categoría {:?} de su origen",
                definition.id, definition.origin
            ));
        }
        match &definition.origin {
            OwnerOrigin::OwnParameter { local } => {
                let expected_index = owner_function
                    .parameters
                    .iter()
                    .position(|(parameter, _, _)| parameter == local)
                    .and_then(|index| u32::try_from(index).ok())
                    .ok_or_else(|| format!("parámetro propietario {local:?} no está declarado"))?;
                if definition.id.index != expected_index {
                    return Err(format!(
                        "identidad de parámetro {:?} no corresponde a su posición {expected_index}",
                        definition.id
                    ));
                }
            }
            OwnerOrigin::SsaValue { .. } | OwnerOrigin::Field { .. } => {
                if definition.id.index != next_ssa_identity {
                    return Err(format!("identidad SSA {:?} no es determinista; se esperaba índice {next_ssa_identity}", definition.id));
                }
                next_ssa_identity = next_ssa_identity
                    .checked_add(1)
                    .ok_or_else(|| "se agotaron las identidades SSA de la función".to_string())?;
            }
            OwnerOrigin::LocalStorage { .. } => {
                if definition.id.index != next_local_storage_identity {
                    return Err(format!("identidad de almacenamiento {:?} no es determinista; se esperaba índice {next_local_storage_identity}", definition.id));
                }
                next_local_storage_identity =
                    next_local_storage_identity.checked_add(1).ok_or_else(|| {
                        "se agotaron las identidades de almacenamiento local".to_string()
                    })?;
            }
            OwnerOrigin::VariantPayload { parent, .. }
            | OwnerOrigin::GenericPayload { parent, .. } => {
                if definition.id.index != next_projection_identity {
                    return Err(format!("identidad Projection {:?} no es determinista; se esperaba índice {next_projection_identity}", definition.id));
                }
                next_projection_identity =
                    next_projection_identity.checked_add(1).ok_or_else(|| {
                        "se agotaron las identidades Projection de la función".to_string()
                    })?;
                let binding = owner_function
                    .value_bindings
                    .iter()
                    .find(|binding| binding.value == *parent)
                    .ok_or_else(|| {
                        format!(
                            "proyección {:?} no tiene binding para su padre ValueId {}",
                            definition.id, parent.0
                        )
                    })?;
                let parent_owner = match binding.owner {
                    Some(owner) => owner,
                    None => {
                        let matches: Vec<_> = owner_function
                            .definitions
                            .iter()
                            .filter(|candidate| candidate.location == binding.location)
                            .map(|candidate| candidate.id)
                            .collect();
                        match matches.as_slice() {
                            [owner] => *owner,
                            [] => {
                                return Err(format!(
                                "proyección {:?} no resuelve la identidad propietaria de su padre",
                                definition.id
                            ))
                            }
                            _ => {
                                return Err(format!(
                                    "proyección {:?} tiene padre ambiguo en {:?}",
                                    definition.id, binding.location
                                ))
                            }
                        }
                    }
                };
                let parent_definition = owner_function
                    .definitions
                    .iter()
                    .find(|candidate| candidate.id == parent_owner)
                    .ok_or_else(|| {
                        format!(
                            "proyección {:?} refiere padre no declarado {parent_owner:?}",
                            definition.id
                        )
                    })?;
                if !parent_definition.ty.is_resource()
                    || parent_definition.id.function != owner_function.function_index
                {
                    return Err(format!(
                        "proyección {:?} tiene padre inválido {parent_owner:?}",
                        definition.id
                    ));
                }
            }
        }
        definitions.insert(definition.id, definition.clone());
    }
    if owner_function.blocks.is_empty()
        || owner_function.entry as usize >= owner_function.blocks.len()
    {
        return Err("bloque de entrada del modelo de propietarios inexistente".into());
    }
    for (index, block) in owner_function.blocks.iter().enumerate() {
        if block.id as usize != index {
            return Err("bloques del modelo de propietarios fuera de orden".into());
        }
    }
    Ok(definitions)
}

fn verify_owner_bindings(
    owner_function: &OwnerFunction,
    definitions: &BTreeMap<OwnerId, OwnerDefinition>,
) -> Result<(), String> {
    let mut bound_values = BTreeSet::new();
    for binding in &owner_function.value_bindings {
        if !binding.ty.is_resource() || !bound_values.insert(binding.value) {
            return Err(format!(
                "binding SSA propietario duplicado o no propietario para ValueId {}",
                binding.value.0
            ));
        }
        match binding.owner {
            Some(owner) => {
                let definition = definitions.get(&owner).ok_or_else(|| {
                    format!(
                        "ValueId {} refiere propietario no declarado {owner:?}",
                        binding.value.0
                    )
                })?;
                let origin_value = match &definition.origin {
                    OwnerOrigin::SsaValue { value } | OwnerOrigin::Field { value, .. } => {
                        Some(*value)
                    }
                    _ => None,
                };
                if origin_value != Some(binding.value)
                    || definition.ty != binding.ty
                    || definition.location != binding.location
                {
                    return Err(format!(
                        "binding SSA inconsistente para ValueId {}",
                        binding.value.0
                    ));
                }
            }
            None if !matches!(&binding.location, OwnerLocation::Local(_)) => {
                return Err(format!(
                    "ValueId {} sin identidad directa no referencia un local",
                    binding.value.0
                ));
            }
            None if !owner_function.tracked_locations.contains(&binding.location) => {
                return Err(format!(
                    "ValueId {} referencia ubicación propietaria no registrada",
                    binding.value.0
                ));
            }
            None => {}
        }
    }
    for definition in definitions.values().filter(|definition| {
        matches!(
            &definition.origin,
            OwnerOrigin::SsaValue { .. } | OwnerOrigin::Field { .. }
        )
    }) {
        if !owner_function
            .value_bindings
            .iter()
            .any(|binding| binding.owner == Some(definition.id))
        {
            return Err(format!(
                "propietario SSA {:?} no está asociado a un ValueId",
                definition.id
            ));
        }
    }
    Ok(())
}
