use crate::verified_ir::{
    verify, BasicBlock, BlockId, Diagnostic, Function, Instruction, InstructionKind, LocalDecl,
    Parameter, ScalarLowLevelModule, Terminator, Type, ValueDef, ValueId,
};

#[path = "tests/cases_01.rs"]
mod cases_01;
#[path = "tests/cases_02.rs"]
mod cases_02;
#[path = "tests/cases_03.rs"]
mod cases_03;
#[path = "tests/frontend_module_verification.rs"]
mod frontend_module_verification;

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
    verify(&ScalarLowLevelModule {
        functions: vec![function],
    })
}

fn has_error(result: Result<(), Vec<Diagnostic>>, fragment: &str) -> bool {
    result
        .err()
        .is_some_and(|errors| errors.iter().any(|error| error.message.contains(fragment)))
}
