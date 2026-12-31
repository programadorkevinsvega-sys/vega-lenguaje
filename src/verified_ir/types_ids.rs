#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ValueId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct LocalId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BlockId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum BorrowKind {
    Shared,
    Mutable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum ParamMode {
    Read,
    Mut,
    Own,
}

/// Types carried by the target-independent IR. Resource is an opaque,
/// non-Copy owner at this layer; its concrete layout belongs to a later
/// verified type-layout description and to the selected backend.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Type {
    Unit,
    Bool,
    I64,
    F64,
    String,
    Resource(String),
    /// Fully resolved Vega type. The frontend supplies the canonical head and
    /// arguments plus its already-computed Copy/owner classification.
    Vega {
        head: String,
        args: Vec<Type>,
        ownership: ValueOwnership,
    },
    Function {
        params: Vec<Type>,
        result: Box<Type>,
    },
    Unknown(String),
    /// A checked polymorphic read-only parameter (e.g. print(value)).
    /// It is valid only as an expected argument type with ParamMode::Read.
    AnyRead,
    Ref {
        kind: BorrowKind,
        pointee: Box<Type>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum ValueOwnership {
    Copy,
    Owned,
    View,
    Unknown,
}

impl Type {
    pub(crate) fn is_copy(&self) -> bool {
        matches!(self, Self::Unit | Self::Bool | Self::I64 | Self::F64)
            || matches!(
                self,
                Self::Vega {
                    ownership: ValueOwnership::Copy,
                    ..
                }
            )
            || matches!(
                self,
                Self::Ref {
                    kind: BorrowKind::Shared,
                    ..
                }
            )
    }

    pub(crate) fn is_reference(&self) -> bool {
        matches!(self, Self::Ref { .. })
            || matches!(
                self,
                Self::Vega {
                    ownership: ValueOwnership::View,
                    ..
                }
            )
    }

    pub(crate) fn is_resource(&self) -> bool {
        matches!(self, Self::String | Self::Resource(_))
            || matches!(
                self,
                Self::Vega {
                    ownership: ValueOwnership::Owned,
                    ..
                }
            )
    }

    pub(crate) fn is_known(&self) -> bool {
        match self {
            Self::Unknown(_) => false,
            Self::Vega {
                args, ownership, ..
            } => *ownership != ValueOwnership::Unknown && args.iter().all(Self::is_known),
            Self::Function { params, result } => {
                params.iter().all(Self::is_known) && result.is_known()
            }
            Self::AnyRead => true,
            Self::Ref { pointee, .. } => pointee.is_known(),
            _ => true,
        }
    }
}
