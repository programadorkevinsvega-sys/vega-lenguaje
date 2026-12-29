#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerKind {
    List,
    Map,
}

/// Identidad estable de una asignación administrada por el runtime común.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AllocationId(pub u64);

/// Descriptor físico de un buffer propiedad de Vega. El backend valida que el
/// ID siga vivo y que bytes/alignment coincidan con el registro del allocator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuntimeAllocation {
    pub id: AllocationId,
    pub bytes: usize,
    pub align: usize,
}

/// ID estable de un elemento dinámico de List/Map. Se retira exactamente una vez.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DynamicElementId(pub u64);

#[derive(Debug)]
pub struct DynamicDropElement {
    pub id: DynamicElementId,
    pub value: DropValue,
}

#[derive(Debug)]
pub enum DropValue {
    Unit,
    Bool(bool),
    I64(i64),
    F64(f64),
    String(String),
    /// String respaldado por una asignación real del allocator común.
    StringBuffer {
        allocation: RuntimeAllocation,
        len: usize,
    },
    Error(String),
    External(u64),
    Struct(BTreeMap<String, Option<Box<DropValue>>>),
    Enum {
        variant: String,
        fields: Vec<Option<Box<DropValue>>>,
    },
    /// Opaque future handle used only to assert that execution remains blocked
    /// until its compiler-generated async state machine has real Drop glue.
    Future {
        handle: u64,
    },
    Option(Option<Box<DropValue>>),
    Result(Result<Box<DropValue>, Box<DropValue>>),
    /// Forma legacy instrumentada, útil para pruebas de orden de destrucción.
    List(Vec<DropValue>),
    Map(Vec<(DropValue, DropValue)>),
    /// Forma física: storage real y un ID estable por cada elemento propietario.
    ListBuffer {
        storage: RuntimeAllocation,
        elements: Vec<DynamicDropElement>,
    },
    /// Map tiene dos asignaciones independientes: entradas e índice hash.
    MapBuffer {
        entries_storage: RuntimeAllocation,
        index_storage: RuntimeAllocation,
        entries: Vec<(DynamicDropElement, DynamicDropElement)>,
    },
}

/// Runtime único de recursos. Los métodos físicos fallan cerrados por defecto:
/// un runtime instrumentado no puede fingir que liberó memoria real.
pub trait DropRuntime {
    fn drop_string(&mut self, value: String);
    fn drop_external(&mut self, symbol: &str, handle: u64);
    fn drop_rust_native(&mut self, type_path: &str, handle: u64);
    fn drop_builtin_handle(&mut self, name: &str, handle: u64);
    fn release_container(&mut self, kind: ContainerKind, elements: usize);

    fn release_allocation(&mut self, allocation: RuntimeAllocation) -> Result<(), String> {
        Err(format!(
            "runtime sin soporte para liberar AllocationId({})",
            allocation.id.0
        ))
    }

    fn retire_dynamic_id(&mut self, id: DynamicElementId) -> Result<(), String> {
        Err(format!(
            "runtime sin soporte para retirar DynamicElementId({})",
            id.0
        ))
    }
}
