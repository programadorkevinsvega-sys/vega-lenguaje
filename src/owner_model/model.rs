#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OwnerId {
    pub function: u32,
    pub index: u32,
    pub kind: OwnerIdentityKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OwnerIdentityKind {
    Parameter,
    SsaValue,
    Projection,
    Phi,
    LocalStorage,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OwnerLocation {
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
pub enum OwnerState {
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
pub struct OwnerDefinition {
    pub id: OwnerId,
    pub ty: Type,
    pub origin: OwnerOrigin,
    pub location: OwnerLocation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnerValueBinding {
    pub value: ValueId,
    pub ty: Type,
    pub location: OwnerLocation,
    /// None means the SSA expression aliases the owner currently stored at this location.
    pub owner: Option<OwnerId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OwnerOrigin {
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
    VariantPayload {
        parent: ValueId,
        variant: String,
        index: u32,
    },
    GenericPayload {
        parent: ValueId,
        index: u32,
    },
    LocalStorage {
        local: LocalId,
        site: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OwnerAction {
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
pub struct OwnerBlock {
    pub id: u32,
    pub actions: Vec<OwnerAction>,
    pub terminator: OwnershipTerminator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnerFunction {
    pub name: String,
    pub function_index: u32,
    pub return_type: Type,
    pub parameters: Vec<(LocalId, ParamMode, Type)>,
    pub temporary_values: Vec<(ValueId, LocalId)>,
    pub value_bindings: Vec<OwnerValueBinding>,
    pub definitions: Vec<OwnerDefinition>,
    pub tracked_locations: Vec<OwnerLocation>,
    pub tracked_loans: Vec<LoanId>,
    pub external_calls: Vec<String>,
    pub blocks: Vec<OwnerBlock>,
    pub entry: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnerModule {
    pub functions: Vec<OwnerFunction>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnerModelError {
    pub function: String,
    pub block: Option<u32>,
    pub message: String,
}
