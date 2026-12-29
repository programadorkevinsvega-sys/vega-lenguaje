use super::*;

impl Gen {
    pub(super) fn new() -> Self {
        Gen {
            struct_names: HashSet::new(),
            enum_names: HashSet::new(),
            structs: HashMap::new(),
            enums: HashMap::new(),
            variants: HashMap::new(),
            fns: HashMap::new(),
            methods: HashMap::new(),
            emitted: HashSet::new(),
            type_defs: String::new(),
            protos: String::new(),
            ffi_protos: String::new(),
            bodies: String::new(),
            out: String::new(),
            indent: 0,
            errors: Vec::new(),
            cur_fn: String::new(),
            cur_ret: Ty::Unit,
            scopes: Vec::new(),
            loop_stack: Vec::new(),
            tmp: 0,
            cur_subst: HashMap::new(),
            struct_templates: HashMap::new(),
            enum_templates: HashMap::new(),
            instances: HashMap::new(),
            generic_fns: HashMap::new(),
            inst_fns: HashMap::new(),
            pending: Vec::new(),
            trait_decls: HashMap::new(),
            std_modules: HashSet::new(),
            external_modules: HashSet::new(),
            external_handles: HashSet::new(),
            external_record_types: HashSet::new(),
            external_fns: HashMap::new(),
            external_generic_fns: HashMap::new(),
            external_instances: HashMap::new(),
        }
    }

    pub(super) fn err<T>(&self, msg: impl Into<String>) -> R<T> {
        Err(CodegenError {
            func: self.cur_fn.clone(),
            msg: msg.into(),
        })
    }

    pub(super) fn report(&mut self, msg: String) {
        let e = CodegenError {
            func: self.cur_fn.clone(),
            msg,
        };
        if !self.errors.contains(&e) {
            self.errors.push(e);
        }
    }

    pub(super) fn push_err(&mut self, e: CodegenError) {
        if !self.errors.contains(&e) {
            self.errors.push(e);
        }
    }

    // ---------- tipos ----------
}
