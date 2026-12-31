use super::err;
use super::ident;
use super::is_cloneable_map;
use super::is_list_i64;
use super::layout_type_resource_type;
use super::local_name;
use super::map_mangle;
use super::owner_kind;
use super::result_types;
use super::ssa_name;
use super::type_mangle;
use super::FunctionEmitter;
use super::ParamMode;
use super::Result;
use super::{ResourceInstruction, ResourceInstructionKind};

impl<'a> FunctionEmitter<'a> {
    pub(super) fn emit_owner_construction(
        &mut self,
        instruction: &ResourceInstruction,
    ) -> Result<()> {
        match instruction {
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::ListClone {
                        call,
                        source,
                        owner_slot,
                    },
                ..
            } => {
                let ty = &self.expression(*call)?.ty;
                if !is_list_i64(ty) || !is_list_i64(&self.expression(*source)?.ty) {
                    return Err(err(
                        &self.source.name,
                        "ListClone requiere List[Int] de entrada y salida",
                    ));
                }
                let owner = self.owner_for(*call, ty)?;
                if let Some(slot) = owner_slot {
                    self.value_slots.insert(*call, *slot);
                }
                let destination = self
                    .value_slots
                    .get(call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(*call));
                let source_view = self.list_view_expression(*source)?;
                self.output.push_str(&format!(
                    "    {} = lg_owned_list_i64_init(lg_list_i64_clone({}), {}u, {}u, {}u);\n",
                    destination,
                    source_view,
                    owner.function,
                    owner.index,
                    owner_kind(owner.kind)
                ));
                self.emitted.insert(*call);
                Ok(())
            }
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::MapClone {
                        call,
                        source,
                        owner_slot,
                    },
                ..
            } => {
                let ty = self.expression(*call)?.ty.clone();
                let source_ty = self.expression(*source)?.ty.clone();
                let valid_call = matches!(
                    &self.expression(*call)?.kind,
                    crate::resource_ir::ResourceValueOperation::Call {
                        callee: crate::resource_ir::ResourceCallable::Method { receiver, name },
                        arguments,
                        receiver_mode: Some(ParamMode::Read),
                        ..
                    } if *receiver == *source && name == "clone" && arguments.is_empty()
                );
                if !is_cloneable_map(&ty) || source_ty != ty || !valid_call {
                    return Err(err(
                        &self.source.name,
                        "MapClone requiere Map propietario con llamada clone read verificada",
                    ));
                }
                let owner = self.owner_for(*call, &ty)?;
                if let Some(slot) = owner_slot {
                    self.value_slots.insert(*call, *slot);
                }
                let destination = self
                    .value_slots
                    .get(call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(*call));
                let source_view = self.map_view_expression(*source)?;
                let map_name =
                    map_mangle(&ty).ok_or_else(|| err(&self.source.name, "MapClone sin mangle"))?;
                self.output.push_str(&format!(
                    "    {} = lg_owned_{}_init(lg_clone_{}({}), {}u, {}u, {}u);\n",
                    destination,
                    map_name,
                    map_name,
                    source_view,
                    owner.function,
                    owner.index,
                    owner_kind(owner.kind)
                ));
                self.emitted.insert(*call);
                Ok(())
            }
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::ConstructResult {
                        value,
                        variant,
                        payload,
                        owner_slot,
                    },
                ..
            } => {
                let result_type = self.expression(*value)?.ty.clone();
                let (ok_type, error_type) = result_types(&result_type).ok_or_else(|| {
                    err(
                        &self.source.name,
                        format!("ConstructResult ValueId {} no es Result soportado", value.0),
                    )
                })?;
                let expected = if variant == "Ok" {
                    ok_type
                } else if variant == "Err" {
                    error_type
                } else {
                    return Err(err(
                        &self.source.name,
                        format!("variante Result desconocida: {}", variant),
                    ));
                };
                let actual = &self.expression(*payload)?.ty;
                if actual != expected {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "Result::{} espera {:?}, recibió {:?}",
                            variant, expected, actual
                        ),
                    ));
                }
                let payload_value = if actual.is_resource() {
                    self.owned_expression(*payload)?
                } else {
                    self.emit_expression(*payload)?;
                    ssa_name(*payload)
                };
                if let Some(slot) = owner_slot {
                    self.value_slots.insert(*value, *slot);
                }
                let destination = self
                    .value_slots
                    .get(value)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(*value));
                let field = if variant == "Ok" { "ok_v" } else { "err_v" };
                self.output.push_str(&format!(
                    "    {} = (lg_{}){{ .ok = {}, .as = {{ .{} = {} }} }};\n",
                    destination,
                    type_mangle(&result_type)
                        .ok_or_else(|| { err(&self.source.name, "Result sin nombre C") })?,
                    if variant == "Ok" { "true" } else { "false" },
                    field,
                    payload_value
                ));
                self.emitted.insert(*value);
                Ok(())
            }
            ResourceInstruction {
                kind:
                    ResourceInstructionKind::ConstructStruct {
                        value,
                        name,
                        arguments,
                        owner_slot,
                    },
                ..
            } => {
                let concrete_name = type_mangle(&self.expression(*value)?.ty).ok_or_else(|| {
                    err(&self.source.name, "constructor Struct sin tipo C concreto")
                })?;
                let layout = self
                    .layouts
                    .iter()
                    .find(|layout| layout.name == concrete_name)
                    .ok_or_else(|| {
                        err(
                            &self.source.name,
                            format!("constructor Struct '{}' sin layout verificado", name),
                        )
                    })?;
                let crate::verified_ir::FrontendTypeLayoutKind::Struct { fields } = &layout.kind
                else {
                    return Err(err(
                        &self.source.name,
                        format!("constructor '{}' no corresponde a un Struct", name),
                    ));
                };
                if fields.len() != arguments.len() {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "constructor '{}' recibe {} campos, layout requiere {}",
                            name,
                            arguments.len(),
                            fields.len()
                        ),
                    ));
                }
                let mut initializers = Vec::with_capacity(fields.len());
                for (field, argument) in fields.iter().zip(arguments) {
                    let expected = layout_type_resource_type(&field.ty).ok_or_else(|| {
                        err(
                            &self.source.name,
                            format!("tipo de campo no soportado: {}.{}", name, field.name),
                        )
                    })?;
                    let actual = &self.expression(*argument)?.ty;
                    if actual != &expected {
                        return Err(err(
                            &self.source.name,
                            format!(
                                "campo {}.{} espera {:?}, recibió {:?}",
                                name, field.name, expected, actual
                            ),
                        ));
                    }
                    let initializer = if actual.is_resource() {
                        self.owned_expression(*argument)?
                    } else {
                        self.emit_expression(*argument)?;
                        ssa_name(*argument)
                    };
                    initializers.push(format!(".f_{} = {}", ident(&field.name), initializer));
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
                    "    {} = (lg_{}){{ {} }};\n",
                    destination,
                    concrete_name,
                    initializers.join(", ")
                ));
                self.emitted.insert(*value);
                Ok(())
            }
            _ => unreachable!(),
        }
    }
}
