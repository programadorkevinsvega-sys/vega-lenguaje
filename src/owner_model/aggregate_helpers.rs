use super::{
    checked_index, checked_payload_index, expr, is_materialized_expression, is_owned_value,
    location_for_value, value_definition, OwnerAction, OwnerLocation,
};
use crate::verified_ir::{
    FrontendCallable, FrontendExpressionKind, FrontendFunction, Type, ValueId,
};

pub(super) fn type_head(ty: &Type) -> Option<&str> {
    match ty {
        Type::Vega { head, .. } | Type::Resource(head) => Some(head),
        _ => None,
    }
}

pub(super) fn append_aggregate_payload_actions(
    function: &FrontendFunction,
    function_index: u32,
    value: ValueId,
    actions: &mut Vec<OwnerAction>,
) -> Result<(), String> {
    let base = location_for_value(function, value)?;
    match &expr(function, value)?.kind {
        FrontendExpressionKind::List(items) => {
            for (index, item) in items.iter().enumerate() {
                if is_owned_value(function, *item) {
                    if is_materialized_expression(function, *item) {
                        let definition = value_definition(function, function_index, *item)?;
                        actions.push(OwnerAction::Materialize {
                            owner: definition.id,
                            value: *item,
                            location: definition.location.clone(),
                        });
                    }
                    actions.push(OwnerAction::StoreField {
                        source: location_for_value(function, *item)?,
                        destination: OwnerLocation::GenericPayload {
                            base: Box::new(base.clone()),
                            index: checked_index(index, "elemento de lista")?,
                        },
                    });
                }
            }
        }
        FrontendExpressionKind::Map(entries) => {
            for (index, (key, item)) in entries.iter().enumerate() {
                if is_owned_value(function, *key) {
                    if is_materialized_expression(function, *key) {
                        let definition = value_definition(function, function_index, *key)?;
                        actions.push(OwnerAction::Materialize {
                            owner: definition.id,
                            value: *key,
                            location: definition.location.clone(),
                        });
                    }
                    actions.push(OwnerAction::StoreField {
                        source: location_for_value(function, *key)?,
                        destination: OwnerLocation::GenericPayload {
                            base: Box::new(base.clone()),
                            index: checked_payload_index(index, 2, 0, "clave de mapa")?,
                        },
                    });
                }
                if is_owned_value(function, *item) {
                    if is_materialized_expression(function, *item) {
                        let definition = value_definition(function, function_index, *item)?;
                        actions.push(OwnerAction::Materialize {
                            owner: definition.id,
                            value: *item,
                            location: definition.location.clone(),
                        });
                    }
                    actions.push(OwnerAction::StoreField {
                        source: location_for_value(function, *item)?,
                        destination: OwnerLocation::GenericPayload {
                            base: Box::new(base.clone()),
                            index: checked_payload_index(index, 2, 1, "valor de mapa")?,
                        },
                    });
                }
            }
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn callee_name(
    function: &FrontendFunction,
    callable: &FrontendCallable,
) -> Result<String, String> {
    match callable {
        FrontendCallable::Named(name) => Ok(name.clone()),
        FrontendCallable::Value(value) => Ok(format!("indirect#{}", value.0)),
        FrontendCallable::Method { receiver, name } => {
            let receiver_type = &expr(function, *receiver)?.ty;
            Ok(type_head(receiver_type)
                .map(|head| format!("{head}::{name}"))
                .unwrap_or_else(|| format!("method::{name}")))
        }
    }
}
