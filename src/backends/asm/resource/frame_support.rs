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
