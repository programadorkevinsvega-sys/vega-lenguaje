use super::*;

fn def(id: u32, ty: Type) -> Option<ValueDef> {
    Some(ValueDef {
        id: ValueId(id),
        ty,
    })
}

fn instruction(result: Option<ValueDef>, kind: InstructionKind) -> Instruction {
    Instruction { result, kind }
}

fn block(id: u32, instructions: Vec<Instruction>, terminator: Terminator) -> BasicBlock {
    BasicBlock {
        id: BlockId(id),
        instructions,
        terminator,
    }
}

fn local(name: &str, ty: Type, mutable: bool) -> LocalDecl {
    LocalDecl {
        name: name.into(),
        ty,
        mutable,
    }
}

fn function(
    name: &str,
    params: Vec<Parameter>,
    return_type: Type,
    locals: Vec<LocalDecl>,
    blocks: Vec<BasicBlock>,
) -> Function {
    Function {
        name: name.into(),
        params,
        return_type,
        locals,
        entry: BlockId(0),
        blocks,
    }
}

fn verified(function: Function) -> Result<(), Vec<Diagnostic>> {
    verify(&Module {
        functions: vec![function],
        frontend: None,
        resource_ssa: None,
        resource_low_level: None,
    })
}

fn has_error(result: Result<(), Vec<Diagnostic>>, fragment: &str) -> bool {
    result
        .err()
        .is_some_and(|errors| errors.iter().any(|error| error.message.contains(fragment)))
}

include!("tests/cases_01.rs");
include!("tests/cases_02.rs");
include!("tests/cases_03.rs");
