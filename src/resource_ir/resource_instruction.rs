use crate::resource_ir::{
    AllocationId, ContainerKind, DynamicElementId, ListOperation, ListReadOperation,
    ListReadSignature, MapOperation, MapReadOperation,
};
use crate::verified_ir::Type;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResourceInstruction {
    pub(crate) result: Option<crate::verified_ir::ValueDef>,
    pub(crate) kind: ResourceInstructionKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ResourceInstructionKind {
    Allocate {
        allocation: AllocationId,
        value: crate::verified_ir::ValueId,
        owner_slot: Option<crate::verified_ir::LocalId>,
        kind: ContainerKind,
        capacity: u32,
    },
    AllocateString {
        allocation: AllocationId,
        value: crate::verified_ir::ValueId,
        owner_slot: Option<crate::verified_ir::LocalId>,
        owner: crate::owner_model::OwnerId,
        bytes: Vec<u8>,
        byte_len: u32,
        capacity: u32,
    },
    ConstructStruct {
        value: crate::verified_ir::ValueId,
        name: String,
        arguments: Vec<crate::verified_ir::ValueId>,
        owner_slot: Option<crate::verified_ir::LocalId>,
    },
    ConstructResult {
        value: crate::verified_ir::ValueId,
        variant: String,
        payload: crate::verified_ir::ValueId,
        owner_slot: Option<crate::verified_ir::LocalId>,
    },
    ListInsert {
        container: crate::verified_ir::ValueId,
        element: crate::verified_ir::ValueId,
        id: DynamicElementId,
    },
    ListClone {
        call: crate::verified_ir::ValueId,
        source: crate::verified_ir::ValueId,
        owner_slot: Option<crate::verified_ir::LocalId>,
    },
    MapClone {
        call: crate::verified_ir::ValueId,
        source: crate::verified_ir::ValueId,
        owner_slot: Option<crate::verified_ir::LocalId>,
    },
    MapInsert {
        container: crate::verified_ir::ValueId,
        key: crate::verified_ir::ValueId,
        value: crate::verified_ir::ValueId,
        key_id: DynamicElementId,
        value_id: DynamicElementId,
    },
    MapRead {
        call: crate::verified_ir::ValueId,
        container: crate::verified_ir::ValueId,
        operation: MapReadOperation,
        arguments: Vec<crate::verified_ir::ValueId>,
    },
    ListMutate {
        call: crate::verified_ir::ValueId,
        container: crate::verified_ir::ValueId,
        operation: ListOperation,
        arguments: Vec<crate::verified_ir::ValueId>,
        inserted_id: Option<DynamicElementId>,
    },
    ListRead {
        call: crate::verified_ir::ValueId,
        container: crate::verified_ir::ValueId,
        operation: ListReadOperation,
        arguments: Vec<crate::verified_ir::ValueId>,
        signature: ListReadSignature,
    },
    MapMutate {
        call: crate::verified_ir::ValueId,
        container: crate::verified_ir::ValueId,
        operation: MapOperation,
        arguments: Vec<crate::verified_ir::ValueId>,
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
        local: crate::verified_ir::LocalId,
        value: crate::verified_ir::ValueId,
        replaces_owner: bool,
    },
    AssignLocal {
        local: crate::verified_ir::LocalId,
        value: crate::verified_ir::ValueId,
    },
    BindPattern {
        source: crate::ownership_cfg::PlacePath,
        local: crate::verified_ir::LocalId,
    },
    AssignPlace {
        target: crate::verified_ir::ValueId,
        value: crate::verified_ir::ValueId,
    },
    Invoke {
        call: crate::verified_ir::ValueId,
    },
    Evaluate(crate::verified_ir::ValueId),
    AssumeVariant {
        place: crate::ownership_cfg::PlacePath,
        variant: String,
    },
}
