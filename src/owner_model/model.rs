use crate::ownership_cfg::{LoanId, OwnershipTerminator, PlacePath};
use crate::verified_ir::{LocalId, ParamMode, Type, ValueId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct OwnerId {
    pub(crate) function: u32,
    pub(crate) index: u32,
    pub(crate) kind: OwnerIdentityKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum OwnerIdentityKind {
    Parameter,
    SsaValue,
    Projection,
    Phi,
    LocalStorage,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum OwnerLocation {
    Local(LocalId),
    Temporary(ValueId),
    Field {
        base: Box<OwnerLocation>,
        name: String,
    },
    VariantField {
        base: Box<OwnerLocation>,
        variant: String,
        index: u32,
    },
    GenericPayload {
        base: Box<OwnerLocation>,
        index: u32,
    },
    DynamicPayload {
        base: Box<OwnerLocation>,
        operation: ValueId,
        index: u32,
    },
    DynamicIndex {
        base: Box<OwnerLocation>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OwnerState {
    Uninitialized,
    Valid,
    Moved,
    PartiallyMoved,
    BorrowedShared,
    BorrowedMutable,
    Destroyed,
    InTransit,
    Transferred,
    Returned,
    MaybeValid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OwnerDefinition {
    pub(crate) id: OwnerId,
    pub(crate) ty: Type,
    pub(crate) origin: OwnerOrigin,
    pub(crate) location: OwnerLocation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OwnerValueBinding {
    pub(crate) value: ValueId,
    pub(crate) ty: Type,
    pub(crate) location: OwnerLocation,
    /// None means the SSA expression aliases the owner currently stored at this location.
    pub(crate) owner: Option<OwnerId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OwnerOrigin {
    OwnParameter {
        local: LocalId,
    },
    SsaValue {
        value: ValueId,
    },
    Field {
        value: ValueId,
        parent: ValueId,
        name: String,
    },
    LocalStorage {
        local: LocalId,
        site: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OwnerAction {
    Init {
        place: PlacePath,
        owner: OwnerId,
    },
    AcquireParameter {
        owner: OwnerId,
        local: LocalId,
    },
    Materialize {
        owner: OwnerId,
        value: ValueId,
        location: OwnerLocation,
    },
    Read {
        place: PlacePath,
    },
    Move {
        place: PlacePath,
    },
    Borrow {
        place: PlacePath,
        loan: LoanId,
        mutable: bool,
    },
    AssumeVariant {
        place: PlacePath,
        variant: String,
        payloads: Vec<(u32, Type)>,
    },
    EndBorrow {
        loan: LoanId,
        conditional: bool,
    },
    Drop {
        place: PlacePath,
        conditional: bool,
    },
    DropLocation {
        location: OwnerLocation,
        conditional: bool,
    },
    Bind {
        source: OwnerLocation,
        destination: OwnerLocation,
    },
    Replace {
        source: OwnerLocation,
        destination: OwnerLocation,
    },
    TransferCall {
        source: OwnerLocation,
        call: ValueId,
        callee: String,
        parameter_index: Option<u32>,
        argument_type: Type,
    },
    Return {
        source: OwnerLocation,
        value: ValueId,
    },
    Propagate {
        source: OwnerLocation,
        operand: ValueId,
    },
    UnwrapTry {
        source: OwnerLocation,
        result: OwnerLocation,
        payload_type: Type,
    },
    StoreField {
        source: OwnerLocation,
        destination: OwnerLocation,
    },
    Wrap {
        source: OwnerLocation,
        wrapper: ValueId,
        variant: String,
        field_index: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OwnerBlock {
    pub(crate) id: u32,
    pub(crate) actions: Vec<OwnerAction>,
    pub(crate) terminator: OwnershipTerminator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OwnerFunction {
    pub(crate) name: String,
    pub(crate) function_index: u32,
    pub(crate) return_type: Type,
    pub(crate) parameters: Vec<(LocalId, ParamMode, Type)>,
    pub(crate) temporary_values: Vec<(ValueId, LocalId)>,
    pub(crate) value_bindings: Vec<OwnerValueBinding>,
    pub(crate) definitions: Vec<OwnerDefinition>,
    pub(crate) tracked_locations: Vec<OwnerLocation>,
    pub(crate) tracked_loans: Vec<LoanId>,
    pub(crate) external_calls: Vec<String>,
    pub(crate) blocks: Vec<OwnerBlock>,
    pub(crate) entry: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg(test)]
pub(crate) struct OwnerModule {
    pub(crate) functions: Vec<OwnerFunction>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OwnerModelError {
    pub(crate) function: String,
    pub(crate) block: Option<u32>,
    pub(crate) message: String,
}
