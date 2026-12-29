use super::*;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Ty {
    Int,
    Float,
    Bool,
    Str,
    Unit,
    Error,
    Struct(String),
    Enum(String),
    Option(Box<Ty>),
    Result(Box<Ty>, Box<Ty>),
    List(Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
    /// Manejador opaco de la librería estándar (Listener, Conn).
    Handle(String),
    /// Recurso opaco administrado por una biblioteca C externa.
    ExternHandle(String),
}

pub(super) type PatternBindings = Vec<(String, String, Ty)>;
pub(super) type PatternResult = (Vec<String>, PatternBindings);

#[derive(Clone, Debug)]
pub(super) struct FnDef {
    pub(super) c_name: String,
    /// Incluye `self` como primer parámetro si lo hay.
    pub(super) params: Vec<(String, Mode, Ty)>,
    pub(super) ret: Ty,
    pub(super) has_self: bool,
    /// Indica que la llamada cruza la frontera ABI hacia una biblioteca C.
    pub(super) is_external: bool,
}

/// Procedencia de un valor, para decidir quién lo libera.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum K {
    /// Sin dueño que gestionar (literal, número, o tipo sin memoria propia).
    Static,
    /// Valor recién producido con memoria propia: quien lo reciba debe
    /// consumirlo (moverlo a un dueño) o liberarlo.
    Temp,
    /// Valor leído de una variable local (se puede mover o clonar).
    Var(String),
    /// Alias de una colección/valor indexado: nunca se transfiere directamente.
    Alias,
    /// Campo de un struct local; conserva el dueño raíz para neutralizarlo al mover.
    Field { owner: String },
}

#[derive(Clone, Debug)]
pub(super) struct Val {
    pub(super) c: String,
    pub(super) ty: Ty,
    pub(super) k: K,
}

#[derive(Clone, Debug)]
pub(super) enum Flag {
    /// El tipo no tiene memoria propia.
    None,
    /// La variable es una vista prestada: nunca libera, mover = clonar.
    Borrowed,
    /// La variable es dueña mientras la bandera C indicada esté en true.
    Owned(String),
}

#[derive(Clone)]
pub(super) struct Local {
    pub(super) c: String,
    pub(super) ty: Ty,
    pub(super) is_ptr: bool,
    pub(super) flag: Flag,
}

#[derive(Default)]
pub(super) struct Scope {
    pub(super) locals: Vec<(String, Local)>,
}

/// Generador AST histórico conservado exclusivamente para pruebas de regresión.
/// La compilación de producción debe usar `generate_verified_with_resources`.
pub(super) struct Gen {
    pub(super) struct_names: HashSet<String>,
    pub(super) enum_names: HashSet<String>,
    pub(super) structs: HashMap<String, Vec<(String, Ty)>>,
    pub(super) enums: HashMap<String, Vec<(String, Vec<Ty>)>>,
    /// variante -> enums que la definen
    pub(super) variants: HashMap<String, Vec<String>>,
    pub(super) fns: HashMap<String, FnDef>,
    pub(super) methods: HashMap<(String, String), Vec<FnDef>>,
    pub(super) emitted: HashSet<String>,
    pub(super) type_defs: String,
    pub(super) protos: String,
    /// Declaraciones ABI públicas que se replican en la cabecera de adaptadores.
    pub(super) ffi_protos: String,
    pub(super) bodies: String,
    pub(super) out: String,
    pub(super) indent: usize,
    pub(super) errors: Vec<CodegenError>,
    pub(super) cur_fn: String,
    pub(super) cur_ret: Ty,
    pub(super) scopes: Vec<Scope>,
    pub(super) loop_stack: Vec<usize>,
    pub(super) tmp: usize,
    /// Genéricos del cuerpo que se está generando (T -> tipo concreto).
    pub(super) cur_subst: HashMap<String, Ty>,
    pub(super) struct_templates: HashMap<String, StructDecl>,
    pub(super) enum_templates: HashMap<String, EnumDecl>,
    /// Instancia (`Par_Int`) -> (plantilla `Par`, argumentos).
    pub(super) instances: HashMap<String, (String, Vec<Ty>)>,
    pub(super) generic_fns: HashMap<String, FnDecl>,
    pub(super) inst_fns: HashMap<String, FnDef>,
    /// Instancias de funciones genéricas pendientes de generar.
    pub(super) pending: Vec<(FnDecl, FnDef, HashMap<String, Ty>)>,
    pub(super) trait_decls: HashMap<String, Vec<FnDecl>>,
    /// Módulos de la librería estándar de confianza que el programa importó.
    pub(super) std_modules: HashSet<String>,
    /// Módulos con un bloque extern y contratos ABI para C.
    pub(super) external_modules: HashSet<String>,
    /// Tipos externos opacos: nombre completo (módulo.Tipo).
    pub(super) external_handles: HashSet<String>,
    /// Tipos externos por valor con layout declarado.
    pub(super) external_record_types: HashSet<String>,
    /// Funciones C externas no genéricas, indexadas por módulo y nombre Vega.
    pub(super) external_fns: HashMap<(String, String), FnDef>,
    /// Firmas C externas genéricas pendientes de especializar.
    pub(super) external_generic_fns: HashMap<(String, String), FnDecl>,
    /// Especializaciones genéricas externas ya declaradas.
    pub(super) external_instances: HashMap<String, FnDef>,
}
