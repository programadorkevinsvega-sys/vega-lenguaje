use super::*;

impl Tc {
    pub(super) fn new(contracts: ContractRegistry) -> Self {
        let mut tc = Tc {
            subst: Vec::new(),
            type_names: HashSet::new(),
            structs: HashMap::new(),
            enums: HashMap::new(),
            variants: HashMap::new(),
            fns: HashMap::new(),
            external_fns: HashMap::new(),
            external_types: HashSet::new(),
            external_opaque_types: HashSet::new(),
            external_rust_types: HashSet::new(),
            traits: HashMap::new(),
            methods: HashMap::new(),
            trait_impls: HashSet::new(),
            from_impls: HashMap::new(),
            modules: HashSet::new(),
            errors: Vec::new(),
            cur_fn: String::new(),
            cur_line: 0,
            cur_generics: Vec::new(),
            ret: unit(),
            decls: Vec::new(),
            facts: TypeFacts::default(),
            copy_types: HashSet::new(),
            bounds: HashMap::new(),
            scopes: vec![HashMap::new()],
            contracts,
        };
        for n in BUILTIN_TYPES.iter() {
            tc.type_names.insert(n.to_string());
        }
        tc.type_names.insert("Error".to_string());
        tc.type_names.insert("Future".to_string());
        // Tipos de la librería estándar de red: dos manejadores opacos (sin campos
        // ni constructor) y la petición HTTP, un struct normal de textos.
        tc.type_names.insert("Listener".to_string());
        tc.type_names.insert("Conn".to_string());
        tc.type_names.insert("Request".to_string());
        tc.structs.insert(
            "Request".to_string(),
            StructInfo {
                generics: Vec::new(),
                fields: vec![
                    ("method".to_string(), con0("String")),
                    ("path".to_string(), con0("String")),
                    ("body".to_string(), con0("String")),
                    ("headers".to_string(), con0("String")),
                ],
            },
        );
        tc.add_enum(
            "Option",
            vec!["T"],
            vec![("Some", vec![con0("T")]), ("None", vec![])],
        );
        tc.add_enum(
            "Result",
            vec!["T", "E"],
            vec![("Ok", vec![con0("T")]), ("Err", vec![con0("E")])],
        );
        tc
    }

    pub(super) fn add_enum(
        &mut self,
        name: &str,
        generics: Vec<&str>,
        variants: Vec<(&str, Vec<Type>)>,
    ) {
        for (v, _) in &variants {
            self.variants
                .entry(v.to_string())
                .or_default()
                .push(name.to_string());
        }
        self.enums.insert(
            name.to_string(),
            EnumInfo {
                generics: generics.into_iter().map(|g| g.to_string()).collect(),
                variants: variants
                    .into_iter()
                    .map(|(v, t)| (v.to_string(), t))
                    .collect(),
            },
        );
    }

    pub(super) fn err(&mut self, msg: String) {
        let e = TypeError {
            func: self.cur_fn.clone(),
            line: self.cur_line,
            msg,
        };
        if !self.errors.contains(&e) {
            self.errors.push(e);
        }
    }

    // ---------- unificación ----------

    pub(super) fn push(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub(super) fn pop(&mut self) {
        self.scopes.pop();
    }

    pub(super) fn declare(&mut self, name: &str, t: Type) {
        self.decls.push((name.to_string(), t.clone()));
        if let Some(s) = self.scopes.last_mut() {
            s.insert(name.to_string(), t);
        }
    }

    /// Clase de un tipo para el verificador de ownership.
    pub(super) fn lookup(&self, name: &str) -> Option<Type> {
        for s in self.scopes.iter().rev() {
            if let Some(t) = s.get(name) {
                return Some(t.clone());
            }
        }
        None
    }
}
