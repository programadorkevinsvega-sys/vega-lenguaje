mod frame;
mod resolution;

pub(in crate::multi_function_drop) use frame::{
    finish_frame, prepare_callee_frame, PreparedCalleeFrame,
};
pub(in crate::multi_function_drop) use resolution::resolve_function;
