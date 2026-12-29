use super::*;

impl Tc {
    pub(super) fn collect_type_names(&mut self, program: &Program) {
        // Pasada 0: nombres de tipos, traits y módulos
        for item in &program.items {
            match item {
                Item::Import(path) => {
                    if let Some(h) = path.first() {
                        self.modules.insert(h.clone());
                    }
                }
                Item::Struct(s) => {
                    self.type_names.insert(s.name.clone());
                    if derives_copy(&s.attrs) {
                        self.copy_types.insert(s.name.clone());
                    }
                }
                Item::Enum(e) => {
                    self.type_names.insert(e.name.clone());
                    if derives_copy(&e.attrs) {
                        self.copy_types.insert(e.name.clone());
                    }
                }
                Item::Trait(t) => {
                    self.traits.entry(t.name.clone()).or_default();
                }
                Item::Extern(external) => {
                    if !self.modules.contains(&external.module) {
                        self.err(format!("el módulo externo `{}` debe importarse antes de declarar sus contratos", external.module));
                    }
                    for external_type in &external.types {
                        let full_name = format!("{}.{}", external.module, external_type.name);
                        if !self.external_types.insert(full_name.clone()) {
                            self.err(format!("tipo externo duplicado `{}`", full_name));
                        }
                        if external_type.fields.is_empty() {
                            self.external_opaque_types.insert(full_name.clone());
                        }
                        if external.abi == ExternAbi::Rust {
                            self.external_rust_types.insert(full_name.clone());
                        }
                        self.type_names.insert(full_name);
                    }
                }
                _ => {}
            }
        }
    }

    pub(super) fn reject_views_in_aggregates(&mut self, program: &Program) {
        // Las vistas son de segunda clase: no se almacenan en campos de
        // structs/enums, ni directa ni indirectamente en tipos propietarios.
        for item in &program.items {
            match item {
                Item::Struct(structure) => {
                    for field in &structure.fields {
                        if type_ref_contains_view(&field.ty) {
                            self.errors.push(TypeError {
                                func: structure.name.clone(),
                                line: 0,
                                msg: format!(
                                    "el campo {} no puede almacenar una vista",
                                    field.name
                                ),
                            });
                        }
                    }
                }
                Item::Enum(enumeration) => {
                    for variant in &enumeration.variants {
                        for field in &variant.fields {
                            if type_ref_contains_view(&field.ty) {
                                self.errors.push(TypeError {
                                    func: enumeration.name.clone(),
                                    line: 0,
                                    msg: format!(
                                        "la variante {} no puede almacenar vistas",
                                        variant.name
                                    ),
                                });
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    pub(super) fn register_signatures_and_fields(&mut self, program: &Program) {
        // Pasada 1: firmas y campos
        for item in &program.items {
            match item {
                Item::Struct(s) => {
                    self.cur_fn = s.name.clone();
                    let g = names_of(&s.generics);
                    let mut fields = Vec::new();
                    for f in &s.fields {
                        let t = self.lower(&f.ty, &g);
                        fields.push((f.name.clone(), t));
                    }
                    self.structs.insert(
                        s.name.clone(),
                        StructInfo {
                            generics: g,
                            fields,
                        },
                    );
                }
                Item::Enum(e) => {
                    self.cur_fn = e.name.clone();
                    let g = names_of(&e.generics);
                    let mut variants = Vec::new();
                    for v in &e.variants {
                        let mut ts = Vec::new();
                        for vf in &v.fields {
                            ts.push(self.lower(&vf.ty, &g));
                        }
                        self.variants
                            .entry(v.name.clone())
                            .or_default()
                            .push(e.name.clone());
                        variants.push((v.name.clone(), ts));
                    }
                    self.enums.insert(
                        e.name.clone(),
                        EnumInfo {
                            generics: g,
                            variants,
                        },
                    );
                }
                Item::Fn(f) => {
                    let info = self.fn_info(f);
                    self.fns.insert(f.name.clone(), info);
                }
                Item::Trait(t) => {
                    for f in &t.fns {
                        let info = self.fn_info(f);
                        self.traits
                            .entry(t.name.clone())
                            .or_default()
                            .insert(f.name.clone(), (info, f.body.is_some()));
                    }
                }
                Item::Impl(i) => {
                    self.cur_fn = format!("impl {}", i.target.name);
                    let self_ref = i.for_type.as_ref().unwrap_or(&i.target);
                    let self_ty = self.lower(self_ref, &[]);
                    let head = match &self_ty {
                        Type::Con(n, _) => n.clone(),
                        _ => continue,
                    };
                    if i.for_type.is_some() {
                        let tname = i.target.name.clone();
                        if !self.traits.contains_key(&tname) && !is_std_trait(&tname) {
                            self.err(format!("trait desconocido `{}`", tname));
                        }
                        self.trait_impls.insert((tname.clone(), head.clone()));
                        if tname == "From" {
                            if let Some(a) = i.target.args.first() {
                                let source_type = self.lower(a, &[]);
                                if matches!(source_type, Type::Con(_, _)) {
                                    let conversions = i
                                        .fns
                                        .iter()
                                        .filter(|function| function.name == "from")
                                        .collect::<Vec<_>>();
                                    match conversions.as_slice() {
                                        [function]
                                            if function.generics.is_empty()
                                                && function.params.len() == 1 =>
                                        {
                                            let info = self.fn_info(function);
                                            let valid = info.params.first()
                                                == Some(&source_type)
                                                && info.ret == self_ty
                                                && function.params[0].mode != Mode::Mut;
                                            if !valid {
                                                self.err(format!(
                                                    "`impl From[{:?}] for {}` requiere `fn from({:?}) -> {:?}`",
                                                    source_type, head, source_type, self_ty
                                                ));
                                            } else if self
                                                .from_impls
                                                .insert(
                                                    (source_type.clone(), self_ty.clone()),
                                                    i.method_identity(function),
                                                )
                                                .is_some()
                                            {
                                                self.err(format!(
                                                    "implementación From ambigua para `{:?}` -> `{:?}`",
                                                    source_type, self_ty
                                                ));
                                            }
                                        }
                                        _ => self.err(format!(
                                            "`impl From[{:?}] for {}` requiere un único `fn from` no genérico con un parámetro",
                                            source_type, head
                                        )),
                                    }
                                }
                            }
                        }
                    }
                    for f in &i.fns {
                        if i.for_type.is_some() && i.target.name == "From" && f.name == "from" {
                            continue;
                        }
                        let info = self.fn_info(f);
                        self.methods
                            .entry(head.clone())
                            .or_default()
                            .insert(f.name.clone(), info);
                    }
                }
                Item::Extern(external) => {
                    for external_type in &external.types {
                        let full_name = format!("{}.{}", external.module, external_type.name);
                        let mut fields = Vec::new();
                        for field in &external_type.fields {
                            fields.push((field.name.clone(), self.lower(&field.ty, &[])));
                        }
                        self.structs.insert(
                            full_name,
                            StructInfo {
                                generics: Vec::new(),
                                fields,
                            },
                        );
                    }
                    for function in &external.functions {
                        let info = self.fn_info(function);
                        if let Some(receiver) = function.params.iter().find(|p| p.name == "self") {
                            let Some(receiver_ty) = &receiver.ty else {
                                self.err(format!(
                                    "el receptor externo `self` de `{}` requiere tipo explícito",
                                    function.name
                                ));
                                continue;
                            };
                            match self.lower(receiver_ty, &[]) {
                                Type::Con(head, _) => {
                                    self.methods
                                        .entry(head)
                                        .or_default()
                                        .insert(function.name.clone(), info);
                                }
                                _ => self.err(format!(
                                    "receptor no válido en el contrato externo `{}::{}`",
                                    external.module, function.name
                                )),
                            }
                        } else if self
                            .external_fns
                            .insert((external.module.clone(), function.name.clone()), info)
                            .is_some()
                        {
                            self.err(format!(
                                "función externa duplicada `{}::{}`",
                                external.module, function.name
                            ));
                        }
                    }
                }
                Item::Import(_) => {}
            }
        }
    }
}
