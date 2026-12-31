use super::{BlockId, Function};
pub(crate) use crate::frontend_model::Diagnostic;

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
