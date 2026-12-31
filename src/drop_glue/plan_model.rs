use crate::frontend_model::{DestructorContract, LayoutType};
use std::collections::BTreeMap;
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DropGluePlan {
    pub(crate) root: LayoutType,
    pub(crate) functions: BTreeMap<LayoutType, DropGlueBody>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DropGlueBody {
    String,
    Error,
    External(DestructorContract),
    BuiltinHandle {
        name: String,
    },
    Struct {
        fields: Vec<DropFieldCall>,
    },
    Enum {
        variants: Vec<DropVariantCall>,
    },
    Option {
        payload: Option<LayoutType>,
    },
    Result {
        ok: Option<LayoutType>,
        error: Option<LayoutType>,
    },
    List {
        element: Option<LayoutType>,
    },
    Map {
        key: Option<LayoutType>,
        value: Option<LayoutType>,
    },
    /// Future is a compiler-generated async state machine. Its fields and
    /// cancellation/drop sequence do not exist until async lowering.
    DeferredAsyncFuture {
        output: LayoutType,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DropFieldCall {
    pub(crate) name: String,
    pub(crate) ty: LayoutType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DropVariantCall {
    pub(crate) name: String,
    pub(crate) field_count: usize,
    pub(crate) fields: Vec<(usize, LayoutType)>,
}
