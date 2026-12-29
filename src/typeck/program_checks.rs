use super::*;

impl Tc {
    pub(super) fn validate_external_parameters(&mut self, program: &Program) {
        for item in &program.items {
            if let Item::Extern(external) = item {
                self.validate_external_ffi_params(external);
            }
        }
    }

    pub(super) fn validate_trait_implementations(&mut self, program: &Program) {
        // Pasada 1b: los impls de traits deben ser completos
        for item in &program.items {
            if let Item::Impl(i) = item {
                if let Some(ft) = &i.for_type {
                    self.cur_fn = format!("impl {} for {}", i.target.name, ft.name);
                    let required = self.traits.get(&i.target.name).cloned();
                    if let Some(tm) = required {
                        for (mname, (info, has_default)) in &tm {
                            let defined = i.fns.iter().find(|f| &f.name == mname);
                            match defined {
                                None => {
                                    if !*has_default {
                                        self.err(format!("falta el método `{}`", mname));
                                    }
                                }
                                Some(f) => {
                                    let n = f.params.iter().filter(|p| p.name != "self").count();
                                    if n != info.params.len() {
                                        self.err(format!(
                                            "el método `{}` debe tener {} parámetro(s), pero tiene {}",
                                            mname,
                                            info.params.len(),
                                            n
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    pub(super) fn check_program_bodies(&mut self, program: &Program) {
        // Pasada 2: cuerpos
        for item in &program.items {
            match item {
                Item::Fn(f) => self.check_fn(f, None, f.name.clone()),
                Item::Impl(i) => {
                    let self_ref = i.for_type.as_ref().unwrap_or(&i.target);
                    let st = self.lower(self_ref, &[]);
                    for f in &i.fns {
                        let label = i.method_identity(f);
                        self.check_fn(f, Some(st.clone()), label);
                    }
                    if let Some(trait_type) = &i.for_type {
                        if let Some(Item::Trait(trait_decl)) = program
                            .items
                            .iter()
                            .find(|item| matches!(item, Item::Trait(t) if t.name == i.target.name))
                        {
                            for method in &trait_decl.fns {
                                if method.body.is_some()
                                    && !i
                                        .fns
                                        .iter()
                                        .any(|implemented| implemented.name == method.name)
                                {
                                    let concrete_self = self.lower(trait_type, &[]);
                                    self.check_fn(
                                        method,
                                        Some(concrete_self),
                                        format!("{}.{}", trait_type.name, method.name),
                                    );
                                }
                            }
                        }
                    }
                }
                Item::Trait(t) => {
                    for f in &t.fns {
                        if f.body.is_some() {
                            let label = format!("{}.{}", t.name, f.name);
                            self.check_fn(f, Some(Type::Dyn), label);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}
