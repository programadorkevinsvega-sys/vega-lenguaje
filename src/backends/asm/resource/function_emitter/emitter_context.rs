use super::imports::{
    fail, is_supported_list_type, is_supported_map_type, is_supported_result_type, layout_type,
    result_types, struct_field_offset, type_from_layout, AllocationId, BTreeMap, BTreeSet, Frame,
    FunctionEmitter, HashMap, LayoutType, Literal, LocalId, ParamMode, ResourceInstruction,
    ResourceSsaFunction, Type, ValueId,
};
use crate::resource_ir::ResourceInstructionKind;

impl<'a> FunctionEmitter<'a> {
    pub(super) fn new(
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
                if let ResourceInstruction {
                    kind:
                        ResourceInstructionKind::AllocateString {
                            value,
                            owner_slot: Some(local),
                            ..
                        },
                    ..
                } = instruction
                {
                    value_slots.insert(*value, *local);
                } else if let ResourceInstruction {
                    kind:
                        ResourceInstructionKind::Allocate {
                            value,
                            owner_slot: Some(local),
                            kind: crate::resource_ir::ContainerKind::Map,
                            ..
                        },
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

    pub(super) fn line(&mut self, value: impl AsRef<str>) {
        self.body.push_str("    ");
        self.body.push_str(value.as_ref());
        self.body.push('\n');
    }

    pub(super) fn label(&mut self, value: impl AsRef<str>) {
        self.body.push_str(value.as_ref());
        self.body.push_str(":\n");
    }

    pub(super) fn fresh_label(&mut self, suffix: &str) -> String {
        let label = format!(
            ".Lvega_{}_{}_{}",
            self.function_index, suffix, self.next_label
        );
        self.next_label += 1;
        label
    }

    pub(super) fn expression(
        &self,
        id: ValueId,
    ) -> Result<&crate::resource_ir::ResourceValue, String> {
        self.resources
            .values
            .get(id.0 as usize)
            .filter(|expression| expression.id == id)
            .ok_or_else(|| fail(self.function, format!("ValueId {} inexistente", id.0)))
    }

    pub(super) fn local_type(
        &self,
        id: LocalId,
    ) -> Result<&(LocalId, Type, Option<ParamMode>), String> {
        self.resources
            .locals
            .get(id.0 as usize)
            .filter(|local| local.0 == id)
            .ok_or_else(|| fail(self.function, format!("LocalId {} inexistente", id.0)))
    }

    pub(super) fn local_field_location(
        &self,
        id: ValueId,
    ) -> Result<(LocalId, isize, Type), String> {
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

    pub(super) fn local_place_location(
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

    pub(super) fn value_storage(&self, id: ValueId) -> Result<isize, String> {
        if let Some(local) = self.value_slots.get(&id) {
            return self.frame.local(*local);
        }
        self.frame.value(id)
    }

    pub(super) fn map_storage(&self, id: ValueId) -> Result<isize, String> {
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

    pub(super) fn list_storage(&self, id: ValueId) -> Result<isize, String> {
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

    pub(super) fn owner_for(&self, value: ValueId) -> Result<crate::owner_model::OwnerId, String> {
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

    pub(super) fn block_label(&self, id: u32) -> String {
        format!(".Lvega_{}_block_{}", self.function_index, id)
    }
}
