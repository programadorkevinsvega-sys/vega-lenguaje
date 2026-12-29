#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DropGluePlan {
    pub root: LayoutType,
    pub functions: BTreeMap<LayoutType, DropGlueBody>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropGlueBody {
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
pub struct DropFieldCall {
    pub name: String,
    pub ty: LayoutType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DropVariantCall {
    pub name: String,
    pub field_count: usize,
    pub fields: Vec<(usize, LayoutType)>,
}
