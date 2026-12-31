use super::model::{CheckError, Checker, OwnershipFacts};
use crate::ast::Program;
use crate::typeck::TypeFacts;

pub(crate) fn check_program_with(program: &Program, facts: TypeFacts) -> Vec<CheckError> {
    check_program_with_facts(program, facts).0
}

pub(crate) fn check_program_with_facts(
    program: &Program,
    facts: TypeFacts,
) -> (Vec<CheckError>, OwnershipFacts) {
    let mut checker = Checker::new(program, facts);
    checker.run(program);
    (checker.errors, checker.ownership_facts)
}

#[allow(dead_code)]
pub(crate) fn check_program(program: &Program) -> Vec<CheckError> {
    let (_, facts) = crate::typeck::analyze(program);
    check_program_with(program, facts)
}
