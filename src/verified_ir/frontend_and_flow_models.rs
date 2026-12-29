include!("frontend_models.rs");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub function: String,
    pub block: Option<BlockId>,
    pub instruction: Option<usize>,
    pub message: String,
}

impl Diagnostic {
    fn function(function: &Function, message: impl Into<String>) -> Self {
        Self {
            function: function.name.clone(),
            block: None,
            instruction: None,
            message: message.into(),
        }
    }

    fn at(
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
