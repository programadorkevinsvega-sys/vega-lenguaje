use crate::frontend_model::Type;
use crate::resource_ir::{
    AllocationId, ContainerKind, DynamicElementId, ListOperation, ListReadOperation,
    ListReadSignature, MapOperation, MapReadOperation,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResourceInstruction {
    pub(crate) result: Option<crate::frontend_model::ValueDef>,
    pub(crate) kind: ResourceInstructionKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ResourceInstructionKind {
    Allocate {
        allocation: AllocationId,
        value: crate::frontend_model::ValueId,
        owner_slot: Option<crate::frontend_model::LocalId>,
        kind: ContainerKind,
        capacity: u32,
    },
    AllocateString {
        allocation: AllocationId,
        value: crate::frontend_model::ValueId,
        owner_slot: Option<crate::frontend_model::LocalId>,
        owner: crate::owner_model::OwnerId,
        bytes: Vec<u8>,
        byte_len: u32,
        capacity: u32,
    },
    ConstructStruct {
        value: crate::frontend_model::ValueId,
        name: String,
        arguments: Vec<crate::frontend_model::ValueId>,
        owner_slot: Option<crate::frontend_model::LocalId>,
    },
    ConstructResult {
        value: crate::frontend_model::ValueId,
        variant: String,
        payload: crate::frontend_model::ValueId,
        owner_slot: Option<crate::frontend_model::LocalId>,
    },
    ListInsert {
        container: crate::frontend_model::ValueId,
        element: crate::frontend_model::ValueId,
        id: DynamicElementId,
    },
    ListClone {
        call: crate::frontend_model::ValueId,
        source: crate::frontend_model::ValueId,
        owner_slot: Option<crate::frontend_model::LocalId>,
    },
    MapClone {
        call: crate::frontend_model::ValueId,
        source: crate::frontend_model::ValueId,
        owner_slot: Option<crate::frontend_model::LocalId>,
    },
    MapInsert {
        container: crate::frontend_model::ValueId,
        key: crate::frontend_model::ValueId,
        value: crate::frontend_model::ValueId,
        key_id: DynamicElementId,
        value_id: DynamicElementId,
    },
    MapRead {
        call: crate::frontend_model::ValueId,
        container: crate::frontend_model::ValueId,
        operation: MapReadOperation,
        arguments: Vec<crate::frontend_model::ValueId>,
    },
    ListMutate {
        call: crate::frontend_model::ValueId,
        container: crate::frontend_model::ValueId,
        operation: ListOperation,
        arguments: Vec<crate::frontend_model::ValueId>,
        inserted_id: Option<DynamicElementId>,
    },
    ListRead {
        call: crate::frontend_model::ValueId,
        container: crate::frontend_model::ValueId,
        operation: ListReadOperation,
        arguments: Vec<crate::frontend_model::ValueId>,
        signature: ListReadSignature,
    },
    MapMutate {
        call: crate::frontend_model::ValueId,
        container: crate::frontend_model::ValueId,
        operation: MapOperation,
        arguments: Vec<crate::frontend_model::ValueId>,
        inserted_key_id: Option<DynamicElementId>,
        inserted_value_id: Option<DynamicElementId>,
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
        loan: crate::ownership_cfg::LoanId,
        holder: Option<crate::frontend_model::LocalId>,
        mutable: bool,
    },
    EndResourceBorrow {
        loan: crate::ownership_cfg::LoanId,
        conditional: bool,
    },
    DropOwner {
        place: crate::ownership_cfg::PlacePath,
        ty: Type,
        conditional: bool,
    },
    AssignOwner {
        local: crate::frontend_model::LocalId,
        value: crate::frontend_model::ValueId,
        replaces_owner: bool,
    },
    AssignLocal {
        local: crate::frontend_model::LocalId,
        value: crate::frontend_model::ValueId,
    },
    BindPattern {
        source: crate::ownership_cfg::PlacePath,
        local: crate::frontend_model::LocalId,
    },
    AssignPlace {
        target: crate::frontend_model::ValueId,
        value: crate::frontend_model::ValueId,
    },
    Invoke {
        call: crate::frontend_model::ValueId,
    },
    Evaluate(crate::frontend_model::ValueId),
    AssumeVariant {
        place: crate::ownership_cfg::PlacePath,
        variant: String,
    },
}
