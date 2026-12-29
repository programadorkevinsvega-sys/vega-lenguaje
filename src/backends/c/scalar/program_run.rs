use super::*;

impl Gen {
    pub(super) fn run(&mut self, program: &Program) {
        self.cur_fn = "<declaraciones>".to_string();

        // Tipo de la librería estándar de red (un programa puede redefinirlo)
        self.struct_names.insert("Request".to_string());
        self.structs.insert(
            "Request".to_string(),
            vec![
                ("method".to_string(), Ty::Str),
                ("path".to_string(), Ty::Str),
                ("body".to_string(), Ty::Str),
                ("headers".to_string(), Ty::Str),
            ],
        );

        // Nombres de tipos, plantillas genéricas y traits
        for item in &program.items {
            match item {
                Item::Struct(s) => {
                    if s.generics.is_empty() {
                        self.struct_names.insert(s.name.clone());
                    } else {
                        self.struct_templates.insert(s.name.clone(), s.clone());
                    }
                }
                Item::Enum(e) => {
                    if e.generics.is_empty() {
                        self.enum_names.insert(e.name.clone());
                    } else {
                        self.enum_templates.insert(e.name.clone(), e.clone());
                    }
                }
                Item::Trait(t) => {
                    self.trait_decls.insert(t.name.clone(), t.fns.clone());
                }
                Item::Extern(ex) => {
                    self.external_modules.insert(ex.module.clone());
                    for ty in &ex.types {
                        let full = format!("{}.{}", ex.module, ty.name);
                        if ty.fields.is_empty() {
                            self.external_handles.insert(full);
                        } else {
                            self.external_record_types.insert(full.clone());
                            self.struct_names.insert(full);
                        }
                    }
                }
                _ => {}
            }
        }

        // Definiciones de tipos y firmas
        for item in &program.items {
            match item {
                Item::Import(path) => {
                    let module = path.join(".");
                    if path.len() == 1 && (path[0] == "fs" || path[0] == "net") {
                        self.std_modules.insert(path[0].clone());
                    } else if self.external_modules.contains(&module) {
                        // El bloque extern aporta las firmas y el ABI de este módulo.
                    } else {
                        self.report(format!(
                            "`import {}`: falta un bloque extern con contratos ABI para el backend",
                            module
                        ));
                    }
                }
                Item::Struct(s) => {
                    if !s.generics.is_empty() {
                        continue; // plantilla: se instancia al usarla
                    }
                    self.cur_fn = s.name.clone();
                    let mut fields = Vec::new();
                    for f in &s.fields {
                        match self.lower(&f.ty) {
                            Ok(t) => fields.push((f.name.clone(), t)),
                            Err(e) => self.push_err(e),
                        }
                    }
                    self.structs.insert(s.name.clone(), fields);
                }
                Item::Enum(e) => {
                    self.cur_fn = e.name.clone();
                    if !e.generics.is_empty() {
                        for v in &e.variants {
                            self.variants
                                .entry(v.name.clone())
                                .or_default()
                                .push(e.name.clone());
                        }
                        continue; // plantilla: se instancia al usarla
                    }
                    let mut variants = Vec::new();
                    for v in &e.variants {
                        let mut tys = Vec::new();
                        for vf in &v.fields {
                            match self.lower(&vf.ty) {
                                Ok(t) => tys.push(t),
                                Err(er) => self.push_err(er),
                            }
                        }
                        self.variants
                            .entry(v.name.clone())
                            .or_default()
                            .push(e.name.clone());
                        variants.push((v.name.clone(), tys));
                    }
                    self.enums.insert(e.name.clone(), variants);
                }
                Item::Extern(ex) => {
                    if ex.abi == ExternAbi::Rust {
                        self.cur_fn = format!("extern \"Rust\" {}", ex.module);
                        self.report(format!(
                            "ABI Rust para el módulo `{}` no puede emitirse como C: usa --build para compilar llamadas Rust nativas mediante Cargo",
                            ex.module
                        ));
                        continue;
                    }
                    for external_type in &ex.types {
                        if external_type.fields.is_empty() {
                            continue;
                        }
                        let full = format!("{}.{}", ex.module, external_type.name);
                        self.cur_fn = full.clone();
                        let mut fields = Vec::new();
                        for field in &external_type.fields {
                            match self.lower(&field.ty) {
                                Ok(ty) => fields.push((field.name.clone(), ty)),
                                Err(err) => self.push_err(err),
                            }
                        }
                        self.structs.insert(full, fields);
                    }
                    for f in &ex.functions {
                        self.cur_fn = format!("{}::{}", ex.module, f.name);
                        if f.is_async {
                            self.report(format!(
                                "la función externa {}.{} es async: el ABI C v0 es síncrono",
                                ex.module, f.name
                            ));
                            continue;
                        }
                        if !f.generics.is_empty() {
                            self.external_generic_fns
                                .insert((ex.module.clone(), f.name.clone()), f.clone());
                            continue;
                        }
                        let receiver = f
                            .params
                            .iter()
                            .find(|p| p.name == "self")
                            .and_then(|p| p.ty.as_ref())
                            .map(|t| t.name.clone());
                        let symbol = ffi_symbol(&ex.module, receiver.as_deref(), &f.name);
                        match self.external_fn_def(f, symbol) {
                            Ok(def) => {
                                match self.external_proto(&def) {
                                    Ok(proto) => {
                                        self.protos.push_str(&proto);
                                        self.ffi_protos.push_str(&proto);
                                    }
                                    Err(err) => self.push_err(err),
                                }
                                if let Some(receiver) = receiver {
                                    self.methods
                                        .entry((receiver, f.name.clone()))
                                        .or_default()
                                        .push(def);
                                } else {
                                    self.external_fns
                                        .insert((ex.module.clone(), f.name.clone()), def);
                                }
                            }
                            Err(err) => self.push_err(err),
                        }
                    }
                }
                Item::Fn(f) => {
                    self.cur_fn = f.name.clone();
                    if !f.generics.is_empty() {
                        if f.is_async {
                            self.report(format!(
                                "la función `{}` es async: no soportado todavía",
                                f.name
                            ));
                        } else {
                            self.generic_fns.insert(f.name.clone(), f.clone());
                        }
                        continue; // plantilla: se instancia en cada llamada
                    }
                    match self.fn_def(f, None, None) {
                        Ok(d) => {
                            self.fns.insert(f.name.clone(), d);
                        }
                        Err(e) => self.push_err(e),
                    }
                }
                Item::Impl(i) => {
                    let self_ref = i.for_type.as_ref().unwrap_or(&i.target);
                    let tname = self_ref.name.clone();
                    if !self.struct_names.contains(&tname) && !self.enum_names.contains(&tname) {
                        self.cur_fn = format!("impl {}", tname);
                        self.report(format!(
                            "`impl` sobre `{}`: tipo no soportado todavía",
                            tname
                        ));
                        continue;
                    }
                    let suffix = from_suffix(i);
                    for f in self.impl_fns(i) {
                        self.cur_fn = format!("{}.{}", tname, f.name);
                        match self.fn_def(&f, Some(tname.as_str()), suffix.as_deref()) {
                            Ok(d) => self
                                .methods
                                .entry((tname.clone(), f.name.clone()))
                                .or_default()
                                .push(d),
                            Err(e) => self.push_err(e),
                        }
                    }
                }
                Item::Trait(_) => {}
            }
        }

        // Cuerpos
        for item in &program.items {
            match item {
                Item::Fn(f) => {
                    if f.body.is_none() || !f.generics.is_empty() {
                        continue;
                    }
                    self.cur_fn = f.name.clone();
                    if let Some(d) = self.fns.get(&f.name).cloned() {
                        if let Err(e) = self.gen_fn(f, &d) {
                            self.push_err(e);
                        }
                    }
                }
                Item::Impl(i) => {
                    let self_ref = i.for_type.as_ref().unwrap_or(&i.target);
                    let tname = self_ref.name.clone();
                    let suffix = from_suffix(i);
                    for f in self.impl_fns(i) {
                        if f.body.is_none() {
                            continue;
                        }
                        self.cur_fn = format!("{}.{}", tname, f.name);
                        let cname = c_name_of(&f, Some(tname.as_str()), suffix.as_deref());
                        let def = self
                            .methods
                            .get(&(tname.clone(), f.name.clone()))
                            .and_then(|v| v.iter().find(|d| d.c_name == cname))
                            .cloned();
                        if let Some(d) = def {
                            if let Err(e) = self.gen_fn(&f, &d) {
                                self.push_err(e);
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        // Instancias de funciones genéricas (pueden encolar más instancias)
        while let Some((decl, def, subst)) = self.pending.pop() {
            self.cur_fn = def.c_name.clone();
            let saved = std::mem::replace(&mut self.cur_subst, subst);
            let r = self.gen_fn(&decl, &def);
            self.cur_subst = saved;
            if let Err(e) = r {
                self.push_err(e);
            }
        }

        self.cur_fn = "main".to_string();
        let main_ok = match self.fns.get("main") {
            None => {
                self.report("no hay una función `main`".to_string());
                true
            }
            Some(d) => {
                d.params.is_empty()
                    && (d.ret == Ty::Unit
                        || d.ret == Ty::Result(Box::new(Ty::Unit), Box::new(Ty::Error)))
            }
        };
        if !main_ok {
            self.report(
                "`main` no recibe parámetros y devuelve Unit o Result[Unit, Error]".to_string(),
            );
        }
    }
}
