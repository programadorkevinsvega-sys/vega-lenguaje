//! Backend x86-64 System V/Linux. Emite GNU assembler AT&T directamente
//! desde la IR tipada; nunca genera ni analiza código C.
pub(crate) const ARG_REGS: [&str; 6] = ["%rdi", "%rsi", "%rdx", "%rcx", "%r8", "%r9"];

pub(crate) fn symbol(name: &str) -> String {
    if name == "main" {
        return "main".into();
    }
    let suffix = name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>();
    format!("vega_{suffix}")
}

fn offset(slot: usize) -> isize {
    -8 * (slot as isize + 1)
}

#[path = "scalar/api.rs"]
mod api;
#[path = "scalar/emission.rs"]
mod emission;
#[path = "scalar/validation.rs"]
mod validation;
pub(crate) use api::generate_from_verified_backend;
use emission::generate_low_level_verified;

#[cfg(test)]
use api::generate_with_resources;
#[cfg(test)]
pub(crate) use api::{generate_verified_with_drop_plans, generate_verified_with_resources};

#[cfg(test)]
#[path = "scalar/tests.rs"]
mod tests;
