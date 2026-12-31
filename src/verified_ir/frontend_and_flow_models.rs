use super::{BlockId, Function};
#[path = "frontend_models.rs"]
mod frontend_models;

pub(crate) use frontend_models::{
    DestructorContract, FrontendAbi, FrontendAccess, FrontendBinaryOp, FrontendBorrowContract,
    FrontendCallable, FrontendDeclaration, FrontendDeclarationKind, FrontendExpression,
    FrontendExpressionKind, FrontendExternalGeneric, FrontendFromConversion, FrontendFunction,
    FrontendLocal, FrontendModule, FrontendParameter, FrontendPattern, FrontendSpecialization,
    FrontendStatement, FrontendStatementKind, FrontendTypeLayout, FrontendTypeLayoutKind,
    LayoutField, LayoutGenericParameter, LayoutType, LayoutVariant,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Diagnostic {
    pub(crate) function: String,
    pub(crate) block: Option<BlockId>,
    pub(crate) instruction: Option<usize>,
    pub(crate) message: String,
}

impl Diagnostic {
    pub(crate) fn function(function: &Function, message: impl Into<String>) -> Self {
        Self {
            function: function.name.clone(),
            block: None,
            instruction: None,
            message: message.into(),
        }
    }

    pub(crate) fn at(
        function: &Function,
        block: BlockId,
        instruction: Option<usize>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            function: function.name.clone(),
            block: Some(block),
            instruction,
            message: message.into(),
        }
    }
}
