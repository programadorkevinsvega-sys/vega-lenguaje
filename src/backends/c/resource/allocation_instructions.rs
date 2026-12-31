use super::c_bytes;
use super::err;
use super::is_supported_list;
use super::is_supported_map;
use super::list_storage_type;
use super::local_name;
use super::map_mangle;
use super::owned_list_type;
use super::owner_kind;
use super::ssa_name;
use super::FunctionEmitter;
use super::Result;
use super::{ResourceInstruction, ResourceInstructionKind};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_list_allocation(
        &mut self,
        instruction: &ResourceInstruction,
    ) -> Result<bool> {
        let ResourceInstruction {
            kind:
                ResourceInstructionKind::Allocate {
                    value,
                    owner_slot,
                    kind: crate::resource_ir::ContainerKind::List,
                    capacity,
                    ..
                },
            ..
        } = instruction
        else {
            return Ok(false);
        };
        let ty = &self.expression(*value)?.ty;
        if !is_supported_list(ty) {
            return Err(err(
                &self.source.name,
                format!("Allocate List para ValueId {} con tipo {:?}", value.0, ty),
            ));
        }
        let owner = self.owner_for(*value, ty)?;
        if !self.emitted.insert(*value) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} asignado más de una vez", value.0),
            ));
        }
        if let Some(slot) = owner_slot {
            self.value_slots.insert(*value, *slot);
        }
        let destination = self
            .value_slots
            .get(value)
            .copied()
            .map(local_name)
            .unwrap_or_else(|| ssa_name(*value));
        let storage = list_storage_type(ty).ok_or_else(|| {
            err(
                &self.source.name,
                format!("List sin almacenamiento C: {:?}", ty),
            )
        })?;
        let owned = owned_list_type(ty).ok_or_else(|| {
            err(
                &self.source.name,
                format!("List sin propietario C: {:?}", ty),
            )
        })?;
        self.output.push_str(&format!(
            "    {} = {}_init({}_new(INT64_C({})), {}u, {}u, {}u);\n",
            destination,
            owned,
            storage,
            capacity,
            owner.function,
            owner.index,
            owner_kind(owner.kind)
        ));
        Ok(true)
    }

    pub(super) fn emit_map_allocation(
        &mut self,
        instruction: &ResourceInstruction,
    ) -> Result<bool> {
        let ResourceInstruction {
            kind:
                ResourceInstructionKind::Allocate {
                    value,
                    owner_slot,
                    kind: crate::resource_ir::ContainerKind::Map,
                    capacity,
                    ..
                },
            ..
        } = instruction
        else {
            return Ok(false);
        };
        let ty = &self.expression(*value)?.ty;
        if !is_supported_map(ty) {
            return Err(err(
                &self.source.name,
                format!(
                    "Allocate Map para ValueId {} con tipo no admitido {:?}",
                    value.0, ty
                ),
            ));
        }
        let owner = self.owner_for(*value, ty)?;
        if !self.emitted.insert(*value) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} asignado más de una vez", value.0),
            ));
        }
        if let Some(slot) = owner_slot {
            self.value_slots.insert(*value, *slot);
        }
        let destination = self
            .value_slots
            .get(value)
            .copied()
            .map(local_name)
            .unwrap_or_else(|| ssa_name(*value));
        self.output.push_str(&format!(
            "    {} = lg_owned_{}_init(lg_{}_new_with_capacity(INT64_C({})), {}u, {}u, {}u);\n",
            destination,
            map_mangle(ty).expect("supported Map has a generated name"),
            map_mangle(ty).expect("supported Map has a generated name"),
            capacity,
            owner.function,
            owner.index,
            owner_kind(owner.kind)
        ));
        Ok(true)
    }

    pub(super) fn emit_allocation(&mut self, instruction: &ResourceInstruction) -> Result<bool> {
        let ResourceInstruction {
            kind:
                ResourceInstructionKind::AllocateString {
                    value,
                    owner_slot,
                    owner,
                    bytes,
                    byte_len,
                    capacity,
                    ..
                },
            ..
        } = instruction
        else {
            return Ok(false);
        };
        if usize::try_from(*byte_len).ok() != Some(bytes.len())
            || *capacity < *byte_len
            || std::str::from_utf8(bytes).is_err()
        {
            return Err(err(
                &self.source.name,
                format!("AllocateString inválido para OwnerId {:?}", owner),
            ));
        }
        if !self.emitted.insert(*value) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} asignado más de una vez", value.0),
            ));
        }
        let kind = owner_kind(owner.kind);
        if let Some(slot) = owner_slot {
            self.value_slots.insert(*value, *slot);
        }
        let destination = self
            .value_slots
            .get(value)
            .copied()
            .map(local_name)
            .unwrap_or_else(|| ssa_name(*value));
        self.output.push_str(&format!(
            "    {} = lg_owned_str_init(lg_lit({}, {}), {}u, {}u, {}u);\n",
            destination,
            c_bytes(bytes),
            byte_len,
            owner.function,
            owner.index,
            kind
        ));
        Ok(true)
    }
}
