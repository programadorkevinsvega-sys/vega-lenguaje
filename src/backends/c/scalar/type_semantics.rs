use super::*;

impl Gen {
    pub(super) fn lower(&mut self, t: &TypeRef) -> R<Ty> {
        if t.args.is_empty() {
            if let Some(ty) = self.cur_subst.get(&t.name) {
                return Ok(ty.clone());
            }
        }
        match (t.name.as_str(), t.args.len()) {
            ("Int", 0) => Ok(Ty::Int),
            ("Float", 0) => Ok(Ty::Float),
            ("Bool", 0) => Ok(Ty::Bool),
            ("String", 0) | ("str", 0) => Ok(Ty::Str),
            ("Unit", 0) => Ok(Ty::Unit),
            ("Error", 0) => Ok(Ty::Error),
            ("Listener", 0) | ("Conn", 0) => Ok(Ty::Handle(t.name.clone())),
            ("Option", 1) => {
                let i = self.lower(&t.args[0])?;
                Ok(Ty::Option(Box::new(i)))
            }
            ("List", 1) => {
                let i = self.lower(&t.args[0])?;
                Ok(Ty::List(Box::new(i)))
            }
            ("Map", 2) => {
                let k = self.lower(&t.args[0])?;
                let v = self.lower(&t.args[1])?;
                if !matches!(k, Ty::Int | Ty::Str) {
                    return self.err("las claves de un Map deben ser Int o String por ahora");
                }
                Ok(Ty::Map(Box::new(k), Box::new(v)))
            }
            ("Result", 2) => {
                let a = self.lower(&t.args[0])?;
                let b = self.lower(&t.args[1])?;
                Ok(Ty::Result(Box::new(a), Box::new(b)))
            }
            (n, k) if k > 0 && self.struct_templates.contains_key(n) => {
                let mut args = Vec::new();
                for a in &t.args {
                    args.push(self.lower(a)?);
                }
                self.instantiate_struct(n, args)
            }
            (n, k) if k > 0 && self.enum_templates.contains_key(n) => {
                let mut args = Vec::new();
                for a in &t.args {
                    args.push(self.lower(a)?);
                }
                self.instantiate_enum(n, args)
            }
            (n, 0) if self.external_handles.contains(n) => Ok(Ty::ExternHandle(n.to_string())),
            (n, 0) if self.struct_names.contains(n) => Ok(Ty::Struct(n.to_string())),
            (n, 0) if self.enum_names.contains(n) => Ok(Ty::Enum(n.to_string())),
            _ => self.err(format!(
                "tipo no soportado todavía en el backend: `{}`",
                describe(t)
            )),
        }
    }

    /// ¿El tipo contiene memoria propia (texto o Error) que hay que liberar?
    pub(super) fn droppable(&self, ty: &Ty) -> bool {
        self.droppable_in(ty, &mut HashSet::new())
    }

    pub(super) fn droppable_in(&self, ty: &Ty, seen: &mut HashSet<String>) -> bool {
        match ty {
            Ty::Str | Ty::Error => true,
            Ty::Int | Ty::Float | Ty::Bool | Ty::Unit => false,
            Ty::Struct(n) => {
                if !seen.insert(n.clone()) {
                    return false;
                }
                match self.structs.get(n) {
                    Some(fs) => fs.iter().any(|(_, t)| self.droppable_in(t, seen)),
                    None => false,
                }
            }
            Ty::Enum(n) => {
                if !seen.insert(n.clone()) {
                    return false;
                }
                match self.enums.get(n) {
                    Some(vs) => vs
                        .iter()
                        .any(|(_, ts)| ts.iter().any(|t| self.droppable_in(t, seen))),
                    None => false,
                }
            }
            Ty::List(_) => true,
            Ty::Map(_, _) => true,
            Ty::Handle(_) | Ty::ExternHandle(_) => true,
            Ty::Option(t) => self.droppable_in(t, seen),
            Ty::Result(a, b) => self.droppable_in(a, seen) || self.droppable_in(b, seen),
        }
    }

    /// Un tipo es clonable solo si todos sus recursos lo son. Los handles
    /// externos y los handles de red no se duplican.
    pub(super) fn cloneable(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Handle(_) | Ty::ExternHandle(_) => false,
            Ty::Struct(n) => self
                .structs
                .get(n)
                .is_some_and(|fs| fs.iter().all(|(_, t)| self.cloneable(t))),
            Ty::Enum(n) => self.enums.get(n).is_some_and(|vs| {
                vs.iter()
                    .all(|(_, ts)| ts.iter().all(|t| self.cloneable(t)))
            }),
            Ty::Option(t) | Ty::List(t) => self.cloneable(t),
            Ty::Map(k, v) => self.cloneable(k) && self.cloneable(v),
            Ty::Result(a, b) => self.cloneable(a) && self.cloneable(b),
            Ty::Int | Ty::Float | Ty::Bool | Ty::Str | Ty::Unit | Ty::Error => true,
        }
    }

    pub(super) fn drop_name(&self, ty: &Ty) -> Option<String> {
        if !self.droppable(ty) {
            return None;
        }
        Some(match ty {
            Ty::Str => "lg_drop_str".to_string(),
            Ty::Error => "lg_drop_Error".to_string(),
            _ => format!("lg_drop_{}", mangle(ty)),
        })
    }

    pub(super) fn clone_name(&self, ty: &Ty) -> Option<String> {
        if !self.droppable(ty) || !self.cloneable(ty) {
            return None;
        }
        Some(match ty {
            Ty::Str => "lg_clone_str".to_string(),
            Ty::Error => "lg_clone_Error".to_string(),
            _ => format!("lg_clone_{}", mangle(ty)),
        })
    }

    /// Nombre de la función de liberación, asegurando que el tipo esté emitido.
    pub(super) fn glue_drop(&mut self, ty: &Ty) -> Option<String> {
        let n = self.drop_name(ty)?;
        self.cty(ty);
        Some(n)
    }

    pub(super) fn glue_clone(&mut self, ty: &Ty) -> Option<String> {
        let n = self.clone_name(ty)?;
        self.cty(ty);
        Some(n)
    }

    /// Nombre C de un tipo; emite su definición (y las de sus dependencias).
    pub(super) fn cty(&mut self, ty: &Ty) -> String {
        match ty {
            Ty::Int => "int64_t".to_string(),
            Ty::Float => "double".to_string(),
            Ty::Bool => "bool".to_string(),
            Ty::Str => "lg_str".to_string(),
            Ty::Unit => "lg_unit".to_string(),
            Ty::Error => "lg_Error".to_string(),
            Ty::Struct(n) => {
                self.ensure_struct(n);
                c_type_name(n)
            }
            Ty::Enum(n) => {
                self.ensure_enum(n);
                c_type_name(n)
            }
            Ty::Option(t) => {
                let name = format!("lg_{}", mangle(ty));
                if self.emitted.insert(name.clone()) {
                    let ct = self.cty(t);
                    self.type_defs.push_str(&format!(
                        "typedef struct {{ bool is_some; {} value; }} {};\n",
                        ct, name
                    ));
                    self.emit_glue(ty);
                }
                name
            }
            Ty::List(t) => {
                let name = format!("lg_{}", mangle(ty));
                if self.emitted.insert(name.clone()) {
                    let et = self.cty(t);
                    self.type_defs.push_str(&format!(
                        "typedef struct {{ {} *ptr; int64_t len; int64_t cap; uint64_t *ids; }} {};\n",
                        et, name
                    ));
                    self.emit_list_helpers(ty);
                }
                name
            }
            Ty::Handle(n) => format!("lg_{}", n),
            Ty::ExternHandle(n) => {
                self.ensure_extern_handle(n);
                c_type_name(n)
            }
            Ty::Map(k, v) => {
                let name = format!("lg_{}", mangle(ty));
                if self.emitted.insert(name.clone()) {
                    let kc = self.cty(k);
                    let vc = self.cty(v);
                    let oc = self.cty(&Ty::Option(v.clone()));
                    let lk = self.cty(&Ty::List(k.clone()));
                    let lv = self.cty(&Ty::List(v.clone()));
                    self.emit_map_helpers(ty, &name, &kc, &vc, &oc, &lk, &lv);
                }
                name
            }
            Ty::Result(t, e) => {
                let name = format!("lg_{}", mangle(ty));
                if self.emitted.insert(name.clone()) {
                    let tc = self.cty(t);
                    let ec = self.cty(e);
                    self.type_defs.push_str(&format!(
                        "typedef struct {{ bool ok; union {{ {} ok_v; {} err_v; }} as; }} {};\n",
                        tc, ec, name
                    ));
                    self.emit_glue(ty);
                }
                name
            }
        }
    }
}
