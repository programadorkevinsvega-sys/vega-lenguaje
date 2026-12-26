//! Target-independent, verified Vega IR v0.
//!
//! This module is deliberately independent from the AST and from every code
//! generator. Frontends lower only after type/contract/ownership analysis;
//! backends accept a Module only after verify() succeeds.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ValueId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BorrowKind {
    Shared,
    Mutable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ParamMode {
    Read,
    Mut,
    Own,
}

/// Types carried by the target-independent IR. Resource is an opaque,
/// non-Copy owner at this layer; its concrete layout belongs to a later
/// verified type-layout description and to the selected backend.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Type {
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
pub enum ValueOwnership {
    Copy,
    Owned,
    View,
    Unknown,
}

impl Type {
    pub fn is_copy(&self) -> bool {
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

    pub fn is_reference(&self) -> bool {
        matches!(self, Self::Ref { .. })
            || matches!(
                self,
                Self::Vega {
                    ownership: ValueOwnership::View,
                    ..
                }
            )
    }

    pub fn is_resource(&self) -> bool {
        matches!(self, Self::String | Self::Resource(_))
            || matches!(
                self,
                Self::Vega {
                    ownership: ValueOwnership::Owned,
                    ..
                }
            )
    }

    pub fn is_known(&self) -> bool {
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasicBlock {
    pub id: BlockId,
    pub instructions: Vec<Instruction>,
    pub terminator: Terminator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terminator {
    Jump(BlockId),
    Branch {
        condition: ValueId,
        then_block: BlockId,
        else_block: BlockId,
    },
    Return(Option<ValueId>),
    /// An explicit non-returning edge (for example, a proven abort/trap).
    /// All owned locals and active loans must still be cleaned before this
    /// terminator; panic/unwind semantics are not implicit in the IR.
    Unreachable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    pub params: Vec<Parameter>,
    pub return_type: Type,
    /// Locals are indexed by LocalId; parameters are aliases into this table.
    pub locals: Vec<LocalDecl>,
    pub entry: BlockId,
    /// Blocks are stored in dense BlockId order: blocks[n].id == BlockId(n).
    pub blocks: Vec<BasicBlock>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Module {
    /// Low-level CFG functions used by hand-authored IR fixtures and future
    /// backend lowering.
    pub functions: Vec<Function>,
    /// Structured, typed mirror lowered from a source Program. Backends are
    /// gated on this module's independent verification during the migration.
    pub frontend: Option<FrontendModule>,
    /// Canonical Resource SSA linked to this exact verified module after the
    /// resource lowering gate. Scalar SSA and resource operations therefore
    /// travel as one immutable backend input rather than as unrelated values.
    pub resource_ssa: Option<crate::resource_ir::ResourceSsaModule>,
    /// Explicit resource instructions in the low-level module CFG, produced
    /// by the verified Resource SSA transformation.
    pub resource_low_level: Option<ResourceLowLevelModule>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResourceLowLevelModule {
    pub functions: Vec<ResourceLowLevelFunction>,
    pub metadata: crate::resource_ir::ResourceModuleMetadata,
    pub source: FrontendModule,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceLowLevelFunction {
    pub name: String,
    pub params: Vec<FrontendParameter>,
    pub generic_params: Vec<String>,
    pub generic_bounds: Vec<(String, Vec<String>)>,
    pub attributes: Vec<(String, Vec<String>)>,
    pub is_async: bool,
    pub return_type: Type,
    pub return_origin: Option<String>,
    pub owner_model: crate::owner_model::OwnerFunction,
    pub locals: Vec<(LocalId, Type, Option<ParamMode>)>,
    pub values: Vec<crate::resource_ir::ResourceValue>,
    pub temporary_values: Vec<(ValueId, LocalId)>,
    pub blocks: Vec<ResourceLowLevelBlock>,
    pub entry: BlockId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceLowLevelBlock {
    pub id: BlockId,
    pub instructions: Vec<Instruction>,
    pub terminator: crate::ownership_cfg::OwnershipTerminator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontendAccess {
    Read,
    Mut,
    Own,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FrontendDeclarationKind {
    Import,
    Struct,
    Enum,
    Trait,
    Impl,
    Extern,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontendAbi {
    C,
    Rust,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendDeclaration {
    pub kind: FrontendDeclarationKind,
    pub name: String,
    pub abi: Option<FrontendAbi>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrontendModule {
    pub functions: Vec<FrontendFunction>,
    /// Declaraciones de módulo que deben conservarse aunque un backend todavía
    /// no tenga representación para ellas. Evita que el lowering las descarte
    /// silenciosamente antes de que el backend pueda rechazarlas.
    pub declarations: Vec<FrontendDeclaration>,
    /// Layouts fuente tipados que se verifican independientemente del AST.
    pub layouts: Vec<FrontendTypeLayout>,
    /// Contratos explícitos de procedencia para funciones externas sin cuerpo Vega.
    pub borrow_contracts: Vec<FrontendBorrowContract>,
    /// Nombres exactos de funciones y métodos externos declarados en bloques ABI.
    /// El verificador de ownership solo acepta transferencias a estos destinos
    /// después de que el type checker haya validado sus firmas.
    pub external_calls: Vec<String>,
    /// Firmas genéricas externas verificadas, conservadas para resolver la
    /// monomorfización C desde los tipos concretos de cada llamada.
    pub external_generics: Vec<FrontendExternalGeneric>,
    /// Concrete non-generic From implementations selected by semantic analysis.
    pub from_conversions: Vec<FrontendFromConversion>,
    /// Identidad concreta y fingerprints de layout/Drop para cada función genérica
    /// especializada que forma parte de este módulo.
    pub monomorphized_instances: Vec<crate::runtime_semantics::MonomorphizedInstance>,
}

/// A From implementation already selected and signature-checked by typeck.
/// Backend lowering may invoke this exact function but must not search trait
/// implementations or infer a conversion from type names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendFromConversion {
    pub source: Type,
    pub destination: Type,
    pub function: String,
    pub parameter_mode: ParamMode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendExternalGeneric {
    pub name: String,
    pub generic_params: Vec<String>,
    pub parameter_types: Vec<Type>,
    pub return_type: Type,
}

/// Tipo almacenado en un campo de un layout. Los parámetros genéricos se
/// conservan simbólicamente hasta especializar una instancia concreta.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LayoutType {
    Unit,
    Bool,
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    F32,
    F64,
    Char,
    String,
    Parameter(String),
    Named {
        name: String,
        args: Vec<LayoutType>,
    },
    /// Las vistas y referencias no poseen el valor apuntado. No se permiten
    /// como campos propietarios en layouts verificables v0.
    View,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutGenericParameter {
    pub name: String,
    pub bounds: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutField {
    pub name: String,
    pub ty: LayoutType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutVariant {
    pub name: String,
    pub fields: Vec<LayoutField>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DestructorContract {
    /// La biblioteca C debe exportar exactamente este símbolo y aceptar el
    /// handle opaco que se entrega al destruirlo.
    C { symbol: String },
    /// La destrucción corresponde al tipo Rust real. No se traduce a C ABI.
    RustNative { type_path: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrontendTypeLayoutKind {
    Struct { fields: Vec<LayoutField> },
    Enum { variants: Vec<LayoutVariant> },
    Opaque { destructor: DestructorContract },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendTypeLayout {
    pub name: String,
    pub generic_params: Vec<LayoutGenericParameter>,
    pub derives_copy: bool,
    pub kind: FrontendTypeLayoutKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendBorrowContract {
    pub callee: String,
    pub params: Vec<String>,
    pub return_origin: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendParameter {
    pub local: LocalId,
    pub mode: ParamMode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendLocal {
    pub id: LocalId,
    pub name: String,
    pub ty: Type,
    pub mutable: bool,
    pub parameter: Option<ParamMode>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendFunction {
    pub name: String,
    pub params: Vec<FrontendParameter>,
    pub generic_params: Vec<String>,
    pub generic_bounds: Vec<(String, Vec<String>)>,
    pub attributes: Vec<(String, Vec<String>)>,
    pub is_async: bool,
    pub return_type: Type,
    pub return_origin: Option<String>,
    pub locals: Vec<FrontendLocal>,
    pub expressions: Vec<FrontendExpression>,
    /// Valores propietarios temporales materializados en slots locales ocultos.
    pub temporary_values: Vec<(ValueId, LocalId)>,
    pub body: Vec<FrontendStatement>,
    /// CFG de control y ownership generado desde el frontend estructurado.
    pub ownership_cfg: crate::ownership_cfg::OwnershipCfg,
    /// True only when the ownership checker returned a checked-function fact
    /// for this exact function/method label.
    pub ownership_checked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendExpression {
    pub id: ValueId,
    pub ty: Type,
    pub access: FrontendAccess,
    pub kind: FrontendExpressionKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontendBinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrontendExpressionKind {
    Bool(bool),
    I64(i64),
    F64Bits(u64),
    String(String),
    Local(LocalId),
    Symbol(String),
    Unary {
        op: UnaryOp,
        operand: ValueId,
    },
    Binary {
        op: FrontendBinaryOp,
        left: ValueId,
        right: ValueId,
    },
    Call {
        callee: FrontendCallable,
        arguments: Vec<ValueId>,
        argument_modes: Vec<ParamMode>,
        expected_argument_types: Vec<Type>,
        receiver_mode: Option<ParamMode>,
    },
    Field {
        base: ValueId,
        name: String,
    },
    Index {
        base: ValueId,
        index: ValueId,
    },
    Try(ValueId),
    Await(ValueId),
    Lambda {
        parameters: Vec<String>,
        body: ValueId,
    },
    List(Vec<ValueId>),
    Map(Vec<(ValueId, ValueId)>),
}

impl FrontendExpressionKind {
    /// Returns the exact UTF-8 payload of a String literal in the verified
    /// frontend IR. The returned slice is the original byte sequence; its
    /// length is a byte count (not a Unicode scalar or grapheme count).
    pub fn string_utf8_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::String(value) => Some(value.as_bytes()),
            _ => None,
        }
    }

    /// Returns the physical byte length of a String literal, suitable for
    /// constructing the runtime's pointer/length representation.
    pub fn string_byte_len(&self) -> Option<usize> {
        self.string_utf8_bytes().map(<[u8]>::len)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrontendCallable {
    Named(String),
    Value(ValueId),
    Method { receiver: ValueId, name: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrontendStatement {
    pub kind: FrontendStatementKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrontendStatementKind {
    Declare {
        local: LocalId,
        value: ValueId,
    },
    AssignLocal {
        local: LocalId,
        value: ValueId,
    },
    AssignPlace {
        target: ValueId,
        value: ValueId,
    },
    Return(Option<ValueId>),
    If {
        branches: Vec<(ValueId, Vec<FrontendStatement>)>,
        else_body: Option<Vec<FrontendStatement>>,
    },
    While {
        condition: ValueId,
        body: Vec<FrontendStatement>,
    },
    For {
        pattern: FrontendPattern,
        mutable: bool,
        iterable: ValueId,
        body: Vec<FrontendStatement>,
    },
    Match {
        scrutinee: ValueId,
        arms: Vec<(FrontendPattern, Vec<FrontendStatement>)>,
    },
    Break,
    Continue,
    Evaluate(ValueId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrontendPattern {
    Wildcard,
    Bool(bool),
    I64(i64),
    F64Bits(u64),
    String(String),
    Bind(LocalId),
    Variant {
        name: String,
        args: Vec<FrontendPattern>,
    },
}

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

#[derive(Clone, Debug)]
struct Signature {
    params: Vec<(Type, ParamMode)>,
    return_type: Type,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Definition {
    ty_index: usize,
    block: BlockId,
    instruction: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Loan {
    local: LocalId,
    kind: BorrowKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LocalState {
    Uninitialized,
    Initialized,
    Moved,
    Dropped,
    Unavailable,
    MaybeInitialized,
    BorrowedRead,
    BorrowedMut,
}

impl LocalState {
    fn is_initialized(self) -> bool {
        matches!(
            self,
            Self::Initialized | Self::BorrowedRead | Self::BorrowedMut
        )
    }

    fn is_definitely_uninitialized(self) -> bool {
        matches!(
            self,
            Self::Uninitialized | Self::Moved | Self::Dropped | Self::Unavailable
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FlowState {
    locals: Vec<LocalState>,
    loans: BTreeMap<ValueId, Loan>,
    incompatible_loan_merge: bool,
}

impl FlowState {
    fn join(&self, other: &Self) -> Self {
        let locals = self
            .locals
            .iter()
            .zip(&other.locals)
            .map(|(left, right)| {
                if left == right {
                    *left
                } else if left.is_definitely_uninitialized() && right.is_definitely_uninitialized()
                {
                    LocalState::Unavailable
                } else {
                    LocalState::MaybeInitialized
                }
            })
            .collect();

        let mut loans = self.loans.clone();
        for (id, loan) in &other.loans {
            loans.insert(*id, *loan);
        }

        Self {
            locals,
            loans,
            incompatible_loan_merge: self.incompatible_loan_merge
                || other.incompatible_loan_merge
                || self.loans != other.loans,
        }
    }
}

#[derive(Clone, Debug)]
struct FunctionContext<'a> {
    function: &'a Function,
    signatures: &'a BTreeMap<String, Signature>,
    definitions: BTreeMap<ValueId, Definition>,
    value_types: Vec<Type>,
    parameter_modes: BTreeMap<LocalId, ParamMode>,
    successors: Vec<Vec<BlockId>>,
    dominators: Vec<BTreeSet<BlockId>>,
    borrow_sources: BTreeMap<ValueId, Loan>,
}

pub fn verify(module: &Module) -> Result<(), Vec<Diagnostic>> {
    verify_with_target(module, &crate::drop_glue::TargetDataLayout::x86_64_sysv())
}

/// Verifies and preserves the exact Resource SSA instance consumed by backends.
/// A backend cannot substitute, mutate, or independently reconstruct owner IDs.
///
/// Resource SSA is validated from its own typed operations and owner model.
/// Re-lowering `Module.frontend` here used to repeat semantic analysis and
/// rebuild OwnerIds merely to check that the already-bound module came from
/// the same compilation. The gate now checks the immutable source snapshot for
/// exact equality when one is present, then validates Resource SSA and its
/// exact low-level lowering. A backend bundle can therefore be verified after
/// dropping the frontend from its scalar module.
pub fn verify_with_resources(
    module: &Module,
    resources: &crate::resource_ir::ResourceSsaModule,
) -> Result<(), Vec<Diagnostic>> {
    verify(module)?;
    if module
        .resource_ssa
        .as_ref()
        .is_some_and(|linked| !std::ptr::eq(linked, resources))
    {
        return Err(vec![Diagnostic {
            function: "<módulo>".into(),
            block: None,
            instruction: None,
            message: "Resource SSA suministrada no es la instancia enlazada al módulo".into(),
        }]);
    }
    crate::resource_ir::verify(resources).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| Diagnostic {
                function: error.function,
                block: None,
                instruction: None,
                message: format!("Resource SSA inválida: {}", error.message),
            })
            .collect::<Vec<_>>()
    })?;
    if let Some(frontend) = module.frontend.as_ref() {
        if &resources.source != frontend {
            return Err(vec![Diagnostic {
                function: "<módulo>".into(),
                block: None,
                instruction: None,
                message: "Resource SSA no conserva el snapshot frontend enlazado".into(),
            }]);
        }
    }
    Ok(())
}

/// Verify the module against an explicitly selected physical layout profile.
///
/// The default `verify` entry point remains x86-64 Linux/System V during the
/// backend migration. Selecting another layout profile does not make the
/// production C or ASM backend support that target.
pub fn verify_with_target(
    module: &Module,
    target: &crate::drop_glue::TargetDataLayout,
) -> Result<(), Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut signatures = BTreeMap::new();

    if let Some(resources) = &module.resource_ssa {
        if let Err(errors) = crate::resource_ir::verify(resources) {
            diagnostics.extend(errors.into_iter().map(|error| Diagnostic {
                function: error.function,
                block: None,
                instruction: None,
                message: format!("Resource SSA enlazada inválida: {}", error.message),
            }));
        }
        let Some(lowered) = &module.resource_low_level else {
            diagnostics.push(Diagnostic {
                function: "<módulo>".into(),
                block: None,
                instruction: None,
                message: "Resource SSA enlazada sin lowering low-level de operaciones".into(),
            });
            return Err(diagnostics);
        };
        let expected = crate::resource_ir::lower_to_low_level(resources);
        if lowered != &expected {
            diagnostics.push(Diagnostic {
                function: "<módulo>".into(),
                block: None,
                instruction: None,
                message:
                    "instrucciones Resource low-level no corresponden a la Resource SSA enlazada"
                        .into(),
            });
        }
    } else if module.resource_low_level.is_some() {
        diagnostics.push(Diagnostic {
            function: "<módulo>".into(),
            block: None,
            instruction: None,
            message: "operaciones Resource low-level sin Resource SSA de origen".into(),
        });
    }

    for function in &module.functions {
        if function.name.trim().is_empty() {
            diagnostics.push(Diagnostic::function(
                function,
                "el nombre de función no puede estar vacío",
            ));
            continue;
        }
        let signature = signature_of(function);
        if signatures
            .insert(function.name.clone(), signature)
            .is_some()
        {
            diagnostics.push(Diagnostic::function(
                function,
                format!("función duplicada '{}'", function.name),
            ));
        }
    }

    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    for function in &module.functions {
        verify_function(function, &signatures, &mut diagnostics);
    }

    if let Some(frontend) = &module.frontend {
        verify_frontend_module(frontend, target, &mut diagnostics);
    }

    if diagnostics.is_empty() {
        Ok(())
    } else {
        diagnostics.sort_by(|left, right| {
            (&left.function, left.block, left.instruction, &left.message).cmp(&(
                &right.function,
                right.block,
                right.instruction,
                &right.message,
            ))
        });
        diagnostics.dedup();
        Err(diagnostics)
    }
}

fn signature_of(function: &Function) -> Signature {
    let params = function
        .params
        .iter()
        .map(|param| {
            let ty = function
                .locals
                .get(param.local.0 as usize)
                .map(|local| local.ty.clone())
                .unwrap_or(Type::Unit);
            (ty, param.mode)
        })
        .collect();

    Signature {
        params,
        return_type: function.return_type.clone(),
    }
}

fn verify_function(
    function: &Function,
    signatures: &BTreeMap<String, Signature>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if function.blocks.is_empty() {
        diagnostics.push(Diagnostic::function(
            function,
            "la función no tiene bloques",
        ));
        return;
    }
    if function.entry.0 as usize >= function.blocks.len() {
        diagnostics.push(Diagnostic::function(
            function,
            "el bloque de entrada no existe",
        ));
        return;
    }

    let mut parameter_modes = BTreeMap::new();
    for parameter in &function.params {
        let Some(local) = function.locals.get(parameter.local.0 as usize) else {
            diagnostics.push(Diagnostic::function(
                function,
                format!(
                    "parámetro referencia un local inexistente: {}",
                    parameter.local.0
                ),
            ));
            continue;
        };
        if parameter_modes
            .insert(parameter.local, parameter.mode)
            .is_some()
        {
            diagnostics.push(Diagnostic::function(
                function,
                format!(
                    "local {} aparece más de una vez como parámetro",
                    parameter.local.0
                ),
            ));
        }
        if local.ty == Type::Unit || local.ty.is_reference() {
            diagnostics.push(Diagnostic::function(
                function,
                format!("el parámetro '{}' tiene un tipo no válido", local.name),
            ));
        }
        if parameter.mode == ParamMode::Mut && !local.mutable {
            diagnostics.push(Diagnostic::function(
                function,
                format!(
                    "el parámetro mut '{}' requiere un local mutable",
                    local.name
                ),
            ));
        }
    }

    if !valid_type(&function.return_type) {
        diagnostics.push(Diagnostic::function(
            function,
            format!("tipo de retorno no válido: {:?}", function.return_type),
        ));
    }

    for local in &function.locals {
        if !valid_type(&local.ty) {
            diagnostics.push(Diagnostic::function(
                function,
                format!(
                    "el local '{}' declara un tipo no válido: {:?}",
                    local.name, local.ty
                ),
            ));
        }
        if local.ty == Type::Unit || local.ty.is_reference() {
            diagnostics.push(Diagnostic::function(
                function,
                format!(
                    "el local '{}' no puede almacenar Unit ni referencias; las referencias son valores temporales de préstamo",
                    local.name
                ),
            ));
        }
        if matches!(&local.ty, Type::Resource(name) if name.trim().is_empty()) {
            diagnostics.push(Diagnostic::function(
                function,
                format!(
                    "el local '{}' declara un recurso sin nombre de tipo",
                    local.name
                ),
            ));
        }
    }

    if function.return_type.is_reference() {
        diagnostics.push(Diagnostic::function(
            function,
            "un retorno prestado requiere metadatos de procedencia 'from'; esta versión de IR aún no los representa",
        ));
    }

    let (predecessors, successors, cfg_valid) = build_cfg(function, diagnostics);
    if !cfg_valid {
        return;
    }
    let reachable = reachable_blocks(function.entry, &successors);
    for block in &function.blocks {
        if !reachable.contains(&block.id) {
            diagnostics.push(Diagnostic::function(
                function,
                format!("el bloque {} es inalcanzable", block.id.0),
            ));
        }
    }
    if predecessors
        .get(function.entry.0 as usize)
        .is_some_and(|preds| !preds.is_empty())
    {
        diagnostics.push(Diagnostic::function(
            function,
            "el bloque de entrada no puede tener predecesores",
        ));
    }

    let dominators = compute_dominators(function.entry, &predecessors, &reachable);
    let mut definitions = BTreeMap::new();
    let mut value_types = Vec::new();
    let mut has_value_id = BTreeSet::new();

    for block in &function.blocks {
        for (index, instruction) in block.instructions.iter().enumerate() {
            if let Some(result) = &instruction.result {
                if !has_value_id.insert(result.id) {
                    diagnostics.push(Diagnostic::at(
                        function,
                        block.id,
                        Some(index),
                        format!("ValueId {} está definido más de una vez", result.id.0),
                    ));
                    continue;
                }
                let slot = value_types.len();
                value_types.push(result.ty.clone());
                definitions.insert(
                    result.id,
                    Definition {
                        ty_index: slot,
                        block: block.id,
                        instruction: index,
                    },
                );
            }
        }
    }

    let mut borrow_sources = BTreeMap::new();
    for block in &function.blocks {
        for instruction in &block.instructions {
            if let (Some(result), InstructionKind::Borrow { local, kind }) =
                (&instruction.result, &instruction.kind)
            {
                borrow_sources.insert(
                    result.id,
                    Loan {
                        local: *local,
                        kind: *kind,
                    },
                );
            }
        }
    }

    let context = FunctionContext {
        function,
        signatures,
        definitions,
        value_types,
        parameter_modes,
        successors,
        dominators,
        borrow_sources,
    };

    verify_value_uses(&context, diagnostics);
    verify_instruction_types(&context, diagnostics);
    verify_owned_temporaries(&context, diagnostics);
    verify_flow(&context, &reachable, diagnostics);
}

fn build_cfg(
    function: &Function,
    diagnostics: &mut Vec<Diagnostic>,
) -> (Vec<Vec<BlockId>>, Vec<Vec<BlockId>>, bool) {
    let count = function.blocks.len();
    let mut valid = true;
    let mut predecessors = vec![Vec::new(); count];
    let mut successors = vec![Vec::new(); count];

    for (index, block) in function.blocks.iter().enumerate() {
        if block.id.0 as usize != index {
            valid = false;
            diagnostics.push(Diagnostic::function(
                function,
                format!(
                    "los bloques deben estar en orden denso: posición {} contiene BlockId {}",
                    index, block.id.0
                ),
            ));
        }

        let targets: Vec<BlockId> = match block.terminator {
            Terminator::Jump(target) => vec![target],
            Terminator::Branch {
                then_block,
                else_block,
                ..
            } => vec![then_block, else_block],
            Terminator::Return(_) | Terminator::Unreachable => Vec::new(),
        };

        for target in targets {
            let Some(target_preds) = predecessors.get_mut(target.0 as usize) else {
                valid = false;
                diagnostics.push(Diagnostic::at(
                    function,
                    block.id,
                    None,
                    format!("salto a bloque inexistente {}", target.0),
                ));
                continue;
            };
            target_preds.push(block.id);
            successors[index].push(target);
        }
    }

    for preds in &mut predecessors {
        preds.sort();
        preds.dedup();
    }
    for succs in &mut successors {
        succs.sort();
        succs.dedup();
    }

    (predecessors, successors, valid)
}

fn reachable_blocks(entry: BlockId, successors: &[Vec<BlockId>]) -> BTreeSet<BlockId> {
    let mut reachable = BTreeSet::new();
    let mut queue = VecDeque::new();
    queue.push_back(entry);

    while let Some(block) = queue.pop_front() {
        if !reachable.insert(block) {
            continue;
        }
        if let Some(next) = successors.get(block.0 as usize) {
            queue.extend(next.iter().copied());
        }
    }
    reachable
}

fn compute_dominators(
    entry: BlockId,
    predecessors: &[Vec<BlockId>],
    reachable: &BTreeSet<BlockId>,
) -> Vec<BTreeSet<BlockId>> {
    let mut dominators = vec![BTreeSet::new(); predecessors.len()];
    for block in reachable {
        if *block == entry {
            dominators[block.0 as usize].insert(entry);
        } else {
            dominators[block.0 as usize] = reachable.clone();
        }
    }

    let mut changed = true;
    while changed {
        changed = false;
        for block in reachable.iter().copied().filter(|block| *block != entry) {
            let preds = &predecessors[block.0 as usize];
            let mut next = if let Some(first) = preds.first() {
                dominators[first.0 as usize].clone()
            } else {
                BTreeSet::new()
            };
            for predecessor in preds.iter().skip(1) {
                next = next
                    .intersection(&dominators[predecessor.0 as usize])
                    .copied()
                    .collect();
            }
            next.insert(block);
            if next != dominators[block.0 as usize] {
                dominators[block.0 as usize] = next;
                changed = true;
            }
        }
    }
    dominators
}

fn value_type<'a>(context: &'a FunctionContext<'_>, id: ValueId) -> Option<&'a Type> {
    let definition = context.definitions.get(&id)?;
    context.value_types.get(definition.ty_index)
}

fn verify_value_uses(context: &FunctionContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
    let function = context.function;
    for block in &function.blocks {
        for (index, instruction) in block.instructions.iter().enumerate() {
            let uses = instruction_uses(&instruction.kind);
            for value in uses {
                verify_value_use(context, value, block.id, Some(index), diagnostics);
            }
        }

        let uses = match block.terminator {
            Terminator::Branch { condition, .. } => vec![condition],
            Terminator::Return(Some(value)) => vec![value],
            Terminator::Jump(_) | Terminator::Return(None) | Terminator::Unreachable => Vec::new(),
        };
        for value in uses {
            verify_value_use(
                context,
                value,
                block.id,
                Some(block.instructions.len()),
                diagnostics,
            );
        }
    }
}

fn instruction_uses(kind: &InstructionKind) -> Vec<ValueId> {
    match kind {
        InstructionKind::Const { .. }
        | InstructionKind::LoadCopy { .. }
        | InstructionKind::MoveOut { .. }
        | InstructionKind::Borrow { .. }
        | InstructionKind::Drop { .. } => Vec::new(),
        InstructionKind::Store { value, .. } => vec![*value],
        InstructionKind::EndBorrow { borrow } => vec![*borrow],
        InstructionKind::Unary { operand, .. } => vec![*operand],
        InstructionKind::Binary { left, right, .. } => vec![*left, *right],
        InstructionKind::Call { args, .. } => args.clone(),
        InstructionKind::Print { value } => vec![*value],
        _ => Vec::new(),
    }
}

fn verify_value_use(
    context: &FunctionContext<'_>,
    value: ValueId,
    use_block: BlockId,
    use_instruction: Option<usize>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(definition) = context.definitions.get(&value) else {
        diagnostics.push(Diagnostic::at(
            context.function,
            use_block,
            use_instruction,
            format!("uso de ValueId {} sin definición", value.0),
        ));
        return;
    };

    let dominates = if definition.block == use_block {
        use_instruction.is_some_and(|index| definition.instruction < index)
    } else {
        context
            .dominators
            .get(use_block.0 as usize)
            .is_some_and(|set| set.contains(&definition.block))
    };

    if !dominates {
        diagnostics.push(Diagnostic::at(
            context.function,
            use_block,
            use_instruction,
            format!(
                "ValueId {} no está definido antes del uso ni domina este punto",
                value.0
            ),
        ));
    }
}

fn check_result(
    context: &FunctionContext<'_>,
    block: BlockId,
    index: usize,
    instruction: &Instruction,
    expected: Option<Type>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match (&instruction.result, expected) {
        (None, None) => {}
        (Some(result), Some(expected)) if result.ty == expected => {}
        (Some(result), Some(expected)) => diagnostics.push(Diagnostic::at(
            context.function,
            block,
            Some(index),
            format!(
                "tipo declarado {:?} para ValueId {} no coincide con el tipo requerido {:?}",
                result.ty, result.id.0, expected
            ),
        )),
        (None, Some(expected)) => diagnostics.push(Diagnostic::at(
            context.function,
            block,
            Some(index),
            format!("falta resultado de tipo {:?} en la instrucción", expected),
        )),
        (Some(result), None) => diagnostics.push(Diagnostic::at(
            context.function,
            block,
            Some(index),
            format!(
                "la instrucción no produce resultado, pero declara ValueId {}",
                result.id.0
            ),
        )),
    }
}

fn verify_instruction_types(context: &FunctionContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
    for block in &context.function.blocks {
        for (index, instruction) in block.instructions.iter().enumerate() {
            let expected = match &instruction.kind {
                InstructionKind::Const { value } => Some(match value {
                    Constant::Bool(_) => Type::Bool,
                    Constant::I64(_) => Type::I64,
                    Constant::F64Bits(_) => Type::F64,
                }),
                kind if kind.is_resource_operation() => {
                    diagnostics.push(Diagnostic::at(
                        context.function,
                        block.id,
                        Some(index),
                        "operación Resource fuera de ResourceLowLevelModule",
                    ));
                    None
                }
                InstructionKind::LoadCopy { local } => match local_decl(context.function, *local) {
                    Some(decl) if decl.ty.is_copy() && !decl.ty.is_reference() => {
                        Some(decl.ty.clone())
                    }
                    Some(decl) => {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!(
                                "LoadCopy requiere tipo Copy; '{}' tiene {:?}",
                                decl.name, decl.ty
                            ),
                        ));
                        None
                    }
                    None => {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!("LoadCopy referencia local inexistente {}", local.0),
                        ));
                        None
                    }
                },
                InstructionKind::Store { local, value } => {
                    let local_type =
                        local_decl(context.function, *local).map(|decl| decl.ty.clone());
                    let value_type = value_type(context, *value).cloned();
                    if local_type.is_none() || value_type.is_none() {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            "Store referencia un local o valor inexistente",
                        ));
                    } else if local_type != value_type {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!(
                                "Store recibe {:?}, pero el local requiere {:?}",
                                value_type, local_type
                            ),
                        ));
                    }
                    None
                }
                InstructionKind::MoveOut { local } => match local_decl(context.function, *local) {
                    Some(decl) if decl.ty.is_resource() => Some(decl.ty.clone()),
                    Some(decl) => {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!(
                                "MoveOut requiere un recurso no-Copy; '{}' es {:?}",
                                decl.name, decl.ty
                            ),
                        ));
                        None
                    }
                    None => {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!("MoveOut referencia local inexistente {}", local.0),
                        ));
                        None
                    }
                },
                InstructionKind::Borrow { local, kind } => {
                    match local_decl(context.function, *local) {
                        Some(decl) => Some(Type::Ref {
                            kind: *kind,
                            pointee: Box::new(decl.ty.clone()),
                        }),
                        None => {
                            diagnostics.push(Diagnostic::at(
                                context.function,
                                block.id,
                                Some(index),
                                format!("Borrow referencia local inexistente {}", local.0),
                            ));
                            None
                        }
                    }
                }
                InstructionKind::EndBorrow { borrow } => match value_type(context, *borrow) {
                    Some(Type::Ref { .. }) => None,
                    Some(other) => {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!("EndBorrow requiere una referencia, recibió {:?}", other),
                        ));
                        None
                    }
                    None => {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!("EndBorrow referencia ValueId inexistente {}", borrow.0),
                        ));
                        None
                    }
                },
                InstructionKind::Unary {
                    op,
                    operand,
                    integer_overflow,
                } => {
                    let operand_type = value_type(context, *operand);
                    match (op, operand_type) {
                        (UnaryOp::Not, Some(Type::Bool)) if integer_overflow.is_none() => {
                            Some(Type::Bool)
                        }
                        (UnaryOp::Negate, Some(Type::I64)) if integer_overflow.is_some() => {
                            Some(Type::I64)
                        }
                        (UnaryOp::Negate, Some(Type::F64)) if integer_overflow.is_none() => {
                            Some(Type::F64)
                        }
                        _ => {
                            diagnostics.push(Diagnostic::at(
                                context.function,
                                block.id,
                                Some(index),
                                "operación unaria incompatible con el tipo o la política de overflow",
                            ));
                            None
                        }
                    }
                }
                InstructionKind::Binary {
                    op,
                    left,
                    right,
                    semantics,
                } => {
                    let left_type = value_type(context, *left);
                    let right_type = value_type(context, *right);
                    verify_binary_type(
                        context,
                        block.id,
                        index,
                        BinaryCheck {
                            op: *op,
                            left: left_type,
                            right: right_type,
                            semantics: *semantics,
                        },
                        diagnostics,
                    )
                }
                InstructionKind::Call { callee, args } => match context.signatures.get(callee) {
                    Some(signature) => {
                        if args.len() != signature.params.len() {
                            diagnostics.push(Diagnostic::at(
                                context.function,
                                block.id,
                                Some(index),
                                format!(
                                    "llamada a '{}' con {} argumentos; se esperaban {}",
                                    callee,
                                    args.len(),
                                    signature.params.len()
                                ),
                            ));
                        }
                        verify_call_aliasing(context, block.id, index, args, diagnostics);
                        for (argument, (parameter_type, mode)) in args.iter().zip(&signature.params)
                        {
                            let actual = value_type(context, *argument);
                            let valid = match (mode, parameter_type, actual) {
                                (ParamMode::Read, ty, Some(actual)) if ty.is_copy() => actual == ty,
                                (
                                    ParamMode::Read,
                                    ty,
                                    Some(Type::Ref {
                                        kind: BorrowKind::Shared,
                                        pointee,
                                    }),
                                ) => pointee.as_ref() == ty,
                                (
                                    ParamMode::Mut,
                                    ty,
                                    Some(Type::Ref {
                                        kind: BorrowKind::Mutable,
                                        pointee,
                                    }),
                                ) => pointee.as_ref() == ty,
                                (ParamMode::Own, ty, Some(actual)) => {
                                    actual == ty && !actual.is_reference()
                                }
                                _ => false,
                            };
                            if !valid {
                                diagnostics.push(Diagnostic::at(
                                        context.function,
                                        block.id,
                                        Some(index),
                                        format!(
                                            "argumento {:?} incompatible con parámetro {:?} {:?} de '{}'",
                                            actual, mode, parameter_type, callee
                                        ),
                                    ));
                            }
                        }
                        if signature.return_type == Type::Unit {
                            None
                        } else {
                            Some(signature.return_type.clone())
                        }
                    }
                    None => {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!("llamada a '{}' sin firma verificada", callee),
                        ));
                        None
                    }
                },
                InstructionKind::Print { value } => match value_type(context, *value) {
                    Some(Type::I64 | Type::Bool) => None,
                    Some(other) => {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!("Print requiere Int o Bool; recibió {:?}", other),
                        ));
                        None
                    }
                    None => {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!("Print referencia ValueId inexistente {}", value.0),
                        ));
                        None
                    }
                },
                InstructionKind::Drop { local } => match local_decl(context.function, *local) {
                    Some(decl) if decl.ty.is_resource() => None,
                    Some(decl) => {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!(
                                "Drop requiere un recurso propietario; '{}' es {:?}",
                                decl.name, decl.ty
                            ),
                        ));
                        None
                    }
                    None => {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            Some(index),
                            format!("Drop referencia local inexistente {}", local.0),
                        ));
                        None
                    }
                },
                _ => {
                    diagnostics.push(Diagnostic::at(
                        context.function,
                        block.id,
                        Some(index),
                        "operación Resource fuera de ResourceLowLevelModule",
                    ));
                    None
                }
            };
            check_result(context, block.id, index, instruction, expected, diagnostics);
        }

        match block.terminator {
            Terminator::Branch { condition, .. } => {
                if value_type(context, condition) != Some(&Type::Bool) {
                    diagnostics.push(Diagnostic::at(
                        context.function,
                        block.id,
                        None,
                        "la condición de Branch debe ser Bool",
                    ));
                }
            }
            Terminator::Return(value) => match (value, &context.function.return_type) {
                (None, Type::Unit) => {}
                (Some(value), expected) if value_type(context, value) == Some(expected) => {
                    if expected.is_reference() {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            None,
                            "no se puede retornar una referencia sin procedencia 'from' verificada",
                        ));
                    }
                }
                (None, expected) => diagnostics.push(Diagnostic::at(
                    context.function,
                    block.id,
                    None,
                    format!("falta retorno de tipo {:?}", expected),
                )),
                (Some(value), expected) => diagnostics.push(Diagnostic::at(
                    context.function,
                    block.id,
                    None,
                    format!(
                        "retorno ValueId {} de tipo {:?}; la función retorna {:?}",
                        value.0,
                        value_type(context, value),
                        expected
                    ),
                )),
            },
            Terminator::Jump(_) | Terminator::Unreachable => {}
        }
    }
}

fn frontend_error(function: &FrontendFunction, message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        function: function.name.clone(),
        block: None,
        instruction: None,
        message: message.into(),
    }
}

fn frontend_expr(function: &FrontendFunction, id: ValueId) -> Option<&FrontendExpression> {
    let expression = function.expressions.get(id.0 as usize)?;
    (expression.id == id).then_some(expression)
}

fn frontend_head(ty: &Type) -> Option<&str> {
    match ty {
        Type::Vega { head, .. } => Some(head),
        Type::String => Some("String"),
        Type::Bool => Some("Bool"),
        Type::I64 => Some("Int"),
        Type::F64 => Some("Float"),
        Type::Unit => Some("Unit"),
        _ => None,
    }
}

fn frontend_matches(actual: &Type, expected: &Type) -> bool {
    actual == expected || matches!(actual, Type::Unknown(_)) || matches!(expected, Type::Unknown(_))
}

fn verify_frontend_module(
    module: &FrontendModule,
    target: &crate::drop_glue::TargetDataLayout,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if let Err(errors) = crate::resource_ir::lower_and_verify(module) {
        for error in errors {
            diagnostics.push(Diagnostic {
                function: error.function,
                block: None,
                instruction: None,
                message: format!("Resource SSA inválida: {}", error.message),
            });
        }
    }

    fn contains_unresolved_generic(ty: &Type, parameters: &[String]) -> bool {
        match ty {
            Type::Resource(name) => parameters.iter().any(|parameter| parameter == name),
            Type::Vega { head, args, .. } => {
                parameters.iter().any(|parameter| parameter == head)
                    || args
                        .iter()
                        .any(|argument| contains_unresolved_generic(argument, parameters))
            }
            Type::Ref { pointee, .. } => contains_unresolved_generic(pointee, parameters),
            Type::Function { params, result } => {
                params
                    .iter()
                    .any(|parameter| contains_unresolved_generic(parameter, parameters))
                    || contains_unresolved_generic(result, parameters)
            }
            Type::Unit
            | Type::Bool
            | Type::I64
            | Type::F64
            | Type::String
            | Type::Unknown(_)
            | Type::AnyRead => false,
        }
    }

    let verified_layouts = match crate::drop_glue::verify_type_layouts(&module.layouts) {
        Ok(layouts) => Some(layouts),
        Err(errors) => {
            for error in errors {
                diagnostics.push(Diagnostic {
                    function: "<layouts>".to_string(),
                    block: None,
                    instruction: None,
                    message: error,
                });
            }
            None
        }
    };

    let mut declaration_names = BTreeSet::new();
    for declaration in &module.declarations {
        let key = (declaration.kind, declaration.name.clone());
        if declaration.name.trim().is_empty() || !declaration_names.insert(key) {
            diagnostics.push(Diagnostic {
                function: declaration.name.clone(),
                block: None,
                instruction: None,
                message: "declaración frontend con nombre vacío o duplicado".to_string(),
            });
        }
    }

    let mut borrow_contract_names = BTreeSet::new();
    for contract in &module.borrow_contracts {
        if contract.callee.trim().is_empty()
            || !borrow_contract_names.insert(contract.callee.clone())
        {
            diagnostics.push(Diagnostic {
                function: contract.callee.clone(),
                block: None,
                instruction: None,
                message: "contrato de préstamo externo con nombre vacío o duplicado".to_string(),
            });
        }
        let mut parameter_names = BTreeSet::new();
        if contract.params.iter().any(|parameter| {
            parameter.trim().is_empty() || !parameter_names.insert(parameter.clone())
        }) {
            diagnostics.push(Diagnostic {
                function: contract.callee.clone(),
                block: None,
                instruction: None,
                message: "contrato from externo con parámetros vacíos o duplicados".to_string(),
            });
        }
        if !parameter_names.contains(&contract.return_origin) {
            diagnostics.push(Diagnostic {
                function: contract.callee.clone(),
                block: None,
                instruction: None,
                message: format!(
                    "el origen from '{}' no pertenece a la firma externa",
                    contract.return_origin
                ),
            });
        }
    }

    for (index, conversion) in module.from_conversions.iter().enumerate() {
        let duplicate = module.from_conversions[..index].iter().any(|previous| {
            previous.source == conversion.source && previous.destination == conversion.destination
        });
        let function = module
            .functions
            .iter()
            .find(|function| function.name == conversion.function);
        let valid_signature = function.is_some_and(|function| {
            !function.is_async
                && function.generic_params.is_empty()
                && function.params.len() == 1
                && function.params[0].mode == conversion.parameter_mode
                && conversion.parameter_mode != ParamMode::Mut
                && function
                    .locals
                    .get(function.params[0].local.0 as usize)
                    .is_some_and(|local| local.ty == conversion.source)
                && function.return_type == conversion.destination
        });
        if duplicate
            || !valid_signature
            || !conversion.source.is_resource()
            || !conversion.destination.is_resource()
        {
            diagnostics.push(Diagnostic {
                function: conversion.function.clone(),
                block: None,
                instruction: None,
                message: "implementación From duplicada o firma fuente/destino no verificable"
                    .into(),
            });
        }
    }

    let mut names = BTreeSet::new();
    for function in &module.functions {
        if !names.insert(function.name.clone()) {
            diagnostics.push(frontend_error(function, "función frontend duplicada"));
        }
        verify_frontend_function(function, diagnostics);
        match crate::ownership_cfg::lower_function_with_conversions(
            function,
            &module.functions,
            &module.borrow_contracts,
            &module.from_conversions,
        ) {
            Ok(expected) if expected != function.ownership_cfg => {
                diagnostics.push(frontend_error(
                    function,
                    "el CFG de ownership no corresponde al frontend tipado",
                ));
            }
            Ok(_) => {}
            Err(errors) => {
                for error in errors {
                    diagnostics.push(frontend_error(function, error));
                }
            }
        }
        if let Err(errors) = crate::ownership_cfg::verify(function, &function.ownership_cfg) {
            for error in errors {
                diagnostics.push(frontend_error(function, error));
            }
        }
        if let Some(layouts) = &verified_layouts {
            for block in &function.ownership_cfg.blocks {
                for event in block.events() {
                    if let crate::ownership_cfg::OwnershipEvent::Drop { ty, .. } = event {
                        // Un parámetro T no tiene layout concreto en el módulo
                        // genérico. La obligación de Drop se conserva y debe
                        // resolverse al especializar T; nunca se emite glue
                        // suponiendo que T sea un escalar o un puntero.
                        // Defer the whole concrete plan until monomorphization
                        // whenever a generic parameter occurs at any depth.
                        let unresolved_parameter =
                            contains_unresolved_generic(ty, &function.generic_params);
                        if !unresolved_parameter {
                            let layout_type = crate::drop_glue::layout_type_from_ir_type(ty);
                            let has_native_rust_layout =
                                layout_type.as_ref().is_ok_and(|layout_type| {
                                    crate::drop_glue::layout_contains_rust_native_abi(
                                        layouts,
                                        layout_type,
                                    )
                                });
                            let has_deferred_async =
                                layout_type.as_ref().is_ok_and(|layout_type| {
                                    crate::drop_glue::layout_contains_deferred_async(
                                        layouts,
                                        layout_type,
                                    )
                                });

                            if has_deferred_async && !function.is_async {
                                diagnostics.push(frontend_error(
                                    function,
                                    "Drop de Future requiere una función async hasta que exista el lowering de state machine",
                                ));
                            }
                            if !has_native_rust_layout && !has_deferred_async {
                                if let Err(error) = crate::drop_glue::compute_layout_for_ir_type(
                                    layouts, ty, target,
                                ) {
                                    diagnostics.push(frontend_error(
                                        function,
                                        format!("Drop sin layout físico verificable: {error}"),
                                    ));
                                }
                            }
                            match crate::drop_glue::build_drop_glue_for_type(layouts, ty) {
                                Ok(Some(plan))
                                    if !plan.is_fully_executable() && !function.is_async =>
                                {
                                    diagnostics.push(frontend_error(
                                        function,
                                        "Drop glue diferido solo puede permanecer dentro de una función async sin codegen",
                                    ));
                                }
                                Ok(_) => {}
                                Err(errors) => {
                                    for error in errors {
                                        diagnostics.push(frontend_error(
                                            function,
                                            format!("Drop sin layout/glue verificable: {error}"),
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut specialization_names = BTreeSet::new();
    for instance in &module.monomorphized_instances {
        if !specialization_names.insert(instance.function.clone()) {
            diagnostics.push(Diagnostic {
                function: instance.function.clone(),
                block: None,
                instruction: None,
                message: "registro de monomorfización duplicado para una función".into(),
            });
        }
        if let Err(errors) = instance.verify() {
            for error in errors {
                diagnostics.push(Diagnostic {
                    function: instance.function.clone(),
                    block: None,
                    instruction: None,
                    message: format!("instancia monomorfizada inválida: {error}"),
                });
            }
        }
        let Some(function) = module
            .functions
            .iter()
            .find(|function| function.name == instance.function)
        else {
            diagnostics.push(Diagnostic {
                function: instance.function.clone(),
                block: None,
                instruction: None,
                message: "instancia monomorfizada sin función frontend correspondiente".into(),
            });
            continue;
        };
        if !function.generic_params.is_empty() {
            diagnostics.push(frontend_error(
                function,
                "una instancia monomorfizada conserva parámetros genéricos sin resolver",
            ));
        }

        if let Some(layouts) = &verified_layouts {
            let types = std::iter::once(&function.return_type)
                .chain(function.locals.iter().map(|local| &local.ty))
                .chain(function.expressions.iter().map(|expression| &expression.ty))
                .filter(|ty| ty.is_resource());
            let mut requires_drop = false;
            for ty in types {
                match crate::drop_glue::build_drop_glue_for_type(layouts, ty) {
                    Ok(Some(_)) => requires_drop = true,
                    Ok(None) => {}
                    Err(errors) => {
                        for error in errors {
                            diagnostics.push(frontend_error(
                                function,
                                format!("instancia sin plan Drop verificable: {error}"),
                            ));
                        }
                    }
                }
            }
            if requires_drop != instance.requires_drop_glue() {
                diagnostics.push(frontend_error(
                    function,
                    "el fingerprint Drop de la instancia no coincide con sus tipos propietarios concretos",
                ));
            }
        }
    }
}

fn frontend_type_has_unknown(ty: &Type) -> bool {
    match ty {
        Type::Unknown(_) | Type::AnyRead => true,
        Type::Vega {
            ownership, args, ..
        } => *ownership == ValueOwnership::Unknown || args.iter().any(frontend_type_has_unknown),
        Type::Function { params, result } => {
            params.iter().any(frontend_type_has_unknown) || frontend_type_has_unknown(result)
        }
        Type::Ref { pointee, .. } => frontend_type_has_unknown(pointee),
        _ => false,
    }
}

fn check_frontend_child(
    function: &FrontendFunction,
    parent_index: usize,
    child: ValueId,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if child.0 as usize >= parent_index {
        diagnostics.push(frontend_error(
            function,
            format!("ValueId {} no está definido antes de su uso", child.0),
        ));
    }
}

fn frontend_block_returns(statements: &[FrontendStatement]) -> bool {
    match statements.last().map(|statement| &statement.kind) {
        Some(FrontendStatementKind::Return(_)) => true,
        Some(FrontendStatementKind::If {
            branches,
            else_body: Some(else_body),
        }) => {
            !branches.is_empty()
                && branches
                    .iter()
                    .all(|(_, body)| frontend_block_returns(body))
                && frontend_block_returns(else_body)
        }
        Some(FrontendStatementKind::Match { arms, .. }) => {
            !arms.is_empty() && arms.iter().all(|(_, body)| frontend_block_returns(body))
        }
        _ => false,
    }
}

fn verify_frontend_function(function: &FrontendFunction, diagnostics: &mut Vec<Diagnostic>) {
    if function.return_type != Type::Unit && !frontend_block_returns(&function.body) {
        diagnostics.push(frontend_error(
            function,
            "no todos los caminos del cuerpo frontend terminan en Return explícito o implícito",
        ));
    }
    if function.return_type != Type::Unit && frontend_type_has_unknown(&function.return_type) {
        diagnostics.push(frontend_error(
            function,
            "el tipo de retorno no está completamente resuelto",
        ));
    }
    if !function.ownership_checked {
        diagnostics.push(frontend_error(
            function,
            "falta el hecho de que ownership verificó esta función",
        ));
    }

    let mut temporary_ids = BTreeSet::new();
    let mut temporary_locals = BTreeSet::new();
    for (value, local_id) in &function.temporary_values {
        let expression = function.expressions.get(value.0 as usize);
        let local = function.locals.get(local_id.0 as usize);
        let valid_expression = expression.is_some_and(|expression| {
            expression.id == *value
                && expression.ty.is_resource()
                && !matches!(
                    &expression.kind,
                    FrontendExpressionKind::Local(_)
                        | FrontendExpressionKind::Field { .. }
                        | FrontendExpressionKind::Index { .. }
                )
        });
        let valid_local = match (expression, local) {
            (Some(expression), Some(local)) => {
                local.id == *local_id && local.ty == expression.ty && local.parameter.is_none()
            }
            _ => false,
        };
        if !temporary_ids.insert(*value)
            || !temporary_locals.insert(*local_id)
            || !valid_expression
            || !valid_local
        {
            diagnostics.push(frontend_error(
                function,
                format!(
                    "temporal propietario inválido o duplicado para ValueId {}",
                    value.0
                ),
            ));
        }
    }

    for (index, local) in function.locals.iter().enumerate() {
        if local.id.0 as usize != index {
            diagnostics.push(frontend_error(function, "LocalId frontend fuera de orden"));
        }
        if frontend_type_has_unknown(&local.ty) && !matches!(local.parameter, Some(ParamMode::Read))
        {
            diagnostics.push(frontend_error(
                function,
                format!(
                    "el local '{}' tiene tipo desconocido y no puede tener ownership mutable: {:?}",
                    local.name, local.ty
                ),
            ));
        }
    }

    for parameter in &function.params {
        match function.locals.get(parameter.local.0 as usize) {
            Some(local) if local.parameter == Some(parameter.mode) => {
                if parameter.mode != ParamMode::Read && frontend_type_has_unknown(&local.ty) {
                    diagnostics.push(frontend_error(
                        function,
                        format!(
                            "el parámetro {:?} '{}' tiene un tipo sin contrato concreto",
                            parameter.mode, local.name
                        ),
                    ));
                }
            }
            Some(local) => diagnostics.push(frontend_error(
                function,
                format!(
                    "el modo del parámetro '{}' no coincide con su local",
                    local.name
                ),
            )),
            None => diagnostics.push(frontend_error(
                function,
                "parámetro con LocalId inexistente",
            )),
        }
    }

    if function.return_type.is_reference() {
        let origin = function.return_origin.as_deref().unwrap_or("");
        if origin.is_empty()
            || !function.params.iter().any(|param| {
                function
                    .locals
                    .get(param.local.0 as usize)
                    .is_some_and(|local| local.name == origin)
            })
        {
            diagnostics.push(frontend_error(
                function,
                "el retorno prestado no conserva un parámetro de origen válido",
            ));
        }
    }

    for (index, expression) in function.expressions.iter().enumerate() {
        if expression.id.0 as usize != index {
            diagnostics.push(frontend_error(function, "ValueId frontend fuera de orden"));
        }
        let requires_temporary = expression.ty.is_resource()
            && !matches!(
                &expression.kind,
                FrontendExpressionKind::Local(_)
                    | FrontendExpressionKind::Field { .. }
                    | FrontendExpressionKind::Index { .. }
            );
        let has_temporary = temporary_ids.contains(&expression.id);
        if requires_temporary != has_temporary {
            diagnostics.push(frontend_error(
                function,
                format!(
                    "ValueId {} no conserva su slot temporal propietario",
                    expression.id.0
                ),
            ));
        }
        if frontend_type_has_unknown(&expression.ty) && expression.access != FrontendAccess::Read {
            diagnostics.push(frontend_error(
                function,
                format!(
                    "la expresión {} tiene tipo desconocido y no puede moverse ni prestarse mut",
                    index
                ),
            ));
        }
        match &expression.kind {
            FrontendExpressionKind::Bool(_) if expression.ty != Type::Bool => {
                diagnostics.push(frontend_error(function, "literal Bool con tipo incorrecto"));
            }
            FrontendExpressionKind::I64(_) if expression.ty != Type::I64 => {
                diagnostics.push(frontend_error(function, "literal Int con tipo incorrecto"));
            }
            FrontendExpressionKind::F64Bits(_) if expression.ty != Type::F64 => {
                diagnostics.push(frontend_error(
                    function,
                    "literal Float con tipo incorrecto",
                ));
            }
            FrontendExpressionKind::String(_)
                if frontend_head(&expression.ty) != Some("String") =>
            {
                diagnostics.push(frontend_error(
                    function,
                    "literal String con tipo incorrecto",
                ));
            }
            FrontendExpressionKind::Local(local_id) => {
                if let Some(local) = function.locals.get(local_id.0 as usize) {
                    if !frontend_matches(&expression.ty, &local.ty) {
                        diagnostics.push(frontend_error(
                            function,
                            format!("tipo de lectura inconsistente para '{}'", local.name),
                        ));
                    }
                    if expression.access == FrontendAccess::Mut
                        && !local.mutable
                        && !matches!(local.parameter, Some(ParamMode::Mut | ParamMode::Own))
                    {
                        diagnostics.push(frontend_error(
                            function,
                            format!("préstamo mut de '{}' sin mutabilidad", local.name),
                        ));
                    }
                    if expression.access == FrontendAccess::Own
                        && (local.ty.is_reference()
                            || frontend_type_has_unknown(&local.ty)
                            || matches!(local.parameter, Some(ParamMode::Read | ParamMode::Mut)))
                    {
                        diagnostics.push(frontend_error(function, format!(
                            "no se puede mover la vista, un tipo desconocido o el parámetro prestado '{}'",
                            local.name
                        )));
                    }
                    if expression.access == FrontendAccess::Mut
                        && frontend_type_has_unknown(&local.ty)
                    {
                        diagnostics.push(frontend_error(
                            function,
                            format!(
                                "no se puede prestar mut el tipo desconocido '{}'",
                                local.name
                            ),
                        ));
                    }
                } else {
                    diagnostics.push(frontend_error(function, "lectura de LocalId inexistente"));
                }
            }
            FrontendExpressionKind::Unary { op, operand } => {
                check_frontend_child(function, index, *operand, diagnostics);
                if let Some(value) = frontend_expr(function, *operand) {
                    let valid = match op {
                        UnaryOp::Not => value.ty == Type::Bool && expression.ty == Type::Bool,
                        UnaryOp::Negate => {
                            frontend_head(&value.ty) == frontend_head(&expression.ty)
                                && matches!(frontend_head(&value.ty), Some("Int" | "Float"))
                        }
                    };
                    if !valid {
                        diagnostics.push(frontend_error(
                            function,
                            "operación unaria con tipos incompatibles",
                        ));
                    }
                }
            }
            FrontendExpressionKind::Binary { op, left, right } => {
                check_frontend_child(function, index, *left, diagnostics);
                check_frontend_child(function, index, *right, diagnostics);
                if let (Some(lhs), Some(rhs)) = (
                    frontend_expr(function, *left),
                    frontend_expr(function, *right),
                ) {
                    let lh = frontend_head(&lhs.ty);
                    let rh = frontend_head(&rhs.ty);
                    let valid = match op {
                        FrontendBinaryOp::And | FrontendBinaryOp::Or => {
                            lh == Some("Bool") && rh == Some("Bool") && expression.ty == Type::Bool
                        }
                        FrontendBinaryOp::Eq | FrontendBinaryOp::Ne => {
                            frontend_matches(&lhs.ty, &rhs.ty) && expression.ty == Type::Bool
                        }
                        FrontendBinaryOp::Lt
                        | FrontendBinaryOp::Le
                        | FrontendBinaryOp::Gt
                        | FrontendBinaryOp::Ge => {
                            lh == rh
                                && matches!(lh, Some("Int" | "Float"))
                                && expression.ty == Type::Bool
                        }
                        FrontendBinaryOp::Add if lh == Some("String") => {
                            rh == Some("String") && frontend_head(&expression.ty) == Some("String")
                        }
                        FrontendBinaryOp::Add
                        | FrontendBinaryOp::Sub
                        | FrontendBinaryOp::Mul
                        | FrontendBinaryOp::Div
                        | FrontendBinaryOp::Rem => {
                            lh == rh
                                && matches!(lh, Some("Int" | "Float"))
                                && frontend_head(&expression.ty) == lh
                        }
                    };
                    if !valid {
                        diagnostics.push(frontend_error(
                            function,
                            "operación binaria con tipos incompatibles",
                        ));
                    }
                }
            }
            FrontendExpressionKind::Call {
                callee,
                arguments,
                argument_modes,
                expected_argument_types,
                receiver_mode,
            } => {
                if frontend_type_has_unknown(&expression.ty) {
                    diagnostics.push(frontend_error(
                        function,
                        "la llamada tiene un tipo de retorno sin contrato concreto",
                    ));
                }
                if arguments.len() != argument_modes.len()
                    || arguments.len() != expected_argument_types.len()
                {
                    diagnostics.push(frontend_error(
                        function,
                        "llamada sin aridad, modos y tipos esperados completos",
                    ));
                }
                for (position, argument) in arguments.iter().enumerate() {
                    check_frontend_child(function, index, *argument, diagnostics);
                    let (Some(value), Some(mode), Some(expected)) = (
                        frontend_expr(function, *argument),
                        argument_modes.get(position),
                        expected_argument_types.get(position),
                    ) else {
                        continue;
                    };
                    let wildcard_read = *expected == Type::AnyRead
                        && *mode == ParamMode::Read
                        && !frontend_type_has_unknown(&value.ty);
                    if (frontend_type_has_unknown(expected) && !wildcard_read)
                        || frontend_type_has_unknown(&value.ty)
                    {
                        diagnostics.push(frontend_error(
                            function,
                            format!(
                                "el argumento {position} de la llamada no tiene tipos/contrato completamente resueltos (real: {:?}, esperado: {:?}, modo: {:?}, acceso: {:?})",
                                value.ty, expected, mode, value.access
                            ),
                        ));
                    }
                    if !wildcard_read && !frontend_matches(&value.ty, expected) {
                        diagnostics.push(frontend_error(
                            function,
                            format!(
                                "tipo incompatible en argumento {position} (real: {:?}, esperado: {:?})",
                                value.ty, expected
                            ),
                        ));
                    }
                    let access_matches = matches!(
                        (mode, value.access),
                        (ParamMode::Read, FrontendAccess::Read)
                            | (ParamMode::Mut, FrontendAccess::Mut)
                            | (ParamMode::Own, FrontendAccess::Own)
                    ) || (*mode == ParamMode::Own
                        && value.access == FrontendAccess::Read
                        && value.ty.is_copy());
                    if !access_matches {
                        diagnostics.push(frontend_error(
                            function,
                            format!("argumento {position} perdió su modo {mode:?} de ownership"),
                        ));
                    }
                }
                match callee {
                    FrontendCallable::Method { receiver, .. } => {
                        check_frontend_child(function, index, *receiver, diagnostics);
                        let receiver_value = frontend_expr(function, *receiver);
                        let receiver_access = receiver_value.map(|value| value.access);
                        let own_copy_receiver = *receiver_mode == Some(ParamMode::Own)
                            && receiver_access == Some(FrontendAccess::Read)
                            && receiver_value.is_some_and(|value| value.ty.is_copy());
                        let mode_matches = matches!(
                            (receiver_mode, receiver_access),
                            (Some(ParamMode::Read), Some(FrontendAccess::Read))
                                | (Some(ParamMode::Mut), Some(FrontendAccess::Mut))
                                | (Some(ParamMode::Own), Some(FrontendAccess::Own))
                        ) || own_copy_receiver;
                        if !mode_matches {
                            diagnostics.push(frontend_error(
                                function,
                                "el receptor de método perdió su modo de ownership",
                            ));
                        }
                    }
                    FrontendCallable::Value(callee_value) => {
                        check_frontend_child(function, index, *callee_value, diagnostics);
                        if let Some(callee_expr) = frontend_expr(function, *callee_value) {
                            match &callee_expr.ty {
                                Type::Function { params, result } => {
                                    if params.len() != arguments.len() {
                                        diagnostics.push(frontend_error(function, "aridad de llamada indirecta incompatible con su tipo función"));
                                    }
                                    for (argument, expected) in arguments.iter().zip(params) {
                                        if frontend_expr(function, *argument).is_none_or(|value| !frontend_matches(&value.ty, expected)) {
                                            diagnostics.push(frontend_error(function, "tipo de argumento de llamada indirecta incompatible"));
                                        }
                                    }
                                    if !frontend_matches(&expression.ty, result) {
                                        diagnostics.push(frontend_error(function, "tipo de retorno de llamada indirecta incompatible"));
                                    }
                                }
                                other => diagnostics.push(frontend_error(
                                    function,
                                    format!("la expresión invocada no tiene tipo función verificable: {:?}", other),
                                )),
                            }
                        }
                    }
                    FrontendCallable::Named(_) => {}
                }
            }
            FrontendExpressionKind::Field { base, .. } => {
                check_frontend_child(function, index, *base, diagnostics)
            }
            FrontendExpressionKind::Index {
                base,
                index: index_value,
            } => {
                check_frontend_child(function, index, *base, diagnostics);
                check_frontend_child(function, index, *index_value, diagnostics);
                match (
                    frontend_expr(function, *base),
                    frontend_expr(function, *index_value),
                ) {
                    (Some(base), Some(index_value)) => {
                        let valid_key = match &base.ty {
                            Type::Vega { head, .. } if head == "List" => {
                                frontend_head(&index_value.ty) == Some("Int")
                            }
                            Type::Vega { head, args, .. } if head == "Map" => {
                                args.first().is_some_and(|key_type| {
                                    !frontend_type_has_unknown(key_type)
                                        && !frontend_type_has_unknown(&index_value.ty)
                                        && frontend_matches(&index_value.ty, key_type)
                                })
                            }
                            _ => false,
                        };
                        if !valid_key {
                            diagnostics.push(frontend_error(
                                function,
                                format!(
                                    "la clave {:?} no coincide con el tipo de índice de {:?}",
                                    index_value.ty, base.ty
                                ),
                            ));
                        }
                    }
                    _ => diagnostics.push(frontend_error(
                        function,
                        "el índice frontend referencia una expresión inexistente",
                    )),
                }
            }
            FrontendExpressionKind::Try(inner) | FrontendExpressionKind::Await(inner) => {
                check_frontend_child(function, index, *inner, diagnostics)
            }
            FrontendExpressionKind::Lambda { body, .. } => {
                check_frontend_child(function, index, *body, diagnostics)
            }
            FrontendExpressionKind::List(items) => {
                for item in items {
                    check_frontend_child(function, index, *item, diagnostics);
                }
            }
            FrontendExpressionKind::Map(items) => {
                for (key, value) in items {
                    check_frontend_child(function, index, *key, diagnostics);
                    check_frontend_child(function, index, *value, diagnostics);
                }
            }
            FrontendExpressionKind::Bool(_)
            | FrontendExpressionKind::I64(_)
            | FrontendExpressionKind::F64Bits(_)
            | FrontendExpressionKind::String(_)
            | FrontendExpressionKind::Symbol(_) => {}
        }
    }

    verify_frontend_statements(function, &function.body, diagnostics);
}

fn verify_frontend_statements(
    function: &FrontendFunction,
    statements: &[FrontendStatement],
    diagnostics: &mut Vec<Diagnostic>,
) {
    for statement in statements {
        match &statement.kind {
            FrontendStatementKind::Declare { local, value } => {
                if let (Some(local), Some(value)) = (
                    function.locals.get(local.0 as usize),
                    frontend_expr(function, *value),
                ) {
                    if !frontend_matches(&local.ty, &value.ty) {
                        diagnostics.push(frontend_error(
                            function,
                            format!("tipo de inicialización incompatible para '{}'", local.name),
                        ));
                    }
                } else {
                    diagnostics.push(frontend_error(
                        function,
                        "declaración con referencia inexistente",
                    ));
                }
            }
            FrontendStatementKind::AssignLocal { local, value } => {
                if let (Some(local), Some(value)) = (
                    function.locals.get(local.0 as usize),
                    frontend_expr(function, *value),
                ) {
                    if !local.mutable {
                        diagnostics.push(frontend_error(
                            function,
                            format!("asignación a '{}' inmutable", local.name),
                        ));
                    }
                    if frontend_type_has_unknown(&local.ty) || frontend_type_has_unknown(&value.ty)
                    {
                        diagnostics.push(frontend_error(
                            function,
                            format!(
                                "asignación a '{}' con tipo sin contrato concreto",
                                local.name
                            ),
                        ));
                    }
                    if !frontend_matches(&local.ty, &value.ty) {
                        diagnostics.push(frontend_error(
                            function,
                            format!("asignación con tipo incompatible para '{}'", local.name),
                        ));
                    }
                } else {
                    diagnostics.push(frontend_error(
                        function,
                        "asignación con referencia inexistente",
                    ));
                }
            }
            FrontendStatementKind::AssignPlace { target, value } => {
                if let (Some(target), Some(value)) = (
                    frontend_expr(function, *target),
                    frontend_expr(function, *value),
                ) {
                    if target.access != FrontendAccess::Mut {
                        diagnostics.push(frontend_error(
                            function,
                            "asignación de campo/índice sin acceso mut",
                        ));
                    }
                    if !frontend_matches(&target.ty, &value.ty) {
                        diagnostics.push(frontend_error(
                            function,
                            "asignación de campo/índice con tipos incompatibles",
                        ));
                    }
                } else {
                    diagnostics.push(frontend_error(
                        function,
                        "asignación de campo/índice con referencia inexistente",
                    ));
                }
            }
            FrontendStatementKind::Return(value) => match value {
                Some(value)
                    if frontend_expr(function, *value)
                        .is_some_and(|expr| frontend_matches(&expr.ty, &function.return_type)) => {}
                Some(_) => {
                    diagnostics.push(frontend_error(function, "retorno con tipo incompatible"))
                }
                None if function.return_type != Type::Unit => {
                    diagnostics.push(frontend_error(function, "falta valor de retorno"))
                }
                None => {}
            },
            FrontendStatementKind::If {
                branches,
                else_body,
            } => {
                for (condition, body) in branches {
                    if frontend_expr(function, *condition).is_none_or(|expr| expr.ty != Type::Bool)
                    {
                        diagnostics.push(frontend_error(function, "condición if no es Bool"));
                    }
                    verify_frontend_statements(function, body, diagnostics);
                }
                if let Some(body) = else_body {
                    verify_frontend_statements(function, body, diagnostics);
                }
            }
            FrontendStatementKind::While { condition, body } => {
                if frontend_expr(function, *condition).is_none_or(|expr| expr.ty != Type::Bool) {
                    diagnostics.push(frontend_error(function, "condición while no es Bool"));
                }
                verify_frontend_statements(function, body, diagnostics);
            }
            FrontendStatementKind::For { iterable, body, .. } => {
                if frontend_expr(function, *iterable).is_none() {
                    diagnostics.push(frontend_error(function, "iterable no existe"));
                }
                verify_frontend_statements(function, body, diagnostics);
            }
            FrontendStatementKind::Match { scrutinee, arms } => {
                if frontend_expr(function, *scrutinee).is_none() {
                    diagnostics.push(frontend_error(function, "scrutinee no existe"));
                }
                for (_, body) in arms {
                    verify_frontend_statements(function, body, diagnostics);
                }
            }
            FrontendStatementKind::Break | FrontendStatementKind::Continue => {}
            FrontendStatementKind::Evaluate(value) => {
                if frontend_expr(function, *value).is_none() {
                    diagnostics.push(frontend_error(function, "expresión evaluada no existe"));
                }
            }
        }
    }
}

fn valid_type(ty: &Type) -> bool {
    match ty {
        Type::Resource(name) => !name.trim().is_empty(),
        Type::Vega {
            head,
            args,
            ownership,
        } => {
            !head.trim().is_empty()
                && *ownership != ValueOwnership::Unknown
                && args.iter().all(valid_type)
        }
        Type::Function { params, result } => params.iter().all(valid_type) && valid_type(result),
        Type::Unknown(_) => false,
        Type::AnyRead => true,
        Type::Ref { pointee, .. } => {
            !matches!(pointee.as_ref(), Type::Unit | Type::Ref { .. }) && valid_type(pointee)
        }
        Type::Unit | Type::Bool | Type::I64 | Type::F64 | Type::String => true,
    }
}

fn local_decl(function: &Function, local: LocalId) -> Option<&LocalDecl> {
    function.locals.get(local.0 as usize)
}

fn verify_call_aliasing(
    context: &FunctionContext<'_>,
    block: BlockId,
    index: usize,
    args: &[ValueId],
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut seen: BTreeMap<LocalId, BorrowKind> = BTreeMap::new();
    for value in args {
        let Some(loan) = context.borrow_sources.get(value) else {
            continue;
        };
        if let Some(previous_kind) = seen.get(&loan.local) {
            if loan.kind == BorrowKind::Mutable || *previous_kind == BorrowKind::Mutable {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block,
                    Some(index),
                    format!(
                        "llamada con aliasing incompatible: más de un argumento presta el local {} y al menos uno es mut",
                        loan.local.0
                    ),
                ));
            }
        } else {
            seen.insert(loan.local, loan.kind);
        }
    }
}

struct BinaryCheck<'a> {
    op: BinaryOp,
    left: Option<&'a Type>,
    right: Option<&'a Type>,
    semantics: BinarySemantics,
}

fn verify_binary_type(
    context: &FunctionContext<'_>,
    block: BlockId,
    index: usize,
    check: BinaryCheck<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Type> {
    let BinaryCheck {
        op,
        left,
        right,
        semantics,
    } = check;
    let result = match (op, left, right, semantics) {
        (
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply,
            Some(Type::I64),
            Some(Type::I64),
            BinarySemantics::Integer { .. },
        ) => Some(Type::I64),
        (
            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply,
            Some(Type::F64),
            Some(Type::F64),
            BinarySemantics::FloatIeee,
        ) => Some(Type::F64),
        (
            BinaryOp::And | BinaryOp::Or,
            Some(Type::Bool),
            Some(Type::Bool),
            BinarySemantics::Boolean,
        ) => Some(Type::Bool),
        (
            BinaryOp::Equal | BinaryOp::NotEqual,
            Some(left),
            Some(right),
            BinarySemantics::Equality,
        ) if left == right && left.is_copy() && !left.is_reference() => Some(Type::Bool),
        (
            BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual,
            Some(Type::I64),
            Some(Type::I64),
            BinarySemantics::IntegerComparison,
        ) => Some(Type::Bool),
        (
            BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual,
            Some(Type::F64),
            Some(Type::F64),
            BinarySemantics::FloatIeee,
        ) => Some(Type::Bool),
        _ => None,
    };

    if result.is_none() {
        diagnostics.push(Diagnostic::at(
            context.function,
            block,
            Some(index),
            format!(
                "operación binaria {:?} no admite {:?} y {:?} con semántica {:?}",
                op, left, right, semantics
            ),
        ));
    }
    result
}

fn verify_owned_temporaries(context: &FunctionContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
    for block in &context.function.blocks {
        let mut defined_here = BTreeSet::new();
        let mut consumed_here = BTreeSet::new();

        for (index, instruction) in block.instructions.iter().enumerate() {
            if let Some(result) = &instruction.result {
                if result.ty.is_resource() {
                    defined_here.insert(result.id);
                }
            }

            match &instruction.kind {
                InstructionKind::Store { value, .. } => {
                    consume_owned_value(
                        context,
                        block.id,
                        Some(index),
                        *value,
                        &mut consumed_here,
                        diagnostics,
                    );
                }
                InstructionKind::Call { callee, args } => {
                    if let Some(signature) = context.signatures.get(callee) {
                        for (argument, (_, mode)) in args.iter().zip(&signature.params) {
                            if *mode == ParamMode::Own {
                                consume_owned_value(
                                    context,
                                    block.id,
                                    Some(index),
                                    *argument,
                                    &mut consumed_here,
                                    diagnostics,
                                );
                            }
                        }
                    }
                }
                InstructionKind::Const { .. }
                | InstructionKind::LoadCopy { .. }
                | InstructionKind::MoveOut { .. }
                | InstructionKind::Borrow { .. }
                | InstructionKind::EndBorrow { .. }
                | InstructionKind::Unary { .. }
                | InstructionKind::Binary { .. }
                | InstructionKind::Print { .. }
                | InstructionKind::Drop { .. } => {}
                _ => {}
            }
        }

        if let Terminator::Return(Some(value)) = block.terminator {
            consume_owned_value(
                context,
                block.id,
                None,
                value,
                &mut consumed_here,
                diagnostics,
            );
        }

        for value in defined_here.difference(&consumed_here) {
            diagnostics.push(Diagnostic::at(
                context.function,
                block.id,
                None,
                format!(
                    "el temporal propietario ValueId {} no se transfiere, retorna ni destruye",
                    value.0
                ),
            ));
        }
    }
}

fn consume_owned_value(
    context: &FunctionContext<'_>,
    block: BlockId,
    instruction: Option<usize>,
    value: ValueId,
    consumed: &mut BTreeSet<ValueId>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(ty) = value_type(context, value) else {
        return;
    };
    if !ty.is_resource() {
        return;
    }
    let Some(definition) = context.definitions.get(&value) else {
        return;
    };
    if definition.block != block {
        diagnostics.push(Diagnostic::at(
            context.function,
            block,
            instruction,
            format!(
                "el temporal propietario ValueId {} cruza bloques; almacénelo en un local antes del salto",
                value.0
            ),
        ));
    }
    if !consumed.insert(value) {
        diagnostics.push(Diagnostic::at(
            context.function,
            block,
            instruction,
            format!(
                "el temporal propietario ValueId {} se consume más de una vez",
                value.0
            ),
        ));
    }
}

fn initial_flow_state(context: &FunctionContext<'_>) -> FlowState {
    let mut locals = vec![LocalState::Uninitialized; context.function.locals.len()];
    for parameter in &context.function.params {
        if let Some(local) = context.function.locals.get(parameter.local.0 as usize) {
            let state = match parameter.mode {
                ParamMode::Read if local.ty.is_resource() => LocalState::BorrowedRead,
                ParamMode::Mut if local.ty.is_resource() => LocalState::BorrowedMut,
                ParamMode::Read | ParamMode::Mut | ParamMode::Own => LocalState::Initialized,
            };
            locals[parameter.local.0 as usize] = state;
        }
    }
    FlowState {
        locals,
        loans: BTreeMap::new(),
        incompatible_loan_merge: false,
    }
}

fn verify_flow(
    context: &FunctionContext<'_>,
    reachable: &BTreeSet<BlockId>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let count = context.function.blocks.len();
    let mut inputs: Vec<Option<FlowState>> = vec![None; count];
    let mut outputs: Vec<Option<FlowState>> = vec![None; count];
    inputs[context.function.entry.0 as usize] = Some(initial_flow_state(context));

    let mut changed = true;
    let mut iterations = 0usize;
    let instruction_count = context
        .function
        .blocks
        .iter()
        .map(|block| block.instructions.len())
        .sum::<usize>();
    let iteration_limit = count
        .saturating_add(1)
        .saturating_mul(
            context
                .function
                .locals
                .len()
                .saturating_add(instruction_count)
                .saturating_add(8),
        )
        .saturating_mul(8)
        .max(64);

    while changed && iterations < iteration_limit {
        changed = false;
        iterations += 1;

        for block_id in reachable {
            let index = block_id.0 as usize;
            let Some(input) = inputs[index].clone() else {
                continue;
            };
            let block = &context.function.blocks[index];
            let output = transfer_block(context, block, input);

            if outputs[index].as_ref() != Some(&output) {
                outputs[index] = Some(output.clone());
                changed = true;
            }

            for successor in &context.successors[index] {
                if *successor == context.function.entry {
                    continue;
                }
                let successor_index = successor.0 as usize;
                let merged = match &inputs[successor_index] {
                    Some(previous) => previous.join(&output),
                    None => output.clone(),
                };
                if inputs[successor_index].as_ref() != Some(&merged) {
                    inputs[successor_index] = Some(merged);
                    changed = true;
                }
            }
        }
    }

    if changed {
        diagnostics.push(Diagnostic::function(
            context.function,
            "el análisis de flujo de la IR no alcanzó un punto fijo",
        ));
        return;
    }

    for block_id in reachable {
        let index = block_id.0 as usize;
        let Some(input) = inputs[index].clone() else {
            continue;
        };
        let block = &context.function.blocks[index];
        let output = transfer_block_checked(context, block, input, diagnostics);

        if matches!(
            block.terminator,
            Terminator::Return(_) | Terminator::Unreachable
        ) {
            if !output.loans.is_empty() {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block.id,
                    None,
                    "la función retorna con préstamos todavía activos",
                ));
            }
            if output.incompatible_loan_merge {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block.id,
                    None,
                    "el conjunto de préstamos activos difiere entre caminos que se unen",
                ));
            }
            for (index, local) in context.function.locals.iter().enumerate() {
                let local_id = LocalId(index as u32);
                let mode = context.parameter_modes.get(&local_id);
                let owns_local = mode.is_none() || mode == Some(&ParamMode::Own);
                if owns_local && local.ty.is_resource() {
                    match output.locals[index] {
                        LocalState::Initialized => diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            None,
                            format!(
                                "el recurso '{}' llega al retorno sin MoveOut o Drop",
                                local.name
                            ),
                        )),
                        LocalState::MaybeInitialized => diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            None,
                            format!(
                                "el recurso '{}' puede llegar vivo al retorno en algún camino",
                                local.name
                            ),
                        )),
                        LocalState::Uninitialized
                        | LocalState::Moved
                        | LocalState::Dropped
                        | LocalState::Unavailable
                        | LocalState::BorrowedRead
                        | LocalState::BorrowedMut => {}
                    }
                }
            }
        }
    }
}

fn transfer_block(
    context: &FunctionContext<'_>,
    block: &BasicBlock,
    mut state: FlowState,
) -> FlowState {
    for (index, instruction) in block.instructions.iter().enumerate() {
        transfer_instruction(context, instruction, &mut state, None, block.id, index);
    }
    state
}

fn transfer_block_checked(
    context: &FunctionContext<'_>,
    block: &BasicBlock,
    mut state: FlowState,
    diagnostics: &mut Vec<Diagnostic>,
) -> FlowState {
    if state.incompatible_loan_merge {
        diagnostics.push(Diagnostic::at(
            context.function,
            block.id,
            None,
            "los préstamos activos no coinciden entre todos los predecesores; deben finalizar antes de unir los caminos",
        ));
    }
    for (index, instruction) in block.instructions.iter().enumerate() {
        transfer_instruction(
            context,
            instruction,
            &mut state,
            Some(&mut *diagnostics),
            block.id,
            index,
        );
        if let Some(value) = instruction.result.as_ref() {
            if value.ty.is_reference()
                && !matches!(&instruction.kind, InstructionKind::Borrow { .. })
            {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block.id,
                    Some(index),
                    "solo Borrow puede producir valores de referencia",
                ));
            }
        }
    }
    state
}

fn transfer_instruction(
    context: &FunctionContext<'_>,
    instruction: &Instruction,
    state: &mut FlowState,
    mut diagnostics: Option<&mut Vec<Diagnostic>>,
    block: BlockId,
    index: usize,
) {
    let mut report = |message: String| {
        if let Some(target) = diagnostics.as_mut() {
            (**target).push(Diagnostic::at(
                context.function,
                block,
                Some(index),
                message,
            ));
        }
    };
    match &instruction.kind {
        InstructionKind::Const { .. } => {}
        kind if kind.is_resource_operation() => {
            report("operación Resource fuera de ResourceLowLevelModule".to_owned())
        }
        InstructionKind::LoadCopy { local } => {
            if let Some(decl) = local_decl(context.function, *local) {
                let local_state = state.locals[local.0 as usize];
                if !local_state.is_initialized() {
                    report(format!(
                        "lectura de '{}' no inicializado o posiblemente movido",
                        decl.name
                    ));
                }
                if state
                    .loans
                    .values()
                    .any(|loan| loan.local == *local && loan.kind == BorrowKind::Mutable)
                {
                    report(format!(
                        "lectura de '{}' durante un préstamo mutable",
                        decl.name
                    ));
                }
            }
        }
        InstructionKind::Store { local, .. } => {
            let Some(decl) = local_decl(context.function, *local) else {
                return;
            };
            let local_state = state.locals[local.0 as usize];
            let mode = context.parameter_modes.get(local);
            // Una variable inmutable admite su inicialización única. Lo que
            // no admite es una segunda escritura después de quedar inicializada.
            if !decl.mutable && !local_state.is_definitely_uninitialized() {
                report(format!(
                    "Store sobre '{}' inmutable ya inicializado",
                    decl.name
                ));
            }
            if mode == Some(&ParamMode::Read) {
                report(format!(
                    "no se puede escribir a través del parámetro read '{}'",
                    decl.name
                ));
            }
            if mode == Some(&ParamMode::Mut) && decl.ty.is_resource() {
                report(format!("Store de reemplazo sobre el parámetro mut propietario '{}' requiere una operación de reemplazo con Drop explícito", decl.name));
            }
            if state.loans.values().any(|loan| loan.local == *local) {
                report(format!(
                    "no se puede escribir '{}' mientras existe un préstamo activo",
                    decl.name
                ));
            }
            if decl.ty.is_resource() && !local_state.is_definitely_uninitialized() {
                report(format!(
                    "el recurso '{}' debe moverse o destruirse antes de sobrescribirlo",
                    decl.name
                ));
            }

            if decl.ty.is_copy() && mode == Some(&ParamMode::Mut) {
                state.locals[local.0 as usize] = LocalState::BorrowedMut;
            } else if decl.ty.is_resource() && local_state == LocalState::MaybeInitialized {
                state.locals[local.0 as usize] = LocalState::MaybeInitialized;
            } else if decl.ty.is_resource() && local_state == LocalState::Initialized {
                // Invalid overwrite: keep the existing owner live so the
                // checked pass reports the overwrite and exit still sees it.
                state.locals[local.0 as usize] = LocalState::Initialized;
            } else {
                state.locals[local.0 as usize] = LocalState::Initialized;
            }
        }
        InstructionKind::MoveOut { local } => {
            let Some(decl) = local_decl(context.function, *local) else {
                return;
            };
            if !decl.ty.is_resource() {
                report(format!("MoveOut de '{}' que no es propietario", decl.name));
            }
            if context
                .parameter_modes
                .get(local)
                .is_some_and(|mode| *mode != ParamMode::Own)
            {
                report(format!(
                    "no se puede mover '{}' desde un parámetro prestado",
                    decl.name
                ));
            }
            if state.loans.values().any(|loan| loan.local == *local) {
                report(format!(
                    "no se puede mover '{}' mientras existe un préstamo activo",
                    decl.name
                ));
            }
            match state.locals[local.0 as usize] {
                LocalState::Initialized => state.locals[local.0 as usize] = LocalState::Moved,
                LocalState::MaybeInitialized => report(format!(
                    "'{}' puede estar movido o sin inicializar",
                    decl.name
                )),
                _ => report(format!(
                    "MoveOut de '{}' que no está inicializado",
                    decl.name
                )),
            }
        }
        InstructionKind::Borrow { local, kind } => {
            let Some(decl) = local_decl(context.function, *local) else {
                return;
            };
            if context.parameter_modes.get(local) == Some(&ParamMode::Read)
                && *kind == BorrowKind::Mutable
            {
                report(format!(
                    "no se puede crear un préstamo mut desde el parámetro read '{}'",
                    decl.name
                ));
            }
            if !state.locals[local.0 as usize].is_initialized() {
                report(format!(
                    "no se puede prestar '{}' porque no está inicializado",
                    decl.name
                ));
            }
            let active: Vec<&Loan> = state
                .loans
                .values()
                .filter(|loan| loan.local == *local)
                .collect();
            match kind {
                BorrowKind::Shared
                    if active.iter().any(|loan| loan.kind == BorrowKind::Mutable) =>
                {
                    report(format!(
                        "préstamo read incompatible con un préstamo mut activo sobre '{}'",
                        decl.name
                    ));
                }
                BorrowKind::Mutable if !decl.mutable => {
                    report(format!(
                        "préstamo mut sobre el local inmutable '{}'",
                        decl.name
                    ));
                }
                BorrowKind::Mutable if !active.is_empty() => {
                    report(format!("préstamo mut no exclusivo sobre '{}'", decl.name));
                }
                _ => {}
            }
            if let Some(result) = &instruction.result {
                state.loans.insert(
                    result.id,
                    Loan {
                        local: *local,
                        kind: *kind,
                    },
                );
            }
        }
        InstructionKind::EndBorrow { borrow } => {
            if state.loans.remove(borrow).is_none() {
                report(format!(
                    "EndBorrow de ValueId {} sin préstamo activo",
                    borrow.0
                ));
            }
        }
        InstructionKind::Drop { local } => {
            let Some(decl) = local_decl(context.function, *local) else {
                return;
            };
            if !decl.ty.is_resource() {
                report(format!("Drop de '{}' que no tiene ownership", decl.name));
            }
            if context
                .parameter_modes
                .get(local)
                .is_some_and(|mode| *mode != ParamMode::Own)
            {
                report(format!(
                    "no se puede liberar '{}' porque es un parámetro prestado",
                    decl.name
                ));
            }
            if state.loans.values().any(|loan| loan.local == *local) {
                report(format!(
                    "no se puede liberar '{}' mientras existe un préstamo activo",
                    decl.name
                ));
            }
            match state.locals[local.0 as usize] {
                LocalState::Initialized => state.locals[local.0 as usize] = LocalState::Dropped,
                LocalState::MaybeInitialized => report(format!(
                    "'{}' puede estar movido o sin inicializar al liberar",
                    decl.name
                )),
                _ => report(format!(
                    "liberación de '{}' sin un recurso inicializado",
                    decl.name
                )),
            }
        }
        InstructionKind::Call { args, .. } => {
            for value in args {
                if matches!(value_type(context, *value), Some(Type::Ref { .. }))
                    && !state.loans.contains_key(value)
                {
                    report(format!(
                        "uso de la referencia ValueId {} después de EndBorrow o fuera de su préstamo",
                        value.0
                    ));
                }
            }
        }
        InstructionKind::Unary { .. }
        | InstructionKind::Binary { .. }
        | InstructionKind::Print { .. } => {}
        _ => report("operación Resource fuera de ResourceLowLevelModule".to_owned()),
    }
}

/// Lowers only the scalar Copy subset of the already-verified frontend into
/// the common block/SSA IR. Unsupported ownership or control-flow operations
/// fail closed; callers must not silently fall back to an AST backend.
pub fn lower_scalar_frontend(module: &Module) -> Result<Module, Vec<Diagnostic>> {
    if !module.functions.is_empty() {
        return Err(vec![Diagnostic {
            function: "<module>".into(),
            block: None,
            instruction: None,
            message: "frontend->SSA lowering does not accept pre-existing low-level functions"
                .into(),
        }]);
    }
    let Some(frontend) = module.frontend.as_ref() else {
        return Err(vec![Diagnostic {
            function: "<module>".into(),
            block: None,
            instruction: None,
            message: "missing verified frontend module".into(),
        }]);
    };

    let mut functions = Vec::with_capacity(frontend.functions.len());
    let mut errors = Vec::new();
    for source in &frontend.functions {
        match ScalarSsaLowerer::new(source).lower() {
            Ok(function) => functions.push(function),
            Err(mut function_errors) => errors.append(&mut function_errors),
        }
    }
    if !errors.is_empty() {
        errors.sort_by(|left, right| {
            (&left.function, left.block, left.instruction, &left.message).cmp(&(
                &right.function,
                right.block,
                right.instruction,
                &right.message,
            ))
        });
        errors.dedup();
        return Err(errors);
    }

    let lowered = Module {
        functions,
        frontend: module.frontend.clone(),
        resource_ssa: module.resource_ssa.clone(),
        resource_low_level: module.resource_low_level.clone(),
    };
    verify(&lowered)?;
    Ok(lowered)
}

struct ScalarSsaLowerer<'a> {
    source: &'a FrontendFunction,
    next_value: u32,
    value_types: BTreeMap<ValueId, Type>,
    errors: Vec<Diagnostic>,
}

impl<'a> ScalarSsaLowerer<'a> {
    fn new(source: &'a FrontendFunction) -> Self {
        Self {
            source,
            next_value: 0,
            value_types: BTreeMap::new(),
            errors: Vec::new(),
        }
    }

    fn error(
        &mut self,
        block: Option<BlockId>,
        instruction: Option<usize>,
        message: impl Into<String>,
    ) {
        self.errors.push(Diagnostic {
            function: self.source.name.clone(),
            block,
            instruction,
            message: message.into(),
        });
    }

    fn lower(mut self) -> Result<Function, Vec<Diagnostic>> {
        if !self.source.ownership_checked {
            self.error(None, None, "function has no verified ownership fact");
        }
        if !self.source.generic_params.is_empty() || !self.source.generic_bounds.is_empty() {
            self.error(
                None,
                None,
                "generic function reached scalar SSA without specialization",
            );
        }
        if self.source.is_async {
            self.error(None, None, "async function requires state-machine lowering");
        }
        if !self.source.attributes.is_empty() {
            self.error(
                None,
                None,
                "function attributes have no scalar SSA representation",
            );
        }
        if self.source.return_origin.is_some() {
            self.error(
                None,
                None,
                "borrowed return requires provenance-aware low-level IR",
            );
        }
        if !matches!(self.source.return_type, Type::Unit | Type::Bool | Type::I64) {
            self.error(
                None,
                None,
                format!(
                    "unsupported scalar SSA return type {:?}",
                    self.source.return_type
                ),
            );
        }

        let mut locals = Vec::with_capacity(self.source.locals.len());
        for local in &self.source.locals {
            if !matches!(local.ty, Type::I64 | Type::Bool) {
                self.error(
                    None,
                    None,
                    format!(
                        "local '{}' has no scalar SSA representation: {:?}",
                        local.name, local.ty
                    ),
                );
            }
            locals.push(LocalDecl {
                name: local.name.clone(),
                ty: local.ty.clone(),
                mutable: local.mutable,
            });
        }

        let mut params = Vec::with_capacity(self.source.params.len());
        for parameter in &self.source.params {
            if parameter.mode != ParamMode::Read {
                self.error(
                    None,
                    None,
                    format!(
                        "parameter LocalId {} uses {:?}; scalar SSA currently requires read",
                        parameter.local.0, parameter.mode
                    ),
                );
            }
            params.push(Parameter {
                local: parameter.local,
                mode: parameter.mode,
            });
        }

        if self.source.ownership_cfg.blocks.is_empty() {
            self.error(None, None, "function has no ownership CFG");
        }

        let mut blocks = Vec::with_capacity(self.source.ownership_cfg.blocks.len());
        for source_block in &self.source.ownership_cfg.blocks {
            let mut instructions = Vec::new();
            let mut cache = BTreeMap::<ValueId, Option<ValueId>>::new();

            for (index, source_instruction) in source_block.instructions.iter().enumerate() {
                match source_instruction {
                    crate::ownership_cfg::OwnershipInstruction::Event(event) => {
                        self.lower_event(source_block.id, index, event);
                    }
                    crate::ownership_cfg::OwnershipInstruction::Operation(operation) => {
                        self.lower_operation(
                            source_block.id,
                            index,
                            operation,
                            &mut instructions,
                            &mut cache,
                        );
                    }
                }
            }

            let terminator = self.lower_terminator(
                source_block.id,
                &source_block.terminator,
                &mut instructions,
                &mut cache,
            );
            blocks.push(BasicBlock {
                id: BlockId(source_block.id),
                instructions,
                terminator,
            });
        }

        if !self.errors.is_empty() {
            self.errors.sort_by(|left, right| {
                (left.block, left.instruction, &left.message).cmp(&(
                    right.block,
                    right.instruction,
                    &right.message,
                ))
            });
            self.errors.dedup();
            return Err(self.errors);
        }

        Ok(Function {
            name: self.source.name.clone(),
            params,
            return_type: self.source.return_type.clone(),
            locals,
            entry: BlockId(self.source.ownership_cfg.entry),
            blocks,
        })
    }

    fn lower_event(
        &mut self,
        block: u32,
        index: usize,
        event: &crate::ownership_cfg::OwnershipEvent,
    ) {
        use crate::ownership_cfg::OwnershipEvent as Event;
        match event {
            Event::Init { place } | Event::Read { place } => {
                if !place.projections.is_empty() {
                    self.error(
                        Some(BlockId(block)),
                        Some(index),
                        "projected place is outside scalar SSA",
                    );
                }
            }
            Event::Move { place } => {
                let Some(local) = self.source.locals.get(place.local.0 as usize) else {
                    self.error(
                        Some(BlockId(block)),
                        Some(index),
                        "Move references a missing local",
                    );
                    return;
                };
                if !local.ty.is_copy() || !place.projections.is_empty() {
                    self.error(
                        Some(BlockId(block)),
                        Some(index),
                        "Move of a non-Copy/projected place is outside scalar SSA",
                    );
                }
            }
            Event::Drop { place, ty } => {
                if ty.is_resource() || !place.projections.is_empty() {
                    self.error(
                        Some(BlockId(block)),
                        Some(index),
                        "owner Drop requires low-level Drop glue",
                    );
                }
            }
            Event::BorrowShared { .. }
            | Event::BorrowMut { .. }
            | Event::EndBorrow { .. }
            | Event::EndBorrowIfActive { .. }
            | Event::AssumeVariant { .. } => {
                self.error(
                    Some(BlockId(block)),
                    Some(index),
                    format!("ownership event {:?} has no scalar SSA lowering", event),
                );
            }
        }
    }

    fn lower_operation(
        &mut self,
        block: u32,
        index: usize,
        operation: &crate::ownership_cfg::OwnershipOperation,
        output: &mut Vec<Instruction>,
        cache: &mut BTreeMap<ValueId, Option<ValueId>>,
    ) {
        use crate::ownership_cfg::OwnershipOperation as Op;
        match operation {
            Op::Declare { local, value } | Op::AssignLocal { local, value } => {
                let Some(value) = self.lower_expression(block, Some(index), *value, output, cache)
                else {
                    self.error(
                        Some(BlockId(block)),
                        Some(index),
                        "scalar binding has no value",
                    );
                    return;
                };
                output.push(Instruction {
                    result: None,
                    kind: InstructionKind::Store {
                        local: *local,
                        value,
                    },
                });
            }
            Op::Evaluate(value) => {
                self.lower_expression(block, Some(index), *value, output, cache);
            }
            Op::Invoke { .. } => {
                // The concrete Call is materialized at its value-use operation.
            }
            Op::BindPattern { .. } => {
                // Resource/owner lowering carries this transfer; scalar SSA has no payload slot.
            }
            Op::AssignPlace { .. } => {
                self.error(
                    Some(BlockId(block)),
                    Some(index),
                    "AssignPlace requires projected-place lowering",
                );
            }
        }
    }

    fn lower_terminator(
        &mut self,
        block: u32,
        terminator: &crate::ownership_cfg::OwnershipTerminator,
        output: &mut Vec<Instruction>,
        cache: &mut BTreeMap<ValueId, Option<ValueId>>,
    ) -> Terminator {
        use crate::ownership_cfg::OwnershipTerminator as Term;
        match terminator {
            Term::Jump(target) => Terminator::Jump(BlockId(*target)),
            Term::Branch {
                condition,
                then_block,
                else_block,
            } => match self.lower_expression(block, None, *condition, output, cache) {
                Some(condition) => Terminator::Branch {
                    condition,
                    then_block: BlockId(*then_block),
                    else_block: BlockId(*else_block),
                },
                None => {
                    self.error(
                        Some(BlockId(block)),
                        None,
                        "Branch condition did not produce a scalar value",
                    );
                    Terminator::Unreachable
                }
            },
            Term::Return(value) => {
                let lowered = value
                    .and_then(|value| self.lower_expression(block, None, value, output, cache));
                if value.is_some() && lowered.is_none() {
                    self.error(
                        Some(BlockId(block)),
                        None,
                        "Return value did not produce a scalar value",
                    );
                }
                Terminator::Return(lowered)
            }
            Term::Unreachable => Terminator::Unreachable,
            Term::Match { .. }
            | Term::ForNext { .. }
            | Term::Try { .. }
            | Term::Propagate { .. } => {
                self.error(
                    Some(BlockId(block)),
                    None,
                    format!("terminator {:?} has no scalar SSA lowering", terminator),
                );
                Terminator::Unreachable
            }
        }
    }

    fn lower_expression(
        &mut self,
        block: u32,
        instruction: Option<usize>,
        source_id: ValueId,
        output: &mut Vec<Instruction>,
        cache: &mut BTreeMap<ValueId, Option<ValueId>>,
    ) -> Option<ValueId> {
        if let Some(cached) = cache.get(&source_id) {
            return *cached;
        }
        let Some(expression) = self
            .source
            .expressions
            .get(source_id.0 as usize)
            .filter(|expression| expression.id == source_id)
            .cloned()
        else {
            self.error(
                Some(BlockId(block)),
                instruction,
                format!("frontend ValueId {} does not exist", source_id.0),
            );
            return None;
        };

        if !matches!(expression.ty, Type::I64 | Type::Bool | Type::Unit) {
            self.error(
                Some(BlockId(block)),
                instruction,
                format!(
                    "ValueId {} type {:?} is outside scalar SSA",
                    source_id.0, expression.ty
                ),
            );
            cache.insert(source_id, None);
            return None;
        }

        let result = match expression.kind {
            FrontendExpressionKind::Bool(value) => self.emit_value(
                output,
                Type::Bool,
                InstructionKind::Const {
                    value: Constant::Bool(value),
                },
            ),
            FrontendExpressionKind::I64(value) => self.emit_value(
                output,
                Type::I64,
                InstructionKind::Const {
                    value: Constant::I64(value),
                },
            ),
            FrontendExpressionKind::Local(local) => {
                self.emit_value(output, expression.ty, InstructionKind::LoadCopy { local })
            }
            FrontendExpressionKind::Unary { op, operand } => {
                let Some(operand) =
                    self.lower_expression(block, instruction, operand, output, cache)
                else {
                    cache.insert(source_id, None);
                    return None;
                };
                let (op, integer_overflow) = match op {
                    UnaryOp::Negate if expression.ty == Type::I64 => {
                        (UnaryOp::Negate, Some(OverflowMode::Checked))
                    }
                    UnaryOp::Not if expression.ty == Type::Bool => (UnaryOp::Not, None),
                    _ => {
                        self.error(
                            Some(BlockId(block)),
                            instruction,
                            "unsupported unary operation in scalar SSA",
                        );
                        cache.insert(source_id, None);
                        return None;
                    }
                };
                self.emit_value(
                    output,
                    expression.ty,
                    InstructionKind::Unary {
                        op,
                        operand,
                        integer_overflow,
                    },
                )
            }
            FrontendExpressionKind::Binary { op, left, right } => {
                let Some(left) = self.lower_expression(block, instruction, left, output, cache)
                else {
                    cache.insert(source_id, None);
                    return None;
                };
                let Some(right) = self.lower_expression(block, instruction, right, output, cache)
                else {
                    cache.insert(source_id, None);
                    return None;
                };
                let left_type = self.value_types.get(&left).cloned();
                let right_type = self.value_types.get(&right).cloned();
                let mapped = match op {
                    crate::verified_ir::FrontendBinaryOp::Add if expression.ty == Type::I64 => {
                        Some((
                            BinaryOp::Add,
                            BinarySemantics::Integer {
                                overflow: OverflowMode::Checked,
                            },
                        ))
                    }
                    crate::verified_ir::FrontendBinaryOp::Sub if expression.ty == Type::I64 => {
                        Some((
                            BinaryOp::Subtract,
                            BinarySemantics::Integer {
                                overflow: OverflowMode::Checked,
                            },
                        ))
                    }
                    crate::verified_ir::FrontendBinaryOp::Mul if expression.ty == Type::I64 => {
                        Some((
                            BinaryOp::Multiply,
                            BinarySemantics::Integer {
                                overflow: OverflowMode::Checked,
                            },
                        ))
                    }
                    crate::verified_ir::FrontendBinaryOp::Eq
                    | crate::verified_ir::FrontendBinaryOp::Ne
                        if left_type == right_type
                            && matches!(left_type, Some(Type::I64 | Type::Bool)) =>
                    {
                        Some((
                            if op == crate::verified_ir::FrontendBinaryOp::Eq {
                                BinaryOp::Equal
                            } else {
                                BinaryOp::NotEqual
                            },
                            BinarySemantics::Equality,
                        ))
                    }
                    crate::verified_ir::FrontendBinaryOp::Lt
                    | crate::verified_ir::FrontendBinaryOp::Le
                    | crate::verified_ir::FrontendBinaryOp::Gt
                    | crate::verified_ir::FrontendBinaryOp::Ge
                        if left_type == Some(Type::I64) && right_type == Some(Type::I64) =>
                    {
                        let op = match op {
                            crate::verified_ir::FrontendBinaryOp::Lt => BinaryOp::Less,
                            crate::verified_ir::FrontendBinaryOp::Le => BinaryOp::LessEqual,
                            crate::verified_ir::FrontendBinaryOp::Gt => BinaryOp::Greater,
                            crate::verified_ir::FrontendBinaryOp::Ge => BinaryOp::GreaterEqual,
                            _ => unreachable!(),
                        };
                        Some((op, BinarySemantics::IntegerComparison))
                    }
                    _ => None,
                };
                let Some((op, semantics)) = mapped else {
                    self.error(
                        Some(BlockId(block)),
                        instruction,
                        format!(
                        "binary operation {:?} is outside scalar SSA or lacks explicit semantics",
                        op
                    ),
                    );
                    cache.insert(source_id, None);
                    return None;
                };
                self.emit_value(
                    output,
                    expression.ty,
                    InstructionKind::Binary {
                        op,
                        left,
                        right,
                        semantics,
                    },
                )
            }
            FrontendExpressionKind::Call {
                callee,
                arguments,
                argument_modes,
                expected_argument_types,
                receiver_mode,
            } => {
                if receiver_mode.is_some()
                    || arguments.len() != argument_modes.len()
                    || arguments.len() != expected_argument_types.len()
                    || argument_modes.iter().any(|mode| *mode != ParamMode::Read)
                {
                    self.error(
                        Some(BlockId(block)),
                        instruction,
                        "call is not a direct read-only scalar call",
                    );
                    cache.insert(source_id, None);
                    return None;
                }
                let FrontendCallable::Named(name) = callee else {
                    self.error(
                        Some(BlockId(block)),
                        instruction,
                        "indirect/method calls need dedicated low-level call metadata",
                    );
                    cache.insert(source_id, None);
                    return None;
                };
                let mut args = Vec::with_capacity(arguments.len());
                for (argument, expected) in arguments.into_iter().zip(expected_argument_types) {
                    let Some(lowered) =
                        self.lower_expression(block, instruction, argument, output, cache)
                    else {
                        cache.insert(source_id, None);
                        return None;
                    };
                    if expected != Type::AnyRead
                        && self.value_types.get(&lowered) != Some(&expected)
                    {
                        self.error(
                            Some(BlockId(block)),
                            instruction,
                            format!(
                                "argument type mismatch in call '{}': expected {:?}, got {:?}",
                                name,
                                expected,
                                self.value_types.get(&lowered)
                            ),
                        );
                        cache.insert(source_id, None);
                        return None;
                    }
                    args.push(lowered);
                }
                if name == "print" {
                    if expression.ty != Type::Unit
                        || args.len() != 1
                        || !matches!(self.value_types.get(&args[0]), Some(Type::I64 | Type::Bool))
                    {
                        self.error(
                            Some(BlockId(block)),
                            instruction,
                            "print requires one Int/Bool argument and Unit result",
                        );
                        cache.insert(source_id, None);
                        return None;
                    }
                    output.push(Instruction {
                        result: None,
                        kind: InstructionKind::Print { value: args[0] },
                    });
                    None
                } else if expression.ty == Type::Unit {
                    output.push(Instruction {
                        result: None,
                        kind: InstructionKind::Call { callee: name, args },
                    });
                    None
                } else {
                    self.emit_value(
                        output,
                        expression.ty,
                        InstructionKind::Call { callee: name, args },
                    )
                }
            }
            other => {
                self.error(
                    Some(BlockId(block)),
                    instruction,
                    format!("expression {:?} has no scalar SSA lowering", other),
                );
                None
            }
        };
        cache.insert(source_id, result);
        result
    }

    fn emit_value(
        &mut self,
        output: &mut Vec<Instruction>,
        ty: Type,
        kind: InstructionKind,
    ) -> Option<ValueId> {
        let id = ValueId(self.next_value);
        let Some(next) = self.next_value.checked_add(1) else {
            self.error(None, None, "SSA ValueId space exhausted");
            return None;
        };
        self.next_value = next;
        self.value_types.insert(id, ty.clone());
        output.push(Instruction {
            result: Some(ValueDef { id, ty }),
            kind,
        });
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(id: u32, ty: Type) -> Option<ValueDef> {
        Some(ValueDef {
            id: ValueId(id),
            ty,
        })
    }

    fn instruction(result: Option<ValueDef>, kind: InstructionKind) -> Instruction {
        Instruction { result, kind }
    }

    fn block(id: u32, instructions: Vec<Instruction>, terminator: Terminator) -> BasicBlock {
        BasicBlock {
            id: BlockId(id),
            instructions,
            terminator,
        }
    }

    fn local(name: &str, ty: Type, mutable: bool) -> LocalDecl {
        LocalDecl {
            name: name.into(),
            ty,
            mutable,
        }
    }

    fn function(
        name: &str,
        params: Vec<Parameter>,
        return_type: Type,
        locals: Vec<LocalDecl>,
        blocks: Vec<BasicBlock>,
    ) -> Function {
        Function {
            name: name.into(),
            params,
            return_type,
            locals,
            entry: BlockId(0),
            blocks,
        }
    }

    fn verified(function: Function) -> Result<(), Vec<Diagnostic>> {
        verify(&Module {
            functions: vec![function],
            frontend: None,
            resource_ssa: None,
            resource_low_level: None,
        })
    }

    fn has_error(result: Result<(), Vec<Diagnostic>>, fragment: &str) -> bool {
        result
            .err()
            .is_some_and(|errors| errors.iter().any(|error| error.message.contains(fragment)))
    }

    #[test]
    fn verifies_frontend_drop_layouts_with_the_explicit_aarch64_profile() {
        let mut frontend_function = FrontendFunction {
            name: "consume_text".into(),
            params: vec![FrontendParameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            generic_params: Vec::new(),
            generic_bounds: Vec::new(),
            attributes: Vec::new(),
            is_async: false,
            return_type: Type::Unit,
            return_origin: None,
            locals: vec![FrontendLocal {
                id: LocalId(0),
                name: "text".into(),
                ty: Type::String,
                mutable: true,
                parameter: Some(ParamMode::Own),
            }],
            expressions: Vec::new(),
            temporary_values: Vec::new(),
            body: Vec::new(),
            ownership_cfg: crate::ownership_cfg::OwnershipCfg::default(),
            ownership_checked: true,
        };
        let signatures = vec![frontend_function.clone()];
        frontend_function.ownership_cfg =
            crate::ownership_cfg::lower_function(&frontend_function, &signatures, &[])
                .expect("CFG de ownership de la función");

        let module = Module {
            functions: Vec::new(),
            frontend: Some(FrontendModule {
                functions: vec![frontend_function],
                declarations: Vec::new(),
                layouts: Vec::new(),
                borrow_contracts: Vec::new(),
                external_calls: Vec::new(),
                external_generics: Vec::new(),
                from_conversions: Vec::new(),
                monomorphized_instances: Vec::new(),
            }),
            resource_ssa: None,
            resource_low_level: None,
        };
        assert!(verify_with_target(
            &module,
            &crate::drop_glue::TargetDataLayout::aarch64_linux_aapcs64(),
        )
        .is_ok());
    }

    #[test]
    fn accepts_typed_scalar_return() {
        let function = function(
            "main",
            vec![],
            Type::I64,
            vec![],
            vec![block(
                0,
                vec![instruction(
                    def(0, Type::I64),
                    InstructionKind::Const {
                        value: Constant::I64(42),
                    },
                )],
                Terminator::Return(Some(ValueId(0))),
            )],
        );
        assert!(verified(function).is_ok());
    }

    #[test]
    fn rejects_result_type_forgery() {
        let function = function(
            "main",
            vec![],
            Type::Bool,
            vec![],
            vec![block(
                0,
                vec![instruction(
                    def(0, Type::Bool),
                    InstructionKind::Const {
                        value: Constant::I64(42),
                    },
                )],
                Terminator::Return(Some(ValueId(0))),
            )],
        );
        assert!(has_error(verified(function), "tipo declarado"));
    }

    #[test]
    fn rejects_non_dominating_value() {
        let function = function(
            "main",
            vec![],
            Type::I64,
            vec![],
            vec![
                block(
                    0,
                    vec![instruction(
                        def(0, Type::Bool),
                        InstructionKind::Const {
                            value: Constant::Bool(true),
                        },
                    )],
                    Terminator::Branch {
                        condition: ValueId(0),
                        then_block: BlockId(1),
                        else_block: BlockId(2),
                    },
                ),
                block(
                    1,
                    vec![instruction(
                        def(1, Type::I64),
                        InstructionKind::Const {
                            value: Constant::I64(1),
                        },
                    )],
                    Terminator::Jump(BlockId(3)),
                ),
                block(2, vec![], Terminator::Jump(BlockId(3))),
                block(3, vec![], Terminator::Return(Some(ValueId(1)))),
            ],
        );
        assert!(has_error(verified(function), "no está definido"));
    }

    #[test]
    fn requires_owned_parameters_to_be_destroyed() {
        let resource = Type::String;
        let function = function(
            "consume",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("text", resource, true)],
            vec![block(0, vec![], Terminator::Return(None))],
        );
        assert!(has_error(verified(function), "sin MoveOut o Drop"));
    }

    #[test]
    fn accepts_move_store_and_exactly_one_drop() {
        let resource = Type::String;
        let function = function(
            "consume",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![
                local("source", resource.clone(), true),
                local("destination", resource, true),
            ],
            vec![block(
                0,
                vec![
                    instruction(
                        def(0, Type::String),
                        InstructionKind::MoveOut { local: LocalId(0) },
                    ),
                    instruction(
                        None,
                        InstructionKind::Store {
                            local: LocalId(1),
                            value: ValueId(0),
                        },
                    ),
                    instruction(None, InstructionKind::Drop { local: LocalId(1) }),
                ],
                Terminator::Return(None),
            )],
        );
        assert!(verified(function).is_ok());
    }

    #[test]
    fn rejects_double_drop() {
        let function = function(
            "consume",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("text", Type::String, true)],
            vec![block(
                0,
                vec![
                    instruction(None, InstructionKind::Drop { local: LocalId(0) }),
                    instruction(None, InstructionKind::Drop { local: LocalId(0) }),
                ],
                Terminator::Return(None),
            )],
        );
        assert!(has_error(verified(function), "sin un recurso inicializado"));
    }

    #[test]
    fn rejects_mutation_while_shared_borrow_is_active() {
        let function = function(
            "change",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![
                local("source", Type::String, true),
                local("replacement", Type::String, true),
            ],
            vec![block(
                0,
                vec![
                    instruction(
                        def(
                            0,
                            Type::Ref {
                                kind: BorrowKind::Shared,
                                pointee: Box::new(Type::String),
                            },
                        ),
                        InstructionKind::Borrow {
                            local: LocalId(0),
                            kind: BorrowKind::Shared,
                        },
                    ),
                    instruction(
                        def(1, Type::String),
                        InstructionKind::MoveOut { local: LocalId(0) },
                    ),
                    instruction(
                        None,
                        InstructionKind::Store {
                            local: LocalId(1),
                            value: ValueId(1),
                        },
                    ),
                    instruction(None, InstructionKind::EndBorrow { borrow: ValueId(0) }),
                    instruction(None, InstructionKind::Drop { local: LocalId(1) }),
                ],
                Terminator::Return(None),
            )],
        );
        assert!(has_error(verified(function), "préstamo activo"));
    }

    #[test]
    fn rejects_borrow_sets_that_differ_at_a_join() {
        let function = function(
            "branch",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("source", Type::String, true)],
            vec![
                block(
                    0,
                    vec![
                        instruction(
                            def(0, Type::Bool),
                            InstructionKind::Const {
                                value: Constant::Bool(true),
                            },
                        ),
                        instruction(
                            def(
                                1,
                                Type::Ref {
                                    kind: BorrowKind::Shared,
                                    pointee: Box::new(Type::String),
                                },
                            ),
                            InstructionKind::Borrow {
                                local: LocalId(0),
                                kind: BorrowKind::Shared,
                            },
                        ),
                    ],
                    Terminator::Branch {
                        condition: ValueId(0),
                        then_block: BlockId(1),
                        else_block: BlockId(2),
                    },
                ),
                block(
                    1,
                    vec![instruction(
                        None,
                        InstructionKind::EndBorrow { borrow: ValueId(1) },
                    )],
                    Terminator::Jump(BlockId(3)),
                ),
                block(2, vec![], Terminator::Jump(BlockId(3))),
                block(3, vec![], Terminator::Return(None)),
            ],
        );
        assert!(has_error(
            verified(function),
            "préstamos activos no coinciden"
        ));
    }

    #[test]
    fn rejects_maybe_moved_owner_after_branch() {
        let function = function(
            "branch_move",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![
                local("source", Type::String, true),
                local("temporary", Type::String, true),
            ],
            vec![
                block(
                    0,
                    vec![instruction(
                        def(0, Type::Bool),
                        InstructionKind::Const {
                            value: Constant::Bool(true),
                        },
                    )],
                    Terminator::Branch {
                        condition: ValueId(0),
                        then_block: BlockId(1),
                        else_block: BlockId(2),
                    },
                ),
                block(
                    1,
                    vec![
                        instruction(
                            def(1, Type::String),
                            InstructionKind::MoveOut { local: LocalId(0) },
                        ),
                        instruction(
                            None,
                            InstructionKind::Store {
                                local: LocalId(1),
                                value: ValueId(1),
                            },
                        ),
                        instruction(None, InstructionKind::Drop { local: LocalId(1) }),
                    ],
                    Terminator::Jump(BlockId(3)),
                ),
                block(2, vec![], Terminator::Jump(BlockId(3))),
                block(
                    3,
                    vec![instruction(
                        None,
                        InstructionKind::Drop { local: LocalId(0) },
                    )],
                    Terminator::Return(None),
                ),
            ],
        );
        assert!(has_error(verified(function), "puede estar movido"));
    }

    #[test]
    fn rejects_reference_use_after_end_borrow() {
        let callee = function(
            "read_text",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Read,
            }],
            Type::Unit,
            vec![local("text", Type::String, false)],
            vec![block(0, vec![], Terminator::Return(None))],
        );
        let caller = function(
            "caller",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("source", Type::String, true)],
            vec![block(
                0,
                vec![
                    instruction(
                        def(
                            0,
                            Type::Ref {
                                kind: BorrowKind::Shared,
                                pointee: Box::new(Type::String),
                            },
                        ),
                        InstructionKind::Borrow {
                            local: LocalId(0),
                            kind: BorrowKind::Shared,
                        },
                    ),
                    instruction(None, InstructionKind::EndBorrow { borrow: ValueId(0) }),
                    instruction(
                        None,
                        InstructionKind::Call {
                            callee: "read_text".into(),
                            args: vec![ValueId(0)],
                        },
                    ),
                    instruction(None, InstructionKind::Drop { local: LocalId(0) }),
                ],
                Terminator::Return(None),
            )],
        );
        let result = verify(&Module {
            functions: vec![callee, caller],
            frontend: None,
            resource_ssa: None,
            resource_low_level: None,
        });
        assert!(has_error(result, "después de EndBorrow"));
    }

    #[test]
    fn rejects_duplicate_mutable_aliases_at_call_site() {
        let callee = function(
            "mutate_both",
            vec![
                Parameter {
                    local: LocalId(0),
                    mode: ParamMode::Mut,
                },
                Parameter {
                    local: LocalId(1),
                    mode: ParamMode::Mut,
                },
            ],
            Type::Unit,
            vec![
                local("left", Type::String, true),
                local("right", Type::String, true),
            ],
            vec![block(0, vec![], Terminator::Return(None))],
        );
        let caller = function(
            "caller",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("source", Type::String, true)],
            vec![block(
                0,
                vec![
                    instruction(
                        def(
                            0,
                            Type::Ref {
                                kind: BorrowKind::Mutable,
                                pointee: Box::new(Type::String),
                            },
                        ),
                        InstructionKind::Borrow {
                            local: LocalId(0),
                            kind: BorrowKind::Mutable,
                        },
                    ),
                    instruction(
                        None,
                        InstructionKind::Call {
                            callee: "mutate_both".into(),
                            args: vec![ValueId(0), ValueId(0)],
                        },
                    ),
                    instruction(None, InstructionKind::EndBorrow { borrow: ValueId(0) }),
                    instruction(None, InstructionKind::Drop { local: LocalId(0) }),
                ],
                Terminator::Return(None),
            )],
        );
        let result = verify(&Module {
            functions: vec![callee, caller],
            frontend: None,
            resource_ssa: None,
            resource_low_level: None,
        });
        assert!(has_error(result, "aliasing incompatible"));
    }

    #[test]
    fn requires_cleanup_before_unreachable_terminator() {
        let function = function(
            "abort_path",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("text", Type::String, true)],
            vec![block(0, vec![], Terminator::Unreachable)],
        );
        assert!(has_error(verified(function), "sin MoveOut o Drop"));
    }

    #[test]
    fn ownership_analysis_reaches_a_loop_fixed_point() {
        let function = function(
            "loop_move",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![
                local("source", Type::String, true),
                local("temporary", Type::String, true),
            ],
            vec![
                block(0, vec![], Terminator::Jump(BlockId(1))),
                block(
                    1,
                    vec![instruction(
                        def(0, Type::Bool),
                        InstructionKind::Const {
                            value: Constant::Bool(true),
                        },
                    )],
                    Terminator::Branch {
                        condition: ValueId(0),
                        then_block: BlockId(2),
                        else_block: BlockId(3),
                    },
                ),
                block(
                    2,
                    vec![
                        instruction(
                            def(1, Type::String),
                            InstructionKind::MoveOut { local: LocalId(0) },
                        ),
                        instruction(
                            None,
                            InstructionKind::Store {
                                local: LocalId(1),
                                value: ValueId(1),
                            },
                        ),
                        instruction(None, InstructionKind::Drop { local: LocalId(1) }),
                    ],
                    Terminator::Jump(BlockId(1)),
                ),
                block(
                    3,
                    vec![instruction(
                        None,
                        InstructionKind::Drop { local: LocalId(0) },
                    )],
                    Terminator::Return(None),
                ),
            ],
        );
        assert!(has_error(verified(function), "puede estar movido"));
    }

    #[test]
    fn requires_explicit_integer_overflow_policy() {
        let function = function(
            "arithmetic",
            vec![],
            Type::I64,
            vec![],
            vec![block(
                0,
                vec![
                    instruction(
                        def(0, Type::I64),
                        InstructionKind::Const {
                            value: Constant::I64(1),
                        },
                    ),
                    instruction(
                        def(1, Type::I64),
                        InstructionKind::Unary {
                            op: UnaryOp::Negate,
                            operand: ValueId(0),
                            integer_overflow: None,
                        },
                    ),
                ],
                Terminator::Return(Some(ValueId(1))),
            )],
        );
        assert!(has_error(verified(function), "política de overflow"));
    }

    #[test]
    fn rejects_unknown_call_contract() {
        let function = function(
            "main",
            vec![],
            Type::Unit,
            vec![],
            vec![block(
                0,
                vec![instruction(
                    None,
                    InstructionKind::Call {
                        callee: "foreign".into(),
                        args: vec![],
                    },
                )],
                Terminator::Return(None),
            )],
        );
        assert!(has_error(verified(function), "sin firma verificada"));
    }

    #[test]
    fn checks_own_call_consumes_the_owner() {
        let callee = function(
            "destroy",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("value", Type::String, true)],
            vec![block(
                0,
                vec![instruction(
                    None,
                    InstructionKind::Drop { local: LocalId(0) },
                )],
                Terminator::Return(None),
            )],
        );
        let caller = function(
            "caller",
            vec![Parameter {
                local: LocalId(0),
                mode: ParamMode::Own,
            }],
            Type::Unit,
            vec![local("value", Type::String, true)],
            vec![block(
                0,
                vec![
                    instruction(
                        def(0, Type::String),
                        InstructionKind::MoveOut { local: LocalId(0) },
                    ),
                    instruction(
                        None,
                        InstructionKind::Call {
                            callee: "destroy".into(),
                            args: vec![ValueId(0)],
                        },
                    ),
                ],
                Terminator::Return(None),
            )],
        );
        assert!(verify(&Module {
            functions: vec![callee, caller],
            frontend: None,
            resource_ssa: None,
            resource_low_level: None,
        })
        .is_ok());
    }
}
