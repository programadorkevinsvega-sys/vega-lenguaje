//! Registro y parser de contratos de ownership para APIs externas.
//!
//! Los contratos son declaraciones exactas: no admiten comodines ni
//! inferencias por nombre. Se comparten entre typeck y ownership checker.

use std::collections::HashMap;

use crate::ast::{Mode, TypeRef};

mod parser;
use parser::parse_contract;

#[derive(Clone, Debug, PartialEq)]
pub enum ContractOrigin {
    SelfValue,
    Param(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExternalContract {
    pub symbol: String,
    pub receiver: Option<String>,
    pub params: Vec<TypeRef>,
    pub modes: Vec<Mode>,
    pub ret: TypeRef,
    pub self_mode: Option<Mode>,
    pub from: Option<ContractOrigin>,
}

#[derive(Clone, Debug, Default)]
pub struct ContractRegistry {
    functions: HashMap<String, ExternalContract>,
    methods: HashMap<(String, String), ExternalContract>,
}

impl ContractRegistry {
    pub fn parse(source: &str) -> Result<Self, String> {
        let mut registry = Self::default();
        for (line_index, raw) in source.lines().enumerate() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let contract = parse_contract(line)
                .map_err(|error| format!("contrato línea {}: {}", line_index + 1, error))?;
            if let Some(receiver) = &contract.receiver {
                let key = (receiver.clone(), contract.symbol.clone());
                if registry.methods.insert(key, contract).is_some() {
                    return Err(format!("contrato duplicado en línea {}", line_index + 1));
                }
            } else if registry
                .functions
                .insert(contract.symbol.clone(), contract)
                .is_some()
            {
                return Err(format!("contrato duplicado en línea {}", line_index + 1));
            }
        }
        Ok(registry)
    }

    pub fn standard() -> Self {
        Self::parse(include_str!("../contracts/externals.vgc"))
            .expect("los contratos estándar de Vega deben ser válidos")
    }

    pub fn function(&self, symbol: &str) -> Option<&ExternalContract> {
        self.functions.get(symbol)
    }

    pub fn method(&self, receiver: &str, name: &str) -> Option<&ExternalContract> {
        self.methods.get(&(receiver.to_string(), name.to_string()))
    }

    /// Indica si existe al menos un método externo con este tipo receptor.
    /// Conserva los contratos exactos de manifiestos estándar.
    pub fn has_receiver_type(&self, receiver: &str) -> bool {
        self.methods.keys().any(|(name, _)| name == receiver)
    }
}

#[cfg(test)]
#[path = "contracts/tests.rs"]
mod tests;
