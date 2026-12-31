use super::c_move_symbol;
use super::is_nominal_owned_type;
use super::is_supported_list;
use super::is_supported_map;
use super::is_supported_option;
use super::list_element_type;
use super::map_key_type;
use super::map_types;
use super::map_value_type;
use super::option_payload_type;
use super::resource_value_by_id;
use super::result_types;
use super::supported_map_value;
use super::type_mangle;
use super::FrontendBinaryOp;
use super::ParamMode;
use super::ResourceSsaFunction;
use super::ResourceSsaModule;
use super::Type;
use super::{ResourceInstruction, ResourceInstructionKind};

pub(super) fn resource_value_support_error(
    resources: &ResourceSsaModule,
    resource: &ResourceSsaFunction,
    expression: &crate::resource_ir::ResourceValue,
    concrete_layouts: &[crate::resource_ir::ResourceTypeLayout],
) -> Option<String> {
    use crate::ownership_cfg::OwnershipTerminator as Term;
    use crate::verified_ir::ValueOwnership;
    match &expression.kind {
        crate::resource_ir::ResourceValueOperation::Bool(_)
        | crate::resource_ir::ResourceValueOperation::I64(_)
        | crate::resource_ir::ResourceValueOperation::String(_)
        | crate::resource_ir::ResourceValueOperation::Local(_) => None,
        crate::resource_ir::ResourceValueOperation::Symbol(name)
            if name == "unit" && expression.ty == Type::Unit =>
        {
            None
        }
        crate::resource_ir::ResourceValueOperation::Symbol(name)
            if name == "None" && is_supported_option(&expression.ty) =>
        {
            None
        }
        crate::resource_ir::ResourceValueOperation::Symbol(name)
            if concrete_layouts.iter().any(|layout| {
                Some(layout.name.as_str()) == type_mangle(&expression.ty).as_deref()
                    && matches!(
                        &layout.kind,
                        crate::resource_ir::ResourceTypeLayoutKind::Enum { variants }
                            if variants.iter().any(|variant| variant.name == *name && variant.fields.is_empty())
                    )
            }) =>
        {
            None
        }
        crate::resource_ir::ResourceValueOperation::Try(operand) => {
            let operand_type =
                resource_value_by_id(resource, *operand).map(|value| &value.ty);
            let valid_result = operand_type.is_some_and(|ty| {
                result_types(ty).is_some_and(|(ok, _)| ok == &expression.ty)
                    || option_payload_type(ty) == Some(&expression.ty)
            });
            let has_cfg_terminator = resource.blocks.iter().any(|block| {
                matches!(&block.terminator, Term::Try { operand: value, .. } if value == operand)
            });
            if !valid_result || !has_cfg_terminator {
                return Some(format!(
                    "Try ValueId {} no tiene Option/Result tipado y terminador CFG verificado",
                    expression.id.0
                ));
            }
            None
        }
        crate::resource_ir::ResourceValueOperation::Field { .. } => {
            let supported_move = expression.access == crate::resource_ir::ResourceAccess::Own
                && (c_move_symbol(&expression.ty).is_some()
                    || matches!(expression.ty, Type::Bool | Type::I64));
            let supported_read = expression.access == crate::resource_ir::ResourceAccess::Read
                && matches!(expression.ty, Type::String | Type::Bool | Type::I64);
            let projection_prefix = expression.access == crate::resource_ir::ResourceAccess::Read
                && is_nominal_owned_type(&expression.ty)
                && resource.values.iter().any(|candidate| {
                    matches!(candidate.kind, crate::resource_ir::ResourceValueOperation::Field { base, .. } if base == expression.id)
                });
            let verified_mutation = expression.access == crate::resource_ir::ResourceAccess::Mut
                && resource.blocks.iter().any(|block| {
                    block.instructions.iter().any(|instruction| {
                        matches!(instruction, ResourceInstruction { kind: ResourceInstructionKind::AssignPlace { target, .. }, .. } if *target == expression.id)
                    })
                });
            let verified_mut_argument = expression.access == crate::resource_ir::ResourceAccess::Mut
                && resource.values.iter().any(|call| {
                    let crate::resource_ir::ResourceValueOperation::Call {
                        callee: crate::resource_ir::ResourceCallable::Named(name),
                        arguments,
                        ..
                    } = &call.kind else { return false; };
                    let Some(index) = arguments.iter().position(|argument| *argument == expression.id) else { return false; };
                    resources.functions.iter().find(|function| function.name == *name)
                        .and_then(|function| function.params.get(index))
                        .is_some_and(|parameter| parameter.mode == ParamMode::Mut)
                });
            let mutation_projection_prefix = expression.access == crate::resource_ir::ResourceAccess::Mut
                && resource.blocks.iter().any(|block| {
                    block.instructions.iter().any(|instruction| {
                        let ResourceInstruction { kind: ResourceInstructionKind::AssignPlace { target, .. }, .. } = instruction else { return false; };
                        let mut current = *target;
                        loop {
                            if current == expression.id { return true; }
                            let Some(crate::resource_ir::ResourceValue {
                                kind: crate::resource_ir::ResourceValueOperation::Field { base, .. },
                                ..
                            }) = resource.values.iter().find(|candidate| candidate.id == current) else { break; };
                            current = *base;
                        }
                        false
                    })
                });
            if !supported_move
                && !supported_read
                && !projection_prefix
                && !verified_mutation
                && !verified_mut_argument
                && !mutation_projection_prefix
            {
                return Some(format!(
                    "campo ValueId {} sin lowering C de lectura/movimiento verificado (tipo {:?}, acceso {:?})",
                    expression.id.0, expression.ty, expression.access
                ));
            }
            None
        }
        crate::resource_ir::ResourceValueOperation::List(items) => {
            let element_type = list_element_type(&expression.ty);
            if !is_supported_list(&expression.ty)
                || items.iter().any(|item| {
                    resource_value_by_id(resource, *item)
                        .is_none_or(|element| Some(&element.ty) != element_type)
                })
            {
                return Some(format!(
                    "literal List ValueId {} no coincide con su tipo de elemento soportado",
                    expression.id.0
                ));
            }
            None
        }
        crate::resource_ir::ResourceValueOperation::Map(entries) => {
            if !is_supported_map(&expression.ty)
                || entries.iter().any(|(key, value)| {
                    resource_value_by_id(resource, *key)
                        .is_none_or(|key| map_key_type(&expression.ty) != Some(&key.ty))
                        || resource_value_by_id(resource, *value)
                            .is_none_or(|value| {
                                map_value_type(&expression.ty) != Some(&value.ty)
                            })
                })
            {
                return Some(format!(
                    "literal Map ValueId {} no coincide con los tipos concretos admitidos",
                    expression.id.0
                ));
            }
            None
        }
        crate::resource_ir::ResourceValueOperation::Index { base, index } => {
            let base_type = resource
                .values
                .iter()
                .find(|candidate| candidate.id == *base)
                .map(|base| &base.ty);
            let index_type = resource_value_by_id(resource, *index).map(|index| &index.ty);
            let list_index = base_type
                == Some(&Type::Vega {
                    head: "List".into(),
                    args: vec![Type::I64],
                    ownership: ValueOwnership::Owned,
                })
                && index_type == Some(&Type::I64)
                && expression.ty == Type::I64;
            let map_index = base_type
                .and_then(|ty| map_types(ty))
                .is_some_and(|(key, value)| {
                    let is_mutation_target = expression.access
                        == crate::resource_ir::ResourceAccess::Mut
                        && resource.blocks.iter().any(|block| {
                            block.instructions.iter().any(|instruction| {
                                matches!(
                                    instruction,
                                    ResourceInstruction { kind: ResourceInstructionKind::MapInsert {
                                        container, key, ..
                                    }, .. } if *container == *base && *key == *index
                                )
                            })
                        });
                    Some(key) == index_type
                        && value == &expression.ty
                        && (matches!(value, Type::I64 | Type::Bool)
                            || (is_mutation_target && supported_map_value(value))
                            || (*value == Type::String
                                && (expression.access
                                    == crate::resource_ir::ResourceAccess::Read
                                    || is_mutation_target)))
                });
            if !list_index && !map_index {
                return Some(format!(
                    "Index ValueId {} no coincide con List[Int] o Map[Key, Value] (base={base_type:?}, índice={index_type:?}, resultado={:?}, acceso={:?})",
                    expression.id.0, expression.ty, expression.access
                ));
            }
            None
        }
        crate::resource_ir::ResourceValueOperation::Unary { .. } => {
            if !matches!(expression.ty, Type::Bool | Type::I64) {
                return Some(format!("Unary ValueId {} no soportado", expression.id.0));
            }
            None
        }
        crate::resource_ir::ResourceValueOperation::Binary { op, left, right } => {
            let Some(left) = resource_value_by_id(resource, *left) else {
                return Some(format!(
                    "Binary ValueId {} referencia operando izquierdo inexistente",
                    expression.id.0
                ));
            };
            let Some(right) = resource_value_by_id(resource, *right) else {
                return Some(format!(
                    "Binary ValueId {} referencia operando derecho inexistente",
                    expression.id.0
                ));
            };
            let string_binary = left.ty == Type::String
                && right.ty == Type::String
                && matches!(
                    op,
                    FrontendBinaryOp::Add | FrontendBinaryOp::Eq | FrontendBinaryOp::Ne
                )
                && (expression.ty == Type::String || expression.ty == Type::Bool);
            let integer_binary = left.ty == Type::I64
                && right.ty == Type::I64
                && matches!(
                    op,
                    FrontendBinaryOp::Add
                        | FrontendBinaryOp::Sub
                        | FrontendBinaryOp::Mul
                        | FrontendBinaryOp::Div
                        | FrontendBinaryOp::Rem
                        | FrontendBinaryOp::Eq
                        | FrontendBinaryOp::Ne
                        | FrontendBinaryOp::Lt
                        | FrontendBinaryOp::Le
                        | FrontendBinaryOp::Gt
                        | FrontendBinaryOp::Ge
                );
            let boolean_binary = left.ty == Type::Bool
                && right.ty == Type::Bool
                && expression.ty == Type::Bool
                && matches!(op, FrontendBinaryOp::And | FrontendBinaryOp::Or);
            if !string_binary && !integer_binary && !boolean_binary {
                return Some(format!(
                    "Binary ValueId {} no soportado: {:?} {:?} {:?}",
                    expression.id.0, left.ty, op, right.ty
                ));
            }
            None
        }
        other => Some(format!(
            "expresión {:?} sin lowering C Resource SSA",
            other
        )),
    }
}
