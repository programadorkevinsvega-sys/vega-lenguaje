use super::*;

impl Tc {
    pub(super) fn instantiate(
        &mut self,
        info: &FnInfo,
    ) -> (Vec<Type>, Type, HashMap<String, Type>) {
        let mut map = HashMap::new();
        for g in &info.generics {
            let v = self.fresh();
            map.insert(g.clone(), v);
        }
        let ps = info.params.iter().map(|p| subst_names(p, &map)).collect();
        let r = subst_names(&info.ret, &map);
        (ps, r, map)
    }

    pub(super) fn is_send_type(&mut self, ty: &Type, seen: &mut HashSet<String>) -> bool {
        match self.resolve(ty) {
            Type::Fn(_, _) | Type::Never => true,
            Type::Con(name, args) => {
                if matches!(
                    name.as_str(),
                    "str" | "Slice" | "Shared" | "Weak" | "Mutex" | "Future"
                ) {
                    return false;
                }
                if matches!(
                    name.as_str(),
                    "Int"
                        | "Int8"
                        | "Int16"
                        | "Int32"
                        | "Int64"
                        | "UInt"
                        | "UInt8"
                        | "UInt16"
                        | "UInt32"
                        | "UInt64"
                        | "Float"
                        | "Float32"
                        | "Float64"
                        | "Bool"
                        | "Char"
                        | "Unit"
                        | "String"
                        | "Error"
                ) {
                    return true;
                }
                let key = format!("{}<{:?}>", name, args);
                if !seen.insert(key.clone()) {
                    return true;
                }
                let result = match name.as_str() {
                    "List" | "Option" => args.len() == 1 && self.is_send_type(&args[0], seen),
                    "Map" | "Result" => {
                        args.len() == 2
                            && self.is_send_type(&args[0], seen)
                            && self.is_send_type(&args[1], seen)
                    }
                    _ => {
                        if let Some(info) = self.structs.get(&name).cloned() {
                            let substitutions: HashMap<String, Type> = info
                                .generics
                                .iter()
                                .cloned()
                                .zip(args.iter().cloned())
                                .collect();
                            let fields: Vec<Type> = info
                                .fields
                                .iter()
                                .map(|(_, field)| subst_names(field, &substitutions))
                                .collect();
                            fields.iter().all(|field| self.is_send_type(field, seen))
                        } else if let Some(info) = self.enums.get(&name).cloned() {
                            let substitutions: HashMap<String, Type> = info
                                .generics
                                .iter()
                                .cloned()
                                .zip(args.iter().cloned())
                                .collect();
                            let fields: Vec<Type> = info
                                .variants
                                .iter()
                                .flat_map(|(_, fields)| fields.iter())
                                .map(|field| subst_names(field, &substitutions))
                                .collect();
                            fields.iter().all(|field| self.is_send_type(field, seen))
                        } else {
                            // Tipos externos u opacos no son Send sin contrato explícito.
                            false
                        }
                    }
                };
                seen.remove(&key);
                result
            }
            Type::Var(_) | Type::Dyn => false,
        }
    }

    pub(super) fn check_bounds(&mut self, what: &str, info: &FnInfo, map: &HashMap<String, Type>) {
        for (generic, traits) in &info.bounds {
            let ty = match map.get(generic) {
                Some(ty) => ty.clone(),
                None => continue,
            };
            for tr in traits {
                if tr == "Send" {
                    if !self.is_send_type(&ty, &mut HashSet::new()) {
                        let resolved = self.resolve(&ty);
                        self.err(format!(
                            "el tipo {:?} no implementa Send y no puede transferirse entre hilos en {}",
                            resolved, what
                        ));
                    }
                    continue;
                }
                if let Type::Con(name, _) = self.resolve(&ty) {
                    if !self.traits.contains_key(tr) {
                        continue;
                    }
                    let own = self
                        .bounds
                        .get(&name)
                        .is_some_and(|bounds| bounds.contains(tr));
                    if !own && !self.trait_impls.contains(&(tr.clone(), name.clone())) {
                        self.err(format!(
                            "el tipo `{}` no implementa el trait `{}` requerido por `{}`",
                            name, tr, what
                        ));
                    }
                }
            }
        }
    }
}
