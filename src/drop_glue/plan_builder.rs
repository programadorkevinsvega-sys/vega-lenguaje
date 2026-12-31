use super::layout_model::VerifiedTypeLayouts;
use super::layout_support::{builtin_arity, substitute};
use super::plan_model::{DropFieldCall, DropGlueBody, DropGluePlan, DropVariantCall};
use crate::frontend_model::{FrontendTypeLayoutKind, LayoutType};
use std::collections::{BTreeMap, BTreeSet};
impl DropGluePlan {
    pub(crate) fn is_fully_executable(&self) -> bool {
        self.functions
            .values()
            .all(|body| !matches!(body, DropGlueBody::DeferredAsyncFuture { .. }))
    }

    pub(crate) fn build(
        layouts: &VerifiedTypeLayouts,
        root: LayoutType,
    ) -> Result<Option<Self>, Vec<String>> {
        let mut builder = PlanBuilder {
            layouts,
            functions: BTreeMap::new(),
            building: BTreeSet::new(),
            errors: Vec::new(),
        };
        let has_drop = builder.register(&root, 0);
        if !builder.errors.is_empty() {
            builder.errors.sort();
            builder.errors.dedup();
            return Err(builder.errors);
        }
        if has_drop {
            Ok(Some(Self {
                root,
                functions: builder.functions,
            }))
        } else {
            Ok(None)
        }
    }
}

struct PlanBuilder<'a> {
    layouts: &'a VerifiedTypeLayouts,
    functions: BTreeMap<LayoutType, DropGlueBody>,
    building: BTreeSet<LayoutType>,
    errors: Vec<String>,
}

impl PlanBuilder<'_> {
    fn register(&mut self, ty: &LayoutType, depth: usize) -> bool {
        if depth > 128 {
            self.errors.push(format!(
                "Drop glue supera el límite de expansión para {:?}",
                ty
            ));
            return false;
        }
        if self.functions.contains_key(ty) || self.building.contains(ty) {
            return true;
        }
        match ty {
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
            LayoutType::String => {
                self.functions.insert(ty.clone(), DropGlueBody::String);
                true
            }
            LayoutType::Named { name, args } => {
                if let Some(arity) = builtin_arity(name) {
                    if args.len() != arity {
                        self.errors.push(format!(
                            "Drop glue: '{}' esperaba {} argumentos, recibió {}",
                            name,
                            arity,
                            args.len()
                        ));
                        return false;
                    }
                    return self.register_builtin(name, args, ty, depth);
                }
                self.register_user_type(name, args, ty, depth)
            }
        }
    }

    fn register_builtin(
        &mut self,
        name: &str,
        args: &[LayoutType],
        key: &LayoutType,
        depth: usize,
    ) -> bool {
        match name {
            "Future" => {
                self.functions.insert(
                    key.clone(),
                    DropGlueBody::DeferredAsyncFuture {
                        output: args[0].clone(),
                    },
                );
                true
            }
            "Error" => {
                self.register(&LayoutType::String, depth + 1);
                self.functions.insert(key.clone(), DropGlueBody::Error);
                true
            }
            "String" => {
                self.functions.insert(key.clone(), DropGlueBody::String);
                true
            }
            "Listener" | "Conn" => {
                self.functions.insert(
                    key.clone(),
                    DropGlueBody::BuiltinHandle {
                        name: name.to_string(),
                    },
                );
                true
            }
            "List" => {
                self.building.insert(key.clone());
                let element = self.register(&args[0], depth + 1).then(|| args[0].clone());
                self.building.remove(key);
                self.functions
                    .insert(key.clone(), DropGlueBody::List { element });
                true
            }
            "Map" => {
                self.building.insert(key.clone());
                let key_drop = self.register(&args[0], depth + 1).then(|| args[0].clone());
                let value_drop = self.register(&args[1], depth + 1).then(|| args[1].clone());
                self.building.remove(key);
                self.functions.insert(
                    key.clone(),
                    DropGlueBody::Map {
                        key: key_drop,
                        value: value_drop,
                    },
                );
                true
            }
            "Option" => {
                self.building.insert(key.clone());
                let payload = self.register(&args[0], depth + 1).then(|| args[0].clone());
                self.building.remove(key);
                if payload.is_some() {
                    self.functions
                        .insert(key.clone(), DropGlueBody::Option { payload });
                    true
                } else {
                    false
                }
            }
            "Result" => {
                self.building.insert(key.clone());
                let ok = self.register(&args[0], depth + 1).then(|| args[0].clone());
                let error = self.register(&args[1], depth + 1).then(|| args[1].clone());
                self.building.remove(key);
                if ok.is_some() || error.is_some() {
                    self.functions
                        .insert(key.clone(), DropGlueBody::Result { ok, error });
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    fn register_user_type(
        &mut self,
        name: &str,
        args: &[LayoutType],
        key: &LayoutType,
        depth: usize,
    ) -> bool {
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
            .zip(args.iter())
            .map(|(parameter, argument)| (parameter.name.clone(), argument.clone()))
            .collect::<BTreeMap<_, _>>();
        self.building.insert(key.clone());
        let body = match &layout.kind {
            FrontendTypeLayoutKind::Opaque { destructor } => {
                Some(DropGlueBody::External(destructor.clone()))
            }
            FrontendTypeLayoutKind::Struct { fields } => {
                let mut calls = Vec::new();
                for field in fields {
                    let field_ty = substitute(&field.ty, &substitutions);
                    if self.register(&field_ty, depth + 1) {
                        calls.push(DropFieldCall {
                            name: field.name.clone(),
                            ty: field_ty,
                        });
                    }
                }
                (!calls.is_empty()).then_some(DropGlueBody::Struct { fields: calls })
            }
            FrontendTypeLayoutKind::Enum { variants } => {
                let mut calls = Vec::new();
                let mut any = false;
                for variant in variants {
                    let mut fields_to_drop = Vec::new();
                    for (index, field) in variant.fields.iter().enumerate() {
                        let field_ty = substitute(&field.ty, &substitutions);
                        if self.register(&field_ty, depth + 1) {
                            any = true;
                            fields_to_drop.push((index, field_ty));
                        }
                    }
                    calls.push(DropVariantCall {
                        name: variant.name.clone(),
                        field_count: variant.fields.len(),
                        fields: fields_to_drop,
                    });
                }
                any.then_some(DropGlueBody::Enum { variants: calls })
            }
        };
        self.building.remove(key);
        if let Some(body) = body {
            self.functions.insert(key.clone(), body);
            true
        } else {
            false
        }
    }
}
