use std::collections::{HashMap, HashSet};

use crate::ast::{FnDecl, TypeRef};
use crate::checker::OwnershipFacts;
use crate::typeck::TypeFacts;
use crate::verified_ir;

use super::FunctionLowerer;

impl<'a> FunctionLowerer<'a> {
    pub(super) fn new(
        source: &'a FnDecl,
        label: String,
        owner_type: Option<&'a TypeRef>,
        type_facts: &'a TypeFacts,
        ownership_facts: &'a OwnershipFacts,
        copy_types: &'a HashSet<String>,
        module_names: &HashSet<String>,
    ) -> Self {
        let mut copy_generics = HashSet::new();
        for generic in &source.generics {
            if generic.bounds.iter().any(|bound| bound.name == "Copy") {
                copy_generics.insert(generic.name.clone());
            }
        }
        Self {
            source,
            label,
            owner_type,
            type_facts,
            ownership_facts,
            copy_types,
            module_names: module_names.clone(),
            copy_generics,
            scopes: vec![HashMap::new()],
            locals: Vec::new(),
            params: Vec::new(),
            expressions: Vec::new(),
            temporary_values: Vec::new(),
            expression_origins: HashMap::new(),
            loop_depth: 0,
            errors: Vec::new(),
        }
    }

    pub(super) fn diagnostic(&self, message: impl Into<String>) -> verified_ir::Diagnostic {
        verified_ir::Diagnostic {
            function: self.label.clone(),
            block: None,
            instruction: None,
            message: message.into(),
        }
    }
}
