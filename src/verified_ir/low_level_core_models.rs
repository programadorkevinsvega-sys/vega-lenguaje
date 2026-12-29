#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalDecl {
    pub name: String,
    pub ty: Type,
    pub mutable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parameter {
    pub local: LocalId,
    pub mode: ParamMode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueDef {
    pub id: ValueId,
    /// Result types are explicit in the serialized IR and are checked against
    /// the instruction semantics by the verifier.
    pub ty: Type,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Constant {
    Bool(bool),
    I64(i64),
    F64Bits(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Negate,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverflowMode {
    Checked,
    Wrapping,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinarySemantics {
    Integer { overflow: OverflowMode },
    IntegerComparison,
    FloatIeee,
    Boolean,
    Equality,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instruction {
    pub result: Option<ValueDef>,
    pub kind: InstructionKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstructionKind {
    Const {
        value: Constant,
    },
    LoadCopy {
        local: LocalId,
    },
    Store {
        local: LocalId,
        value: ValueId,
    },
    MoveOut {
        local: LocalId,
    },
    Borrow {
        local: LocalId,
        kind: BorrowKind,
    },
    EndBorrow {
        borrow: ValueId,
    },
    Unary {
        op: UnaryOp,
        operand: ValueId,
        integer_overflow: Option<OverflowMode>,
    },
    Binary {
        op: BinaryOp,
        left: ValueId,
        right: ValueId,
        semantics: BinarySemantics,
    },
    Call {
        callee: String,
        args: Vec<ValueId>,
    },
    /// Built-in scalar output is an explicit low-level side effect, not an
    /// implicit frontend-only call that a backend has to rediscover.
    Print {
        value: ValueId,
    },
    Drop {
        local: LocalId,
    },
    // Resource operations have explicit low-level variants. They retain the
    // original SSA/owner/allocation identities and are verified against the
    // bound Resource SSA module before emission.
    Allocate {
        allocation: crate::resource_ir::AllocationId,
        value: ValueId,
        owner_slot: Option<LocalId>,
        kind: crate::resource_ir::ContainerKind,
        capacity: u32,
    },
    AllocateString {
        allocation: crate::resource_ir::AllocationId,
        value: ValueId,
        owner_slot: Option<LocalId>,
        owner: crate::owner_model::OwnerId,
        bytes: Vec<u8>,
        byte_len: u32,
        capacity: u32,
    },
    ConstructStruct {
        value: ValueId,
        name: String,
        arguments: Vec<ValueId>,
        owner_slot: Option<LocalId>,
    },
    ConstructResult {
        value: ValueId,
        variant: String,
        payload: ValueId,
        owner_slot: Option<LocalId>,
    },
    ListInsert {
        container: ValueId,
        element: ValueId,
        id: crate::resource_ir::DynamicElementId,
    },
    ListClone {
        call: ValueId,
        source: ValueId,
        owner_slot: Option<LocalId>,
    },
    MapClone {
        call: ValueId,
        source: ValueId,
        owner_slot: Option<LocalId>,
    },
    MapInsert {
        container: ValueId,
        key: ValueId,
        value: ValueId,
        key_id: crate::resource_ir::DynamicElementId,
        value_id: crate::resource_ir::DynamicElementId,
    },
    MapRead {
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::MapReadOperation,
        arguments: Vec<ValueId>,
    },
    ListMutate {
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::ListOperation,
        arguments: Vec<ValueId>,
        inserted_id: Option<crate::resource_ir::DynamicElementId>,
    },
    ListRead {
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::ListReadOperation,
        arguments: Vec<ValueId>,
        signature: crate::resource_ir::ListReadSignature,
    },
    MapMutate {
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::MapOperation,
        arguments: Vec<ValueId>,
        inserted_key_id: Option<crate::resource_ir::DynamicElementId>,
        inserted_value_id: Option<crate::resource_ir::DynamicElementId>,
    },
    InitializeOwner {
        place: crate::ownership_cfg::PlacePath,
    },
    ReadOwner {
        place: crate::ownership_cfg::PlacePath,
    },
    MoveOwner {
        place: crate::ownership_cfg::PlacePath,
    },
    BorrowOwner {
        place: crate::ownership_cfg::PlacePath,
        mutable: bool,
    },
    EndResourceBorrow {
        loan: crate::ownership_cfg::LoanId,
    },
    DropOwner {
        place: crate::ownership_cfg::PlacePath,
        ty: Type,
        conditional: bool,
    },
    AssignOwner {
        local: LocalId,
        value: ValueId,
        replaces_owner: bool,
    },
    AssignLocal {
        local: LocalId,
        value: ValueId,
    },
    BindPattern {
        source: crate::ownership_cfg::PlacePath,
        local: LocalId,
    },
    AssignPlace {
        target: ValueId,
        value: ValueId,
    },
    Invoke {
        call: ValueId,
    },
    Evaluate(ValueId),
    AssumeVariant {
        place: crate::ownership_cfg::PlacePath,
        variant: String,
    },
}

impl InstructionKind {
    pub fn is_resource_operation(&self) -> bool {
        matches!(
            self,
            Self::Allocate { .. }
                | Self::AllocateString { .. }
                | Self::ConstructStruct { .. }
                | Self::ConstructResult { .. }
                | Self::ListInsert { .. }
                | Self::ListClone { .. }
                | Self::MapClone { .. }
                | Self::MapInsert { .. }
                | Self::MapRead { .. }
                | Self::ListMutate { .. }
                | Self::ListRead { .. }
                | Self::MapMutate { .. }
                | Self::InitializeOwner { .. }
                | Self::ReadOwner { .. }
                | Self::MoveOwner { .. }
                | Self::BorrowOwner { .. }
                | Self::EndResourceBorrow { .. }
                | Self::DropOwner { .. }
                | Self::AssignOwner { .. }
                | Self::AssignLocal { .. }
                | Self::BindPattern { .. }
                | Self::AssignPlace { .. }
                | Self::Invoke { .. }
                | Self::Evaluate(_)
                | Self::AssumeVariant { .. }
        )
    }
}
