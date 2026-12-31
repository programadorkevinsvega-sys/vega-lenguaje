use super::analysis_helpers::{is_upper, root_name};
use super::{builtin_fn_sig, builtin_method_sig, Callee, Checker, Env};
use crate::ast::Expr;

impl Checker {
    pub(super) fn resolve(&self, callee: &Expr, env: &Env) -> Callee {
        match callee {
            Expr::Name(function) => {
                if let Some(sig) = env.callables.get(function) {
                    return Callee::Func(sig.clone());
                }
                if let Some(sig) = self.fns.get(function) {
                    return Callee::Func(sig.clone());
                }
                if let Some(sig) = builtin_fn_sig(function) {
                    return Callee::Func(sig);
                }
                if is_upper(function) {
                    return Callee::Ctor(function.clone());
                }
                Callee::Unknown
            }
            Expr::Field { obj, name } => {
                if let Expr::Name(module_or_type) = &**obj {
                    if let Some(sig) = self
                        .external_fns
                        .get(&(module_or_type.clone(), name.clone()))
                    {
                        return Callee::Func(sig.clone());
                    }
                    if let Some(contract) = self
                        .contracts
                        .function(&format!("{}.{}", module_or_type, name))
                    {
                        return Callee::Func(self.external_sig(contract));
                    }
                    if is_upper(module_or_type) {
                        if is_upper(name) {
                            return Callee::Ctor(name.clone());
                        }
                        return Callee::Unknown;
                    }
                }

                if let Some(root) = root_name(obj) {
                    if env.vars.contains_key(&root) {
                        if let Expr::Name(receiver) = &**obj {
                            if let Some(head) = self.head_of_var(&root) {
                                if let Some(sig) =
                                    self.methods_by_type.get(&(head.clone(), name.clone()))
                                {
                                    return Callee::Method(sig.clone());
                                }
                                if let Some(contract) = self.contracts.method(&head, name) {
                                    return Callee::Method(self.external_sig(contract));
                                }
                                if let Some(sig) = builtin_method_sig(&head, name) {
                                    return Callee::Method(sig);
                                }
                                if let Some(traits) =
                                    self.generic_traits.get(&(self.cur_fn.clone(), head))
                                {
                                    for trait_name in traits {
                                        if let Some(sig) = self
                                            .trait_methods
                                            .get(&(trait_name.clone(), name.clone()))
                                        {
                                            return Callee::Method(sig.clone());
                                        }
                                    }
                                }
                            } else if receiver == "self" {
                                if let Some((trait_name, _)) = self.cur_fn.split_once('.') {
                                    if let Some(sig) = self
                                        .trait_methods
                                        .get(&(trait_name.to_string(), name.clone()))
                                    {
                                        return Callee::Method(sig.clone());
                                    }
                                }
                            }
                        }
                    }
                } else if let Some(head) = self.head_of_expr(obj, env) {
                    if let Some(contract) = self.contracts.method(&head, name) {
                        return Callee::Method(self.external_sig(contract));
                    }
                    if let Some(sig) = builtin_method_sig(&head, name) {
                        return Callee::Method(sig);
                    }
                }
                Callee::Unknown
            }
            _ => Callee::Unknown,
        }
    }
}
