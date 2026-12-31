use super::support::{builtin_arity_for_verification, instantiate_type};
use crate::drop_glue::layout_model::VerifiedTypeLayouts;
use crate::drop_glue::plan_model::{DropFieldCall, DropGlueBody, DropGluePlan, DropVariantCall};
use crate::frontend_model::{FrontendTypeLayoutKind, LayoutType};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct PlanVerifier<'a> {
    layouts: &'a VerifiedTypeLayouts,
    plan: &'a DropGluePlan,
    pub(super) expected: BTreeMap<LayoutType, DropGlueBody>,
    checked: BTreeMap<LayoutType, bool>,
    active: BTreeSet<LayoutType>,
    pub(super) errors: Vec<String>,
}

impl<'a> PlanVerifier<'a> {
    pub(super) fn new(layouts: &'a VerifiedTypeLayouts, plan: &'a DropGluePlan) -> Self {
        Self {
            layouts,
            plan,
            expected: BTreeMap::new(),
            checked: BTreeMap::new(),
            active: BTreeSet::new(),
            errors: Vec::new(),
        }
    }

    pub(super) fn visit(&mut self, ty: &LayoutType, depth: usize) -> bool {
        if depth > 128 {
            self.errors.push(format!(
                "Drop glue: se excedió el límite de verificación para {:?}",
                ty
            ));
            return false;
        }
        if let Some(has_drop) = self.checked.get(ty) {
            return *has_drop;
        }
        if self.active.contains(ty) {
            if !self.plan.functions.contains_key(ty) {
                self.errors.push(format!(
                    "Drop glue: ciclo sin cuerpo de destrucción para {:?}",
                    ty
                ));
                return false;
            }
            return true;
        }

        self.active.insert(ty.clone());
        let has_drop = match ty {
            LayoutType::Unit
            | LayoutType::Bool
            | LayoutType::I8
            | LayoutType::I16
            | LayoutType::I32
            | LayoutType::I64
            | LayoutType::U8
            | LayoutType::U16
            | LayoutType::U32
            | LayoutType::U64
            | LayoutType::F32
            | LayoutType::F64
            | LayoutType::Char
            | LayoutType::Parameter(_)
            | LayoutType::View => false,
            LayoutType::String => self.record(ty, DropGlueBody::String),
            LayoutType::Named { name, args } => self.visit_named(ty, name, args, depth),
        };
        self.active.remove(ty);
        self.checked.insert(ty.clone(), has_drop);
        has_drop
    }

    fn visit_named(
        &mut self,
        key: &LayoutType,
        name: &str,
        args: &[LayoutType],
        depth: usize,
    ) -> bool {
        if let Some(arity) = builtin_arity_for_verification(name) {
            if args.len() != arity {
                self.errors.push(format!(
                    "Drop glue: '{}' requiere {} argumentos, recibió {}",
                    name,
                    arity,
                    args.len()
                ));
                return false;
            }
            return self.visit_builtin(key, name, args, depth);
        }

        let Some(layout) = self.layouts.get(name).cloned() else {
            self.errors
                .push(format!("Drop glue: no existe layout para '{}'", name));
            return false;
        };
        if args.len() != layout.generic_params.len() {
            self.errors.push(format!(
                "Drop glue: '{}' requiere {} argumentos, recibió {}",
                name,
                layout.generic_params.len(),
                args.len()
            ));
            return false;
        }
        let substitutions = layout
            .generic_params
            .iter()
            .zip(args)
            .map(|(parameter, argument)| (parameter.name.clone(), argument.clone()))
            .collect::<BTreeMap<_, _>>();

        match layout.kind {
            FrontendTypeLayoutKind::Opaque { destructor } => {
                self.record(key, DropGlueBody::External(destructor))
            }
            FrontendTypeLayoutKind::Struct { fields } => {
                let mut calls = Vec::new();
                for field in fields {
                    let field_ty = instantiate_type(&field.ty, &substitutions);
                    if self.visit(&field_ty, depth + 1) {
                        calls.push(DropFieldCall {
                            name: field.name,
                            ty: field_ty,
                        });
                    }
                }
                if calls.is_empty() {
                    false
                } else {
                    self.record(key, DropGlueBody::Struct { fields: calls })
                }
            }
            FrontendTypeLayoutKind::Enum { variants } => {
                let mut has_drop = false;
                let mut calls = Vec::new();
                for variant in variants {
                    let mut fields = Vec::new();
                    for (index, field) in variant.fields.iter().enumerate() {
                        let field_ty = instantiate_type(&field.ty, &substitutions);
                        if self.visit(&field_ty, depth + 1) {
                            has_drop = true;
                            fields.push((index, field_ty));
                        }
                    }
                    calls.push(DropVariantCall {
                        name: variant.name,
                        field_count: variant.fields.len(),
                        fields,
                    });
                }
                if has_drop {
                    self.record(key, DropGlueBody::Enum { variants: calls })
                } else {
                    false
                }
            }
        }
    }

    fn visit_builtin(
        &mut self,
        key: &LayoutType,
        name: &str,
        args: &[LayoutType],
        depth: usize,
    ) -> bool {
        match name {
            "Future" => self.record(
                key,
                DropGlueBody::DeferredAsyncFuture {
                    output: args[0].clone(),
                },
            ),
            "Error" => {
                self.visit(&LayoutType::String, depth + 1);
                self.record(key, DropGlueBody::Error)
            }
            "String" => self.record(key, DropGlueBody::String),
            "Listener" | "Conn" => self.record(
                key,
                DropGlueBody::BuiltinHandle {
                    name: name.to_string(),
                },
            ),
            "List" => {
                let element = self.visit(&args[0], depth + 1).then(|| args[0].clone());
                self.record(key, DropGlueBody::List { element })
            }
            "Map" => {
                let key_drop = self.visit(&args[0], depth + 1).then(|| args[0].clone());
                let value_drop = self.visit(&args[1], depth + 1).then(|| args[1].clone());
                self.record(
                    key,
                    DropGlueBody::Map {
                        key: key_drop,
                        value: value_drop,
                    },
                )
            }
            "Option" => {
                let payload = self.visit(&args[0], depth + 1).then(|| args[0].clone());
                if let Some(payload) = payload {
                    self.record(
                        key,
                        DropGlueBody::Option {
                            payload: Some(payload),
                        },
                    )
                } else {
                    false
                }
            }
            "Result" => {
                let ok = self.visit(&args[0], depth + 1).then(|| args[0].clone());
                let error = self.visit(&args[1], depth + 1).then(|| args[1].clone());
                if ok.is_some() || error.is_some() {
                    self.record(key, DropGlueBody::Result { ok, error })
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    fn record(&mut self, ty: &LayoutType, body: DropGlueBody) -> bool {
        if self.expected.insert(ty.clone(), body).is_some() {
            self.errors.push(format!(
                "Drop glue: cuerpo derivado duplicado para {:?}",
                ty
            ));
        }
        true
    }
}
