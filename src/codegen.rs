//! Backend C: emite desde IR verificada (Resource SSA o low-level scalar SSA).
//! La generación de producción nunca reconstruye semántica desde el AST.
//!
//! Subconjunto soportado:
//! - Tipos: Int (int64_t), Float (double), Bool, String/str, Unit, Error,
//!   structs y enums con datos (no genéricos), Option[T] y Result[T, E].
//! - Funciones y métodos (no async), `main`.
//! - Genéricos: funciones libres con `[T]` y structs/enums con `[T]` se compilan
//!   creando una copia por cada combinación de tipos usada (monomorfización);
//!   los tipos de `T` se infieren de los argumentos (o del tipo esperado). Los
//!   métodos de un trait sobre `T: Trait` se resuelven al tipo concreto.
//! - Métodos por defecto de los traits.
//! - let / var / asignación, return (y valor final implícito), if/elif/else,
//!   while, break/continue, match (enums, Option, Result, literales),
//!   `?` (con conversión de error vía `impl From[E] for E2`).
//! - Parámetros: lectura y `own` van por valor; `mut` va por puntero.
//! - Texto: literales, `+` (concatena), `==`/`!=`, `print`, `to_string`, `clone`.
//! - Librería estándar de confianza: `import fs` (leer/escribir archivos) e
//!   `import net` (servidor TCP/HTTP básico). Ver `runtime.h`.
//! - Frontera FFI C síncrona: contratos `extern`, símbolos ABI deterministas,
//!   generación de cabecera, wrappers opacos y destructores por módulo.
//! - Map[K, V] (claves Int o String, orden de inserción): `{k: v}`, `m[k]`,
//!   `m[k] = v`, `len`, `is_empty`, `get`, `insert`, `remove`, `contains_key`,
//!   `keys`, `values`, `clear`, `clone`.
//! - List[T]: literal `[a, b]`, `xs[i]`, `xs[i] = v`, `len`, `is_empty`, `push`,
//!   `pop`, `get`, `clear`, `contains` (Int/Float/Bool/String), `clone`, y
//!   `for x in xs` / `for x in mut xs`.
//!
//! No soportado todavía (se informa como error): `for` directo sobre un Map
//! (usa `m.keys()`), `impl` genéricos, async/await, lambdas, FFI externo
//! asíncrono, métodos FFI genéricos y callbacks C con valores función,
//! comparar structs/enums, números de otros tamaños y mover un campo temporal.
//!
//! MEMORIA (liberación determinista, sin recolector):
//! - Cada tipo propietario tiene `lg_drop_T`; solo los tipos clonables
//!   reciben `lg_clone_T`. Los handles opacos externos tienen solo destructor.
//! - Cada variable local o parámetro `own` de un tipo así lleva una bandera de
//!   dueño `d_x`. Mover la variable (asignarla, pasarla a un parámetro `own`,
//!   devolverla, guardarla en un struct/enum) apaga la bandera; si la bandera
//!   ya estaba apagada (la variable era una vista prestada), se CLONA solo si el
//!   tipo lo permite. Los handles FFI son no clonables y el frontend impide
//!   transferir desde un préstamo. Así nunca hay doble liberación ni uso tras liberar.
//! - Al salir de un ámbito (fin de bloque, `return`, `break`, `continue`, o el
//!   `?` que retorna) se liberan, en orden inverso, las variables cuya bandera
//!   siga encendida.
//! - Los temporales que solo se leen (`print(a + b)`) se liberan justo después
//!   de usarse, dentro de la misma expresión.
//!
//! Limitaciones de memoria conocidas: si un `?` retorna dentro de una expresión
//! que tiene temporales intermedios vivos, esos temporales se filtran en ese
//! camino de error (no hay uso tras liberar, solo una fuga acotada).
//!
//! El C generado usa expresiones de sentencia (`({ ... })`): requiere GCC o
//! Clang.

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::ast::*;

const RUNTIME: &str = include_str!("runtime.h");
const RUNTIME_LIST_I64: &str = include_str!("runtime_list_i64.h");
const RUNTIME_OWNED_LIST_I64: &str = include_str!("runtime_owned_list_i64.h");
const RUNTIME_LIST_OWNED_STR: &str = include_str!("runtime_list_owned_str.h");
const RUNTIME_OWNED_LIST_OWNED_STR: &str = include_str!("runtime_owned_list_owned_str.h");
const MAP_TEMPLATE: &str = include_str!("map_template.h");

#[derive(Debug, Clone, PartialEq)]
pub struct CodegenError {
    pub func: String,
    pub msg: String,
}

impl fmt::Display for CodegenError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "error del backend C en `{}`: {}", self.func, self.msg)
    }
}

impl std::error::Error for CodegenError {}

type R<T> = Result<T, CodegenError>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Ty {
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

type PatternBindings = Vec<(String, String, Ty)>;
type PatternResult = (Vec<String>, PatternBindings);

#[derive(Clone, Debug)]
struct FnDef {
    c_name: String,
    /// Incluye `self` como primer parámetro si lo hay.
    params: Vec<(String, Mode, Ty)>,
    ret: Ty,
    has_self: bool,
    /// Indica que la llamada cruza la frontera ABI hacia una biblioteca C.
    is_external: bool,
}

/// Procedencia de un valor, para decidir quién lo libera.
#[derive(Clone, Debug, PartialEq)]
enum K {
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
struct Val {
    c: String,
    ty: Ty,
    k: K,
}

#[derive(Clone, Debug)]
enum Flag {
    /// El tipo no tiene memoria propia.
    None,
    /// La variable es una vista prestada: nunca libera, mover = clonar.
    Borrowed,
    /// La variable es dueña mientras la bandera C indicada esté en true.
    Owned(String),
}

#[derive(Clone)]
struct Local {
    c: String,
    ty: Ty,
    is_ptr: bool,
    flag: Flag,
}

#[derive(Default)]
struct Scope {
    locals: Vec<(String, Local)>,
}

/// Generador AST histórico conservado exclusivamente para pruebas de regresión.
/// La compilación de producción debe usar `generate_verified_with_resources`.
#[cfg(test)]
pub fn generate(program: &Program) -> Result<String, Vec<CodegenError>> {
    let mut g = Gen::new();
    g.run(program);
    if g.errors.is_empty() {
        Ok(g.finish())
    } else {
        Err(g.errors)
    }
}

/// AST-free C backend entry point. It accepts only verified target-independent IR
/// and concrete Drop plans; it never receives or reconstructs the source AST.
///
/// During the backend migration this entry point deliberately accepts only the
/// scalar Copy subset already represented completely in low-level SSA. Owned
/// values, FFI layouts and containers fail closed until their operations and
/// type declarations are represented in the common IR as well.
#[cfg(test)]
pub fn generate_verified_ir(
    module: &crate::verified_ir::Module,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<CodegenError>> {
    let frontend = module.frontend.as_ref().ok_or_else(|| {
        vec![CodegenError {
            func: "<módulo>".into(),
            msg: "backend C requiere IR frontend verificada".into(),
        }]
    })?;
    crate::verified_ir::verify(module).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| CodegenError {
                func: error.function,
                msg: format!("IR no verificada: {}", error.message),
            })
            .collect::<Vec<_>>()
    })?;

    let layouts = crate::drop_glue::verify_type_layouts(&frontend.layouts).map_err(|errors| {
        errors
            .into_iter()
            .map(|message| CodegenError {
                func: "<layouts>".into(),
                msg: message,
            })
            .collect::<Vec<_>>()
    })?;
    for (root, plan) in plans {
        if plan.root != *root || !plan.is_fully_executable() {
            return Err(vec![CodegenError {
                func: "<Drop>".into(),
                msg: format!("DropGluePlan inválido o diferido para {:?}", root),
            }]);
        }
        if crate::drop_glue::layout_contains_rust_native_abi(&layouts, root) {
            return Err(vec![CodegenError {
                func: "<FFI Rust>".into(),
                msg: format!("el plan {:?} requiere Drop Rust nativo", root),
            }]);
        }
    }

    if !plans.is_empty()
        || !frontend.declarations.is_empty()
        || !frontend.borrow_contracts.is_empty()
    {
        return Err(vec![CodegenError {
            func: "<módulo>".into(),
            msg: "el backend C AST-free todavía no admite propietarios, FFI, layouts ni contratos de préstamo; se rechaza en lugar de recurrir al AST".into(),
        }]);
    }

    let low_level = crate::verified_ir::lower_scalar_frontend(module).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| CodegenError {
                func: error.function,
                msg: format!("lowering SSA: {}", error.message),
            })
            .collect::<Vec<_>>()
    })?;
    generate_low_level_verified(&low_level)
}

/// Test-only compatibility entry point. Production C generation consumes the
/// canonical verified Resource SSA; it never reconstructs ownership from AST.
#[cfg(test)]
pub fn generate_verified(
    module: &crate::verified_ir::Module,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<CodegenError>> {
    let frontend = module.frontend.as_ref().ok_or_else(|| {
        vec![CodegenError {
            func: "<módulo>".into(),
            msg: "backend C requiere la IR frontend verificada".into(),
        }]
    })?;
    let resources = crate::resource_ir::lower_and_verify(frontend).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| CodegenError {
                func: error.function,
                msg: format!("Resource SSA inválida: {}", error.message),
            })
            .collect::<Vec<_>>()
    })?;
    generate_verified_with_resources(module, &resources, plans)
}

/// C consumes the same canonical Resource SSA and OwnerIds verified by the frontend.
#[cfg(test)]
pub fn generate_verified_with_resources(
    module: &crate::verified_ir::Module,
    resources: &crate::resource_ir::ResourceSsaModule,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<CodegenError>> {
    generate_with_resources(module, resources, plans)
}

#[cfg(test)]
fn generate_with_resources(
    module: &crate::verified_ir::Module,
    resources: &crate::resource_ir::ResourceSsaModule,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<CodegenError>> {
    if let Err(errors) = crate::verified_ir::verify_with_resources(module, resources) {
        return Err(errors
            .into_iter()
            .map(|error| CodegenError {
                func: error.function,
                msg: format!("IR/OwnerId no verificada: {}", error.message),
            })
            .collect());
    }

    emit_resource_module(resources, plans, module.resource_low_level.as_ref())
}

/// Emit production C from the already verified Resource bundle. This function
/// deliberately has no frontend or source-module input: all decisions must be
/// derivable from Resource SSA, its module metadata, and the verified Drop
/// plans attached to the canonical backend bundle.
fn emit_resource_module(
    resources: &crate::resource_ir::ResourceSsaModule,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
    prelowered: Option<&crate::verified_ir::ResourceLowLevelModule>,
) -> Result<String, Vec<CodegenError>> {
    use crate::resource_ir::ResourceTypeLayoutKind;

    let frontend_layouts = resources
        .metadata
        .layouts
        .iter()
        .map(|layout| crate::verified_ir::FrontendTypeLayout {
            name: layout.name.clone(),
            generic_params: layout.generic_params.clone(),
            derives_copy: layout.derives_copy,
            kind: match &layout.kind {
                ResourceTypeLayoutKind::Struct { fields } => {
                    crate::verified_ir::FrontendTypeLayoutKind::Struct {
                        fields: fields.clone(),
                    }
                }
                ResourceTypeLayoutKind::Enum { variants } => {
                    crate::verified_ir::FrontendTypeLayoutKind::Enum {
                        variants: variants.clone(),
                    }
                }
                ResourceTypeLayoutKind::Opaque { destructor } => {
                    crate::verified_ir::FrontendTypeLayoutKind::Opaque {
                        destructor: destructor.clone(),
                    }
                }
            },
        })
        .collect::<Vec<_>>();

    let verified_layouts =
        crate::drop_glue::verify_type_layouts(&frontend_layouts).map_err(|errors| {
            errors
                .into_iter()
                .map(|message| CodegenError {
                    func: "<layouts>".into(),
                    msg: message,
                })
                .collect::<Vec<_>>()
        })?;

    // String allocations are part of the verified resource contract. Do not
    // let the C resource route silently fall back to AST-only ownership when
    // Resource SSA contains an allocated String without its canonical Drop
    // glue. The runtime representation is lg_str and its verified destructor
    // is lg_drop_str (emitted from the concrete LayoutType::String plan).
    let has_string_allocations = resources.functions.iter().any(|function| {
        function.blocks.iter().any(|block| {
            block.instructions.iter().any(|instruction| {
                matches!(
                    instruction,
                    crate::resource_ir::ResourceInstruction::AllocateString { .. }
                )
            })
        })
    });
    let has_string_resources = has_string_allocations
        || resources.functions.iter().any(|function| {
            function.owner_model.return_type == crate::verified_ir::Type::String
                || function
                    .locals
                    .iter()
                    .any(|(_, ty, _)| *ty == crate::verified_ir::Type::String)
        });
    if has_string_resources {
        let string_root = crate::verified_ir::LayoutType::String;
        if !plans.contains_key(&string_root) {
            return Err(vec![CodegenError {
                func: "<String>".into(),
                msg: "Resource SSA contiene AllocateString, pero falta el DropGluePlan verificado para LayoutType::String".into(),
            }]);
        }
        for function in &resources.functions {
            for block in &function.blocks {
                for instruction in &block.instructions {
                    if let crate::resource_ir::ResourceInstruction::AllocateString {
                        owner,
                        bytes,
                        byte_len,
                        capacity,
                        ..
                    } = instruction
                    {
                        if bytes.len() != *byte_len as usize
                            || *capacity < *byte_len
                            || std::str::from_utf8(bytes).is_err()
                        {
                            return Err(vec![CodegenError {
                                func: function.name.clone(),
                                msg: format!("AllocateString con payload UTF-8/longitud/capacidad inconsistente para OwnerId {:?}", owner),
                            }]);
                        }
                    }
                }
            }
        }
    }

    for function in &resources.functions {
        for block in &function.blocks {
            for instruction in &block.instructions {
                if let crate::resource_ir::ResourceInstruction::DropOwner { ty, .. } = instruction {
                    if !ty.is_resource() {
                        continue;
                    }
                    let root =
                        crate::drop_glue::layout_type_from_ir_type(ty).map_err(|message| {
                            vec![CodegenError {
                                func: function.name.clone(),
                                msg: message,
                            }]
                        })?;
                    let requires_drop =
                        crate::drop_glue::DropGluePlan::build(&verified_layouts, root.clone())
                            .map_err(|errors| {
                                errors
                                    .into_iter()
                                    .map(|message| CodegenError {
                                        func: function.name.clone(),
                                        msg: message,
                                    })
                                    .collect::<Vec<_>>()
                            })?
                            .is_some();
                    if requires_drop && !plans.contains_key(&root) {
                        return Err(vec![CodegenError {
                            func: function.name.clone(),
                            msg: format!("falta DropGluePlan concreto para {:?}", root),
                        }]);
                    }
                }
            }
        }
    }

    for root in plans.keys() {
        if crate::drop_glue::layout_contains_rust_native_abi(&verified_layouts, root) {
            return Err(vec![CodegenError {
                func: "<FFI Rust>".into(),
                msg: format!(
                    "el plan {:?} requiere Drop Rust nativo; debe emitirlo rustc, no el backend C",
                    root
                ),
            }]);
        }
    }
    // No existe una segunda ruta semántica basada en AST. Todo módulo que no
    // pertenezca al backend escalar low-level anterior debe ser emitido por
    // Resource SSA. Si falta lowering para cualquier operación, se rechaza
    // antes de producir C: nunca se reconstruyen moves, OwnerId ni Drop desde
    // el árbol sintáctico.
    if let Some(reason) = crate::resource_c_codegen::support_error(resources) {
        return Err(vec![CodegenError {
            func: "<Resource SSA C>".into(),
            msg: format!(
                "{}; sin fallback al AST (no existe fallback al AST)",
                reason
            ),
        }]);
    }

    let lowered_for_emission;
    let low_level = if let Some(low_level) = prelowered {
        low_level
    } else {
        // Test-only compatibility APIs may pass a verified Resource SSA
        // directly. Production always receives the prebound bundle above.
        lowered_for_emission = crate::resource_ir::lower_to_low_level(resources);
        &lowered_for_emission
    };
    let body = crate::resource_c_codegen::generate_bound(low_level).map_err(|error| {
        vec![CodegenError {
            func: error.function,
            msg: error.message,
        }]
    })?;
    let has_option_i64 = resources.functions.iter().any(|function| {
        let is_option_i64 = |ty: &crate::verified_ir::Type| {
            matches!(ty, crate::verified_ir::Type::Vega { head, args, .. } if head == "Option" && args.as_slice() == [crate::verified_ir::Type::I64])
        };
        function.values.iter().any(|value| is_option_i64(&value.ty))
            || function.locals.iter().any(|(_, ty, _)| is_option_i64(ty))
            || is_option_i64(&function.return_type)
    });
    let has_list_i64 = has_option_i64
        || resources.functions.iter().any(|function| {
            matches!(
                &function.owner_model.return_type,
                crate::verified_ir::Type::Vega { head, args, .. }
                    if head == "List" && args.as_slice() == [crate::verified_ir::Type::I64]
            ) || function.locals.iter().any(|(_, ty, _)| {
                matches!(
                    ty,
                    crate::verified_ir::Type::Vega { head, args, .. }
                        if head == "List" && args.as_slice() == [crate::verified_ir::Type::I64]
                )
            }) || function.blocks.iter().any(|block| {
                block.instructions.iter().any(|instruction| {
                    matches!(
                        instruction,
                        crate::resource_ir::ResourceInstruction::Allocate {
                            kind: crate::resource_ir::ContainerKind::List,
                            ..
                        } | crate::resource_ir::ResourceInstruction::ListClone { .. }
                            | crate::resource_ir::ResourceInstruction::ListInsert { .. }
                            | crate::resource_ir::ResourceInstruction::ListMutate { .. }
                            | crate::resource_ir::ResourceInstruction::Allocate {
                                kind: crate::resource_ir::ContainerKind::Map,
                                ..
                            }
                            | crate::resource_ir::ResourceInstruction::MapInsert { .. }
                            | crate::resource_ir::ResourceInstruction::MapRead { .. }
                            | crate::resource_ir::ResourceInstruction::MapMutate { .. }
                    )
                })
            })
        });
    fn needs_owned_string_list(ty: &crate::verified_ir::Type) -> bool {
        use crate::verified_ir::Type;
        match ty {
            Type::Vega { head, args, .. } => {
                (head == "List" && args.as_slice() == [Type::String])
                    || (head == "Map"
                        && args
                            .iter()
                            .take(2)
                            .any(|argument| *argument == Type::String))
                    || args.iter().any(needs_owned_string_list)
            }
            _ => false,
        }
    }
    let has_list_owned_str = resources.functions.iter().any(|function| {
        function
            .values
            .iter()
            .any(|value| needs_owned_string_list(&value.ty))
            || function
                .locals
                .iter()
                .any(|(_, ty, _)| needs_owned_string_list(ty))
            || needs_owned_string_list(&function.return_type)
    });
    let mut generated = String::new();
    if has_list_i64 {
        generated.push_str(RUNTIME);
        generated.push('\n');
        generated.push_str(RUNTIME_LIST_I64);
        generated.push('\n');
        generated.push_str(RUNTIME_OWNED_LIST_I64);
    } else {
        generated.push_str(RUNTIME);
    }
    if has_list_owned_str {
        generated.push('\n');
        generated.push_str(RUNTIME_LIST_OWNED_STR);
        generated.push('\n');
        generated.push_str(RUNTIME_OWNED_LIST_OWNED_STR);
    }
    generated.push_str("\n/* C generado directamente desde Resource SSA verificada. */\n");
    generated.push_str(&body);
    let external_c_records = resources
        .metadata
        .layouts
        .iter()
        .filter(|layout| {
            layout.name.contains('.')
                && matches!(
                    layout.kind,
                    crate::resource_ir::ResourceTypeLayoutKind::Struct { .. }
                )
        })
        .filter_map(|layout| {
            c_drop_symbol_for_layout(&crate::verified_ir::LayoutType::Named {
                name: layout.name.clone(),
                args: Vec::new(),
            })
        })
        .collect::<std::collections::BTreeSet<_>>();
    let mut generated = apply_verified_drop_plans(generated, plans, &external_c_records)?;
    generated.push_str(&owner_identity_manifest(resources));
    Ok(generated)
}

/// Production entry point for the canonical frontend/SSA/Resource SSA/layout/
/// Drop bundle. It prevents the CLI from pairing independently derived
/// resources or Drop plans with a different frontend module.
pub fn generate_from_verified_backend(
    backend: &crate::verified_backend::VerifiedBackendModule,
) -> Result<String, Vec<CodegenError>> {
    if let Some(scalar_ssa) = backend.scalar_ssa() {
        return generate_low_level_verified(scalar_ssa);
    }
    emit_resource_module(
        backend.resources(),
        backend.drop_plans(),
        Some(backend.resource_low_level()),
    )
}

fn owner_identity_manifest(resources: &crate::resource_ir::ResourceSsaModule) -> String {
    let entries: Vec<_> = resources
        .functions
        .iter()
        .flat_map(|function| {
            function
                .owner_model
                .definitions
                .iter()
                .map(move |definition| {
                    let kind = match definition.id.kind {
                        crate::owner_model::OwnerIdentityKind::Parameter => 0,
                        crate::owner_model::OwnerIdentityKind::SsaValue => 1,
                        crate::owner_model::OwnerIdentityKind::Projection => 2,
                        crate::owner_model::OwnerIdentityKind::Phi => 3,
                        crate::owner_model::OwnerIdentityKind::LocalStorage => 4,
                    };
                    (definition.id.function, definition.id.index, kind)
                })
        })
        .collect();
    if entries.is_empty() {
        return String::new();
    }
    let mut output = String::from(
        "\n/* Canonical verified Vega OwnerId manifest; generated from Resource SSA. */\nstruct vega_owner_identity { unsigned int function; unsigned int index; unsigned int kind; };\nconst struct vega_owner_identity vega_owner_identity_manifest[] = {\n"
    );
    for (function, index, kind) in entries {
        output.push_str(&format!("    {{{function}u, {index}u, {kind}u}},\n"));
    }
    output.push_str("};\n");
    output
}

/// C emitter for the common low-level scalar SSA module. This path is
/// intentionally independent of the source AST and shares its instruction
/// and terminator semantics with the x86-64 ASM backend.
fn generate_low_level_verified(
    module: &crate::verified_ir::Module,
) -> Result<String, Vec<CodegenError>> {
    use crate::verified_ir::{BinaryOp, InstructionKind as Inst, Terminator as Term, Type};

    crate::verified_ir::verify(module).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| CodegenError {
                func: error.function,
                msg: format!("IR low-level no verificada: {}", error.message),
            })
            .collect::<Vec<_>>()
    })?;

    if module.functions.is_empty() {
        return Err(vec![CodegenError {
            func: "<módulo>".into(),
            msg: "el módulo SSA no contiene funciones".into(),
        }]);
    }

    let mut symbols = HashMap::new();
    let mut used_symbols = HashSet::new();
    for function in &module.functions {
        let symbol = if function.name == "main" {
            "main".to_string()
        } else {
            format!("vega_{}", c_ident(&function.name))
        };
        if !used_symbols.insert(symbol.clone())
            || symbols
                .insert(function.name.clone(), symbol.clone())
                .is_some()
        {
            return Err(vec![CodegenError {
                func: function.name.clone(),
                msg: format!("colisión de símbolo C '{}'", symbol),
            }]);
        }
        if function
            .params
            .iter()
            .any(|parameter| parameter.mode != crate::verified_ir::ParamMode::Read)
            || function.params.len() > 6
        {
            return Err(vec![CodegenError {
                func: function.name.clone(),
                msg: "el subset C SSA requiere parámetros read y máximo seis argumentos".into(),
            }]);
        }
        if !matches!(function.return_type, Type::Unit | Type::I64 | Type::Bool)
            || function
                .locals
                .iter()
                .any(|local| !matches!(local.ty, Type::I64 | Type::Bool))
        {
            return Err(vec![CodegenError {
                func: function.name.clone(),
                msg: "el subset C SSA solo representa Unit, Int y Bool".into(),
            }]);
        }
    }
    let Some(main) = module
        .functions
        .iter()
        .find(|function| function.name == "main")
    else {
        return Err(vec![CodegenError {
            func: "<módulo>".into(),
            msg: "el backend C SSA requiere fn main()".into(),
        }]);
    };
    if !main.params.is_empty() || !matches!(main.return_type, Type::Unit | Type::I64) {
        return Err(vec![CodegenError {
            func: "main".into(),
            msg: "main debe recibir cero parámetros y retornar Unit o Int".into(),
        }]);
    }

    let mut output = String::from(
        "#include <stdint.h>\n#include <stdbool.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <limits.h>\n\n"
    );
    output.push_str("static void vega_scalar_overflow(void) { fputs(\"panic: integer overflow\\n\", stderr); exit(101); }\n\n");

    // Forward declarations allow direct calls regardless of definition order.
    for function in &module.functions {
        let return_type = c_scalar_type(&function.return_type).ok_or_else(|| {
            vec![CodegenError {
                func: function.name.clone(),
                msg: format!(
                    "retorno SSA {:?} no tiene tipo C escalar",
                    function.return_type
                ),
            }]
        })?;
        let params = if function.params.is_empty() {
            "void".to_string()
        } else {
            function
                .params
                .iter()
                .enumerate()
                .map(|(index, parameter)| {
                    let ty = &function.locals[parameter.local.0 as usize].ty;
                    format!("{} arg_{}", c_scalar_type(ty).unwrap_or("void"), index)
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let symbol = &symbols[&function.name];
        output.push_str(&format!(
            "{} {}({});\n",
            if function.name == "main" {
                "int"
            } else {
                return_type
            },
            symbol,
            params
        ));
    }
    output.push('\n');

    for function in &module.functions {
        let symbol = &symbols[&function.name];
        let local_types = function
            .locals
            .iter()
            .map(|local| local.ty.clone())
            .collect::<Vec<_>>();
        let value_types = function
            .blocks
            .iter()
            .flat_map(|block| block.instructions.iter())
            .filter_map(|instruction| instruction.result.as_ref())
            .map(|result| (result.id, result.ty.clone()))
            .collect::<std::collections::BTreeMap<_, _>>();

        let return_type = if function.name == "main" {
            "int"
        } else {
            c_scalar_type(&function.return_type).ok_or_else(|| {
                vec![CodegenError {
                    func: function.name.clone(),
                    msg: format!("retorno {:?} no tiene tipo C escalar", function.return_type),
                }]
            })?
        };
        let params = if function.params.is_empty() {
            "void".to_string()
        } else {
            function
                .params
                .iter()
                .enumerate()
                .map(|(index, parameter)| {
                    let ty = &function.locals[parameter.local.0 as usize].ty;
                    format!("{} arg_{}", c_scalar_type(ty).unwrap_or("void"), index)
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        output.push_str(&format!("{return_type} {symbol}({params}) {{\n"));

        for (index, local) in function.locals.iter().enumerate() {
            let ty = c_scalar_type(&local.ty).ok_or_else(|| {
                vec![CodegenError {
                    func: function.name.clone(),
                    msg: format!("local '{}' sin representación C escalar", local.name),
                }]
            })?;
            output.push_str(&format!("    {ty} local_{index} = 0;\n"));
        }
        for (value, ty) in &value_types {
            let ty = c_scalar_type(ty).ok_or_else(|| {
                vec![CodegenError {
                    func: function.name.clone(),
                    msg: format!("ValueId {} sin representación C escalar", value.0),
                }]
            })?;
            output.push_str(&format!("    {ty} ssa_{} = 0;\n", value.0));
        }
        for (index, parameter) in function.params.iter().enumerate() {
            output.push_str(&format!(
                "    local_{} = arg_{};\n",
                parameter.local.0, index
            ));
        }
        output.push_str(&format!("    goto vega_block_{};\n", function.entry.0));

        for block in &function.blocks {
            output.push_str(&format!("vega_block_{}: ;\n", block.id.0));
            for instruction in &block.instructions {
                match &instruction.kind {
                    Inst::Const { value } => {
                        let result = instruction.result.as_ref().ok_or_else(|| {
                            vec![CodegenError {
                                func: function.name.clone(),
                                msg: "Const SSA sin resultado".into(),
                            }]
                        })?;
                        let expression = match value {
                            crate::verified_ir::Constant::I64(value) => format!("INT64_C({value})"),
                            crate::verified_ir::Constant::Bool(value) => value.to_string(),
                            crate::verified_ir::Constant::F64Bits(_) => {
                                return Err(vec![CodegenError {
                                    func: function.name.clone(),
                                    msg: "Float aún no está habilitado en el backend C SSA".into(),
                                }]);
                            }
                        };
                        output.push_str(&format!("    ssa_{} = {};\n", result.id.0, expression));
                    }
                    Inst::LoadCopy { local } => {
                        let result = instruction.result.as_ref().ok_or_else(|| {
                            vec![CodegenError {
                                func: function.name.clone(),
                                msg: "LoadCopy SSA sin resultado".into(),
                            }]
                        })?;
                        output.push_str(&format!("    ssa_{} = local_{};\n", result.id.0, local.0));
                    }
                    Inst::Store { local, value } => {
                        output.push_str(&format!("    local_{} = ssa_{};\n", local.0, value.0));
                    }
                    Inst::Unary {
                        op,
                        operand,
                        integer_overflow,
                    } => {
                        let result = instruction.result.as_ref().ok_or_else(|| {
                            vec![CodegenError {
                                func: function.name.clone(),
                                msg: "Unary SSA sin resultado".into(),
                            }]
                        })?;
                        match op {
                            crate::verified_ir::UnaryOp::Not => {
                                output.push_str(&format!(
                                    "    ssa_{} = !ssa_{};\n",
                                    result.id.0, operand.0
                                ));
                            }
                            crate::verified_ir::UnaryOp::Negate => {
                                if *integer_overflow
                                    != Some(crate::verified_ir::OverflowMode::Checked)
                                {
                                    return Err(vec![CodegenError {
                                        func: function.name.clone(),
                                        msg: "negación Int requiere overflow checked".into(),
                                    }]);
                                }
                                output.push_str(&format!(
                                    "    if (ssa_{} == INT64_MIN) vega_scalar_overflow();\n    ssa_{} = -ssa_{};\n",
                                    operand.0, result.id.0, operand.0
                                ));
                            }
                        }
                    }
                    Inst::Binary {
                        op,
                        left,
                        right,
                        semantics,
                    } => {
                        let result = instruction.result.as_ref().ok_or_else(|| {
                            vec![CodegenError {
                                func: function.name.clone(),
                                msg: "Binary SSA sin resultado".into(),
                            }]
                        })?;
                        match op {
                            BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply => {
                                if !matches!(
                                    semantics,
                                    crate::verified_ir::BinarySemantics::Integer {
                                        overflow: crate::verified_ir::OverflowMode::Checked
                                    }
                                ) {
                                    return Err(vec![CodegenError {
                                        func: function.name.clone(),
                                        msg: "aritmética Int requiere overflow checked".into(),
                                    }]);
                                }
                                let builtin = match op {
                                    BinaryOp::Add => "__builtin_add_overflow",
                                    BinaryOp::Subtract => "__builtin_sub_overflow",
                                    BinaryOp::Multiply => "__builtin_mul_overflow",
                                    _ => unreachable!(),
                                };
                                output.push_str(&format!(
                                    "    if ({builtin}(ssa_{}, ssa_{}, &ssa_{})) vega_scalar_overflow();\n",
                                    left.0, right.0, result.id.0
                                ));
                            }
                            BinaryOp::Equal => output.push_str(&format!(
                                "    ssa_{} = (ssa_{} == ssa_{});\n",
                                result.id.0, left.0, right.0
                            )),
                            BinaryOp::NotEqual => output.push_str(&format!(
                                "    ssa_{} = (ssa_{} != ssa_{});\n",
                                result.id.0, left.0, right.0
                            )),
                            BinaryOp::Less => output.push_str(&format!(
                                "    ssa_{} = (ssa_{} < ssa_{});\n",
                                result.id.0, left.0, right.0
                            )),
                            BinaryOp::LessEqual => output.push_str(&format!(
                                "    ssa_{} = (ssa_{} <= ssa_{});\n",
                                result.id.0, left.0, right.0
                            )),
                            BinaryOp::Greater => output.push_str(&format!(
                                "    ssa_{} = (ssa_{} > ssa_{});\n",
                                result.id.0, left.0, right.0
                            )),
                            BinaryOp::GreaterEqual => output.push_str(&format!(
                                "    ssa_{} = (ssa_{} >= ssa_{});\n",
                                result.id.0, left.0, right.0
                            )),
                            BinaryOp::And | BinaryOp::Or => {
                                return Err(vec![CodegenError {
                                    func: function.name.clone(),
                                    msg: "And/Or requieren short-circuit explícito en CFG".into(),
                                }]);
                            }
                        }
                    }
                    Inst::Call { callee, args } => {
                        let target = symbols.get(callee).ok_or_else(|| {
                            vec![CodegenError {
                                func: function.name.clone(),
                                msg: format!("llamada SSA a función no declarada '{callee}'"),
                            }]
                        })?;
                        let args = args
                            .iter()
                            .map(|value| format!("ssa_{}", value.0))
                            .collect::<Vec<_>>()
                            .join(", ");
                        if let Some(result) = &instruction.result {
                            output.push_str(&format!(
                                "    ssa_{} = {}({});\n",
                                result.id.0, target, args
                            ));
                        } else {
                            output.push_str(&format!("    {}({});\n", target, args));
                        }
                    }
                    Inst::Print { value } => match value_types.get(value) {
                        Some(Type::I64) => output.push_str(&format!(
                            "    printf(\"%lld\\n\", (long long)ssa_{});\n",
                            value.0
                        )),
                        Some(Type::Bool) => output.push_str(&format!(
                            "    puts(ssa_{} ? \"true\" : \"false\");\n",
                            value.0
                        )),
                        _ => {
                            return Err(vec![CodegenError {
                                func: function.name.clone(),
                                msg: format!("Print solo acepta Int/Bool; ValueId {}", value.0),
                            }])
                        }
                    },
                    Inst::MoveOut { .. }
                    | Inst::Borrow { .. }
                    | Inst::EndBorrow { .. }
                    | Inst::Drop { .. } => {
                        return Err(vec![CodegenError {
                            func: function.name.clone(),
                            msg: format!(
                                "instrucción de ownership {:?} fuera del subset C SSA",
                                instruction.kind
                            ),
                        }]);
                    }
                    _ => {
                        return Err(vec![CodegenError {
                            func: function.name.clone(),
                            msg: format!(
                                "instrucción {:?} fuera del subset escalar C",
                                instruction.kind
                            ),
                        }]);
                    }
                }
            }

            match &block.terminator {
                Term::Jump(target) => {
                    output.push_str(&format!("    goto vega_block_{};\n", target.0))
                }
                Term::Branch {
                    condition,
                    then_block,
                    else_block,
                } => output.push_str(&format!(
                    "    if (ssa_{}) goto vega_block_{}; else goto vega_block_{};\n",
                    condition.0, then_block.0, else_block.0
                )),
                Term::Return(value) => match (function.name.as_str(), value) {
                    ("main", Some(value)) => {
                        output.push_str(&format!("    return (int)ssa_{};\n", value.0))
                    }
                    ("main", None) => output.push_str("    return 0;\n"),
                    (_, Some(value)) => output.push_str(&format!("    return ssa_{};\n", value.0)),
                    (_, None) => output.push_str("    return;\n"),
                },
                Term::Unreachable => output.push_str("    abort();\n"),
            }
        }
        output.push_str("}\n\n");
        let _ = &local_types;
    }

    Ok(output)
}

fn c_scalar_type(ty: &crate::verified_ir::Type) -> Option<&'static str> {
    match ty {
        crate::verified_ir::Type::I64 => Some("int64_t"),
        crate::verified_ir::Type::Bool => Some("bool"),
        crate::verified_ir::Type::Unit => Some("void"),
        _ => None,
    }
}

fn c_drop_symbol_for_layout(ty: &crate::verified_ir::LayoutType) -> Option<String> {
    use crate::verified_ir::LayoutType;

    fn mangle(ty: &LayoutType) -> Option<String> {
        match ty {
            LayoutType::Unit => Some("Unit".into()),
            LayoutType::Bool => Some("Bool".into()),
            LayoutType::I8 => Some("I8".into()),
            LayoutType::I16 => Some("I16".into()),
            LayoutType::I32 => Some("I32".into()),
            LayoutType::I64 => Some("Int".into()),
            LayoutType::U8 => Some("U8".into()),
            LayoutType::U16 => Some("U16".into()),
            LayoutType::U32 => Some("U32".into()),
            LayoutType::U64 => Some("U64".into()),
            LayoutType::F32 => Some("F32".into()),
            LayoutType::F64 => Some("Float".into()),
            LayoutType::Char => Some("Char".into()),
            LayoutType::String => Some("Str".into()),
            LayoutType::Parameter(_) | LayoutType::View => None,
            LayoutType::Named { name, args } => {
                let base = match name.as_str() {
                    "String" => "Str".into(),
                    "Error" => "Error".into(),
                    "List" | "Option" | "Result" | "Map" => {
                        let suffixes = args.iter().map(mangle).collect::<Option<Vec<_>>>()?;
                        format!("{}_{}", name, suffixes.join("_"))
                    }
                    _ if args.is_empty() => c_ident(name),
                    _ => {
                        let suffixes = args.iter().map(mangle).collect::<Option<Vec<_>>>()?;
                        format!("{}_{}", c_ident(name), suffixes.join("_"))
                    }
                };
                Some(base)
            }
        }
    }

    match ty {
        LayoutType::String => Some("lg_drop_str".into()),
        LayoutType::Named { name, args } if name == "String" && args.is_empty() => {
            Some("lg_drop_str".into())
        }
        _ => Some(format!("lg_drop_{}", mangle(ty)?)),
    }
}

fn c_owned_drop_symbol_for_layout(ty: &crate::verified_ir::LayoutType) -> Option<String> {
    use crate::verified_ir::LayoutType;

    match ty {
        LayoutType::Named { name, args } if name == "List" && args.len() == 1 => {
            match args.first()? {
                LayoutType::I64 => Some("lg_owned_list_i64_drop".into()),
                LayoutType::String => Some("lg_drop_List_Str".into()),
                LayoutType::Named { name, args } if name == "String" && args.is_empty() => {
                    Some("lg_drop_List_Str".into())
                }
                _ => {
                    let raw = c_drop_symbol_for_layout(ty)?;
                    let suffix = raw.strip_prefix("lg_drop_List_")?;
                    Some(format!("lg_owned_list_{suffix}_drop"))
                }
            }
        }
        LayoutType::Named { name, .. } if name == "Map" => {
            let raw = c_drop_symbol_for_layout(ty)?;
            Some(format!("lg_owned_{}_drop", raw.strip_prefix("lg_drop_")?))
        }
        _ => c_drop_symbol_for_layout(ty),
    }
}

/// Builds the final C destructor bodies from verified DropGluePlan nodes.
/// The AST emitter still owns type declarations and ordinary operations, but it
/// no longer decides how an owned value is destroyed.
fn emit_verified_drop_body(
    ty: &crate::verified_ir::LayoutType,
    body: &crate::drop_glue::DropGlueBody,
    external_c_record: bool,
) -> Result<String, String> {
    use crate::drop_glue::DropGlueBody as Body;
    use crate::verified_ir::{DestructorContract, LayoutType};

    let child_drop = |child: &LayoutType| {
        let symbol = match child {
            LayoutType::String => Some("lg_owned_str_drop".into()),
            LayoutType::Named { name, args } if name == "String" && args.is_empty() => {
                Some("lg_owned_str_drop".into())
            }
            _ => c_owned_drop_symbol_for_layout(child),
        };
        symbol.ok_or_else(|| format!("no hay símbolo C para el Drop hijo {child:?}"))
    };
    let child_needs_drop = |child: &LayoutType| {
        !matches!(
            child,
            LayoutType::Unit
                | LayoutType::Bool
                | LayoutType::I8
                | LayoutType::I16
                | LayoutType::I32
                | LayoutType::I64
                | LayoutType::U8
                | LayoutType::U16
                | LayoutType::U32
                | LayoutType::U64
                | LayoutType::F32
                | LayoutType::F64
                | LayoutType::Char
        )
    };
    let mut out = String::from("    (void)v;\n");
    match body {
        Body::String => out.push_str("    lg_drop_str(v);\n"),
        Body::Error => out.push_str("    lg_drop_str(&v->msg);\n"),
        Body::External(DestructorContract::C { symbol }) => {
            out.push_str(&format!(
                "    lg_runtime_drop_external(&v->ptr, {symbol});\n"
            ));
        }
        Body::External(DestructorContract::RustNative { type_path }) => {
            return Err(format!(
                "el backend C no puede ejecutar Drop Rust nativo para '{type_path}'"
            ));
        }
        Body::BuiltinHandle { name } => {
            if name != "Listener" && name != "Conn" {
                return Err(format!("handle builtin sin adaptador C: '{name}'"));
            }
            out.push_str(&format!("    lg_drop_{name}(v);\n"));
        }
        Body::Struct { fields } => {
            for field in fields {
                if field.ty == LayoutType::String && external_c_record {
                    out.push_str(&format!(
                        "    lg_drop_str(&v->f_{});\n",
                        c_ident(&field.name)
                    ));
                } else if field.ty == LayoutType::String {
                    out.push_str(&format!(
                        "    lg_owned_str_drop(&v->f_{});\n",
                        c_ident(&field.name)
                    ));
                } else {
                    if child_needs_drop(&field.ty) {
                        let drop = child_drop(&field.ty)?;
                        out.push_str(&format!("    {drop}(&v->f_{});\n", c_ident(&field.name)));
                    }
                }
            }
        }
        Body::Enum { variants } => {
            let tag_base = c_drop_symbol_for_layout(ty)
                .and_then(|symbol| symbol.strip_prefix("lg_drop_").map(str::to_owned))
                .ok_or_else(|| format!("no se puede derivar el tag C de {ty:?}"))?;
            out.push_str("    switch (v->tag) {\n");
            for variant in variants {
                out.push_str(&format!(
                    "    case lg_{tag_base}_T_{}:\n",
                    c_ident(&variant.name)
                ));
                for (index, field_ty) in &variant.fields {
                    if *field_ty == LayoutType::String {
                        out.push_str(&format!(
                            "        lg_owned_str_drop(&v->as.{}.f{});\n",
                            c_ident(&variant.name),
                            index
                        ));
                    } else {
                        if child_needs_drop(field_ty) {
                            let drop = child_drop(field_ty)?;
                            out.push_str(&format!(
                                "        {drop}(&v->as.{}.f{});\n",
                                c_ident(&variant.name),
                                index
                            ));
                        }
                    }
                }
                out.push_str("        break;\n");
            }
            out.push_str("    default: break;\n    }\n    v->tag = -1;\n");
        }
        Body::Option { payload } => {
            if let Some(payload) = payload {
                let drop = child_drop(payload)?;
                out.push_str(&format!(
                    "    if (v->is_some) {{ {drop}(&v->value); v->is_some = false; }}\n"
                ));
            }
        }
        Body::Result { ok, error } => {
            out.push_str("    if (v->ok) {\n");
            if let Some(ok) = ok {
                out.push_str(&format!("        {}(&v->as.ok_v);\n", child_drop(ok)?));
            }
            out.push_str("    } else {\n");
            if let Some(error) = error {
                out.push_str(&format!("        {}(&v->as.err_v);\n", child_drop(error)?));
            }
            out.push_str("    }\n    v->ok = false;\n");
        }
        Body::List { element } => {
            out.push_str("    for (int64_t i = v->len; i-- > 0;) {\n");
            out.push_str("        lg_runtime_retire_id(&v->ids[i]);\n");
            if let Some(element) = element {
                out.push_str(&format!("        {}(&v->ptr[i]);\n", child_drop(element)?));
            }
            out.push_str("    }\n");
            out.push_str("    lg_runtime_release_list_storage(v->ptr, v->ids);\n");
            out.push_str("    v->ptr = NULL; v->ids = NULL; v->len = 0; v->cap = 0;\n");
        }
        Body::Map { key, value } => {
            out.push_str("    for (int64_t i = v->n; i-- > 0;) {\n");
            out.push_str("        if (v->ents[i].live) {\n");
            out.push_str("            lg_runtime_retire_id(&v->ents[i].value_id);\n");
            if let Some(value) = value {
                out.push_str(&format!(
                    "            {}(&v->ents[i].val);\n",
                    child_drop(value)?
                ));
            }
            out.push_str("            lg_runtime_retire_id(&v->ents[i].key_id);\n");
            if let Some(key) = key {
                out.push_str(&format!(
                    "            {}(&v->ents[i].key);\n",
                    child_drop(key)?
                ));
            }
            out.push_str("            v->ents[i].live = 0;\n        }\n    }\n");
            out.push_str("    lg_runtime_release_map_storage(v->ents, v->idx);\n");
            out.push_str("    v->ents = NULL; v->idx = NULL; v->n = 0; v->ecap = 0; v->icap = 0; v->len = 0;\n");
        }
        Body::DeferredAsyncFuture { .. } => {
            return Err("Drop de Future diferido hasta el lowering async".into());
        }
    }
    Ok(out)
}

/// Replaces one generated C function body while respecting strings and comments.
fn replace_c_function_body(source: &mut String, symbol: &str, body: &str) -> Result<bool, String> {
    let prefix = format!("static inline void {symbol}(");
    let mut search_from = 0;
    let (start, open) = loop {
        let Some(start) = source[search_from..]
            .find(&prefix)
            .map(|offset| search_from + offset)
        else {
            return Ok(false);
        };
        let signature = &source[start..];
        let opening_brace = signature.find('{');
        let semicolon = signature.find(';');
        match (opening_brace, semicolon) {
            (Some(open), Some(end)) if end < open => search_from = start + end + 1,
            (Some(open), _) => break (start, start + open),
            (None, Some(end)) => search_from = start + end + 1,
            (None, None) => {
                return Err(format!("firma C sin cuerpo para '{symbol}'"));
            }
        }
    };
    let bytes = source.as_bytes();
    let mut depth = 0usize;
    let mut index = open;
    let mut state = 0u8; // normal, string, char, line comment, block comment
    let mut escaped = false;
    let mut close = None;
    while index < bytes.len() {
        let byte = bytes[index];
        let next = bytes.get(index + 1).copied();
        match state {
            0 => match (byte, next) {
                (b'"', _) => state = 1,
                (b'\'', _) => state = 2,
                (b'/', Some(b'/')) => {
                    state = 3;
                    index += 1;
                }
                (b'/', Some(b'*')) => {
                    state = 4;
                    index += 1;
                }
                (b'{', _) => depth += 1,
                (b'}', _) => {
                    depth = depth
                        .checked_sub(1)
                        .ok_or_else(|| format!("llaves C desbalanceadas en '{symbol}'"))?;
                    if depth == 0 {
                        close = Some(index);
                        break;
                    }
                }
                _ => {}
            },
            1 | 2 => {
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if (state == 1 && byte == b'"') || (state == 2 && byte == b'\'') {
                    state = 0;
                }
            }
            3 => {
                if byte == b'\n' {
                    state = 0;
                }
            }
            4 => {
                if byte == b'*' && next == Some(b'/') {
                    state = 0;
                    index += 1;
                }
            }
            _ => unreachable!(),
        }
        index += 1;
    }
    let close = close.ok_or_else(|| format!("cuerpo C sin cerrar para '{symbol}'"))?;
    let parameter_name = &source[start..open];
    let normalized_body = if parameter_name.contains("*value") {
        body.replace("v->", "value->")
            .replace("(void)v;", "(void)value;")
            .replace("(v)", "(value)")
    } else {
        body.to_string()
    };
    source.replace_range(open..=close, &format!("{{\n{normalized_body}}}"));
    Ok(true)
}

/// Makes every emitted destructor consume its verified recursive plan.
fn apply_verified_drop_plans(
    mut generated: String,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
    external_c_records: &std::collections::BTreeSet<String>,
) -> Result<String, Vec<CodegenError>> {
    use crate::verified_ir::LayoutType;
    for (root, plan) in plans {
        if plan.root != *root {
            return Err(vec![CodegenError {
                func: "<Drop>".into(),
                msg: format!(
                    "la clave {:?} no coincide con la raíz {:?}",
                    root, plan.root
                ),
            }]);
        }
        if !plan.is_fully_executable() {
            return Err(vec![CodegenError {
                func: "<Drop>".into(),
                msg: format!("el plan {:?} contiene destrucción diferida", root),
            }]);
        }
        for (ty, body) in &plan.functions {
            let symbol = c_drop_symbol_for_layout(ty).ok_or_else(|| {
                vec![CodegenError {
                    func: "<Drop>".into(),
                    msg: format!("no existe símbolo C para el nodo de Drop {:?}", ty),
                }]
            })?;
            // String, Error and standard handles are implemented by runtime.h.
            let runtime_owned = match ty {
                LayoutType::String => true,
                LayoutType::Named { name, args } => {
                    (args.is_empty()
                        && (name == "String"
                            || name == "Error"
                            || name == "Listener"
                            || name == "Conn"))
                        || (name == "List" && args.as_slice() == [LayoutType::I64])
                        || (name == "List" && args.as_slice() == [LayoutType::String])
                        || name == "Option"
                }
                _ => false,
            };
            // These destructors are authoritative runtime primitives. Never
            // replace them with wrappers that would recursively call themselves.
            if runtime_owned {
                continue;
            }
            let body = emit_verified_drop_body(ty, body, external_c_records.contains(&symbol))
                .map_err(|message| {
                    vec![CodegenError {
                        func: "<Drop>".into(),
                        msg: message,
                    }]
                })?;
            match replace_c_function_body(&mut generated, &symbol, &body) {
                Ok(true) => {}
                Ok(false) if runtime_owned => {}
                Ok(false) => {
                    return Err(vec![CodegenError {
                        func: "<Drop>".into(),
                        msg: format!("el backend C no emitió '{symbol}' para el plan {:?}", root),
                    }])
                }
                Err(message) => {
                    return Err(vec![CodegenError {
                        func: "<Drop>".into(),
                        msg: message,
                    }])
                }
            }
        }
    }
    Ok(generated)
}

/// Emite una cabecera C autocontenida para los adaptadores nativos del ABI FFI.
/// Incluye los tipos exactos que el backend genera y solo las declaraciones
/// externas (no los prototipos estáticos de las funciones Vega).
pub fn generate_ffi_header(program: &Program) -> Result<String, Vec<CodegenError>> {
    let mut g = Gen::new();
    g.run(program);
    g.errors
        .retain(|e| !(e.func == "main" && e.msg == "no hay una función `main`"));
    if !g.errors.is_empty() {
        return Err(g.errors);
    }

    let mut header = String::new();
    header.push_str("/* Cabecera generada por Vega. No editar a mano. */\n");
    header.push_str("#ifndef VEGA_GENERATED_FFI_H\n#define VEGA_GENERATED_FFI_H\n#define VEGA_FFI_ABI_VERSION 2\n");
    header.push_str(RUNTIME);
    header.push('\n');
    header.push_str(&g.type_defs);
    header.push_str("\n#ifdef __cplusplus\nextern \"C\" {\n#endif\n");
    header.push_str(&g.ffi_protos);
    header.push_str("#ifdef __cplusplus\n}\n#endif\n#endif /* VEGA_GENERATED_FFI_H */\n");
    Ok(header)
}

fn is_upper(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_uppercase())
}

fn describe(t: &TypeRef) -> String {
    if t.args.is_empty() {
        t.name.clone()
    } else {
        let parts: Vec<String> = t.args.iter().map(describe).collect();
        format!("{}[{}]", t.name, parts.join(", "))
    }
}

fn mangle(t: &Ty) -> String {
    match t {
        Ty::Int => "Int".to_string(),
        Ty::Float => "Float".to_string(),
        Ty::Bool => "Bool".to_string(),
        Ty::Str => "Str".to_string(),
        Ty::Unit => "Unit".to_string(),
        Ty::Error => "Error".to_string(),
        Ty::Struct(n) | Ty::Enum(n) => c_ident(n),
        Ty::Option(i) => format!("Option_{}", mangle(i)),
        Ty::List(i) => format!("List_{}", mangle(i)),
        Ty::Map(k, v) => format!("Map_{}_{}", mangle(k), mangle(v)),
        Ty::Handle(n) | Ty::ExternHandle(n) => c_ident(n),
        Ty::Result(a, b) => format!("Result_{}_{}", mangle(a), mangle(b)),
    }
}

/// Literal de texto C: `lg_lit("...", n)` con escapes en octal.
fn c_str(s: &str) -> String {
    let mut out = String::new();
    for &b in s.as_bytes() {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\t' => out.push_str("\\t"),
            b'\r' => out.push_str("\\r"),
            32..=126 if b != b'?' => out.push(b as char),
            _ => out.push_str(&format!("\\{:03o}", b)),
        }
    }
    format!("lg_lit(\"{}\", {})", out, s.len())
}

fn c_ident(s: &str) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if i == 0 && ch.is_ascii_digit() {
                out.push('_');
            }
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "_".to_string()
    } else {
        out
    }
}

fn c_type_name(n: &str) -> String {
    format!("lg_{}", c_ident(n))
}

fn ffi_symbol(module: &str, receiver: Option<&str>, name: &str) -> String {
    match receiver {
        Some(ty) => {
            let simple = ty.rsplit('.').next().unwrap_or(ty);
            format!(
                "vega_{}_{}_{}",
                c_ident(module),
                c_ident(simple),
                c_ident(name)
            )
        }
        None => format!("vega_{}_{}", c_ident(module), c_ident(name)),
    }
}

fn c_name_of(f: &FnDecl, owner: Option<&str>, suffix: Option<&str>) -> String {
    match (owner, suffix) {
        (None, _) => format!("lg_{}", f.name),
        (Some(o), Some(s)) => format!("lg_{}_{}_{}", o, f.name, s),
        (Some(o), None) => format!("lg_{}_{}", o, f.name),
    }
}

/// Sufijo de nombre para los `impl From[X] for Y` (evita choques entre varios).
fn from_suffix(i: &ImplDecl) -> Option<String> {
    if i.for_type.is_some() && i.target.name == "From" {
        i.target.args.first().map(|a| a.name.clone())
    } else {
        None
    }
}

struct Gen {
    struct_names: HashSet<String>,
    enum_names: HashSet<String>,
    structs: HashMap<String, Vec<(String, Ty)>>,
    enums: HashMap<String, Vec<(String, Vec<Ty>)>>,
    /// variante -> enums que la definen
    variants: HashMap<String, Vec<String>>,
    fns: HashMap<String, FnDef>,
    methods: HashMap<(String, String), Vec<FnDef>>,
    emitted: HashSet<String>,
    type_defs: String,
    protos: String,
    /// Declaraciones ABI públicas que se replican en la cabecera de adaptadores.
    ffi_protos: String,
    bodies: String,
    out: String,
    indent: usize,
    errors: Vec<CodegenError>,
    cur_fn: String,
    cur_ret: Ty,
    scopes: Vec<Scope>,
    loop_stack: Vec<usize>,
    tmp: usize,
    /// Genéricos del cuerpo que se está generando (T -> tipo concreto).
    cur_subst: HashMap<String, Ty>,
    struct_templates: HashMap<String, StructDecl>,
    enum_templates: HashMap<String, EnumDecl>,
    /// Instancia (`Par_Int`) -> (plantilla `Par`, argumentos).
    instances: HashMap<String, (String, Vec<Ty>)>,
    generic_fns: HashMap<String, FnDecl>,
    inst_fns: HashMap<String, FnDef>,
    /// Instancias de funciones genéricas pendientes de generar.
    pending: Vec<(FnDecl, FnDef, HashMap<String, Ty>)>,
    trait_decls: HashMap<String, Vec<FnDecl>>,
    /// Módulos de la librería estándar de confianza que el programa importó.
    std_modules: HashSet<String>,
    /// Módulos con un bloque extern y contratos ABI para C.
    external_modules: HashSet<String>,
    /// Tipos externos opacos: nombre completo (módulo.Tipo).
    external_handles: HashSet<String>,
    /// Tipos externos por valor con layout declarado.
    external_record_types: HashSet<String>,
    /// Funciones C externas no genéricas, indexadas por módulo y nombre Vega.
    external_fns: HashMap<(String, String), FnDef>,
    /// Firmas C externas genéricas pendientes de especializar.
    external_generic_fns: HashMap<(String, String), FnDecl>,
    /// Especializaciones genéricas externas ya declaradas.
    external_instances: HashMap<String, FnDef>,
}

impl Gen {
    fn new() -> Self {
        Gen {
            struct_names: HashSet::new(),
            enum_names: HashSet::new(),
            structs: HashMap::new(),
            enums: HashMap::new(),
            variants: HashMap::new(),
            fns: HashMap::new(),
            methods: HashMap::new(),
            emitted: HashSet::new(),
            type_defs: String::new(),
            protos: String::new(),
            ffi_protos: String::new(),
            bodies: String::new(),
            out: String::new(),
            indent: 0,
            errors: Vec::new(),
            cur_fn: String::new(),
            cur_ret: Ty::Unit,
            scopes: Vec::new(),
            loop_stack: Vec::new(),
            tmp: 0,
            cur_subst: HashMap::new(),
            struct_templates: HashMap::new(),
            enum_templates: HashMap::new(),
            instances: HashMap::new(),
            generic_fns: HashMap::new(),
            inst_fns: HashMap::new(),
            pending: Vec::new(),
            trait_decls: HashMap::new(),
            std_modules: HashSet::new(),
            external_modules: HashSet::new(),
            external_handles: HashSet::new(),
            external_record_types: HashSet::new(),
            external_fns: HashMap::new(),
            external_generic_fns: HashMap::new(),
            external_instances: HashMap::new(),
        }
    }

    fn err<T>(&self, msg: impl Into<String>) -> R<T> {
        Err(CodegenError {
            func: self.cur_fn.clone(),
            msg: msg.into(),
        })
    }

    fn report(&mut self, msg: String) {
        let e = CodegenError {
            func: self.cur_fn.clone(),
            msg,
        };
        if !self.errors.contains(&e) {
            self.errors.push(e);
        }
    }

    fn push_err(&mut self, e: CodegenError) {
        if !self.errors.contains(&e) {
            self.errors.push(e);
        }
    }

    // ---------- tipos ----------

    fn lower(&mut self, t: &TypeRef) -> R<Ty> {
        if t.args.is_empty() {
            if let Some(ty) = self.cur_subst.get(&t.name) {
                return Ok(ty.clone());
            }
        }
        match (t.name.as_str(), t.args.len()) {
            ("Int", 0) => Ok(Ty::Int),
            ("Float", 0) => Ok(Ty::Float),
            ("Bool", 0) => Ok(Ty::Bool),
            ("String", 0) | ("str", 0) => Ok(Ty::Str),
            ("Unit", 0) => Ok(Ty::Unit),
            ("Error", 0) => Ok(Ty::Error),
            ("Listener", 0) | ("Conn", 0) => Ok(Ty::Handle(t.name.clone())),
            ("Option", 1) => {
                let i = self.lower(&t.args[0])?;
                Ok(Ty::Option(Box::new(i)))
            }
            ("List", 1) => {
                let i = self.lower(&t.args[0])?;
                Ok(Ty::List(Box::new(i)))
            }
            ("Map", 2) => {
                let k = self.lower(&t.args[0])?;
                let v = self.lower(&t.args[1])?;
                if !matches!(k, Ty::Int | Ty::Str) {
                    return self.err("las claves de un Map deben ser Int o String por ahora");
                }
                Ok(Ty::Map(Box::new(k), Box::new(v)))
            }
            ("Result", 2) => {
                let a = self.lower(&t.args[0])?;
                let b = self.lower(&t.args[1])?;
                Ok(Ty::Result(Box::new(a), Box::new(b)))
            }
            (n, k) if k > 0 && self.struct_templates.contains_key(n) => {
                let mut args = Vec::new();
                for a in &t.args {
                    args.push(self.lower(a)?);
                }
                self.instantiate_struct(n, args)
            }
            (n, k) if k > 0 && self.enum_templates.contains_key(n) => {
                let mut args = Vec::new();
                for a in &t.args {
                    args.push(self.lower(a)?);
                }
                self.instantiate_enum(n, args)
            }
            (n, 0) if self.external_handles.contains(n) => Ok(Ty::ExternHandle(n.to_string())),
            (n, 0) if self.struct_names.contains(n) => Ok(Ty::Struct(n.to_string())),
            (n, 0) if self.enum_names.contains(n) => Ok(Ty::Enum(n.to_string())),
            _ => self.err(format!(
                "tipo no soportado todavía en el backend: `{}`",
                describe(t)
            )),
        }
    }

    /// ¿El tipo contiene memoria propia (texto o Error) que hay que liberar?
    fn droppable(&self, ty: &Ty) -> bool {
        self.droppable_in(ty, &mut HashSet::new())
    }

    fn droppable_in(&self, ty: &Ty, seen: &mut HashSet<String>) -> bool {
        match ty {
            Ty::Str | Ty::Error => true,
            Ty::Int | Ty::Float | Ty::Bool | Ty::Unit => false,
            Ty::Struct(n) => {
                if !seen.insert(n.clone()) {
                    return false;
                }
                match self.structs.get(n) {
                    Some(fs) => fs.iter().any(|(_, t)| self.droppable_in(t, seen)),
                    None => false,
                }
            }
            Ty::Enum(n) => {
                if !seen.insert(n.clone()) {
                    return false;
                }
                match self.enums.get(n) {
                    Some(vs) => vs
                        .iter()
                        .any(|(_, ts)| ts.iter().any(|t| self.droppable_in(t, seen))),
                    None => false,
                }
            }
            Ty::List(_) => true,
            Ty::Map(_, _) => true,
            Ty::Handle(_) | Ty::ExternHandle(_) => true,
            Ty::Option(t) => self.droppable_in(t, seen),
            Ty::Result(a, b) => self.droppable_in(a, seen) || self.droppable_in(b, seen),
        }
    }

    /// Un tipo es clonable solo si todos sus recursos lo son. Los handles
    /// externos y los handles de red no se duplican.
    fn cloneable(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Handle(_) | Ty::ExternHandle(_) => false,
            Ty::Struct(n) => self
                .structs
                .get(n)
                .is_some_and(|fs| fs.iter().all(|(_, t)| self.cloneable(t))),
            Ty::Enum(n) => self.enums.get(n).is_some_and(|vs| {
                vs.iter()
                    .all(|(_, ts)| ts.iter().all(|t| self.cloneable(t)))
            }),
            Ty::Option(t) | Ty::List(t) => self.cloneable(t),
            Ty::Map(k, v) => self.cloneable(k) && self.cloneable(v),
            Ty::Result(a, b) => self.cloneable(a) && self.cloneable(b),
            Ty::Int | Ty::Float | Ty::Bool | Ty::Str | Ty::Unit | Ty::Error => true,
        }
    }

    fn drop_name(&self, ty: &Ty) -> Option<String> {
        if !self.droppable(ty) {
            return None;
        }
        Some(match ty {
            Ty::Str => "lg_drop_str".to_string(),
            Ty::Error => "lg_drop_Error".to_string(),
            _ => format!("lg_drop_{}", mangle(ty)),
        })
    }

    fn clone_name(&self, ty: &Ty) -> Option<String> {
        if !self.droppable(ty) || !self.cloneable(ty) {
            return None;
        }
        Some(match ty {
            Ty::Str => "lg_clone_str".to_string(),
            Ty::Error => "lg_clone_Error".to_string(),
            _ => format!("lg_clone_{}", mangle(ty)),
        })
    }

    /// Nombre de la función de liberación, asegurando que el tipo esté emitido.
    fn glue_drop(&mut self, ty: &Ty) -> Option<String> {
        let n = self.drop_name(ty)?;
        self.cty(ty);
        Some(n)
    }

    fn glue_clone(&mut self, ty: &Ty) -> Option<String> {
        let n = self.clone_name(ty)?;
        self.cty(ty);
        Some(n)
    }

    /// Nombre C de un tipo; emite su definición (y las de sus dependencias).
    fn cty(&mut self, ty: &Ty) -> String {
        match ty {
            Ty::Int => "int64_t".to_string(),
            Ty::Float => "double".to_string(),
            Ty::Bool => "bool".to_string(),
            Ty::Str => "lg_str".to_string(),
            Ty::Unit => "lg_unit".to_string(),
            Ty::Error => "lg_Error".to_string(),
            Ty::Struct(n) => {
                self.ensure_struct(n);
                c_type_name(n)
            }
            Ty::Enum(n) => {
                self.ensure_enum(n);
                c_type_name(n)
            }
            Ty::Option(t) => {
                let name = format!("lg_{}", mangle(ty));
                if self.emitted.insert(name.clone()) {
                    let ct = self.cty(t);
                    self.type_defs.push_str(&format!(
                        "typedef struct {{ bool is_some; {} value; }} {};\n",
                        ct, name
                    ));
                    self.emit_glue(ty);
                }
                name
            }
            Ty::List(t) => {
                let name = format!("lg_{}", mangle(ty));
                if self.emitted.insert(name.clone()) {
                    let et = self.cty(t);
                    self.type_defs.push_str(&format!(
                        "typedef struct {{ {} *ptr; int64_t len; int64_t cap; uint64_t *ids; }} {};\n",
                        et, name
                    ));
                    self.emit_list_helpers(ty);
                }
                name
            }
            Ty::Handle(n) => format!("lg_{}", n),
            Ty::ExternHandle(n) => {
                self.ensure_extern_handle(n);
                c_type_name(n)
            }
            Ty::Map(k, v) => {
                let name = format!("lg_{}", mangle(ty));
                if self.emitted.insert(name.clone()) {
                    let kc = self.cty(k);
                    let vc = self.cty(v);
                    let oc = self.cty(&Ty::Option(v.clone()));
                    let lk = self.cty(&Ty::List(k.clone()));
                    let lv = self.cty(&Ty::List(v.clone()));
                    self.emit_map_helpers(ty, &name, &kc, &vc, &oc, &lk, &lv);
                }
                name
            }
            Ty::Result(t, e) => {
                let name = format!("lg_{}", mangle(ty));
                if self.emitted.insert(name.clone()) {
                    let tc = self.cty(t);
                    let ec = self.cty(e);
                    self.type_defs.push_str(&format!(
                        "typedef struct {{ bool ok; union {{ {} ok_v; {} err_v; }} as; }} {};\n",
                        tc, ec, name
                    ));
                    self.emit_glue(ty);
                }
                name
            }
        }
    }

    fn ensure_extern_handle(&mut self, n: &str) {
        let key = c_type_name(n);
        if !self.emitted.insert(key.clone()) {
            return;
        }
        self.type_defs.push_str(&format!(
            "typedef struct {} {{ void *ptr; }} {};\n",
            key, key
        ));
        self.emit_glue(&Ty::ExternHandle(n.to_string()));
        self.type_defs.push('\n');
    }

    fn ensure_struct(&mut self, n: &str) {
        let key = c_type_name(n);
        if !self.emitted.insert(key.clone()) {
            return;
        }
        let fields = self.structs.get(n).cloned().unwrap_or_default();
        let mut s = format!("typedef struct {} {{\n", key);
        for (fname, fty) in &fields {
            let ct = self.cty(fty);
            s.push_str(&format!("    {} f_{};\n", ct, fname));
        }
        if fields.is_empty() {
            s.push_str("    uint8_t empty_;\n");
        }
        s.push_str(&format!("}} {};\n", key));
        self.type_defs.push_str(&s);
        self.emit_glue(&Ty::Struct(n.to_string()));
        self.type_defs.push('\n');
    }

    fn ensure_enum(&mut self, n: &str) {
        let key = c_type_name(n);
        if !self.emitted.insert(key.clone()) {
            return;
        }
        let variants = self.enums.get(n).cloned().unwrap_or_default();
        let mut payload_c: Vec<Vec<String>> = Vec::new();
        for (_, tys) in &variants {
            let mut v = Vec::new();
            for t in tys {
                v.push(self.cty(t));
            }
            payload_c.push(v);
        }
        let tags: Vec<String> = variants
            .iter()
            .map(|(v, _)| format!("lg_{}_T_{}", n, v))
            .collect();
        let mut s = String::new();
        if !tags.is_empty() {
            s.push_str(&format!("enum {{ {} }};\n", tags.join(", ")));
        }
        s.push_str(&format!("typedef struct {} {{\n    int tag;\n", key));
        if variants.iter().any(|(_, t)| !t.is_empty()) {
            s.push_str("    union {\n");
            for ((vname, tys), cts) in variants.iter().zip(payload_c.iter()) {
                if tys.is_empty() {
                    continue;
                }
                s.push_str("        struct { ");
                for (i, ct) in cts.iter().enumerate() {
                    s.push_str(&format!("{} f{}; ", ct, i));
                }
                s.push_str(&format!("}} {};\n", vname));
            }
            s.push_str("    } as;\n");
        }
        s.push_str(&format!("}} {};\n", key));
        for ((vname, tys), cts) in variants.iter().zip(payload_c.iter()) {
            let params = if tys.is_empty() {
                "void".to_string()
            } else {
                cts.iter()
                    .enumerate()
                    .map(|(i, ct)| format!("{} f{}", ct, i))
                    .collect::<Vec<String>>()
                    .join(", ")
            };
            s.push_str(&format!(
                "static inline {} lg_{}_mk_{}({}) {{ {} r; memset(&r, 0, sizeof r); r.tag = lg_{}_T_{};",
                key, n, vname, params, key, n, vname
            ));
            for i in 0..tys.len() {
                s.push_str(&format!(" r.as.{}.f{} = f{};", vname, i, i));
            }
            s.push_str(" return r; }\n");
        }
        self.type_defs.push_str(&s);
        self.emit_glue(&Ty::Enum(n.to_string()));
        self.type_defs.push('\n');
    }

    /// Funciones de apoyo de una instancia de Map (hash, igualdad, drop y clone de
    /// clave y valor) seguidas de la plantilla genérica de `map_template.h`.
    #[allow(clippy::too_many_arguments)]
    fn emit_map_helpers(
        &mut self,
        ty: &Ty,
        n: &str,
        kc: &str,
        vc: &str,
        oc: &str,
        lk: &str,
        lv: &str,
    ) {
        let (k, v) = match ty {
            Ty::Map(k, v) => ((**k).clone(), (**v).clone()),
            _ => return,
        };
        let hash = match &k {
            Ty::Int => "return lg_hash_int(k);",
            _ => "return lg_hash_str(k);",
        };
        let eq = match &k {
            Ty::Int => "return a == b;",
            _ => "return lg_str_eq(a, b);",
        };
        let dropk = self
            .drop_name(&k)
            .map(|f| format!("{}(k);", f))
            .unwrap_or_else(|| "(void)k;".to_string());
        let clonek = self
            .clone_name(&k)
            .map(|f| format!("return {}(k);", f))
            .unwrap_or_else(|| "return k;".to_string());
        let dropv = self
            .drop_name(&v)
            .map(|f| format!("{}(v);", f))
            .unwrap_or_else(|| "(void)v;".to_string());
        let clonev = self
            .clone_name(&v)
            .map(|f| format!("return {}(v);", f))
            .unwrap_or_else(|| {
                if self.cloneable(&v) {
                    "return v;".to_string()
                } else {
                    format!(
                        "(void)v; lg_panic(\"intento de clonar un valor FFI no clonable\"); return ({}){{0}};",
                        vc
                    )
                }
            });
        let mut s = String::new();
        s.push_str(&format!(
            "static inline {kc} {n}_key_view({kc} k) {{ return k; }}\n"
        ));
        s.push_str(&format!(
            "static inline uint64_t {n}_hash({kc} k) {{ {hash} }}\n"
        ));
        s.push_str(&format!(
            "static inline bool {n}_eq({kc} a, {kc} b) {{ {eq} }}\n"
        ));
        s.push_str(&format!(
            "static inline void {n}_dropk({kc} *k) {{ {dropk} }}\n"
        ));
        s.push_str(&format!(
            "static inline {kc} {n}_clonek({kc} k) {{ {clonek} }}\n"
        ));
        s.push_str(&format!(
            "static inline void {n}_dropv({vc} *v) {{ {dropv} }}\n"
        ));
        s.push_str(&format!(
            "static inline {vc} {n}_clonev({vc} v) {{ {clonev} }}\n"
        ));
        let values_impl = format!(
            "static inline {lv} {n}_values({n} m) {{\n\
             {n}_validate(&m);\n\
             {lv} r = {{ 0 }};\n\
             for (int64_t i = 0; i < m.n; i++) {{\n\
                 if (m.ents[i].live) {lv}_push(&r, {n}_clonev(m.ents[i].val));\n\
             }}\n\
             return r;\n\
             }}\n"
        );
        let body = MAP_TEMPLATE
            .replace("@N@", n)
            .replace("@M@", &mangle(ty))
            .replace("@K@", kc)
            .replace("@KV@", kc)
            .replace("@V@", vc)
            .replace("@OPT@", oc)
            .replace("@OPT_ACTIVE_INIT@", "")
            .replace("@LK@", lk)
            .replace("@LV@", lv)
            .replace("@VALUES_IMPL@", &values_impl);
        s.push_str(&body);
        s.push('\n');
        self.type_defs.push_str(&s);
    }

    /// Funciones C de una `List[T]`: new, push, at, pop, get, clear, contains,
    /// drop y clone.
    fn emit_list_helpers(&mut self, ty: &Ty) {
        let et_ty = match ty {
            Ty::List(t) => (**t).clone(),
            _ => return,
        };
        let n = format!("lg_{}", mangle(ty));
        let m = mangle(ty);
        let et = self.cty(&et_ty);
        let opt = Ty::Option(Box::new(et_ty.clone()));
        let on = self.cty(&opt);
        let clear_drop = self
            .drop_name(&et_ty)
            .map(|f| format!("{}(&l->ptr[i]);", f))
            .unwrap_or_default();
        let clone_elem = self
            .clone_name(&et_ty)
            .map(|f| format!("{}(v.ptr[i])", f))
            .unwrap_or_else(|| {
                if self.cloneable(&et_ty) {
                    "v.ptr[i]".to_string()
                } else {
                    format!(
                        "({{ lg_panic(\"intento de clonar un elemento FFI no clonable\"); ({}){{0}}; }})",
                        et
                    )
                }
            });
        let get_elem = self
            .clone_name(&et_ty)
            .map(|f| format!("{}(l.ptr[i])", f))
            .unwrap_or_else(|| {
                if self.cloneable(&et_ty) {
                    "l.ptr[i]".to_string()
                } else {
                    format!(
                        "({{ lg_panic(\"intento de copiar un elemento FFI no clonable\"); ({}){{0}}; }})",
                        et
                    )
                }
            });
        let eq = match &et_ty {
            Ty::Int | Ty::Float | Ty::Bool => Some("l.ptr[i] == x".to_string()),
            Ty::Str => Some("lg_str_eq(l.ptr[i], x)".to_string()),
            _ => None,
        };
        let mut s = String::new();
        s.push_str(&format!(
            "static inline {n} {n}_new(void) {{ {n} l = {{ 0, 0, 0, 0 }}; return l; }}\n"
        ));
        s.push_str(&format!(
            "static inline void {n}_push({n} *l, {et} v) {{ if (l->len == l->cap) {{ int64_t cap = l->cap ? l->cap * 2 : 4; l->ptr = ({et} *)lg_runtime_realloc(l->ptr, (size_t)cap * sizeof({et})); l->ids = (uint64_t *)lg_runtime_realloc(l->ids, (size_t)cap * sizeof(uint64_t)); l->cap = cap; }} l->ptr[l->len] = v; l->ids[l->len] = lg_dynamic_id_next(); l->len++; }}\n"
        ));
        s.push_str(&format!(
            "static inline {et} *{n}_at({n} l, int64_t i) {{ if (i < 0 || i >= l.len) lg_panic(\"indice fuera de rango\"); return &l.ptr[i]; }}\n"
        ));
        s.push_str(&format!(
            "static inline {on} {n}_pop({n} *l) {{ {on} r; memset(&r, 0, sizeof r); if (l->len > 0) {{ l->len--; r.is_some = true; r.value = l->ptr[l->len]; lg_runtime_retire_id(&l->ids[l->len]); }} return r; }}\n"
        ));
        s.push_str(&format!(
            "static inline {on} {n}_get({n} l, int64_t i) {{ {on} r; memset(&r, 0, sizeof r); if (i >= 0 && i < l.len) {{ r.is_some = true; r.value = {get_elem}; }} return r; }}\n"
        ));
        s.push_str(&format!(
            "static inline void {n}_clear({n} *l) {{ for (int64_t i = l->len; i-- > 0;) {{ lg_runtime_retire_id(&l->ids[i]); {clear_drop} }} l->len = 0; }}\n"
        ));
        if let Some(eq) = eq {
            s.push_str(&format!(
                "static inline bool {n}_contains({n} l, {et} x) {{ for (int64_t i = 0; i < l.len; i++) {{ if ({eq}) return true; }} return false; }}\n"
            ));
        }
        s.push_str(&format!(
            "static inline void lg_drop_{m}({n} *v) {{ {n}_clear(v); lg_runtime_release_list_storage(v->ptr, v->ids); v->ptr = 0; v->ids = 0; v->len = 0; v->cap = 0; }}\n"
        ));
        s.push_str(&format!(
            "static inline {n} lg_clone_{m}({n} v) {{ {n} r = {{ 0, 0, 0, 0 }}; for (int64_t i = 0; i < v.len; i++) {{ {n}_push(&r, {clone_elem}); }} return r; }}\n\n"
        ));
        self.type_defs.push_str(&s);
    }

    /// Emite `lg_drop_T` y `lg_clone_T` para un tipo con memoria propia.
    /// Emite liberación para todo tipo propietario y clonación solo si es segura.
    fn emit_glue(&mut self, ty: &Ty) {
        if !self.droppable(ty) {
            return;
        }
        let ct = format!("lg_{}", mangle(ty));
        let dn = format!("lg_drop_{}", mangle(ty));
        let cn = format!("lg_clone_{}", mangle(ty));
        let mut d = String::new();
        let mut c = String::new();

        match ty {
            Ty::ExternHandle(n) => {
                let symbol = crate::ffi_manifest::ffi_drop_symbol(n);
                self.type_defs
                    .push_str(&format!("extern void {}(void *);\n", symbol));
                d = format!(
                    " if (v->ptr != NULL) {{ {}(v->ptr); v->ptr = NULL; }}",
                    symbol
                );
            }
            Ty::Struct(n) => {
                let fields = self.structs.get(n).cloned().unwrap_or_default();
                for (f, ft) in &fields {
                    if let Some(df) = self.drop_name(ft) {
                        d.push_str(&format!(" {}(&v->f_{});", df, f));
                    }
                    if let Some(cf) = self.clone_name(ft) {
                        c.push_str(&format!(" v.f_{} = {}(v.f_{});", f, cf, f));
                    }
                }
            }
            Ty::Enum(n) => {
                let variants = self.enums.get(n).cloned().unwrap_or_default();
                let mut dcases = String::new();
                let mut ccases = String::new();
                for (vn, tys) in &variants {
                    let mut dl = String::new();
                    let mut cl = String::new();
                    for (i, t) in tys.iter().enumerate() {
                        if let Some(df) = self.drop_name(t) {
                            dl.push_str(&format!(" {}(&v->as.{}.f{});", df, vn, i));
                        }
                        if let Some(cf) = self.clone_name(t) {
                            cl.push_str(&format!(
                                " v.as.{}.f{} = {}(v.as.{}.f{});",
                                vn, i, cf, vn, i
                            ));
                        }
                    }
                    if !dl.is_empty() {
                        dcases.push_str(&format!(
                            " case lg_{}_T_{}:{} break;",
                            mangle(&Ty::Enum(n.clone())),
                            vn,
                            dl
                        ));
                    }
                    if !cl.is_empty() {
                        ccases.push_str(&format!(
                            " case lg_{}_T_{}:{} break;",
                            mangle(&Ty::Enum(n.clone())),
                            vn,
                            cl
                        ));
                    }
                }
                d = format!(" switch (v->tag) {{{} default: break; }}", dcases);
                c = format!(" switch (v.tag) {{{} default: break; }}", ccases);
            }
            Ty::Option(t) => {
                if let Some(df) = self.drop_name(t) {
                    d = format!(" if (v->is_some) {}(&v->value);", df);
                }
                if let Some(cf) = self.clone_name(t) {
                    c = format!(" if (v.is_some) v.value = {}(v.value);", cf);
                }
            }
            Ty::Result(a, b) => {
                let okd = self
                    .drop_name(a)
                    .map(|f| format!("{}(&v->as.ok_v);", f))
                    .unwrap_or_default();
                let errd = self
                    .drop_name(b)
                    .map(|f| format!("{}(&v->as.err_v);", f))
                    .unwrap_or_default();
                let okc = self
                    .clone_name(a)
                    .map(|f| format!("v.as.ok_v = {}(v.as.ok_v);", f))
                    .unwrap_or_default();
                let errc = self
                    .clone_name(b)
                    .map(|f| format!("v.as.err_v = {}(v.as.err_v);", f))
                    .unwrap_or_default();
                d = format!(" if (v->ok) {{ {} }} else {{ {} }}", okd, errd);
                c = format!(" if (v.ok) {{ {} }} else {{ {} }}", okc, errc);
            }
            _ => return,
        }

        self.type_defs.push_str(&format!(
            "static inline void {}({} *v) {{{} }}\n",
            dn, ct, d
        ));
        if self.cloneable(ty) {
            self.type_defs.push_str(&format!(
                "static inline {} {}({} v) {{{} return v; }}\n",
                ct, cn, ct, c
            ));
        }
    }

    // ---------- recorrido del programa ----------

    /// Funciones de un impl, más los métodos por defecto de su trait que el
    /// impl no sobrescribe.
    fn impl_fns(&self, i: &ImplDecl) -> Vec<FnDecl> {
        let mut fns: Vec<FnDecl> = i.fns.clone();
        if i.for_type.is_some() {
            if let Some(defaults) = self.trait_decls.get(&i.target.name) {
                for d in defaults {
                    if d.body.is_some() && !fns.iter().any(|f| f.name == d.name) {
                        fns.push(d.clone());
                    }
                }
            }
        }
        fns
    }

    fn run(&mut self, program: &Program) {
        self.cur_fn = "<declaraciones>".to_string();

        // Tipo de la librería estándar de red (un programa puede redefinirlo)
        self.struct_names.insert("Request".to_string());
        self.structs.insert(
            "Request".to_string(),
            vec![
                ("method".to_string(), Ty::Str),
                ("path".to_string(), Ty::Str),
                ("body".to_string(), Ty::Str),
                ("headers".to_string(), Ty::Str),
            ],
        );

        // Nombres de tipos, plantillas genéricas y traits
        for item in &program.items {
            match item {
                Item::Struct(s) => {
                    if s.generics.is_empty() {
                        self.struct_names.insert(s.name.clone());
                    } else {
                        self.struct_templates.insert(s.name.clone(), s.clone());
                    }
                }
                Item::Enum(e) => {
                    if e.generics.is_empty() {
                        self.enum_names.insert(e.name.clone());
                    } else {
                        self.enum_templates.insert(e.name.clone(), e.clone());
                    }
                }
                Item::Trait(t) => {
                    self.trait_decls.insert(t.name.clone(), t.fns.clone());
                }
                Item::Extern(ex) => {
                    self.external_modules.insert(ex.module.clone());
                    for ty in &ex.types {
                        let full = format!("{}.{}", ex.module, ty.name);
                        if ty.fields.is_empty() {
                            self.external_handles.insert(full);
                        } else {
                            self.external_record_types.insert(full.clone());
                            self.struct_names.insert(full);
                        }
                    }
                }
                _ => {}
            }
        }

        // Definiciones de tipos y firmas
        for item in &program.items {
            match item {
                Item::Import(path) => {
                    let module = path.join(".");
                    if path.len() == 1 && (path[0] == "fs" || path[0] == "net") {
                        self.std_modules.insert(path[0].clone());
                    } else if self.external_modules.contains(&module) {
                        // El bloque extern aporta las firmas y el ABI de este módulo.
                    } else {
                        self.report(format!(
                            "`import {}`: falta un bloque extern con contratos ABI para el backend",
                            module
                        ));
                    }
                }
                Item::Struct(s) => {
                    if !s.generics.is_empty() {
                        continue; // plantilla: se instancia al usarla
                    }
                    self.cur_fn = s.name.clone();
                    let mut fields = Vec::new();
                    for f in &s.fields {
                        match self.lower(&f.ty) {
                            Ok(t) => fields.push((f.name.clone(), t)),
                            Err(e) => self.push_err(e),
                        }
                    }
                    self.structs.insert(s.name.clone(), fields);
                }
                Item::Enum(e) => {
                    self.cur_fn = e.name.clone();
                    if !e.generics.is_empty() {
                        for v in &e.variants {
                            self.variants
                                .entry(v.name.clone())
                                .or_default()
                                .push(e.name.clone());
                        }
                        continue; // plantilla: se instancia al usarla
                    }
                    let mut variants = Vec::new();
                    for v in &e.variants {
                        let mut tys = Vec::new();
                        for vf in &v.fields {
                            match self.lower(&vf.ty) {
                                Ok(t) => tys.push(t),
                                Err(er) => self.push_err(er),
                            }
                        }
                        self.variants
                            .entry(v.name.clone())
                            .or_default()
                            .push(e.name.clone());
                        variants.push((v.name.clone(), tys));
                    }
                    self.enums.insert(e.name.clone(), variants);
                }
                Item::Extern(ex) => {
                    if ex.abi == ExternAbi::Rust {
                        self.cur_fn = format!("extern \"Rust\" {}", ex.module);
                        self.report(format!(
                            "ABI Rust para el módulo `{}` no puede emitirse como C: usa --build para compilar llamadas Rust nativas mediante Cargo",
                            ex.module
                        ));
                        continue;
                    }
                    for external_type in &ex.types {
                        if external_type.fields.is_empty() {
                            continue;
                        }
                        let full = format!("{}.{}", ex.module, external_type.name);
                        self.cur_fn = full.clone();
                        let mut fields = Vec::new();
                        for field in &external_type.fields {
                            match self.lower(&field.ty) {
                                Ok(ty) => fields.push((field.name.clone(), ty)),
                                Err(err) => self.push_err(err),
                            }
                        }
                        self.structs.insert(full, fields);
                    }
                    for f in &ex.functions {
                        self.cur_fn = format!("{}::{}", ex.module, f.name);
                        if f.is_async {
                            self.report(format!(
                                "la función externa {}.{} es async: el ABI C v0 es síncrono",
                                ex.module, f.name
                            ));
                            continue;
                        }
                        if !f.generics.is_empty() {
                            self.external_generic_fns
                                .insert((ex.module.clone(), f.name.clone()), f.clone());
                            continue;
                        }
                        let receiver = f
                            .params
                            .iter()
                            .find(|p| p.name == "self")
                            .and_then(|p| p.ty.as_ref())
                            .map(|t| t.name.clone());
                        let symbol = ffi_symbol(&ex.module, receiver.as_deref(), &f.name);
                        match self.external_fn_def(f, symbol) {
                            Ok(def) => {
                                match self.external_proto(&def) {
                                    Ok(proto) => {
                                        self.protos.push_str(&proto);
                                        self.ffi_protos.push_str(&proto);
                                    }
                                    Err(err) => self.push_err(err),
                                }
                                if let Some(receiver) = receiver {
                                    self.methods
                                        .entry((receiver, f.name.clone()))
                                        .or_default()
                                        .push(def);
                                } else {
                                    self.external_fns
                                        .insert((ex.module.clone(), f.name.clone()), def);
                                }
                            }
                            Err(err) => self.push_err(err),
                        }
                    }
                }
                Item::Fn(f) => {
                    self.cur_fn = f.name.clone();
                    if !f.generics.is_empty() {
                        if f.is_async {
                            self.report(format!(
                                "la función `{}` es async: no soportado todavía",
                                f.name
                            ));
                        } else {
                            self.generic_fns.insert(f.name.clone(), f.clone());
                        }
                        continue; // plantilla: se instancia en cada llamada
                    }
                    match self.fn_def(f, None, None) {
                        Ok(d) => {
                            self.fns.insert(f.name.clone(), d);
                        }
                        Err(e) => self.push_err(e),
                    }
                }
                Item::Impl(i) => {
                    let self_ref = i.for_type.as_ref().unwrap_or(&i.target);
                    let tname = self_ref.name.clone();
                    if !self.struct_names.contains(&tname) && !self.enum_names.contains(&tname) {
                        self.cur_fn = format!("impl {}", tname);
                        self.report(format!(
                            "`impl` sobre `{}`: tipo no soportado todavía",
                            tname
                        ));
                        continue;
                    }
                    let suffix = from_suffix(i);
                    for f in self.impl_fns(i) {
                        self.cur_fn = format!("{}.{}", tname, f.name);
                        match self.fn_def(&f, Some(tname.as_str()), suffix.as_deref()) {
                            Ok(d) => self
                                .methods
                                .entry((tname.clone(), f.name.clone()))
                                .or_default()
                                .push(d),
                            Err(e) => self.push_err(e),
                        }
                    }
                }
                Item::Trait(_) => {}
            }
        }

        // Cuerpos
        for item in &program.items {
            match item {
                Item::Fn(f) => {
                    if f.body.is_none() || !f.generics.is_empty() {
                        continue;
                    }
                    self.cur_fn = f.name.clone();
                    if let Some(d) = self.fns.get(&f.name).cloned() {
                        if let Err(e) = self.gen_fn(f, &d) {
                            self.push_err(e);
                        }
                    }
                }
                Item::Impl(i) => {
                    let self_ref = i.for_type.as_ref().unwrap_or(&i.target);
                    let tname = self_ref.name.clone();
                    let suffix = from_suffix(i);
                    for f in self.impl_fns(i) {
                        if f.body.is_none() {
                            continue;
                        }
                        self.cur_fn = format!("{}.{}", tname, f.name);
                        let cname = c_name_of(&f, Some(tname.as_str()), suffix.as_deref());
                        let def = self
                            .methods
                            .get(&(tname.clone(), f.name.clone()))
                            .and_then(|v| v.iter().find(|d| d.c_name == cname))
                            .cloned();
                        if let Some(d) = def {
                            if let Err(e) = self.gen_fn(&f, &d) {
                                self.push_err(e);
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        // Instancias de funciones genéricas (pueden encolar más instancias)
        while let Some((decl, def, subst)) = self.pending.pop() {
            self.cur_fn = def.c_name.clone();
            let saved = std::mem::replace(&mut self.cur_subst, subst);
            let r = self.gen_fn(&decl, &def);
            self.cur_subst = saved;
            if let Err(e) = r {
                self.push_err(e);
            }
        }

        self.cur_fn = "main".to_string();
        let main_ok = match self.fns.get("main") {
            None => {
                self.report("no hay una función `main`".to_string());
                true
            }
            Some(d) => {
                d.params.is_empty()
                    && (d.ret == Ty::Unit
                        || d.ret == Ty::Result(Box::new(Ty::Unit), Box::new(Ty::Error)))
            }
        };
        if !main_ok {
            self.report(
                "`main` no recibe parámetros y devuelve Unit o Result[Unit, Error]".to_string(),
            );
        }
    }

    fn external_fn_def(&mut self, f: &FnDecl, c_name: String) -> R<FnDef> {
        let mut params = Vec::new();
        let mut has_self = false;
        for p in &f.params {
            let tr = match &p.ty {
                Some(t) => t,
                None => return self.err(format!("el parámetro externo {} no tiene tipo", p.name)),
            };
            let ty = self.lower(tr)?;
            has_self |= p.name == "self";
            params.push((p.name.clone(), p.mode, ty));
        }
        let ret = match &f.ret {
            Some(t) => self.lower(t)?,
            None => return self.err(format!("la función externa {} no declara retorno", f.name)),
        };
        Ok(FnDef {
            c_name,
            params,
            ret,
            has_self,
            is_external: true,
        })
    }

    /// Rechaza parámetros prestados cuya representación C expondría ownership
    /// interno. Los strings read se convierten a lg_str_view; las estructuras
    /// con recursos esperan una vista ABI recursiva que todavía no existe.
    fn validate_external_param(&self, name: &str, mode: Mode, ty: &Ty) -> R<()> {
        match mode {
            Mode::Read if matches!(ty, Ty::Str | Ty::ExternHandle(_)) => Ok(()),
            Mode::Mut if matches!(ty, Ty::ExternHandle(_)) => Ok(()),
            Mode::Read | Mode::Mut if self.droppable(ty) => self.err(format!(
                "el parámetro externo `{}` usa {:?} sobre un tipo con recursos ({}); su vista ABI no propietaria todavía no está implementada",
                name,
                mode,
                mangle(ty)
            )),
            _ => Ok(()),
        }
    }

    fn external_param_cty(&mut self, name: &str, mode: Mode, ty: &Ty) -> R<String> {
        self.validate_external_param(name, mode, ty)?;
        if mode == Mode::Read && *ty == Ty::Str {
            Ok("lg_str_view".to_string())
        } else {
            Ok(self.cty(ty))
        }
    }

    fn external_proto(&mut self, def: &FnDef) -> R<String> {
        let ret = self.cty(&def.ret);
        let mut params = Vec::new();
        for (i, (name, mode, ty)) in def.params.iter().enumerate() {
            let ct = self.external_param_cty(name, *mode, ty)?;
            let ident = format!("a{}_{}", i, c_ident(name));
            params.push(match mode {
                Mode::Mut => format!("{} *{}", ct, ident),
                Mode::Read => format!("const {} {}", ct, ident),
                Mode::Own => format!("{} {}", ct, ident),
            });
        }
        Ok(format!(
            "extern {} {}({});\n",
            ret,
            def.c_name,
            if params.is_empty() {
                "void".to_string()
            } else {
                params.join(", ")
            }
        ))
    }

    fn fn_def(&mut self, f: &FnDecl, owner: Option<&str>, suffix: Option<&str>) -> R<FnDef> {
        if !f.generics.is_empty() {
            return self.err(format!(
                "la función `{}` es genérica: solo se soportan funciones libres genéricas",
                f.name
            ));
        }
        if f.is_async {
            return self.err(format!(
                "la función `{}` es async: no soportado todavía",
                f.name
            ));
        }
        self.build_def(f, owner, c_name_of(f, owner, suffix))
    }

    /// Firma lowered de una función (con `cur_subst` si es una instancia).
    fn build_def(&mut self, f: &FnDecl, owner: Option<&str>, c_name: String) -> R<FnDef> {
        let mut params = Vec::new();
        let mut has_self = false;
        for p in &f.params {
            if p.name == "self" {
                let o = match owner {
                    Some(o) => o,
                    None => return self.err("`self` fuera de un impl"),
                };
                let ty = if self.struct_names.contains(o) {
                    Ty::Struct(o.to_string())
                } else {
                    Ty::Enum(o.to_string())
                };
                params.push(("self".to_string(), p.mode, ty));
                has_self = true;
            } else {
                let tr = match &p.ty {
                    Some(t) => t,
                    None => return self.err(format!("el parámetro `{}` no tiene tipo", p.name)),
                };
                let ty = self.lower(tr)?;
                params.push((p.name.clone(), p.mode, ty));
            }
        }
        let ret = match &f.ret {
            Some(t) => self.lower(t)?,
            None => Ty::Unit,
        };
        Ok(FnDef {
            c_name,
            params,
            ret,
            has_self,
            is_external: false,
        })
    }

    fn gen_fn(&mut self, f: &FnDecl, def: &FnDef) -> R<()> {
        let body = match &f.body {
            Some(b) => b,
            None => return Ok(()),
        };
        self.cur_ret = def.ret.clone();
        self.scopes = vec![Scope::default()];
        self.loop_stack.clear();
        self.tmp = 0;
        self.out.clear();
        self.indent = 1;

        let mut params_c = Vec::new();
        for (name, mode, ty) in &def.params {
            let ct = self.cty(ty);
            let c = format!("v_{}", name);
            let is_ptr = *mode == Mode::Mut;
            if is_ptr {
                params_c.push(format!("{}* {}", ct, c));
            } else {
                params_c.push(format!("{} {}", ct, c));
            }
            let flag = if !self.droppable(ty) {
                Flag::None
            } else if *mode == Mode::Own {
                let d = format!("d_{}", name);
                self.line(&format!("bool {} = true;", d));
                Flag::Owned(d)
            } else {
                Flag::Borrowed
            };
            self.declare(
                name,
                Local {
                    c,
                    ty: ty.clone(),
                    is_ptr,
                    flag,
                },
            );
        }
        let ret_c = self.cty(&def.ret);
        let sig = format!(
            "static {} {}({})",
            ret_c,
            def.c_name,
            if params_c.is_empty() {
                "void".to_string()
            } else {
                params_c.join(", ")
            }
        );
        self.protos.push_str(&format!("{};\n", sig));

        self.block_stmts(body, true)?;
        if def.ret == Ty::Unit {
            for d in self.drops_of_scope(0) {
                self.line(&d);
            }
            self.line("return 0;");
        } else {
            self.line("__builtin_unreachable();");
        }
        let text = format!("{} {{\n{}}}\n\n", sig, self.out);
        self.bodies.push_str(&text);
        Ok(())
    }

    #[cfg(test)]
    fn finish(&mut self) -> String {
        let main_def = self.fns.get("main").cloned();
        let mut main_c = String::new();
        if let Some(d) = main_def {
            match &d.ret {
                Ty::Result(_, _) => {
                    let rc = self.cty(&d.ret);
                    main_c.push_str(&format!(
                        "int main(void) {{\n    {} r = {}();\n    if (!r.ok) {{\n        fputs(\"error: \", stderr);\n        if (r.as.err_v.msg.len) fwrite(r.as.err_v.msg.ptr, 1, (size_t)r.as.err_v.msg.len, stderr);\n        fputc('\\n', stderr);\n        lg_drop_Error(&r.as.err_v);\n        return 1;\n    }}\n    return 0;\n}}\n",
                        rc, d.c_name
                    ));
                }
                _ => {
                    main_c.push_str(&format!(
                        "int main(void) {{\n    {}();\n    return 0;\n}}\n",
                        d.c_name
                    ));
                }
            }
        }
        let mut out = String::new();
        out.push_str("/* Generado por `lenguaje`. No editar a mano. */\n");
        out.push_str(RUNTIME);
        out.push('\n');
        out.push_str(&self.type_defs);
        out.push_str(&self.protos);
        out.push('\n');
        out.push_str(&self.bodies);
        out.push_str(&main_c);
        out
    }

    // ---------- utilidades de emisión ----------

    fn line(&mut self, s: &str) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
        self.out.push_str(s);
        self.out.push('\n');
    }

    fn fresh(&mut self) -> String {
        self.tmp += 1;
        format!("t_{}", self.tmp)
    }

    fn stat(&self, c: String, ty: Ty) -> Val {
        Val {
            c,
            ty,
            k: K::Static,
        }
    }

    /// Valor recién producido: Temp si el tipo tiene memoria propia.
    fn fresh_val(&self, c: String, ty: Ty) -> Val {
        let k = if self.droppable(&ty) {
            K::Temp
        } else {
            K::Static
        };
        Val { c, ty, k }
    }

    fn declare(&mut self, name: &str, l: Local) {
        if let Some(s) = self.scopes.last_mut() {
            s.locals.push((name.to_string(), l));
        }
    }

    fn lookup(&self, name: &str) -> Option<&Local> {
        for s in self.scopes.iter().rev() {
            for (n, l) in s.locals.iter().rev() {
                if n == name {
                    return Some(l);
                }
            }
        }
        None
    }

    fn drop_line(&self, l: &Local) -> Option<String> {
        if let Flag::Owned(d) = &l.flag {
            let f = self.drop_name(&l.ty)?;
            Some(format!("if ({}) {}(&{});", d, f, l.c))
        } else {
            None
        }
    }

    fn drops_of_scope(&self, idx: usize) -> Vec<String> {
        match self.scopes.get(idx) {
            Some(s) => s
                .locals
                .iter()
                .rev()
                .filter_map(|(_, l)| self.drop_line(l))
                .collect(),
            None => Vec::new(),
        }
    }

    /// Liberaciones de todos los ámbitos desde `idx` hasta el más interno.
    fn drops_from(&self, idx: usize) -> Vec<String> {
        let mut out = Vec::new();
        for i in (idx..self.scopes.len()).rev() {
            out.extend(self.drops_of_scope(i));
        }
        out
    }

    fn emit_return(&mut self, c: Option<String>) {
        let value = c.unwrap_or_else(|| "0".to_string());
        let drops = self.drops_from(0);
        if drops.is_empty() {
            self.line(&format!("return {};", value));
            return;
        }
        let ret = self.cur_ret.clone();
        let rc = self.cty(&ret);
        self.line("{");
        self.indent += 1;
        self.line(&format!("{} r_ = {};", rc, value));
        for d in drops {
            self.line(&d);
        }
        self.line("return r_;");
        self.indent -= 1;
        self.line("}");
    }

    /// Transfiere un valor a un nuevo dueño. Los handles opacos no se
    /// pueden clonar: en ese caso el movimiento apaga siempre la bandera del
    /// dueño, y cualquier ruta que intentara duplicar el handle hace panic.
    fn consume(&mut self, v: Val) -> String {
        if !self.droppable(&v.ty) {
            return v.c;
        }
        let clone = self.glue_clone(&v.ty);
        let ct = self.cty(&v.ty);
        let invalid_clone = format!(
            "({{ lg_panic(\"intento de duplicar un recurso no clonable\"); ({}){{0}}; }})",
            ct
        );
        match &v.k {
            K::Static | K::Temp => v.c,
            K::Alias => clone
                .map(|f| format!("{}({})", f, v.c))
                .unwrap_or(invalid_clone),
            K::Field { owner } => {
                let flag = self.lookup(owner).map(|l| l.flag.clone());
                match flag {
                    Some(Flag::Owned(d)) => {
                        let moved = self.fresh();
                        let copy = clone
                            .map(|f| format!("{}({})", f, v.c))
                            .unwrap_or(invalid_clone);
                        format!(
                            "({{ {ct} {moved}; if ({d}) {{ {moved} = {value}; {value} = ({ct}){{0}}; }} else {{ {moved} = {copy}; }} {moved}; }})",
                            ct = ct,
                            moved = moved,
                            d = d,
                            value = v.c,
                            copy = copy
                        )
                    }
                    _ => clone
                        .map(|f| format!("{}({})", f, v.c))
                        .unwrap_or(invalid_clone),
                }
            }
            K::Var(n) => {
                let flag = self.lookup(n).map(|l| l.flag.clone());
                match flag {
                    Some(Flag::Owned(d)) => {
                        if let Some(f) = clone {
                            format!("({} ? ({} = false, {}) : {}({}))", d, d, v.c, f, v.c)
                        } else {
                            format!("({} ? ({} = false, {}) : {})", d, d, v.c, invalid_clone)
                        }
                    }
                    _ => clone
                        .map(|f| format!("{}({})", f, v.c))
                        .unwrap_or(invalid_clone),
                }
            }
        }
    }

    /// Usa valores solo para leerlos: los temporales con memoria propia se
    /// guardan en variables y se liberan justo después, dentro de la expresión.
    fn borrow_all(
        &mut self,
        vals: Vec<Val>,
        ret: &Ty,
        f: impl FnOnce(&[String]) -> String,
    ) -> String {
        let mut decls = String::new();
        let mut drops = String::new();
        let mut names: Vec<String> = Vec::new();
        for v in vals {
            if v.k == K::Temp {
                if let Some(df) = self.glue_drop(&v.ty) {
                    let t = self.fresh();
                    let ct = self.cty(&v.ty);
                    decls.push_str(&format!("{} {} = {}; ", ct, t, v.c));
                    drops.push_str(&format!("{}(&{}); ", df, t));
                    names.push(t);
                    continue;
                }
            }
            names.push(v.c);
        }
        let body = f(&names);
        if decls.is_empty() {
            return body;
        }
        let r = self.fresh();
        let rc = self.cty(ret);
        format!("({{ {}{} {} = {}; {}{}; }})", decls, rc, r, body, drops, r)
    }

    fn local_decl(&mut self, name: &str, ty: Ty, value: String) -> R<()> {
        let ct = self.cty(&ty);
        let c = format!("v_{}", name);
        self.line(&format!("{} {} = {};", ct, c, value));
        let flag = if self.droppable(&ty) {
            let d = format!("d_{}", name);
            self.line(&format!("bool {} = true;", d));
            Flag::Owned(d)
        } else {
            Flag::None
        };
        self.declare(
            name,
            Local {
                c,
                ty,
                is_ptr: false,
                flag,
            },
        );
        Ok(())
    }

    /// `lhs = nv`, liberando antes el valor anterior si tenía memoria propia.
    fn assign_place(&mut self, lhs: &str, ty: &Ty, nv: String, flag: Option<&Flag>) {
        match self.glue_drop(ty) {
            None => self.line(&format!("{} = {};", lhs, nv)),
            Some(df) => {
                let t = self.fresh();
                let ct = self.cty(ty);
                match flag {
                    Some(Flag::Owned(d)) => self.line(&format!(
                        "{{ {} {} = {}; if ({}) {}(&{}); {} = {}; {} = true; }}",
                        ct, t, nv, d, df, lhs, lhs, t, d
                    )),
                    _ => self.line(&format!(
                        "{{ {} {} = {}; {}(&{}); {} = {}; }}",
                        ct, t, nv, df, lhs, lhs, t
                    )),
                }
            }
        }
    }

    // ---------- sentencias ----------

    fn block_stmts(&mut self, stmts: &[Stmt], tail: bool) -> R<()> {
        self.scopes.push(Scope::default());
        let mut diverges = false;
        for (i, s) in stmts.iter().enumerate() {
            let is_last = i + 1 == stmts.len();
            self.stmt(s, tail && is_last)?;
            if matches!(
                s.kind,
                StmtKind::Return(_) | StmtKind::Break | StmtKind::Continue
            ) {
                diverges = true;
            }
        }
        if !diverges {
            let idx = self.scopes.len() - 1;
            for d in self.drops_of_scope(idx) {
                self.line(&d);
            }
        }
        self.scopes.pop();
        Ok(())
    }

    fn stmt(&mut self, s: &Stmt, tail: bool) -> R<()> {
        match &s.kind {
            StmtKind::Let {
                name, ty, value, ..
            } => {
                let expected = match ty {
                    Some(t) => Some(self.lower(t)?),
                    None => None,
                };
                let v = self.expr(value, expected.as_ref())?;
                let t = match expected {
                    Some(e) => e,
                    None => v.ty.clone(),
                };
                let c = self.consume(v);
                self.local_decl(name, t, c)
            }
            StmtKind::Assign { target, value } => match target {
                Expr::Name(n) => {
                    let existing = self
                        .lookup(n)
                        .map(|l| (l.c.clone(), l.ty.clone(), l.is_ptr, l.flag.clone()));
                    match existing {
                        Some((c, ty, is_ptr, flag)) => {
                            let v = self.expr(value, Some(&ty))?;
                            let nv = self.consume(v);
                            let lhs = if is_ptr { format!("(*{})", c) } else { c };
                            self.assign_place(&lhs, &ty, nv, Some(&flag));
                            Ok(())
                        }
                        None => {
                            let v = self.expr(value, None)?;
                            let t = v.ty.clone();
                            let c = self.consume(v);
                            self.local_decl(n, t, c)
                        }
                    }
                }
                Expr::Index { obj, index } => self.assign_index(obj, index, value),
                other => {
                    let tv = self.expr(other, None)?;
                    let v = self.expr(value, Some(&tv.ty))?;
                    let nv = self.consume(v);
                    self.assign_place(&tv.c, &tv.ty, nv, None);
                    Ok(())
                }
            },
            StmtKind::Return(v) => {
                match v {
                    Some(e) => {
                        let ret = self.cur_ret.clone();
                        let val = self.expr(e, Some(&ret))?;
                        let c = self.consume(val);
                        self.emit_return(Some(c));
                    }
                    None => self.emit_return(None),
                }
                Ok(())
            }
            StmtKind::Break => {
                let idx = match self.loop_stack.last() {
                    Some(i) => *i,
                    None => return self.err("`break` fuera de un bucle"),
                };
                for d in self.drops_from(idx) {
                    self.line(&d);
                }
                self.line("break;");
                Ok(())
            }
            StmtKind::Continue => {
                let idx = match self.loop_stack.last() {
                    Some(i) => *i,
                    None => return self.err("`continue` fuera de un bucle"),
                };
                for d in self.drops_from(idx) {
                    self.line(&d);
                }
                self.line("continue;");
                Ok(())
            }
            StmtKind::Expr(e) => {
                if tail && self.cur_ret != Ty::Unit {
                    let ret = self.cur_ret.clone();
                    let v = self.expr(e, Some(&ret))?;
                    let c = self.consume(v);
                    self.emit_return(Some(c));
                } else {
                    let v = self.expr(e, None)?;
                    let tmpdrop = if v.k == K::Temp {
                        self.glue_drop(&v.ty)
                    } else {
                        None
                    };
                    match tmpdrop {
                        Some(df) => {
                            let t = self.fresh();
                            let ct = self.cty(&v.ty);
                            self.line(&format!("{{ {} {} = {}; {}(&{}); }}", ct, t, v.c, df, t));
                        }
                        None => self.line(&format!("(void)({});", v.c)),
                    }
                }
                Ok(())
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                let branch_tail = tail && else_body.is_some();
                for (i, (cond, body)) in branches.iter().enumerate() {
                    let cv = self.expr(cond, Some(&Ty::Bool))?;
                    if i == 0 {
                        self.line(&format!("if ({}) {{", cv.c));
                    } else {
                        self.line(&format!("}} else if ({}) {{", cv.c));
                    }
                    self.indent += 1;
                    self.block_stmts(body, branch_tail)?;
                    self.indent -= 1;
                }
                if let Some(eb) = else_body {
                    self.line("} else {");
                    self.indent += 1;
                    self.block_stmts(eb, branch_tail)?;
                    self.indent -= 1;
                }
                self.line("}");
                Ok(())
            }
            StmtKind::While { cond, body } => {
                let cv = self.expr(cond, Some(&Ty::Bool))?;
                self.line(&format!("while ({}) {{", cv.c));
                self.indent += 1;
                let idx = self.scopes.len();
                self.loop_stack.push(idx);
                let r = self.block_stmts(body, false);
                self.loop_stack.pop();
                self.indent -= 1;
                r?;
                self.line("}");
                Ok(())
            }
            StmtKind::For {
                pattern,
                mutable,
                iter,
                body,
            } => self.gen_for(pattern, *mutable, iter, body),
            StmtKind::Match { scrutinee, arms } => self.gen_match(scrutinee, arms, tail),
        }
    }

    /// `for x in xs` (por valor, como vista prestada) y `for x in mut xs`
    /// (con puntero al elemento). Si la lista es un temporal, el bucle la posee
    /// y la libera al terminar (o al salir con return/`?`).
    fn gen_for(&mut self, pattern: &Pattern, mutable: bool, iter: &Expr, body: &[Stmt]) -> R<()> {
        let name = match pattern {
            Pattern::Bind(n) if !is_upper(n) => Some(n.clone()),
            Pattern::Wildcard => None,
            _ => return self.err("`for` solo soporta una variable o `_` como patrón por ahora"),
        };
        let iv = self.expr(iter, None)?;
        let et = match &iv.ty {
            Ty::List(t) => (**t).clone(),
            _ => return self.err("`for` solo itera sobre List por ahora"),
        };
        let lt = iv.ty.clone();
        let lc = self.cty(&lt);
        let ts = self.fresh();
        let ti = self.fresh();
        self.line("{");
        self.indent += 1;
        self.scopes.push(Scope::default());
        self.line(&format!("{} {} = {};", lc, ts, iv.c));
        let flag = if iv.k == K::Temp {
            let d = format!("d_{}", ts);
            self.line(&format!("bool {} = true;", d));
            Flag::Owned(d)
        } else {
            Flag::Borrowed
        };
        self.declare(
            &format!("%{}", ts),
            Local {
                c: ts.clone(),
                ty: lt,
                is_ptr: false,
                flag,
            },
        );
        self.line(&format!(
            "for (int64_t {} = 0; {} < {}.len; {}++) {{",
            ti, ti, ts, ti
        ));
        self.indent += 1;
        self.scopes.push(Scope::default());
        if let Some(n) = &name {
            let ect = self.cty(&et);
            let c = format!("v_{}", n);
            if mutable {
                self.line(&format!("{}* {} = &{}.ptr[{}];", ect, c, ts, ti));
            } else {
                self.line(&format!("{} {} = {}.ptr[{}];", ect, c, ts, ti));
            }
            self.line(&format!("(void){};", c));
            let bflag = if self.droppable(&et) {
                Flag::Borrowed
            } else {
                Flag::None
            };
            self.declare(
                n,
                Local {
                    c,
                    ty: et.clone(),
                    is_ptr: mutable,
                    flag: bflag,
                },
            );
        }
        let idx = self.scopes.len();
        self.loop_stack.push(idx);
        let r = self.block_stmts(body, false);
        self.loop_stack.pop();
        self.scopes.pop();
        self.indent -= 1;
        r?;
        self.line("}");
        let sidx = self.scopes.len() - 1;
        for d in self.drops_of_scope(sidx) {
            self.line(&d);
        }
        self.scopes.pop();
        self.indent -= 1;
        self.line("}");
        Ok(())
    }

    fn gen_match(&mut self, scrutinee: &Expr, arms: &[Arm], tail: bool) -> R<()> {
        let sv = self.expr(scrutinee, None)?;
        let sty = sv.ty.clone();
        let tmp = self.fresh();
        let ct = self.cty(&sty);
        self.line("{");
        self.indent += 1;
        self.scopes.push(Scope::default());
        self.line(&format!("{} {} = {};", ct, tmp, sv.c));
        let owned_temp = sv.k == K::Temp && self.droppable(&sty);
        let flag = if owned_temp {
            let d = format!("d_{}", tmp);
            self.line(&format!("bool {} = true;", d));
            Flag::Owned(d)
        } else {
            Flag::None
        };
        self.declare(
            &format!("%{}", tmp),
            Local {
                c: tmp.clone(),
                ty: sty.clone(),
                is_ptr: false,
                flag,
            },
        );
        let mut first = true;
        for arm in arms {
            let (conds, binds) = self.pattern(&arm.pattern, &tmp, &sty)?;
            let cond = if conds.is_empty() {
                "1".to_string()
            } else {
                conds.join(" && ")
            };
            if first {
                self.line(&format!("if ({}) {{", cond));
                first = false;
            } else {
                self.line(&format!("}} else if ({}) {{", cond));
            }
            self.indent += 1;
            self.scopes.push(Scope::default());
            for (name, cexpr, ty) in binds {
                let bct = self.cty(&ty);
                let c = format!("v_{}", name);
                self.line(&format!("{} {} = {};", bct, c, cexpr));
                self.line(&format!("(void){};", c));
                let bflag = if self.droppable(&ty) {
                    Flag::Borrowed
                } else {
                    Flag::None
                };
                self.declare(
                    &name,
                    Local {
                        c,
                        ty,
                        is_ptr: false,
                        flag: bflag,
                    },
                );
            }
            self.block_stmts(&arm.body, tail)?;
            self.scopes.pop();
            self.indent -= 1;
        }
        if !first {
            self.line("}");
        }
        let idx = self.scopes.len() - 1;
        for d in self.drops_of_scope(idx) {
            self.line(&d);
        }
        self.scopes.pop();
        self.indent -= 1;
        self.line("}");
        Ok(())
    }

    /// Condiciones C y ligaduras (nombre, expresión C, tipo) de un patrón.
    fn pattern(&mut self, p: &Pattern, val: &str, ty: &Ty) -> R<PatternResult> {
        match p {
            Pattern::Wildcard => Ok((vec![], vec![])),
            Pattern::Lit(l) => {
                let cond = match (l, ty) {
                    (Literal::Int(v), Ty::Int) => format!("{} == INT64_C({})", val, v),
                    (Literal::Bool(true), Ty::Bool) => val.to_string(),
                    (Literal::Bool(false), Ty::Bool) => format!("!{}", val),
                    (Literal::Str(s), Ty::Str) => format!("lg_str_eq({}, {})", val, c_str(s)),
                    _ => return self.err("patrón literal no soportado para este tipo"),
                };
                Ok((vec![cond], vec![]))
            }
            Pattern::Bind(n) => {
                if is_upper(n) {
                    self.variant_pattern(n, &[], val, ty)
                } else {
                    Ok((vec![], vec![(n.clone(), val.to_string(), ty.clone())]))
                }
            }
            Pattern::Variant { name, args } => self.variant_pattern(name, args, val, ty),
        }
    }

    fn variant_pattern(
        &mut self,
        name: &str,
        args: &[Pattern],
        val: &str,
        ty: &Ty,
    ) -> R<PatternResult> {
        match ty {
            Ty::Option(inner) => match (name, args.len()) {
                ("Some", 1) => {
                    let (mut c, b) = self.pattern(&args[0], &format!("{}.value", val), inner)?;
                    c.insert(0, format!("{}.is_some", val));
                    Ok((c, b))
                }
                ("None", 0) => Ok((vec![format!("!{}.is_some", val)], vec![])),
                _ => self.err(format!("patrón `{}` inválido para un Option", name)),
            },
            Ty::Result(t, e) => match (name, args.len()) {
                ("Ok", 1) => {
                    let (mut c, b) = self.pattern(&args[0], &format!("{}.as.ok_v", val), t)?;
                    c.insert(0, format!("{}.ok", val));
                    Ok((c, b))
                }
                ("Err", 1) => {
                    let (mut c, b) = self.pattern(&args[0], &format!("{}.as.err_v", val), e)?;
                    c.insert(0, format!("!{}.ok", val));
                    Ok((c, b))
                }
                _ => self.err(format!("patrón `{}` inválido para un Result", name)),
            },
            Ty::Enum(en) => {
                let variants = self.enums.get(en).cloned().unwrap_or_default();
                let tys = match variants.iter().find(|(v, _)| v == name) {
                    Some((_, t)) => t.clone(),
                    None => {
                        return self
                            .err(format!("el enum `{}` no tiene la variante `{}`", en, name))
                    }
                };
                if tys.len() != args.len() {
                    return self.err(format!(
                        "la variante `{}` tiene {} campo(s), pero el patrón usa {}",
                        name,
                        tys.len(),
                        args.len()
                    ));
                }
                let mut conds = vec![format!("{}.tag == lg_{}_T_{}", val, en, name)];
                let mut binds = Vec::new();
                for (i, (a, t)) in args.iter().zip(tys.iter()).enumerate() {
                    let (c, b) = self.pattern(a, &format!("{}.as.{}.f{}", val, name, i), t)?;
                    conds.extend(c);
                    binds.extend(b);
                }
                Ok((conds, binds))
            }
            _ => self.err(format!("patrón `{}` no soportado para este tipo", name)),
        }
    }

    // ---------- expresiones ----------

    fn expr(&mut self, e: &Expr, expected: Option<&Ty>) -> R<Val> {
        match e {
            Expr::Lit(l) => Ok(match l {
                Literal::Int(v) => self.stat(format!("INT64_C({})", v), Ty::Int),
                Literal::Float(v) => self.stat(format!("{:?}", v), Ty::Float),
                Literal::Str(s) => self.stat(c_str(s), Ty::Str),
                Literal::Bool(b) => self.stat(b.to_string(), Ty::Bool),
            }),
            Expr::Name(n) => {
                let found = self
                    .lookup(n)
                    .map(|l| (l.c.clone(), l.is_ptr, l.ty.clone()));
                if let Some((c, is_ptr, ty)) = found {
                    let c = if is_ptr { format!("(*{})", c) } else { c };
                    let k = if self.droppable(&ty) {
                        K::Var(n.clone())
                    } else {
                        K::Static
                    };
                    return Ok(Val { c, ty, k });
                }
                self.bare_name(n, expected)
            }
            Expr::Unary { op, expr } => {
                let v = self.expr(expr, None)?;
                match op {
                    UnOp::Neg => Ok(self.stat(format!("(-{})", v.c), v.ty)),
                    UnOp::Not => Ok(self.stat(format!("(!{})", v.c), Ty::Bool)),
                }
            }
            Expr::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs),
            Expr::Call { callee, args } => self.call(callee, args, expected),
            Expr::Field { obj, name } => self.field(obj, name),
            Expr::Try(inner) => self.try_expr(inner),
            Expr::Index { obj, index } => {
                let ov = self.expr(obj, None)?;
                let map_info = match &ov.ty {
                    Ty::Map(k, v) => Some(((**k).clone(), (**v).clone())),
                    _ => None,
                };
                if let Some((kt, vt)) = map_info {
                    let kv = self.expr(index, Some(&kt))?;
                    let mc = self.cty(&ov.ty);
                    if ov.k == K::Temp && self.droppable(&vt) {
                        return self.err(
                            "indexar un mapa temporal con valores con memoria propia no está soportado; asígnalo primero a una variable",
                        );
                    }
                    let kind = if self.droppable(&vt) {
                        K::Alias
                    } else {
                        K::Static
                    };
                    let c = self.borrow_all(vec![ov, kv], &vt, |n| {
                        format!("(*{}_at({}, {}))", mc, n[0], n[1])
                    });
                    return Ok(Val { c, ty: vt, k: kind });
                }
                let et = match &ov.ty {
                    Ty::List(t) => (**t).clone(),
                    _ => return self.err("indexación: solo se soporta sobre List"),
                };
                let iv = self.expr(index, Some(&Ty::Int))?;
                let lc = self.cty(&ov.ty);
                if ov.k == K::Temp {
                    if self.droppable(&et) {
                        return self.err(
                            "indexar una lista temporal con elementos con memoria propia no está soportado; asígnala primero a una variable",
                        );
                    }
                    let c = self.borrow_all(vec![ov, iv], &et, |n| {
                        format!("(*{}_at({}, {}))", lc, n[0], n[1])
                    });
                    return Ok(self.stat(c, et));
                }
                let c = format!("(*{}_at({}, {}))", lc, ov.c, iv.c);
                let k = if self.droppable(&et) {
                    K::Alias
                } else {
                    K::Static
                };
                Ok(Val { c, ty: et, k })
            }
            Expr::Lambda { .. } => self.err("lambdas: aún no soportadas por el backend"),
            Expr::List(items) => self.list_literal(items, expected),
            Expr::Map(pairs) => self.map_literal(pairs, expected),
            Expr::Await(_) => self.err("async/await: aún no soportado por el backend"),
        }
    }

    fn list_literal(&mut self, items: &[Expr], expected: Option<&Ty>) -> R<Val> {
        let mut ety: Option<Ty> = match expected {
            Some(Ty::List(t)) => Some((**t).clone()),
            _ => None,
        };
        let mut vals = Vec::new();
        for it in items {
            let v = self.expr(it, ety.as_ref())?;
            if ety.is_none() {
                ety = Some(v.ty.clone());
            }
            vals.push(v);
        }
        let ety =
            match ety {
                Some(t) => t,
                None => return self.err(
                    "no se puede inferir el tipo de una lista vacía; anota el tipo de la variable",
                ),
            };
        let lt = Ty::List(Box::new(ety));
        let lc = self.cty(&lt);
        let t = self.fresh();
        let mut s = format!("({{ {} {} = {}_new(); ", lc, t, lc);
        for v in vals {
            let c = self.consume(v);
            s.push_str(&format!("{}_push(&{}, {}); ", lc, t, c));
        }
        s.push_str(&format!("{}; }})", t));
        Ok(self.fresh_val(s, lt))
    }

    /// `xs[i] = v`: evalúa el valor, libera el elemento anterior y lo reemplaza.
    fn assign_index(&mut self, obj: &Expr, index: &Expr, value: &Expr) -> R<()> {
        let ov = self.expr(obj, None)?;
        let map_info = match &ov.ty {
            Ty::Map(k, v) => Some(((**k).clone(), (**v).clone())),
            _ => None,
        };
        if let Some((kt, vt)) = map_info {
            if ov.k == K::Temp {
                return self.err("no se puede asignar por clave en un mapa temporal");
            }
            let mc = self.cty(&ov.ty);
            let kv = self.expr(index, Some(&kt))?;
            let kc = self.consume(kv);
            let v = self.expr(value, Some(&vt))?;
            let vc = self.consume(v);
            self.line(&format!("{}_set(&{}, {}, {});", mc, ov.c, kc, vc));
            return Ok(());
        }
        let et = match &ov.ty {
            Ty::List(t) => (**t).clone(),
            _ => return self.err("asignación por índice: solo se soporta sobre List"),
        };
        if ov.k == K::Temp {
            return self.err("no se puede asignar por índice en una lista temporal");
        }
        let lc = self.cty(&ov.ty);
        let iv = self.expr(index, Some(&Ty::Int))?;
        let v = self.expr(value, Some(&et))?;
        let nv = self.consume(v);
        let ect = self.cty(&et);
        let tn = self.fresh();
        let tp = self.fresh();
        let drop_old = match self.glue_drop(&et) {
            Some(df) => format!("{}({}); ", df, tp),
            None => String::new(),
        };
        self.line(&format!(
            "{{ {} {} = {}; {} *{} = {}_at({}, {}); {}*{} = {}; }}",
            ect, tn, nv, ect, tp, lc, ov.c, iv.c, drop_old, tp, tn
        ));
        Ok(())
    }

    fn map_literal(&mut self, pairs: &[(Expr, Expr)], expected: Option<&Ty>) -> R<Val> {
        let (mut kt, mut vt): (Option<Ty>, Option<Ty>) = match expected {
            Some(Ty::Map(k, v)) => (Some((**k).clone()), Some((**v).clone())),
            _ => (None, None),
        };
        let mut vals = Vec::new();
        for (ke, ve) in pairs {
            let k = self.expr(ke, kt.as_ref())?;
            if kt.is_none() {
                kt = Some(k.ty.clone());
            }
            let v = self.expr(ve, vt.as_ref())?;
            if vt.is_none() {
                vt = Some(v.ty.clone());
            }
            vals.push((k, v));
        }
        let (kt, vt) =
            match (kt, vt) {
                (Some(k), Some(v)) => (k, v),
                _ => return self.err(
                    "no se puede inferir el tipo de un mapa vacío; anota el tipo de la variable",
                ),
            };
        if !matches!(kt, Ty::Int | Ty::Str) {
            return self.err("las claves de un Map deben ser Int o String por ahora");
        }
        let mt = Ty::Map(Box::new(kt), Box::new(vt));
        let mc = self.cty(&mt);
        let t = self.fresh();
        let mut s = format!("({{ {} {} = {}_new(); ", mc, t, mc);
        for (k, v) in vals {
            let kc = self.consume(k);
            let vc = self.consume(v);
            s.push_str(&format!("{}_set(&{}, {}, {}); ", mc, t, kc, vc));
        }
        s.push_str(&format!("{}; }})", t));
        Ok(self.fresh_val(s, mt))
    }

    fn bare_name(&mut self, n: &str, expected: Option<&Ty>) -> R<Val> {
        if n == "unit" {
            return Ok(self.stat("0".to_string(), Ty::Unit));
        }
        if n == "None" {
            return match expected {
                Some(Ty::Option(t)) => {
                    let ty = Ty::Option(t.clone());
                    let name = self.cty(&ty);
                    Ok(self.fresh_val(format!("(({}){{ .is_some = false }})", name), ty))
                }
                _ => {
                    self.err("no se puede inferir el tipo de `None`; anota el tipo de la variable")
                }
            };
        }
        if let Some(en) = self.find_enum_for_variant(n, expected) {
            if self.enum_templates.contains_key(&en) {
                return self.generic_enum_ctor(&en, n, &[], expected);
            }
            return self.enum_ctor(&en, n, &[]);
        }
        self.err(format!("nombre no soportado por el backend: `{}`", n))
    }

    /// Enum al que pertenece una variante. Si se espera una instancia concreta
    /// de un enum genérico, devuelve esa instancia; si no, la plantilla.
    fn find_enum_for_variant(&self, v: &str, expected: Option<&Ty>) -> Option<String> {
        let owners = self.variants.get(v)?;
        if let Some(Ty::Enum(e)) = expected {
            if owners.contains(e) {
                return Some(e.clone());
            }
            if let Some((tpl, _)) = self.instances.get(e) {
                if owners.contains(tpl) {
                    return Some(e.clone());
                }
            }
        }
        if owners.len() == 1 {
            Some(owners[0].clone())
        } else {
            None
        }
    }

    fn field(&mut self, obj: &Expr, name: &str) -> R<Val> {
        if let Expr::Name(o) = obj {
            if self.lookup(o).is_none() && self.enum_names.contains(o) {
                return self.enum_ctor(o, name, &[]);
            }
            if self.lookup(o).is_none() && self.enum_templates.contains_key(o) {
                return self.generic_enum_ctor(o, name, &[], None);
            }
        }
        let ov = self.expr(obj, None)?;
        let sn = match &ov.ty {
            Ty::Struct(sn) => sn.clone(),
            _ => {
                return self.err(format!(
                    "acceso al campo `{}` sobre un tipo no soportado",
                    name
                ))
            }
        };
        let fields = self.structs.get(&sn).cloned().unwrap_or_default();
        let ft = match fields.iter().find(|(f, _)| f == name) {
            Some((_, t)) => t.clone(),
            None => return self.err(format!("el struct `{}` no tiene el campo `{}`", sn, name)),
        };
        if self.droppable(&ft) {
            if ov.k == K::Temp {
                return self.err(
                    "no se puede mover un campo con memoria propia fuera de un valor temporal; asígnalo primero a una variable",
                );
            }
            let owner = match &ov.k {
                K::Var(name) => Some(name.clone()),
                K::Field { owner } => Some(owner.clone()),
                _ => None,
            };
            Ok(Val {
                c: format!("{}.f_{}", ov.c, name),
                ty: ft,
                k: owner.map(|owner| K::Field { owner }).unwrap_or(K::Alias),
            })
        } else if ov.k == K::Temp {
            let c = self.borrow_all(vec![ov], &ft, |n| format!("{}.f_{}", n[0], name));
            Ok(self.stat(c, ft))
        } else {
            Ok(self.stat(format!("{}.f_{}", ov.c, name), ft))
        }
    }

    fn binary(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr) -> R<Val> {
        let l = self.expr(lhs, None)?;
        let r = self.expr(rhs, Some(&l.ty))?;
        let lt = l.ty.clone();
        match op {
            BinOp::And => Ok(self.stat(format!("({} && {})", l.c, r.c), Ty::Bool)),
            BinOp::Or => Ok(self.stat(format!("({} || {})", l.c, r.c), Ty::Bool)),
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let sym = match op {
                    BinOp::Eq => "==",
                    BinOp::Ne => "!=",
                    BinOp::Lt => "<",
                    BinOp::Le => "<=",
                    BinOp::Gt => ">",
                    _ => ">=",
                };
                match &lt {
                    Ty::Str => match op {
                        BinOp::Eq => {
                            let c = self.borrow_all(vec![l, r], &Ty::Bool, |n| {
                                format!("lg_str_eq({}, {})", n[0], n[1])
                            });
                            Ok(self.stat(c, Ty::Bool))
                        }
                        BinOp::Ne => {
                            let c = self.borrow_all(vec![l, r], &Ty::Bool, |n| {
                                format!("(!lg_str_eq({}, {}))", n[0], n[1])
                            });
                            Ok(self.stat(c, Ty::Bool))
                        }
                        _ => self.err("comparar textos con `<`/`>` no está soportado todavía"),
                    },
                    Ty::Int | Ty::Float | Ty::Bool => {
                        Ok(self.stat(format!("({} {} {})", l.c, sym, r.c), Ty::Bool))
                    }
                    _ => self.err("comparación no soportada para este tipo"),
                }
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => match &lt {
                Ty::Str if op == BinOp::Add => {
                    let c = self.borrow_all(vec![l, r], &Ty::Str, |n| {
                        format!("lg_str_concat({}, {})", n[0], n[1])
                    });
                    Ok(self.fresh_val(c, Ty::Str))
                }
                Ty::Int => {
                    let c = match op {
                        BinOp::Add => format!("({} + {})", l.c, r.c),
                        BinOp::Sub => format!("({} - {})", l.c, r.c),
                        BinOp::Mul => format!("({} * {})", l.c, r.c),
                        BinOp::Div => format!("lg_idiv({}, {})", l.c, r.c),
                        _ => format!("lg_imod({}, {})", l.c, r.c),
                    };
                    Ok(self.stat(c, Ty::Int))
                }
                Ty::Float => {
                    let c = match op {
                        BinOp::Add => format!("({} + {})", l.c, r.c),
                        BinOp::Sub => format!("({} - {})", l.c, r.c),
                        BinOp::Mul => format!("({} * {})", l.c, r.c),
                        BinOp::Div => format!("({} / {})", l.c, r.c),
                        _ => return self.err("`%` no está soportado para Float"),
                    };
                    Ok(self.stat(c, Ty::Float))
                }
                _ => self.err("operación aritmética no soportada para este tipo"),
            },
        }
    }

    // ---------- llamadas ----------

    fn call(&mut self, callee: &Expr, args: &[Arg], expected: Option<&Ty>) -> R<Val> {
        match callee {
            Expr::Name(f) => {
                if self.lookup(f).is_some() {
                    return self
                        .err("llamar a una variable (función como valor) no está soportado");
                }
                if let Some(def) = self.fns.get(f).cloned() {
                    return self.call_def(&def, None, args);
                }
                if let Some(decl) = self.generic_fns.get(f).cloned() {
                    return self.call_generic(&decl, args, expected);
                }
                match f.as_str() {
                    "print" => return self.builtin_print(args),
                    "to_string" => return self.builtin_to_string(args),
                    "error" => {
                        if args.len() != 1 {
                            return self.err("`error` recibe un argumento");
                        }
                        let v = self.expr(&args[0].value, Some(&Ty::Str))?;
                        let c = self.consume(v);
                        return Ok(self.fresh_val(format!("lg_error({})", c), Ty::Error));
                    }
                    "Some" | "Ok" | "Err" => return self.builtin_variant(f, args, expected),
                    _ => {}
                }
                if self.struct_templates.contains_key(f) {
                    return self.generic_struct_ctor(f, args, expected);
                }
                if self.struct_names.contains(f) && !self.external_record_types.contains(f) {
                    return self.struct_ctor(f, args);
                }
                if let Some(en) = self.find_enum_for_variant(f, expected) {
                    if self.enum_templates.contains_key(&en) {
                        return self.generic_enum_ctor(&en, f, args, expected);
                    }
                    return self.enum_ctor(&en, f, args);
                }
                self.err(format!("función no soportada o no definida: `{}`", f))
            }
            Expr::Field { obj, name } => self.method_call(obj, name, args),
            _ => self.err("llamada a una expresión arbitraria: aún no soportada"),
        }
    }

    /// Prepara un argumento según el modo del parámetro.
    fn pass_arg(
        &mut self,
        v: Val,
        mode: Mode,
        is_external: bool,
        decls: &mut String,
        drops: &mut String,
    ) -> String {
        match mode {
            Mode::Mut => format!("&{}", v.c),
            Mode::Own => self.consume(v),
            Mode::Read => {
                // No exponer lg_str (incluye heap) a C cuando el contrato es
                // read. Se materializa una sola vez y solo se pasa ptr + len.
                if is_external && v.ty == Ty::Str {
                    let t = self.fresh();
                    decls.push_str(&format!("lg_str {} = {}; ", t, v.c));
                    if v.k == K::Temp {
                        drops.push_str(&format!("lg_drop_str(&{}); ", t));
                    }
                    return format!("((lg_str_view){{ .ptr = {}.ptr, .len = {}.len }})", t, t);
                }
                if v.k == K::Temp {
                    if let Some(df) = self.glue_drop(&v.ty) {
                        let t = self.fresh();
                        let ct = self.cty(&v.ty);
                        decls.push_str(&format!("{} {} = {}; ", ct, t, v.c));
                        drops.push_str(&format!("{}(&{}); ", df, t));
                        return t;
                    }
                }
                v.c
            }
        }
    }

    fn call_def(&mut self, def: &FnDef, recv: Option<Val>, args: &[Arg]) -> R<Val> {
        let skip = if recv.is_some() { 1 } else { 0 };
        let params: Vec<(String, Mode, Ty)> = def.params[skip..].to_vec();
        if params.len() != args.len() {
            return self.err(format!(
                "`{}` espera {} argumento(s), pero recibió {}",
                def.c_name,
                params.len(),
                args.len()
            ));
        }
        let mut vals = Vec::new();
        for ((_, _, ty), a) in params.iter().zip(args.iter()) {
            vals.push(self.expr(&a.value, Some(ty))?);
        }
        self.call_def_vals(def, recv, vals)
    }

    /// Llamada con los argumentos ya evaluados.
    fn call_def_vals(&mut self, def: &FnDef, recv: Option<Val>, vals: Vec<Val>) -> R<Val> {
        let skip = if recv.is_some() { 1 } else { 0 };
        let params: Vec<(String, Mode, Ty)> = def.params[skip..].to_vec();
        if params.len() != vals.len() {
            return self.err(format!(
                "`{}` espera {} argumento(s), pero recibió {}",
                def.c_name,
                params.len(),
                vals.len()
            ));
        }
        let mut decls = String::new();
        let mut drops = String::new();
        let mut cargs: Vec<String> = Vec::new();
        if let Some(r) = recv {
            let mode = def.params[0].1;
            let c = self.pass_arg(r, mode, def.is_external, &mut decls, &mut drops);
            cargs.push(c);
        }
        for ((_, mode, _), v) in params.iter().zip(vals) {
            let c = self.pass_arg(v, *mode, def.is_external, &mut decls, &mut drops);
            cargs.push(c);
        }
        let call = format!("{}({})", def.c_name, cargs.join(", "));
        let ret = def.ret.clone();
        let c = if decls.is_empty() {
            call
        } else {
            let r = self.fresh();
            let rc = self.cty(&ret);
            format!("({{ {}{} {} = {}; {}{}; }})", decls, rc, r, call, drops, r)
        };
        Ok(self.fresh_val(c, ret))
    }

    // ---------- genéricos (monomorfización) ----------

    /// Une un tipo escrito (con genéricos) con un tipo concreto y anota en
    /// `subst` qué tipo corresponde a cada genérico.
    fn match_type(
        &self,
        t: &TypeRef,
        ty: &Ty,
        generics: &[String],
        subst: &mut HashMap<String, Ty>,
    ) -> bool {
        if t.args.is_empty() && generics.contains(&t.name) {
            return match subst.get(&t.name) {
                Some(prev) => prev == ty,
                None => {
                    subst.insert(t.name.clone(), ty.clone());
                    true
                }
            };
        }
        match (t.name.as_str(), t.args.len(), ty) {
            ("Int", 0, Ty::Int)
            | ("Float", 0, Ty::Float)
            | ("Bool", 0, Ty::Bool)
            | ("String", 0, Ty::Str)
            | ("str", 0, Ty::Str)
            | ("Unit", 0, Ty::Unit)
            | ("Error", 0, Ty::Error) => true,
            ("Option", 1, Ty::Option(i)) => self.match_type(&t.args[0], i, generics, subst),
            ("List", 1, Ty::List(i)) => self.match_type(&t.args[0], i, generics, subst),
            ("Map", 2, Ty::Map(a, b)) => {
                self.match_type(&t.args[0], a, generics, subst)
                    && self.match_type(&t.args[1], b, generics, subst)
            }
            ("Result", 2, Ty::Result(a, b)) => {
                self.match_type(&t.args[0], a, generics, subst)
                    && self.match_type(&t.args[1], b, generics, subst)
            }
            (n, 0, Ty::Handle(h)) => n == h,
            (n, 0, Ty::ExternHandle(h)) => n == h,
            (n, 0, Ty::Struct(s)) | (n, 0, Ty::Enum(s)) => n == s,
            (n, k, Ty::Struct(s)) | (n, k, Ty::Enum(s)) if k > 0 => match self.instances.get(s) {
                Some((tpl, targs)) if tpl == n && targs.len() == k => {
                    (0..k).all(|i| self.match_type(&t.args[i], &targs[i], generics, subst))
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn instantiate_struct(&mut self, tpl: &str, args: Vec<Ty>) -> R<Ty> {
        let decl = match self.struct_templates.get(tpl) {
            Some(d) => d.clone(),
            None => return self.err(format!("`{}` no es un struct genérico", tpl)),
        };
        if decl.generics.len() != args.len() {
            return self.err(format!(
                "`{}` espera {} tipo(s) genérico(s), pero recibió {}",
                tpl,
                decl.generics.len(),
                args.len()
            ));
        }
        let parts: Vec<String> = args.iter().map(mangle).collect();
        let inst = format!("{}_{}", tpl, parts.join("_"));
        if !self.struct_names.contains(&inst) {
            self.struct_names.insert(inst.clone());
            self.instances
                .insert(inst.clone(), (tpl.to_string(), args.clone()));
            let subst: HashMap<String, Ty> = decl
                .generics
                .iter()
                .map(|g| g.name.clone())
                .zip(args.iter().cloned())
                .collect();
            let saved = std::mem::replace(&mut self.cur_subst, subst);
            let mut fields = Vec::new();
            let mut failure = None;
            for f in &decl.fields {
                match self.lower(&f.ty) {
                    Ok(t) => fields.push((f.name.clone(), t)),
                    Err(e) => {
                        failure = Some(e);
                        break;
                    }
                }
            }
            self.cur_subst = saved;
            if let Some(e) = failure {
                return Err(e);
            }
            self.structs.insert(inst.clone(), fields);
        }
        Ok(Ty::Struct(inst))
    }

    fn instantiate_enum(&mut self, tpl: &str, args: Vec<Ty>) -> R<Ty> {
        let decl = match self.enum_templates.get(tpl) {
            Some(d) => d.clone(),
            None => return self.err(format!("`{}` no es un enum genérico", tpl)),
        };
        if decl.generics.len() != args.len() {
            return self.err(format!(
                "`{}` espera {} tipo(s) genérico(s), pero recibió {}",
                tpl,
                decl.generics.len(),
                args.len()
            ));
        }
        let parts: Vec<String> = args.iter().map(mangle).collect();
        let inst = format!("{}_{}", tpl, parts.join("_"));
        if !self.enum_names.contains(&inst) {
            self.enum_names.insert(inst.clone());
            self.instances
                .insert(inst.clone(), (tpl.to_string(), args.clone()));
            let subst: HashMap<String, Ty> = decl
                .generics
                .iter()
                .map(|g| g.name.clone())
                .zip(args.iter().cloned())
                .collect();
            let saved = std::mem::replace(&mut self.cur_subst, subst);
            let mut variants = Vec::new();
            let mut failure = None;
            'vars: for v in &decl.variants {
                let mut tys = Vec::new();
                for vf in &v.fields {
                    match self.lower(&vf.ty) {
                        Ok(t) => tys.push(t),
                        Err(e) => {
                            failure = Some(e);
                            break 'vars;
                        }
                    }
                }
                variants.push((v.name.clone(), tys));
            }
            self.cur_subst = saved;
            if let Some(e) = failure {
                return Err(e);
            }
            self.enums.insert(inst.clone(), variants);
        }
        Ok(Ty::Enum(inst))
    }

    /// Instancia de una función genérica para unos tipos concretos.
    fn instantiate_fn(&mut self, decl: &FnDecl, subst: &HashMap<String, Ty>) -> R<FnDef> {
        let order: Vec<Ty> = decl
            .generics
            .iter()
            .map(|g| subst.get(&g.name).cloned().unwrap_or(Ty::Unit))
            .collect();
        let parts: Vec<String> = order.iter().map(mangle).collect();
        let key = format!("{}<{}>", decl.name, parts.join(","));
        if let Some(d) = self.inst_fns.get(&key) {
            return Ok(d.clone());
        }
        let c_name = format!("lg_{}__{}", decl.name, parts.join("_"));
        let saved = std::mem::replace(&mut self.cur_subst, subst.clone());
        let def = self.build_def(decl, None, c_name);
        self.cur_subst = saved;
        let def = def?;
        self.inst_fns.insert(key, def.clone());
        self.pending
            .push((decl.clone(), def.clone(), subst.clone()));
        Ok(def)
    }

    fn call_external_generic(
        &mut self,
        module: &str,
        decl: &FnDecl,
        args: &[Arg],
        expected: Option<&Ty>,
    ) -> R<Val> {
        if decl.params.iter().any(|p| p.name == "self") {
            return self.err("los métodos externos genéricos aún no tienen ABI especializado");
        }
        if decl.params.len() != args.len() {
            return self.err(format!(
                "{}.{} espera {} argumento(s), pero recibió {}",
                module,
                decl.name,
                decl.params.len(),
                args.len()
            ));
        }
        let generics: Vec<String> = decl.generics.iter().map(|g| g.name.clone()).collect();
        let mut vals = Vec::new();
        for arg in args {
            vals.push(self.expr(&arg.value, None)?);
        }
        let mut subst = HashMap::new();
        for (param, value) in decl.params.iter().zip(vals.iter()) {
            let pattern = match &param.ty {
                Some(t) => t,
                None => return self.err(format!("parámetro externo {} sin tipo", param.name)),
            };
            if !self.match_type(pattern, &value.ty, &generics, &mut subst) {
                return self.err(format!(
                    "no se pueden inferir los tipos genéricos de {}.{} desde {}",
                    module, decl.name, param.name
                ));
            }
        }
        if let (Some(ret_pattern), Some(expected_ty)) = (&decl.ret, expected) {
            if !self.match_type(ret_pattern, expected_ty, &generics, &mut subst) {
                return self.err(format!(
                    "tipo esperado incompatible con el retorno de {}.{}",
                    module, decl.name
                ));
            }
        }
        if generics.iter().any(|g| !subst.contains_key(g)) {
            return self.err(format!(
                "no se pueden inferir todos los parámetros genéricos de {}.{}",
                module, decl.name
            ));
        }

        let ordered: Vec<Ty> = generics.iter().map(|g| subst[g].clone()).collect();
        let suffix = ordered.iter().map(mangle).collect::<Vec<_>>().join("_");
        let key = format!("{}::{}<{}>", module, decl.name, suffix);
        let def = if let Some(def) = self.external_instances.get(&key) {
            def.clone()
        } else {
            let symbol = format!("{}__{}", ffi_symbol(module, None, &decl.name), suffix);
            let saved = std::mem::replace(&mut self.cur_subst, subst);
            let lowered = self.external_fn_def(decl, symbol);
            self.cur_subst = saved;
            let def = lowered?;
            let proto = self.external_proto(&def)?;
            self.protos.push_str(&proto);
            self.ffi_protos.push_str(&proto);
            self.external_instances.insert(key, def.clone());
            def
        };
        self.call_def_vals(&def, None, vals)
    }

    fn call_generic(&mut self, decl: &FnDecl, args: &[Arg], expected: Option<&Ty>) -> R<Val> {
        if decl.params.len() != args.len() {
            return self.err(format!(
                "`{}` espera {} argumento(s), pero recibió {}",
                decl.name,
                decl.params.len(),
                args.len()
            ));
        }
        let generics: Vec<String> = decl.generics.iter().map(|g| g.name.clone()).collect();
        let mut vals = Vec::new();
        for a in args {
            vals.push(self.expr(&a.value, None)?);
        }
        let mut subst: HashMap<String, Ty> = HashMap::new();
        for (p, v) in decl.params.iter().zip(vals.iter()) {
            let tr = match &p.ty {
                Some(t) => t,
                None => return self.err(format!("el parámetro `{}` no tiene tipo", p.name)),
            };
            if !self.match_type(tr, &v.ty, &generics, &mut subst) {
                return self.err(format!(
                    "no se pueden inferir los tipos genéricos de `{}`: el argumento `{}` no coincide",
                    decl.name, p.name
                ));
            }
        }
        if let (Some(rt), Some(exp)) = (&decl.ret, expected) {
            let _ = self.match_type(rt, exp, &generics, &mut subst);
        }
        for g in &generics {
            if !subst.contains_key(g) {
                return self.err(format!(
                    "no se puede inferir el tipo `{}` de `{}`; pásalo en un argumento o anota el tipo del resultado",
                    g, decl.name
                ));
            }
        }
        let def = self.instantiate_fn(decl, &subst)?;
        self.call_def_vals(&def, None, vals)
    }

    fn generic_struct_ctor(&mut self, tpl: &str, args: &[Arg], expected: Option<&Ty>) -> R<Val> {
        if let Some(Ty::Struct(inst)) = expected {
            let same = self.instances.get(inst).is_some_and(|(t, _)| t == tpl);
            if same {
                let inst = inst.clone();
                return self.struct_ctor(&inst, args);
            }
        }
        let decl = match self.struct_templates.get(tpl) {
            Some(d) => d.clone(),
            None => return self.err(format!("`{}` no es un struct genérico", tpl)),
        };
        if decl.fields.len() != args.len() {
            return self.err(format!(
                "`{}` tiene {} campo(s), pero se pasaron {}",
                tpl,
                decl.fields.len(),
                args.len()
            ));
        }
        let generics: Vec<String> = decl.generics.iter().map(|g| g.name.clone()).collect();
        let mut vals = Vec::new();
        for a in args {
            vals.push(self.expr(&a.value, None)?);
        }
        let mut subst: HashMap<String, Ty> = HashMap::new();
        for (f, v) in decl.fields.iter().zip(vals.iter()) {
            if !self.match_type(&f.ty, &v.ty, &generics, &mut subst) {
                return self.err(format!(
                    "no se pueden inferir los tipos genéricos de `{}`: el campo `{}` no coincide",
                    tpl, f.name
                ));
            }
        }
        let mut targs = Vec::new();
        for g in &generics {
            match subst.get(g) {
                Some(t) => targs.push(t.clone()),
                None => {
                    return self.err(format!(
                        "no se puede inferir el tipo `{}` de `{}`; anota el tipo de la variable",
                        g, tpl
                    ))
                }
            }
        }
        let ty = self.instantiate_struct(tpl, targs)?;
        let inst = match &ty {
            Ty::Struct(n) => n.clone(),
            _ => return self.err("tipo interno inválido"),
        };
        self.struct_ctor_vals(&inst, vals)
    }

    fn generic_enum_ctor(
        &mut self,
        tpl: &str,
        v: &str,
        args: &[Arg],
        expected: Option<&Ty>,
    ) -> R<Val> {
        if let Some(Ty::Enum(inst)) = expected {
            let same = self.instances.get(inst).is_some_and(|(t, _)| t == tpl);
            if same {
                let inst = inst.clone();
                return self.enum_ctor(&inst, v, args);
            }
        }
        let decl = match self.enum_templates.get(tpl) {
            Some(d) => d.clone(),
            None => return self.err(format!("`{}` no es un enum genérico", tpl)),
        };
        let variant = match decl.variants.iter().find(|x| x.name == v) {
            Some(x) => x.clone(),
            None => return self.err(format!("el enum `{}` no tiene la variante `{}`", tpl, v)),
        };
        if variant.fields.len() != args.len() {
            return self.err(format!(
                "la variante `{}` tiene {} campo(s), pero se pasaron {}",
                v,
                variant.fields.len(),
                args.len()
            ));
        }
        let generics: Vec<String> = decl.generics.iter().map(|g| g.name.clone()).collect();
        let mut vals = Vec::new();
        for a in args {
            vals.push(self.expr(&a.value, None)?);
        }
        let mut subst: HashMap<String, Ty> = HashMap::new();
        for (vf, val) in variant.fields.iter().zip(vals.iter()) {
            if !self.match_type(&vf.ty, &val.ty, &generics, &mut subst) {
                return self.err(format!(
                    "no se pueden inferir los tipos genéricos de `{}`: un argumento no coincide",
                    v
                ));
            }
        }
        let mut targs = Vec::new();
        for g in &generics {
            match subst.get(g) {
                Some(t) => targs.push(t.clone()),
                None => {
                    return self.err(format!(
                        "no se puede inferir el tipo `{}` de `{}`; anota el tipo de la variable",
                        g, v
                    ))
                }
            }
        }
        let ty = self.instantiate_enum(tpl, targs)?;
        let inst = match &ty {
            Ty::Enum(n) => n.clone(),
            _ => return self.err("tipo interno inválido"),
        };
        self.enum_ctor_vals(&inst, v, vals)
    }

    /// Llamadas a la librería estándar de confianza (`import fs`). Las funciones
    /// C del runtime usan parámetros de salida; aquí se envuelven en un Result.
    fn std_call(&mut self, module: &str, name: &str, args: &[Arg]) -> R<Val> {
        match (module, name) {
            ("fs", "exists") => {
                if args.len() != 1 {
                    return self.err("`fs.exists` recibe una ruta");
                }
                let p = self.expr(&args[0].value, Some(&Ty::Str))?;
                let c = self.borrow_all(vec![p], &Ty::Bool, |n| format!("lg_fs_exists({})", n[0]));
                Ok(self.stat(c, Ty::Bool))
            }
            ("fs", "read_to_string") => {
                if args.len() != 1 {
                    return self.err("`fs.read_to_string` recibe una ruta");
                }
                let p = self.expr(&args[0].value, Some(&Ty::Str))?;
                let rty = Ty::Result(Box::new(Ty::Str), Box::new(Ty::Error));
                let rc = self.cty(&rty);
                let t = self.fresh();
                let c = self.borrow_all(vec![p], &rty, |n| {
                    format!(
                        "({{ {rc} {t}; memset(&{t}, 0, sizeof {t}); lg_str o_; lg_Error e_; if (lg_fs_read_to_string({p}, &o_, &e_)) {{ {t}.ok = true; {t}.as.ok_v = o_; }} else {{ {t}.ok = false; {t}.as.err_v = e_; }} {t}; }})",
                        p = n[0]
                    )
                });
                Ok(self.fresh_val(c, rty))
            }
            ("fs", "write") => {
                if args.len() != 2 {
                    return self.err("`fs.write` recibe una ruta y el contenido");
                }
                let p = self.expr(&args[0].value, Some(&Ty::Str))?;
                let d = self.expr(&args[1].value, Some(&Ty::Str))?;
                let rty = Ty::Result(Box::new(Ty::Unit), Box::new(Ty::Error));
                let rc = self.cty(&rty);
                let t = self.fresh();
                let c = self.borrow_all(vec![p, d], &rty, |n| {
                    format!(
                        "({{ {rc} {t}; memset(&{t}, 0, sizeof {t}); lg_Error e_; if (lg_fs_write({p}, {d}, &e_)) {{ {t}.ok = true; {t}.as.ok_v = 0; }} else {{ {t}.ok = false; {t}.as.err_v = e_; }} {t}; }})",
                        p = n[0],
                        d = n[1]
                    )
                });
                Ok(self.fresh_val(c, rty))
            }
            ("net", "listen") => {
                if args.len() != 2 {
                    return self.err("`net.listen` recibe una dirección IPv4 y un puerto");
                }
                let h = self.expr(&args[0].value, Some(&Ty::Str))?;
                let p = self.expr(&args[1].value, Some(&Ty::Int))?;
                let rty = Ty::Result(
                    Box::new(Ty::Handle("Listener".to_string())),
                    Box::new(Ty::Error),
                );
                let rc = self.cty(&rty);
                let t = self.fresh();
                let c = self.borrow_all(vec![h, p], &rty, |n| {
                    format!(
                        "({{ {rc} {t}; memset(&{t}, 0, sizeof {t}); lg_Listener o_; lg_Error e_; if (lg_net_listen({h}, {p}, &o_, &e_)) {{ {t}.ok = true; {t}.as.ok_v = o_; }} else {{ {t}.ok = false; {t}.as.err_v = e_; }} {t}; }})",
                        h = n[0],
                        p = n[1]
                    )
                });
                Ok(self.fresh_val(c, rty))
            }
            _ => self.err(format!(
                "`{}.{}` no existe en la librería estándar de confianza",
                module, name
            )),
        }
    }

    fn pick_method(&self, tn: &str, name: &str) -> Option<FnDef> {
        match self.methods.get(&(tn.to_string(), name.to_string())) {
            Some(v) if !v.is_empty() => Some(v[0].clone()),
            _ => None,
        }
    }

    fn method_call(&mut self, obj: &Expr, name: &str, args: &[Arg]) -> R<Val> {
        if let Expr::Name(o) = obj {
            if self.lookup(o).is_none() {
                if self.std_modules.contains(o) {
                    return self.std_call(o, name, args);
                }
                if self.external_modules.contains(o) {
                    if let Some(def) = self
                        .external_fns
                        .get(&(o.clone(), name.to_string()))
                        .cloned()
                    {
                        return self.call_def(&def, None, args);
                    }
                    if let Some(decl) = self
                        .external_generic_fns
                        .get(&(o.clone(), name.to_string()))
                        .cloned()
                    {
                        return self.call_external_generic(o, &decl, args, None);
                    }
                    return self.err(format!(
                        "función externa {}.{} sin símbolo ABI verificable",
                        o, name
                    ));
                }
                if self.enum_names.contains(o) {
                    return self.enum_ctor(o, name, args);
                }
                if self.enum_templates.contains_key(o) {
                    return self.generic_enum_ctor(o, name, args, None);
                }
                if self.struct_names.contains(o) {
                    return match self.pick_method(o, name) {
                        Some(def) => self.call_def(&def, None, args),
                        None => self.err(format!("el tipo `{}` no tiene la función `{}`", o, name)),
                    };
                }
            }
        }
        let ov = self.expr(obj, None)?;
        let ot = ov.ty.clone();
        match &ot {
            Ty::Struct(tn) | Ty::Enum(tn) => {
                if let Some(def) = self.pick_method(tn, name) {
                    if !def.has_self {
                        return self.err(format!(
                            "`{}.{}` es una función asociada, no un método",
                            tn, name
                        ));
                    }
                    return self.call_def(&def, Some(ov), args);
                }
                if tn == "Request" && name == "header" {
                    if args.len() != 1 {
                        return self.err("`header` recibe el nombre de la cabecera");
                    }
                    let nv = self.expr(&args[0].value, Some(&Ty::Str))?;
                    let oty = Ty::Option(Box::new(Ty::Str));
                    let oc = self.cty(&oty);
                    let t = self.fresh();
                    let c = self.borrow_all(vec![ov, nv], &oty, |n| {
                        format!(
                            "({{ {oc} {t}; memset(&{t}, 0, sizeof {t}); lg_str o_; if (lg_net_header({r}.f_headers, {nm}, &o_)) {{ {t}.is_some = true; {t}.value = o_; }} {t}; }})",
                            r = n[0],
                            nm = n[1]
                        )
                    });
                    return Ok(self.fresh_val(c, oty));
                }
                if name == "clone" && args.is_empty() {
                    return self.clone_value(ov);
                }
                self.err(format!("el tipo `{}` no tiene el método `{}`", tn, name))
            }
            Ty::Str => match name {
                "len" => {
                    let c = self.borrow_all(vec![ov], &Ty::Int, |n| format!("{}.len", n[0]));
                    Ok(self.stat(c, Ty::Int))
                }
                "is_empty" => {
                    let c =
                        self.borrow_all(vec![ov], &Ty::Bool, |n| format!("({}.len == 0)", n[0]));
                    Ok(self.stat(c, Ty::Bool))
                }
                "clone" => self.clone_value(ov),
                "to_int" if args.is_empty() => {
                    let rty = Ty::Result(Box::new(Ty::Int), Box::new(Ty::Error));
                    let rc = self.cty(&rty);
                    let t = self.fresh();
                    let c = self.borrow_all(vec![ov], &rty, |n| {
                        format!(
                            "({{ {rc} {t}; memset(&{t}, 0, sizeof {t}); int64_t o_; lg_Error e_; if (lg_str_to_int({s}, &o_, &e_)) {{ {t}.ok = true; {t}.as.ok_v = o_; }} else {{ {t}.ok = false; {t}.as.err_v = e_; }} {t}; }})",
                            s = n[0]
                        )
                    });
                    Ok(self.fresh_val(c, rty))
                }
                "to_int" => self.err("`to_int` no recibe argumentos"),
                _ => self.err(format!("método de texto no soportado: `{}`", name)),
            },
            Ty::ExternHandle(tn) => {
                if name == "clone" && args.is_empty() {
                    return self.clone_value(ov);
                }
                if let Some(def) = self.pick_method(tn, name) {
                    self.call_def(&def, Some(ov), args)
                } else {
                    self.err(format!(
                        "el handle externo {} no declara el método {}",
                        tn, name
                    ))
                }
            }
            Ty::Handle(h) => match (h.as_str(), name) {
                ("Listener", "accept") => {
                    if !args.is_empty() {
                        return self.err("`accept` no recibe argumentos");
                    }
                    let rty = Ty::Result(
                        Box::new(Ty::Handle("Conn".to_string())),
                        Box::new(Ty::Error),
                    );
                    let rc = self.cty(&rty);
                    let t = self.fresh();
                    let c = self.borrow_all(vec![ov], &rty, |n| {
                        format!(
                            "({{ {rc} {t}; memset(&{t}, 0, sizeof {t}); lg_Conn o_; lg_Error e_; if (lg_net_accept({l}, &o_, &e_)) {{ {t}.ok = true; {t}.as.ok_v = o_; }} else {{ {t}.ok = false; {t}.as.err_v = e_; }} {t}; }})",
                            l = n[0]
                        )
                    });
                    Ok(self.fresh_val(c, rty))
                }
                ("Conn", "read_request") => {
                    if !args.is_empty() {
                        return self.err("`read_request` no recibe argumentos");
                    }
                    let req = Ty::Struct("Request".to_string());
                    self.cty(&req);
                    let rty = Ty::Result(Box::new(req), Box::new(Ty::Error));
                    let rc = self.cty(&rty);
                    let t = self.fresh();
                    let c = self.borrow_all(vec![ov], &rty, |n| {
                        format!(
                            "({{ {rc} {t}; memset(&{t}, 0, sizeof {t}); lg_str m_, p_, h_, b_; lg_Error e_; if (lg_net_read_request({c}, &m_, &p_, &h_, &b_, &e_)) {{ {t}.ok = true; {t}.as.ok_v = ((lg_Request){{ .f_method = m_, .f_path = p_, .f_body = b_, .f_headers = h_ }}); }} else {{ {t}.ok = false; {t}.as.err_v = e_; }} {t}; }})",
                            c = n[0]
                        )
                    });
                    Ok(self.fresh_val(c, rty))
                }
                ("Conn", "respond") => {
                    if args.len() != 2 {
                        return self.err("`respond` recibe un código de estado y el cuerpo");
                    }
                    let s = self.expr(&args[0].value, Some(&Ty::Int))?;
                    let b = self.expr(&args[1].value, Some(&Ty::Str))?;
                    let rty = Ty::Result(Box::new(Ty::Unit), Box::new(Ty::Error));
                    let rc = self.cty(&rty);
                    let t = self.fresh();
                    let c = self.borrow_all(vec![ov, s, b], &rty, |n| {
                        format!(
                            "({{ {rc} {t}; memset(&{t}, 0, sizeof {t}); lg_Error e_; if (lg_net_respond({c}, {s}, {b}, &e_)) {{ {t}.ok = true; {t}.as.ok_v = 0; }} else {{ {t}.ok = false; {t}.as.err_v = e_; }} {t}; }})",
                            c = n[0],
                            s = n[1],
                            b = n[2]
                        )
                    });
                    Ok(self.fresh_val(c, rty))
                }
                ("Conn", "respond_with") => {
                    if args.len() != 3 {
                        return self
                            .err("`respond_with` recibe estado, tipo de contenido y cuerpo");
                    }
                    let s = self.expr(&args[0].value, Some(&Ty::Int))?;
                    let ct = self.expr(&args[1].value, Some(&Ty::Str))?;
                    let b = self.expr(&args[2].value, Some(&Ty::Str))?;
                    let rty = Ty::Result(Box::new(Ty::Unit), Box::new(Ty::Error));
                    let rc = self.cty(&rty);
                    let t = self.fresh();
                    let c = self.borrow_all(vec![ov, s, ct, b], &rty, |n| {
                        format!(
                            "({{ {rc} {t}; memset(&{t}, 0, sizeof {t}); lg_Error e_; if (lg_net_respond_with({c}, {s}, {ct}, {b}, &e_)) {{ {t}.ok = true; {t}.as.ok_v = 0; }} else {{ {t}.ok = false; {t}.as.err_v = e_; }} {t}; }})",
                            c = n[0],
                            s = n[1],
                            ct = n[2],
                            b = n[3]
                        )
                    });
                    Ok(self.fresh_val(c, rty))
                }
                _ => self.err(format!("método no soportado en `{}`: `{}`", h, name)),
            },
            Ty::Map(kt, vt) => {
                let kt = (**kt).clone();
                let vt = (**vt).clone();
                let mc = self.cty(&ot);
                match name {
                    "len" => {
                        let c = self.borrow_all(vec![ov], &Ty::Int, |n| format!("{}.len", n[0]));
                        Ok(self.stat(c, Ty::Int))
                    }
                    "is_empty" => {
                        let c = self
                            .borrow_all(vec![ov], &Ty::Bool, |n| format!("({}.len == 0)", n[0]));
                        Ok(self.stat(c, Ty::Bool))
                    }
                    "contains_key" => {
                        if args.len() != 1 {
                            return self.err("`contains_key` recibe una clave");
                        }
                        let kv = self.expr(&args[0].value, Some(&kt))?;
                        let c = self.borrow_all(vec![ov, kv], &Ty::Bool, |n| {
                            format!("{}_contains_key({}, {})", mc, n[0], n[1])
                        });
                        Ok(self.stat(c, Ty::Bool))
                    }
                    "get" => {
                        if args.len() != 1 {
                            return self.err("`get` recibe una clave");
                        }
                        if !self.cloneable(&vt) {
                            return self.err("Map.get requiere que el valor almacenado sea clonable; usa remove para transferirlo");
                        }
                        let kv = self.expr(&args[0].value, Some(&kt))?;
                        let oty = Ty::Option(Box::new(vt));
                        self.cty(&oty);
                        let c = self.borrow_all(vec![ov, kv], &oty, |n| {
                            format!("{}_get({}, {})", mc, n[0], n[1])
                        });
                        Ok(self.fresh_val(c, oty))
                    }
                    "insert" => {
                        if args.len() != 2 {
                            return self.err("`insert` recibe una clave y un valor");
                        }
                        if ov.k == K::Temp {
                            return self.err("no se puede hacer `insert` sobre un mapa temporal");
                        }
                        let kv = self.expr(&args[0].value, Some(&kt))?;
                        let vv = self.expr(&args[1].value, Some(&vt))?;
                        let kc = self.consume(kv);
                        let vc = self.consume(vv);
                        Ok(self.stat(format!("{}_set(&{}, {}, {})", mc, ov.c, kc, vc), Ty::Unit))
                    }
                    "remove" => {
                        if args.len() != 1 {
                            return self.err("`remove` recibe una clave");
                        }
                        if ov.k == K::Temp {
                            return self.err("no se puede hacer `remove` sobre un mapa temporal");
                        }
                        let kv = self.expr(&args[0].value, Some(&kt))?;
                        let oty = Ty::Option(Box::new(vt));
                        self.cty(&oty);
                        let place = ov.c.clone();
                        let c = self.borrow_all(vec![kv], &oty, |n| {
                            format!("{}_remove(&{}, {})", mc, place, n[0])
                        });
                        Ok(self.fresh_val(c, oty))
                    }
                    "keys" => {
                        let lty = Ty::List(Box::new(kt));
                        self.cty(&lty);
                        let c =
                            self.borrow_all(vec![ov], &lty, |n| format!("{}_keys({})", mc, n[0]));
                        Ok(self.fresh_val(c, lty))
                    }
                    "values" => {
                        if !self.cloneable(&vt) {
                            return self
                                .err("Map.values requiere que el valor almacenado sea clonable");
                        }
                        let lty = Ty::List(Box::new(vt));
                        self.cty(&lty);
                        let c =
                            self.borrow_all(vec![ov], &lty, |n| format!("{}_values({})", mc, n[0]));
                        Ok(self.fresh_val(c, lty))
                    }
                    "clear" => {
                        if ov.k == K::Temp {
                            return self.err("no se puede hacer `clear` sobre un mapa temporal");
                        }
                        Ok(self.stat(format!("{}_clear(&{})", mc, ov.c), Ty::Unit))
                    }
                    "clone" => self.clone_value(ov),
                    _ => self.err(format!("método de Map no soportado: `{}`", name)),
                }
            }
            Ty::List(et) => {
                let et = (**et).clone();
                let lc = self.cty(&ot);
                match name {
                    "len" => {
                        let c = self.borrow_all(vec![ov], &Ty::Int, |n| format!("{}.len", n[0]));
                        Ok(self.stat(c, Ty::Int))
                    }
                    "is_empty" => {
                        let c = self
                            .borrow_all(vec![ov], &Ty::Bool, |n| format!("({}.len == 0)", n[0]));
                        Ok(self.stat(c, Ty::Bool))
                    }
                    "push" => {
                        if args.len() != 1 {
                            return self.err("`push` recibe un argumento");
                        }
                        if ov.k == K::Temp {
                            return self.err("no se puede hacer `push` sobre una lista temporal");
                        }
                        let v = self.expr(&args[0].value, Some(&et))?;
                        let c = self.consume(v);
                        Ok(self.stat(format!("{}_push(&{}, {})", lc, ov.c, c), Ty::Unit))
                    }
                    "pop" => {
                        if ov.k == K::Temp {
                            return self.err("no se puede hacer `pop` sobre una lista temporal");
                        }
                        let oty = Ty::Option(Box::new(et));
                        self.cty(&oty);
                        Ok(self.fresh_val(format!("{}_pop(&{})", lc, ov.c), oty))
                    }
                    "clear" => {
                        if ov.k == K::Temp {
                            return self.err("no se puede hacer `clear` sobre una lista temporal");
                        }
                        Ok(self.stat(format!("{}_clear(&{})", lc, ov.c), Ty::Unit))
                    }
                    "get" => {
                        if args.len() != 1 {
                            return self.err("`get` recibe un índice");
                        }
                        if !self.cloneable(&et) {
                            return self.err("List.get requiere elementos clonables; usa pop para transferir el elemento final");
                        }
                        let iv = self.expr(&args[0].value, Some(&Ty::Int))?;
                        let oty = Ty::Option(Box::new(et));
                        self.cty(&oty);
                        let c = self.borrow_all(vec![ov, iv], &oty, |n| {
                            format!("{}_get({}, {})", lc, n[0], n[1])
                        });
                        Ok(self.fresh_val(c, oty))
                    }
                    "contains" => {
                        if args.len() != 1 {
                            return self.err("`contains` recibe un valor");
                        }
                        if !matches!(et, Ty::Int | Ty::Float | Ty::Bool | Ty::Str) {
                            return self.err(
                                "`contains` solo soporta listas de Int, Float, Bool o String por ahora",
                            );
                        }
                        let v = self.expr(&args[0].value, Some(&et))?;
                        let c = self.borrow_all(vec![ov, v], &Ty::Bool, |n| {
                            format!("{}_contains({}, {})", lc, n[0], n[1])
                        });
                        Ok(self.stat(c, Ty::Bool))
                    }
                    "clone" => self.clone_value(ov),
                    _ => self.err(format!("método de List no soportado: `{}`", name)),
                }
            }
            Ty::Option(inner) => {
                let ct = self.cty(&ot);
                let inner_ty = (**inner).clone();
                match name {
                    "is_some" => {
                        let c =
                            self.borrow_all(vec![ov], &Ty::Bool, |n| format!("{}.is_some", n[0]));
                        Ok(self.stat(c, Ty::Bool))
                    }
                    "is_none" => {
                        let c = self
                            .borrow_all(vec![ov], &Ty::Bool, |n| format!("(!{}.is_some)", n[0]));
                        Ok(self.stat(c, Ty::Bool))
                    }
                    "unwrap" => {
                        let oc = self.consume(ov);
                        let t = self.fresh();
                        Ok(self.fresh_val(
                            format!(
                                "({{ {} {} = {}; if (!{}.is_some) lg_panic(\"unwrap sobre None\"); {}.value; }})",
                                ct, t, oc, t, t
                            ),
                            inner_ty,
                        ))
                    }
                    "clone" => self.clone_value(ov),
                    _ => self.err(format!("método de Option no soportado: `{}`", name)),
                }
            }
            Ty::Result(t0, _) => {
                let ct = self.cty(&ot);
                let ok_ty = (**t0).clone();
                match name {
                    "is_ok" => {
                        let c = self.borrow_all(vec![ov], &Ty::Bool, |n| format!("{}.ok", n[0]));
                        Ok(self.stat(c, Ty::Bool))
                    }
                    "is_err" => {
                        let c = self.borrow_all(vec![ov], &Ty::Bool, |n| format!("(!{}.ok)", n[0]));
                        Ok(self.stat(c, Ty::Bool))
                    }
                    "unwrap" => {
                        let oc = self.consume(ov);
                        let t = self.fresh();
                        Ok(self.fresh_val(
                            format!(
                                "({{ {} {} = {}; if (!{}.ok) lg_panic(\"unwrap sobre Err\"); {}.as.ok_v; }})",
                                ct, t, oc, t, t
                            ),
                            ok_ty,
                        ))
                    }
                    "clone" => self.clone_value(ov),
                    _ => self.err(format!("método de Result no soportado: `{}`", name)),
                }
            }
            _ => self.err(format!("método `{}` sobre un tipo no soportado", name)),
        }
    }

    /// `x.clone()`: copia profunda (o la misma copia si el tipo no tiene memoria propia).
    fn clone_value(&mut self, v: Val) -> R<Val> {
        let ty = v.ty.clone();
        if self.droppable(&ty) && !self.cloneable(&ty) {
            return self.err(format!(
                "el tipo {} contiene recursos no clonables",
                mangle(&ty)
            ));
        }
        match self.glue_clone(&ty) {
            Some(cf) => {
                let c = self.borrow_all(vec![v], &ty, |n| format!("{}({})", cf, n[0]));
                Ok(self.fresh_val(c, ty))
            }
            None => Ok(self.stat(v.c, ty)),
        }
    }

    fn struct_ctor(&mut self, sn: &str, args: &[Arg]) -> R<Val> {
        let fields = self.structs.get(sn).cloned().unwrap_or_default();
        if fields.len() != args.len() {
            return self.err(format!(
                "`{}` tiene {} campo(s), pero se pasaron {}",
                sn,
                fields.len(),
                args.len()
            ));
        }
        let mut vals = Vec::new();
        for ((_, fty), a) in fields.iter().zip(args.iter()) {
            vals.push(self.expr(&a.value, Some(fty))?);
        }
        self.struct_ctor_vals(sn, vals)
    }

    fn struct_ctor_vals(&mut self, sn: &str, vals: Vec<Val>) -> R<Val> {
        let fields = self.structs.get(sn).cloned().unwrap_or_default();
        let ty = Ty::Struct(sn.to_string());
        let ct = self.cty(&ty);
        let mut inits = Vec::new();
        for ((fname, _), v) in fields.iter().zip(vals) {
            let c = self.consume(v);
            inits.push(format!(".f_{} = {}", fname, c));
        }
        let body = if inits.is_empty() {
            "0".to_string()
        } else {
            inits.join(", ")
        };
        Ok(self.fresh_val(format!("(({}){{ {} }})", ct, body), ty))
    }

    fn enum_ctor(&mut self, en: &str, v: &str, args: &[Arg]) -> R<Val> {
        let variants = self.enums.get(en).cloned().unwrap_or_default();
        let tys = match variants.iter().find(|(n, _)| n == v) {
            Some((_, t)) => t.clone(),
            None => return self.err(format!("el enum `{}` no tiene la variante `{}`", en, v)),
        };
        if tys.len() != args.len() {
            return self.err(format!(
                "la variante `{}` tiene {} campo(s), pero se pasaron {}",
                v,
                tys.len(),
                args.len()
            ));
        }
        let mut vals = Vec::new();
        for (t, a) in tys.iter().zip(args.iter()) {
            vals.push(self.expr(&a.value, Some(t))?);
        }
        self.enum_ctor_vals(en, v, vals)
    }

    fn enum_ctor_vals(&mut self, en: &str, v: &str, vals: Vec<Val>) -> R<Val> {
        let ty = Ty::Enum(en.to_string());
        self.cty(&ty);
        let mut cargs = Vec::new();
        for val in vals {
            let c = self.consume(val);
            cargs.push(c);
        }
        let call = if cargs.is_empty() {
            format!("lg_{}_mk_{}()", en, v)
        } else {
            format!("lg_{}_mk_{}({})", en, v, cargs.join(", "))
        };
        Ok(self.fresh_val(call, ty))
    }

    fn builtin_variant(&mut self, f: &str, args: &[Arg], expected: Option<&Ty>) -> R<Val> {
        if args.len() != 1 {
            return self.err(format!("`{}` recibe un argumento", f));
        }
        match f {
            "Some" => {
                let inner_expected = match expected {
                    Some(Ty::Option(t)) => Some((**t).clone()),
                    _ => None,
                };
                let v = self.expr(&args[0].value, inner_expected.as_ref())?;
                let vt = v.ty.clone();
                let c = self.consume(v);
                let ty = match expected {
                    Some(Ty::Option(_)) => expected
                        .cloned()
                        .unwrap_or_else(|| Ty::Option(Box::new(vt.clone()))),
                    _ => Ty::Option(Box::new(vt)),
                };
                let name = self.cty(&ty);
                Ok(self.fresh_val(
                    format!("(({}){{ .is_some = true, .value = {} }})", name, c),
                    ty,
                ))
            }
            "Ok" | "Err" => {
                let (t, e) = match expected {
                    Some(Ty::Result(t, e)) => ((**t).clone(), (**e).clone()),
                    _ => {
                        return self.err(format!(
                            "no se puede inferir el tipo completo de `{}(...)`; anota el tipo de la variable o devuélvelo directamente",
                            f
                        ))
                    }
                };
                let ty = Ty::Result(Box::new(t.clone()), Box::new(e.clone()));
                let name = self.cty(&ty);
                if f == "Ok" {
                    let v = self.expr(&args[0].value, Some(&t))?;
                    let c = self.consume(v);
                    Ok(self.fresh_val(
                        format!("(({}){{ .ok = true, .as = {{ .ok_v = {} }} }})", name, c),
                        ty,
                    ))
                } else {
                    let v = self.expr(&args[0].value, Some(&e))?;
                    let c = self.consume(v);
                    Ok(self.fresh_val(
                        format!("(({}){{ .ok = false, .as = {{ .err_v = {} }} }})", name, c),
                        ty,
                    ))
                }
            }
            _ => self.err("variante interna desconocida"),
        }
    }

    fn builtin_print(&mut self, args: &[Arg]) -> R<Val> {
        if args.len() != 1 {
            return self.err("`print` recibe un argumento");
        }
        let v = self.expr(&args[0].value, None)?;
        let f = match &v.ty {
            Ty::Str => "lg_print_str",
            Ty::Int => "lg_print_int",
            Ty::Float => "lg_print_float",
            Ty::Bool => "lg_print_bool",
            _ => {
                return self.err("`print` solo soporta Int, Float, Bool y String; usa `to_string`")
            }
        };
        let c = self.borrow_all(vec![v], &Ty::Unit, |n| format!("{}({})", f, n[0]));
        Ok(self.stat(c, Ty::Unit))
    }

    fn builtin_to_string(&mut self, args: &[Arg]) -> R<Val> {
        if args.len() != 1 {
            return self.err("`to_string` recibe un argumento");
        }
        let v = self.expr(&args[0].value, None)?;
        match &v.ty {
            Ty::Str => self.clone_value(v),
            Ty::Int => Ok(self.fresh_val(format!("lg_int_to_str({})", v.c), Ty::Str)),
            Ty::Float => Ok(self.fresh_val(format!("lg_float_to_str({})", v.c), Ty::Str)),
            Ty::Bool => Ok(self.fresh_val(format!("lg_bool_to_str({})", v.c), Ty::Str)),
            _ => self.err("`to_string` solo soporta Int, Float, Bool y String"),
        }
    }

    fn convert_from(&self, src: &Ty, dst: &Ty, val: &str) -> R<String> {
        let tn = match dst {
            Ty::Struct(n) | Ty::Enum(n) => n.clone(),
            _ => return self.err("conversión de error no soportada para este tipo"),
        };
        let found = self
            .methods
            .get(&(tn.clone(), "from".to_string()))
            .and_then(|v| {
                v.iter()
                    .find(|d| d.params.first().map(|p| &p.2) == Some(src))
            });
        match found {
            Some(d) => Ok(format!("{}({})", d.c_name, val)),
            None => self.err(format!(
                "falta `impl From[...] for {}` para convertir el error",
                tn
            )),
        }
    }

    fn try_expr(&mut self, inner: &Expr) -> R<Val> {
        let iv = self.expr(inner, None)?;
        let it = iv.ty.clone();
        let ic = self.consume(iv);
        let tmp = self.fresh();
        let rv = self.fresh();
        let ret = self.cur_ret.clone();
        let ret_c = self.cty(&ret);
        let it_c = self.cty(&it);
        let drops = self.drops_from(0).join(" ");
        match (&it, &ret) {
            (Ty::Result(t, e), Ty::Result(_, re)) => {
                let err_val = format!("{}.as.err_v", tmp);
                let conv = if e == re {
                    err_val
                } else {
                    self.convert_from(e, re, &err_val)?
                };
                let c = format!(
                    "({{ {it_c} {tmp} = {ic}; if (!{tmp}.ok) {{ {ret_c} {rv} = (({ret_c}){{ .ok = false, .as = {{ .err_v = {conv} }} }}); {drops} return {rv}; }} {tmp}.as.ok_v; }})",
                );
                Ok(self.fresh_val(c, (**t).clone()))
            }
            (Ty::Option(t), Ty::Option(_)) => {
                let c = format!(
                    "({{ {it_c} {tmp} = {ic}; if (!{tmp}.is_some) {{ {ret_c} {rv} = (({ret_c}){{ .is_some = false }}); {drops} return {rv}; }} {tmp}.value; }})",
                );
                Ok(self.fresh_val(c, (**t).clone()))
            }
            _ => self.err(
                "`?` requiere que la función devuelva el mismo tipo (Result u Option) que la expresión",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use std::process::Command;

    #[test]
    fn reemplazo_de_drop_ignora_el_prototipo_y_reconoce_el_parametro() {
        let mut generated = String::from(
            "static inline void lg_drop_Box(lg_Box *value);\nstatic inline void lg_drop_Box(lg_Box *value) { old(); }\n",
        );
        assert!(
            replace_c_function_body(&mut generated, "lg_drop_Box", "value->field = 0;\n")
                .expect("reemplazo de Drop")
        );
        assert!(generated
            .contains("static inline void lg_drop_Box(lg_Box *value) {\nvalue->field = 0;\n}"));
    }

    fn parse(src: &str) -> Program {
        let tokens = Lexer::new(src).tokenize().expect("lexer");
        Parser::new(tokens).parse_program().expect("parser")
    }

    fn genera(src: &str) -> Result<String, Vec<CodegenError>> {
        generate(&parse(src))
    }

    #[test]
    fn verified_resource_emission_does_not_consult_provenance_frontend() {
        let program = parse(
            "struct Item:\n    value: String\n\nfn main():\n    item = Item(\"kept\")\n    print(item.value)\n",
        );
        let (type_errors, type_facts) = crate::typeck::analyze(&program);
        assert!(type_errors.is_empty(), "{type_errors:#?}");
        let (ownership_errors, ownership_facts) =
            crate::checker::check_program_with_facts(&program, type_facts.clone());
        assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");
        let module = crate::ir_lowering::lower(&program, &type_facts, &ownership_facts)
            .expect("frontend verificado");
        let backend = crate::verified_backend::VerifiedBackendModule::lower_and_verify(module)
            .expect("bundle Resource verificado");
        let expected = generate_from_verified_backend(&backend).expect("C canónico");

        let mut resources = backend.resources().clone();
        resources.source = crate::verified_ir::FrontendModule::default();
        let mut low_level = backend.resource_low_level().clone();
        low_level.source = crate::verified_ir::FrontendModule::default();
        let detached = emit_resource_module(&resources, backend.drop_plans(), Some(&low_level))
            .expect("la emisión consume únicamente Resource verificada");
        assert_eq!(detached, expected);
    }

    /// Verifica, genera, compila con `cc` y ejecuta. `None` si no hay `cc`.
    /// Devuelve (stdout, stderr, éxito). Con `asan`, compila con AddressSanitizer
    /// (si el compilador no lo soporta, vuelve a compilar sin él).
    fn construye_y_ejecuta(src: &str, nombre: &str, asan: bool) -> Option<(String, String, bool)> {
        if Command::new("cc").arg("--version").output().is_err() {
            return None;
        }
        let programa = parse(src);
        let (terr, facts) = crate::typeck::analyze(&programa);
        assert!(terr.is_empty(), "{:?}", terr);
        let oerr = crate::checker::check_program_with(&programa, facts);
        assert!(oerr.is_empty(), "{:?}", oerr);
        let c = generate(&programa).expect("codegen");

        let dir =
            std::env::temp_dir().join(format!("lenguaje_test_{}_{}", nombre, std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cpath = dir.join(format!("{}.c", nombre));
        let exe = dir.join(nombre);
        std::fs::write(&cpath, &c).unwrap();

        let mut compilado = false;
        if asan {
            let out = Command::new("cc")
                .args(["-std=gnu11", "-g", "-fsanitize=address,undefined", "-o"])
                .arg(&exe)
                .arg(&cpath)
                .output()
                .unwrap();
            compilado = out.status.success();
        }
        if !compilado {
            let out = Command::new("cc")
                .args(["-std=gnu11", "-O1", "-o"])
                .arg(&exe)
                .arg(&cpath)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "cc falló:\n{}\n--- C generado ---\n{}",
                String::from_utf8_lossy(&out.stderr),
                c
            );
        }
        let run = Command::new(&exe)
            .env("ASAN_OPTIONS", "detect_leaks=1")
            .output()
            .unwrap();
        Some((
            String::from_utf8_lossy(&run.stdout).to_string(),
            String::from_utf8_lossy(&run.stderr).to_string(),
            run.status.success(),
        ))
    }

    /// Verifica, genera y compila; devuelve la ruta del ejecutable (None si no hay `cc`).
    fn construye_exe(src: &str, nombre: &str, asan: bool) -> Option<std::path::PathBuf> {
        if Command::new("cc").arg("--version").output().is_err() {
            return None;
        }
        let programa = parse(src);
        let (terr, facts) = crate::typeck::analyze(&programa);
        assert!(terr.is_empty(), "{:?}", terr);
        let oerr = crate::checker::check_program_with(&programa, facts);
        assert!(oerr.is_empty(), "{:?}", oerr);
        let c = generate(&programa).expect("codegen");
        let dir =
            std::env::temp_dir().join(format!("lenguaje_exe_{}_{}", nombre, std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cpath = dir.join(format!("{}.c", nombre));
        let exe = dir.join(nombre);
        std::fs::write(&cpath, &c).unwrap();
        let mut compilado = false;
        if asan {
            let out = Command::new("cc")
                .args(["-std=gnu11", "-g", "-fsanitize=address,undefined", "-o"])
                .arg(&exe)
                .arg(&cpath)
                .output()
                .unwrap();
            compilado = out.status.success();
        }
        if !compilado {
            let out = Command::new("cc")
                .args(["-std=gnu11", "-O1", "-o"])
                .arg(&exe)
                .arg(&cpath)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "cc falló:\n{}\n--- C generado ---\n{}",
                String::from_utf8_lossy(&out.stderr),
                c
            );
        }
        Some(exe)
    }

    #[test]
    fn net_se_traduce_a_funciones_del_runtime() {
        let src = "import net\n\nfn main() -> Result[Unit, Error]:\n    srv = net.listen(\"127.0.0.1\", 9000)?\n    conn = srv.accept()?\n    req = conn.read_request()?\n    conn.respond(200, req.path)?\n    return Ok(unit)\n";
        let c = genera(src).expect("codegen");
        assert!(c.contains("lg_net_listen("), "{}", c);
        assert!(c.contains("lg_net_accept("), "{}", c);
        assert!(c.contains("lg_net_read_request("), "{}", c);
        assert!(c.contains("lg_net_respond("), "{}", c);
        assert!(c.contains("lg_drop_Conn(&v_conn)"), "{}", c);
        assert!(c.contains("lg_drop_Listener(&v_srv)"), "{}", c);
    }

    #[test]
    fn el_servidor_http_atiende_peticiones_reales_sin_fugas() {
        use std::io::{Read, Write};
        use std::net::TcpStream;
        use std::process::Stdio;
        use std::time::Duration;

        let src = include_str!("../ejemplos/servidor.lang");
        let exe = match construye_exe(src, "servidor", true) {
            Some(e) => e,
            None => return,
        };
        let mut child = Command::new(&exe)
            .env("ASAN_OPTIONS", "detect_leaks=1")
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let pedir = |ruta: &str| -> String {
            for _ in 0..50 {
                if let Ok(mut s) = TcpStream::connect(("127.0.0.1", 18080)) {
                    s.set_read_timeout(Some(Duration::from_secs(5))).ok();
                    let req = format!("GET {} HTTP/1.1\r\nHost: prueba\r\n\r\n", ruta);
                    s.write_all(req.as_bytes()).unwrap();
                    let mut out = String::new();
                    s.read_to_string(&mut out).ok();
                    return out;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            String::new()
        };
        let r1 = pedir("/hola");
        let r2 = pedir("/otra");
        if r1.is_empty() || r2.is_empty() {
            let _ = child.kill();
        }
        let salida = child.wait_with_output().unwrap();
        let stderr = String::from_utf8_lossy(&salida.stderr).to_string();
        assert!(
            r1.contains("200 OK") && r1.contains("hola GET"),
            "{}\n{}",
            r1,
            stderr
        );
        assert!(
            r2.contains("404 Not Found") && r2.contains("no encontrado"),
            "{}\n{}",
            r2,
            stderr
        );
        assert!(salida.status.success(), "{}", stderr);
        assert!(!stderr.contains("Sanitizer"), "{}", stderr);
    }

    #[test]
    fn genera_funciones_enums_y_match() {
        let src = "enum Forma:\n    Circulo(Int)\n    Nada\n\nfn area(f: Forma) -> Int:\n    match f:\n        Circulo(r) -> 3 * r * r\n        Nada -> 0\n\nfn main():\n    print(to_string(area(Circulo(2))))\n";
        let c = genera(src).expect("codegen");
        assert!(c.contains("lg_Forma_mk_Circulo"), "{}", c);
        assert!(c.contains("lg_Forma_T_Nada"), "{}", c);
        assert!(c.contains("static int64_t lg_area(lg_Forma v_f)"), "{}", c);
        assert!(c.contains("int main(void)"), "{}", c);
    }

    #[test]
    fn parametros_mut_van_por_puntero() {
        let src = "struct C:\n    n: Int\n\nfn inc(c: mut C):\n    c.n = c.n + 1\n\nfn main():\n    var c = C(0)\n    inc(mut c)\n    print(to_string(c.n))\n";
        let c = genera(src).expect("codegen");
        assert!(c.contains("lg_C* v_c"), "{}", c);
        assert!(c.contains("(*v_c).f_n = "), "{}", c);
        assert!(c.contains("lg_inc(&v_c)"), "{}", c);
    }

    #[test]
    fn la_interrogacion_se_traduce_a_un_return_temprano() {
        let src = "fn a() -> Result[Int, Error]:\n    return Ok(1)\n\nfn b() -> Result[Int, Error]:\n    x = a()?\n    return Ok(x)\n\nfn main():\n    print(\"ok\")\n";
        let c = genera(src).expect("codegen");
        assert!(c.contains("if (!t_1.ok) {"), "{}", c);
    }

    #[test]
    fn los_textos_con_dueno_se_liberan_al_salir_del_ambito() {
        let src = "fn main():\n    s = \"a\" + \"b\"\n    print(s)\n";
        let c = genera(src).expect("codegen");
        assert!(c.contains("bool d_s = true;"), "{}", c);
        assert!(c.contains("if (d_s) lg_drop_str(&v_s);"), "{}", c);
    }

    #[test]
    fn mover_una_variable_apaga_su_bandera_o_clona() {
        let src = "fn guarda(s: own String) -> Int:\n    return 1\n\nfn main():\n    s = \"a\" + \"b\"\n    n = guarda(s)\n    print(to_string(n))\n";
        let c = genera(src).expect("codegen");
        assert!(
            c.contains("(d_s ? (d_s = false, v_s) : lg_clone_str(v_s))"),
            "{}",
            c
        );
    }

    #[test]
    fn los_structs_con_texto_tienen_drop_y_clone() {
        let src = "struct P:\n    nombre: String\n    edad: Int\n\nfn main():\n    p = P(\"a\" + \"b\", 3)\n    print(to_string(p.edad))\n";
        let c = genera(src).expect("codegen");
        assert!(c.contains("lg_drop_P(lg_P *v)"), "{}", c);
        assert!(c.contains("lg_clone_P(lg_P v)"), "{}", c);
        assert!(c.contains("if (d_p) lg_drop_P(&v_p);"), "{}", c);
    }

    #[test]
    fn las_listas_generan_sus_funciones_y_se_liberan() {
        let src = "fn main():\n    var xs: List[Int] = []\n    xs.push(1)\n    print(to_string(xs.len()))\n";
        let c = genera(src).expect("codegen");
        assert!(c.contains("lg_List_Int_push(&v_xs, INT64_C(1))"), "{}", c);
        assert!(c.contains("lg_drop_List_Int(lg_List_Int *v)"), "{}", c);
        assert!(c.contains("uint64_t *ids;"), "{}", c);
        assert!(c.contains("l->ids[l->len] = lg_dynamic_id_next()"), "{}", c);
        assert!(c.contains("lg_runtime_retire_id(&l->ids[i])"), "{}", c);
        assert!(c.contains("if (d_xs) lg_drop_List_Int(&v_xs);"), "{}", c);
    }

    #[test]
    fn for_sobre_listas_recorre_por_indice() {
        let src = "fn main():\n    xs = [1, 2, 3]\n    for x in xs:\n        print(to_string(x))\n";
        let c = genera(src).expect("codegen");
        assert!(c.contains("for (int64_t t_"), "{}", c);
        assert!(c.contains(".ptr["), "{}", c);
    }

    #[test]
    fn c_y_asm_consumen_la_misma_ir_ssa_escalar() {
        let source = "fn inc(x: Int) -> Int:\n    return x + 1\n\nfn main() -> Int:\n    var total = 0\n    var i = 0\n    while i < 4:\n        i = i + 1\n        if i == 2:\n            continue\n        total = total + inc(i)\n    print(total)\n    return 0\n";
        let program = parse(source);
        let (type_errors, type_facts) = crate::typeck::analyze(&program);
        assert!(type_errors.is_empty(), "{type_errors:#?}");
        let (ownership_errors, ownership_facts) =
            crate::checker::check_program_with_facts(&program, type_facts.clone());
        assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");

        let module = crate::ir_lowering::lower(&program, &type_facts, &ownership_facts)
            .unwrap_or_else(|errors| panic!("lowering verificado: {errors:#?}"));
        crate::verified_ir::verify(&module).unwrap_or_else(|errors| panic!("{errors:#?}"));
        let backend = crate::verified_backend::VerifiedBackendModule::lower_and_verify(module)
            .unwrap_or_else(|errors| panic!("entrada backend común: {errors:#?}"));
        let low_level = backend.scalar_ssa().expect("SSA escalar común verificada");
        let c = generate_from_verified_backend(&backend)
            .unwrap_or_else(|errors| panic!("backend C SSA de producción: {errors:#?}"));
        let assembly = crate::asm_codegen::generate_from_verified_backend(&backend)
            .unwrap_or_else(|errors| panic!("backend ASM SSA: {errors:#?}"));

        assert!(c.contains("vega_block_"));
        assert!(c.contains("__builtin_add_overflow"));
        assert!(assembly.contains(".Lvega_"));
        assert!(assembly.contains("addq %rcx, %rax"));
        assert!(low_level.functions.iter().all(|function| {
            function
                .blocks
                .iter()
                .flat_map(|block| &block.instructions)
                .all(|instruction| {
                    !matches!(
                        instruction.kind,
                        crate::verified_ir::InstructionKind::MoveOut { .. }
                            | crate::verified_ir::InstructionKind::Borrow { .. }
                            | crate::verified_ir::InstructionKind::Drop { .. }
                    )
                })
        }));

        if Command::new("cc").arg("--version").output().is_err() {
            return;
        }
        let directory =
            std::env::temp_dir().join(format!("vega_shared_scalar_ssa_{}", std::process::id(),));
        std::fs::create_dir_all(&directory).unwrap();
        let c_path = directory.join("shared_ssa.c");
        let asm_path = directory.join("shared_ssa.s");
        let c_executable = directory.join("shared_ssa_c");
        let asm_executable = directory.join("shared_ssa_asm");
        std::fs::write(&c_path, &c).unwrap();
        std::fs::write(&asm_path, &assembly).unwrap();

        let c_compile = Command::new("cc")
            .args(["-std=gnu11", "-O1", "-o"])
            .arg(&c_executable)
            .arg(&c_path)
            .output()
            .unwrap();
        assert!(
            c_compile.status.success(),
            "no se pudo compilar C SSA:\n{}",
            String::from_utf8_lossy(&c_compile.stderr)
        );
        let asm_compile = Command::new("cc")
            .arg("-o")
            .arg(&asm_executable)
            .arg(&asm_path)
            .output()
            .unwrap();
        assert!(
            asm_compile.status.success(),
            "no se pudo compilar ASM SSA:\n{}",
            String::from_utf8_lossy(&asm_compile.stderr)
        );
        let c_run = Command::new(&c_executable).output().unwrap();
        let asm_run = Command::new(&asm_executable).output().unwrap();
        assert!(
            c_run.status.success(),
            "C SSA stderr: {}",
            String::from_utf8_lossy(&c_run.stderr)
        );
        assert!(
            asm_run.status.success(),
            "ASM SSA stderr: {}",
            String::from_utf8_lossy(&asm_run.stderr)
        );
        assert_eq!(
            c_run.stdout,
            b"11\n",
            "C stdout: {:?}\n--- generated C ---\n{}\n--- generated ASM ---\n{}",
            String::from_utf8_lossy(&c_run.stdout),
            c,
            assembly,
        );
        assert_eq!(asm_run.stdout, c_run.stdout);
    }

    #[test]
    fn los_genericos_se_monomorfizan_por_tipo() {
        let src = "fn id[T](x: own T) -> T:\n    return x\n\nfn main():\n    a = id(1)\n    b = id(\"x\" + \"y\")\n    print(to_string(a))\n    print(b)\n";
        let c = genera(src).expect("codegen");
        assert!(c.contains("lg_id__Int("), "{}", c);
        assert!(c.contains("lg_id__Str("), "{}", c);
    }

    #[test]
    fn structs_y_enums_genericos_crean_una_instancia_por_tipo() {
        let src = "struct Par[T]:\n    a: T\n    b: T\n\nenum Opcion[T]:\n    Alguno(T)\n    Nada\n\nfn main():\n    p = Par(1, 2)\n    q = Par(\"a\", \"b\")\n    o: Opcion[Int] = Nada\n    print(to_string(p.a))\n    print(q.a)\n";
        let c = genera(src).expect("codegen");
        assert!(c.contains("lg_Par_Int"), "{}", c);
        assert!(c.contains("lg_Par_Str"), "{}", c);
        assert!(c.contains("lg_Opcion_Int_mk_Nada"), "{}", c);
        assert!(c.contains("lg_drop_Par_Str"), "{}", c);
    }

    #[test]
    fn un_generico_sin_pistas_de_tipo_se_informa() {
        let e = genera("fn vacia[T]() -> List[T]:\n    return []\n\nfn main():\n    x = vacia()\n    print(\"a\")\n").unwrap_err();
        assert!(
            e.iter().any(|m| m.msg.contains("no se puede inferir")),
            "{:?}",
            e
        );
    }

    #[test]
    fn fs_se_traduce_a_funciones_del_runtime() {
        let src = "import fs\n\nfn main() -> Result[Unit, Error]:\n    t = fs.read_to_string(\"a.txt\")?\n    print(t)\n    return Ok(unit)\n";
        let c = genera(src).expect("codegen");
        assert!(c.contains("lg_fs_read_to_string("), "{}", c);
        assert!(c.contains("lg_Result_Str_Error"), "{}", c);
    }

    #[test]
    fn archivos_se_leen_y_escriben_sin_fugas() {
        let src = include_str!("../ejemplos/archivos.lang");
        if let Some((stdout, stderr, ok)) = construye_y_ejecuta(src, "archivos", true) {
            assert!(ok, "{}", stderr);
            assert!(!stderr.contains("Sanitizer"), "{}", stderr);
            assert_eq!(stdout, "hola desde el lenguaje\ntrue\nerror esperado\n");
        }
    }

    #[test]
    fn los_mapas_generan_su_tabla_hash_y_se_liberan() {
        let src = "fn main():\n    var m: Map[String, Int] = {}\n    m[\"a\"] = 1\n    print(to_string(m.len()))\n";
        let c = genera(src).expect("codegen");
        assert!(
            c.contains("lg_Map_Str_Int_set(&v_m, lg_lit(\"a\", 1), INT64_C(1));"),
            "{}",
            c
        );
        assert!(
            c.contains("lg_drop_Map_Str_Int(lg_Map_Str_Int *v)"),
            "{}",
            c
        );
        assert!(c.contains("uint64_t key_id; uint64_t value_id;"), "{}", c);
        assert!(
            c.contains("m->ents[i].key_id = lg_dynamic_id_next()")
                || c.contains("m->ents[i].key_id = lg_dynamic_id_next()"),
            "{}",
            c
        );
        assert!(
            c.contains("lg_runtime_retire_id(&m->ents[i].key_id)"),
            "{}",
            c
        );
        assert!(
            c.contains("lg_runtime_retire_id(&m->ents[i].value_id)"),
            "{}",
            c
        );
        assert!(c.contains("if (d_m) lg_drop_Map_Str_Int(&v_m);"), "{}", c);
    }

    #[test]
    fn las_claves_de_un_mapa_solo_pueden_ser_int_o_string() {
        let e =
            genera("fn main():\n    var m: Map[Bool, Int] = {}\n    print(\"a\")\n").unwrap_err();
        assert!(
            e.iter().any(|x| x.msg.contains("claves de un Map")),
            "{:?}",
            e
        );
    }

    #[test]
    fn runtime_retires_each_dynamic_list_and_map_element_id_once() {
        // Este test certifica IDs dinámicos de List/Map. Los agregados
        // propietarios tienen su propia suite y no deben ampliar este fixture.
        let source = r#"fn main():
    var first: List[String] = []
    first.push("left" + "right")
    item = first.pop()

    var second: List[String] = []
    second.push("keep" + "me")

    var nested: List[List[String]] = []
    var inner: List[String] = []
    inner.push("nested" + "value")
    nested.push(inner)

    var empty: List[String] = []
    var empty_map: Map[String, String] = {}

    var values: Map[String, String] = {}
    values["key" + "1"] = "value" + "1"
    values["key" + "1"] = "value" + "2"
    values["key" + "2"] = "value" + "3"
    values["key" + "3"] = "value" + "4"
    values["key" + "4"] = "value" + "5"
    values["key" + "5"] = "value" + "6"
    removed = values.remove("key" + "2")

    var nested_values: Map[String, List[String]] = {}
    var mapped: List[String] = []
    mapped.push("map" + "value")
    nested_values["nested"] = mapped
"#;
        let program = parse(source);
        let (type_errors, type_facts) = crate::typeck::analyze(&program);
        assert!(type_errors.is_empty(), "{type_errors:#?}");
        let (ownership_errors, ownership_facts) =
            crate::checker::check_program_with_facts(&program, type_facts.clone());
        assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");
        let module = crate::ir_lowering::lower(&program, &type_facts, &ownership_facts)
            .unwrap_or_else(|errors| panic!("lowering verificado: {errors:#?}"));
        crate::verified_ir::verify(&module).unwrap_or_else(|errors| panic!("{errors:#?}"));
        let frontend = module.frontend.as_ref().expect("frontend verificado");
        let plans = crate::drop_glue::build_module_drop_plans(
            frontend,
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .unwrap_or_else(|errors| panic!("planes Drop: {errors:#?}"));
        assert!(plans.contains_key(&crate::verified_ir::LayoutType::Named {
            name: "List".into(),
            args: vec![crate::verified_ir::LayoutType::String],
        }));
        assert!(plans.contains_key(&crate::verified_ir::LayoutType::Named {
            name: "Map".into(),
            args: vec![
                crate::verified_ir::LayoutType::String,
                crate::verified_ir::LayoutType::String,
            ],
        }));

        assert!(plans.contains_key(&crate::verified_ir::LayoutType::Named {
            name: "List".into(),
            args: vec![crate::verified_ir::LayoutType::Named {
                name: "List".into(),
                args: vec![crate::verified_ir::LayoutType::String],
            }],
        }));
        assert!(plans.contains_key(&crate::verified_ir::LayoutType::Named {
            name: "Map".into(),
            args: vec![
                crate::verified_ir::LayoutType::String,
                crate::verified_ir::LayoutType::Named {
                    name: "List".into(),
                    args: vec![crate::verified_ir::LayoutType::String],
                },
            ],
        }));

        let mut generated = generate_verified(&module, &plans)
            .unwrap_or_else(|errors| panic!("backend C verificado: {errors:#?}"));
        assert!(
            generated.contains("lg_runtime_retire_id(&v->ids[i]);"),
            "{generated}"
        );
        assert!(
            generated.contains("lg_drop_List_Str(&v->ptr[i]);"),
            "{generated}"
        );
        assert!(
            generated.contains("lg_runtime_retire_id(&v->ents[i].value_id);"),
            "{generated}"
        );
        assert!(
            generated.contains("lg_drop_List_Str(&v->ents[i].val);"),
            "{generated}"
        );
        assert!(generated.contains("lg_runtime_alloc("), "{generated}");
        assert!(
            generated.contains("lg_runtime_release_map_storage(v->ents, v->idx);"),
            "{generated}"
        );
        assert!(
            generated.contains("lg_runtime_realloc(l->ptr"),
            "{generated}"
        );
        generated.insert_str(0, "#define LG_TEST_MEMORY_ACCOUNTING\n");
        generated.push_str(
            r#"
__attribute__((destructor)) static void verify_dynamic_element_ids(void) {
    printf("dynamic_ids=%llu/%llu\n",
        (unsigned long long)lg_test_dynamic_ids_created,
        (unsigned long long)lg_test_dynamic_ids_retired);
    if (lg_test_dynamic_ids_created != lg_test_dynamic_ids_retired
        || lg_test_allocations != lg_test_frees) {
        fprintf(stderr, "dynamic IDs %zu/%zu; allocations %zu/%zu\n",
            (size_t)lg_test_dynamic_ids_created,
            (size_t)lg_test_dynamic_ids_retired,
            lg_test_allocations,
            lg_test_frees);
        _Exit(97);
    }
}
"#,
        );

        if Command::new("cc").arg("--version").output().is_err() {
            return;
        }
        let directory = std::env::temp_dir()
            .join(format!("vega_dynamic_container_ids_{}", std::process::id(),));
        std::fs::create_dir_all(&directory).unwrap();
        let c_path = directory.join("dynamic_ids.c");
        let executable = directory.join("dynamic_ids");
        std::fs::write(&c_path, generated).unwrap();

        let compile = Command::new("cc")
            .args(["-std=gnu11", "-O1", "-o"])
            .arg(&executable)
            .arg(&c_path)
            .output()
            .unwrap();
        assert!(
            compile.status.success(),
            "no se pudo compilar el runtime de contenedores:\\n{}",
            String::from_utf8_lossy(&compile.stderr),
        );
        let run = Command::new(&executable).output().unwrap();
        assert!(
            run.status.success(),
            "los IDs de elementos dinámicos quedaron sin retirar:\\n{}",
            String::from_utf8_lossy(&run.stderr),
        );
        assert_eq!(run.stdout, b"dynamic_ids=18/18\n");
    }

    #[test]
    fn mapas_funcionan_y_no_tienen_fugas() {
        let src = include_str!("../ejemplos/mapas.lang");
        if let Some((stdout, stderr, ok)) = construye_y_ejecuta(src, "mapas", true) {
            assert!(ok, "{}", stderr);
            assert!(!stderr.contains("Sanitizer"), "{}", stderr);
            assert_eq!(
                stdout,
                "ana: 31\ntotal: 2\ncarla no esta\nbob esta\n- ana\n- bob\nquite a bob de 25\ndos!\n2 0\n"
            );
        }
    }

    #[test]
    fn for_directo_sobre_un_mapa_se_informa() {
        let e = genera(
            "fn main():\n    n: Map[Int, Int] = {}\n    for k in n:\n        print(\"a\")\n",
        )
        .unwrap_err();
        assert!(
            e.iter().any(|x| x.msg.contains("solo itera sobre List")),
            "{:?}",
            e
        );
    }

    #[test]
    fn lo_no_soportado_se_informa() {
        let e = genera("fn main():\n    f = |x| x\n    print(\"a\")\n").unwrap_err();
        assert!(
            e.iter()
                .any(|x| x.msg.contains("no está soportado") || x.msg.contains("aún no soportad")),
            "{:?}",
            e
        );
        let e2 = genera("import http\n\nfn main():\n    print(\"a\")\n").unwrap_err();
        assert!(
            e2.iter().any(|x| x.msg.contains("falta un bloque extern")),
            "{:?}",
            e2
        );
        let e3 = genera("fn f():\n    print(\"a\")\n").unwrap_err();
        assert!(
            e3.iter()
                .any(|x| x.msg.contains("no hay una función `main`")),
            "{:?}",
            e3
        );
    }

    #[test]
    fn ffi_emite_abi_tipos_opacos_metodos_y_destructores() {
        let src = include_str!("../tests/seguridad/ffi/main.lang");
        let c = genera(src).expect("codegen FFI");
        assert!(
            c.contains("typedef struct lg_store_Buffer { void *ptr; } lg_store_Buffer"),
            "{}",
            c
        );
        assert!(
            c.contains("extern void vega_store_Buffer_drop(void *)"),
            "{}",
            c
        );
        assert!(c.contains("vega_store_Buffer_read"), "{}", c);
        assert!(c.contains("vega_store_Buffer_bump"), "{}", c);
        assert!(c.contains("lg_drop_store_Buffer"), "{}", c);
        assert!(c.contains("d_handle = false"), "{}", c);
        assert!(!c.contains("lg_clone_store_Buffer"), "{}", c);

        let header = generate_ffi_header(&parse(src)).expect("cabecera FFI");
        assert!(
            header.contains("#define VEGA_FFI_ABI_VERSION 2"),
            "{}",
            header
        );
        assert!(
            header.contains(
                "typedef struct lg_str_view { const char *ptr; int64_t len; } lg_str_view;"
            ),
            "{}",
            header
        );
        assert!(
            header.contains("extern int64_t vega_store_view_len(const lg_str_view a0_value);"),
            "{}",
            header
        );
        assert!(header.contains("lg_store_Row"), "{}", header);
        assert!(header.contains("vega_store_create"), "{}", header);
        assert!(header.contains("vega_store_identity__Int"), "{}", header);
        assert!(header.contains("vega_store_Buffer_drop"), "{}", header);
        assert!(c.contains("((lg_str_view){ .ptr ="), "{}", c);
    }

    #[test]
    fn ast_free_c_backend_emits_from_verified_scalar_ir_only() {
        let program = parse("fn main():\n    print(42)\n");
        let (type_errors, type_facts) = crate::typeck::analyze(&program);
        assert!(type_errors.is_empty(), "{type_errors:#?}");
        let (ownership_errors, ownership_facts) =
            crate::checker::check_program_with_facts(&program, type_facts.clone());
        assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");
        let module = crate::ir_lowering::lower(&program, &type_facts, &ownership_facts)
            .unwrap_or_else(|errors| panic!("lowering verificado: {errors:#?}"));

        let generated = generate_verified_ir(&module, &std::collections::BTreeMap::new())
            .unwrap_or_else(|errors| panic!("backend C AST-free: {errors:#?}"));
        assert!(generated.contains("int main(void)"), "{generated}");
        assert!(generated.contains("printf(\"%lld\\n\""), "{generated}");
        assert!(!generated.contains("lg_drop_"), "{generated}");
    }

    #[test]
    fn verified_c_backend_binds_opaque_ffi_drop_to_the_manifest_symbol() {
        let source = r#"import store
extern store:
    type Buffer
    fn create(value: Int) -> store.Buffer
fn main():
    buffer = store.create(10)
"#;
        let program = parse(source);
        let (type_errors, type_facts) = crate::typeck::analyze(&program);
        assert!(type_errors.is_empty(), "{type_errors:#?}");
        let (ownership_errors, ownership_facts) =
            crate::checker::check_program_with_facts(&program, type_facts.clone());
        assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");

        let module = crate::ir_lowering::lower(&program, &type_facts, &ownership_facts)
            .unwrap_or_else(|errors| panic!("lowering verificado: {errors:#?}"));
        crate::verified_ir::verify(&module).unwrap_or_else(|errors| panic!("{errors:#?}"));
        let frontend = module.frontend.as_ref().expect("frontend verificado");
        let plans = crate::drop_glue::build_module_drop_plans(
            frontend,
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .unwrap_or_else(|errors| panic!("planes Drop FFI: {errors:#?}"));

        let root = crate::verified_ir::LayoutType::Named {
            name: "store.Buffer".into(),
            args: Vec::new(),
        };
        let plan = plans.get(&root).expect("plan Drop para Buffer opaco");
        assert!(plan.functions.values().any(|body| matches!(
            body,
            crate::drop_glue::DropGlueBody::External(
                crate::verified_ir::DestructorContract::C { symbol }
            ) if symbol == "vega_store_Buffer_drop"
        )));

        let generated = generate_verified(&module, &plans)
            .unwrap_or_else(|errors| panic!("backend C verificado: {errors:#?}"));
        assert!(
            generated.contains("extern void vega_store_Buffer_drop(void *)"),
            "{}",
            generated
        );
        assert!(
            generated.contains("static inline void lg_drop_store_Buffer("),
            "{}",
            generated
        );
        assert!(
            generated.contains("lg_runtime_drop_external(&v->ptr, vega_store_Buffer_drop)"),
            "{}",
            generated
        );

        let error = generate_verified(&module, &std::collections::BTreeMap::new())
            .expect_err("el backend C no debe emitir un recurso FFI sin su plan Drop");
        assert!(
            error
                .iter()
                .any(|diagnostic| diagnostic.msg.contains("falta DropGluePlan concreto")),
            "{error:#?}"
        );

        if Command::new("cc").arg("--version").output().is_ok() {
            let mut linked_source = generated;
            linked_source.push_str(
                r#"
static int ffi_drop_count = 0;
lg_store_Buffer vega_store_create(int64_t value) {
    lg_store_Buffer result = {0};
    int64_t *payload = (int64_t *)lg_alloc(sizeof(int64_t));
    *payload = value;
    result.ptr = payload;
    return result;
}
void vega_store_Buffer_drop(void *ptr) {
    if (ptr != NULL) {
        ffi_drop_count++;
        lg_free(ptr);
    }
}
__attribute__((destructor)) static void verify_ffi_drop_count(void) {
    printf("ffi_drop_count=%d\\n", ffi_drop_count);
}
"#,
            );
            let directory = std::env::temp_dir()
                .join(format!("vega_verified_ffi_drop_{}", std::process::id(),));
            std::fs::create_dir_all(&directory).unwrap();
            let c_path = directory.join("ffi_drop.c");
            let executable = directory.join("ffi_drop");
            std::fs::write(&c_path, linked_source).unwrap();
            let compile = Command::new("cc")
                .args(["-std=gnu11", "-O1", "-o"])
                .arg(&executable)
                .arg(&c_path)
                .output()
                .unwrap();
            assert!(
                compile.status.success(),
                "cc falló al enlazar el destructor FFI:\\n{}",
                String::from_utf8_lossy(&compile.stderr),
            );
            let run = Command::new(&executable).output().unwrap();
            assert!(
                run.status.success(),
                "la ejecución FFI falló:\\n{}",
                String::from_utf8_lossy(&run.stderr),
            );
            assert_eq!(String::from_utf8_lossy(&run.stdout), "ffi_drop_count=1\\n",);
        }
    }

    #[test]
    fn ffi_rechaza_prestamo_de_registro_con_recursos() {
        let src = "import store\n\nextern store:\n    type Row:\n        name: String\n    fn inspect(value: store.Row) -> Int\n\nfn main():\n    print(\"no debe llegar\")\n";
        let errors = genera(src).expect_err("read de registro propietario debe rechazarse");
        assert!(
            errors
                .iter()
                .any(|e| e.msg.contains("vista ABI no propietaria")),
            "{:?}",
            errors
        );
    }

    #[test]
    fn ffi_rechaza_prestamo_mutable_de_registro_con_recursos() {
        let src = "import store\n\nextern store:\n    type Row:\n        name: String\n    fn modify(value: mut store.Row) -> Unit\n\nfn main():\n    print(\"no debe llegar\")\n";
        let errors = genera(src).expect_err("mut de registro propietario debe rechazarse");
        assert!(
            errors
                .iter()
                .any(|e| e.msg.contains("vista ABI no propietaria")),
            "{:?}",
            errors
        );
    }

    #[test]
    fn ffi_rechaza_prestamo_mutable_de_string_propietario() {
        let src = "import store\n\nextern store:\n    fn mutate(value: mut String) -> Unit\n\nfn main():\n    print(\"no debe llegar\")\n";
        let errors = genera(src).expect_err("mut String debe rechazarse hasta tener vista mutable");
        assert!(
            errors
                .iter()
                .any(|e| e.msg.contains("vista ABI no propietaria")),
            "{:?}",
            errors
        );
    }

    #[test]
    fn los_handles_ffi_no_admiten_clonacion() {
        let src = "import store\n\nextern store:\n    type Buffer\n    fn create() -> store.Buffer\n\nfn main():\n    a = store.create()\n    b = a.clone()\n    print(\"no debe llegar\")\n";
        let errors = genera(src).expect_err("handle FFI no clonable");
        assert!(
            errors
                .iter()
                .any(|e| e.msg.contains("recursos no clonables")),
            "{:?}",
            errors
        );
    }

    #[test]
    fn listas_funcionan_y_no_tienen_fugas() {
        let src = include_str!("../ejemplos/listas.lang");
        if let Some((stdout, stderr, ok)) = construye_y_ejecuta(src, "listas", true) {
            assert!(ok, "{}", stderr);
            assert!(!stderr.contains("Sanitizer"), "{}", stderr);
            assert_eq!(stdout, "len: 5\nsuma: 55\n");
        }
    }

    #[test]
    fn movimiento_parcial_de_campos_no_duplica_liberaciones() {
        let src = "struct Par:\n    a: String\n    b: String\n\nfn main():\n    var p = Par(\"primero\", \"segundo\")\n    tomar(p.a)\n    print(p.b)\n    p.a = \"reiniciado\"\n    tomar(p.a)\n\nfn tomar(texto: own String):\n    print(texto)\n";
        if let Some((stdout, stderr, ok)) =
            construye_y_ejecuta(src, "movimiento_parcial_campos", true)
        {
            assert!(ok, "{}", stderr);
            assert!(!stderr.contains("Sanitizer"), "{}", stderr);
            assert_eq!(stdout, "primero\nsegundo\nreiniciado\n");
        }
    }

    #[test]
    fn genericos_traits_y_metodos_por_defecto_sin_fugas() {
        let src = include_str!("../ejemplos/genericos.lang");
        if let Some((stdout, stderr, ok)) = construye_y_ejecuta(src, "genericos", true) {
            assert!(ok, "{}", stderr);
            assert!(!stderr.contains("Sanitizer"), "{}", stderr);
            assert_eq!(
                stdout,
                "2,1\ny2x1\npersona anapersona ana\n5\n9\nprimero ab\n"
            );
        }
    }

    #[test]
    fn hola_compila_y_se_ejecuta_si_hay_cc() {
        let src = include_str!("../ejemplos/hola.lang");
        let (stdout, _stderr, ok) = match construye_y_ejecuta(src, "hola", false) {
            Some(r) => r,
            None => return,
        };
        assert!(ok);
        let esperado = "punto: 3, 4\narea: 15\nfib(0) = 0\nfib(1) = 1\nfib(2) = 1\nfib(3) = 2\nfib(4) = 3\nok 6\nerror: división por cero\n";
        assert_eq!(stdout, esperado);
    }

    #[test]
    fn hola_no_tiene_fugas_ni_errores_de_memoria() {
        let src = include_str!("../ejemplos/hola.lang");
        if let Some((_, stderr, ok)) = construye_y_ejecuta(src, "hola_asan", true) {
            assert!(ok, "{}", stderr);
            assert!(!stderr.contains("Sanitizer"), "{}", stderr);
        }
    }

    #[test]
    fn c_backend_rejects_string_program_outside_resource_subset_without_ast_fallback() {
        let source = r#"
struct Wrapper[T]:
    text: T

fn main():
    print("Resource SSA only")
"#;
        let program = parse(source);
        let (type_errors, type_facts) = crate::typeck::analyze(&program);
        assert!(type_errors.is_empty(), "{type_errors:#?}");
        let (ownership_errors, ownership_facts) =
            crate::checker::check_program_with_facts(&program, type_facts.clone());
        assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");
        let module = crate::ir_lowering::lower(&program, &type_facts, &ownership_facts)
            .unwrap_or_else(|errors| panic!("verified IR: {errors:#?}"));
        let frontend = module.frontend.as_ref().expect("frontend verificada");
        let resources = crate::resource_ir::lower_and_verify(frontend)
            .unwrap_or_else(|errors| panic!("Resource SSA: {errors:#?}"));
        let plans = crate::drop_glue::build_module_drop_plans(
            frontend,
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .unwrap_or_else(|errors| panic!("Drop plans: {errors:#?}"));

        assert!(
            resources
                .functions
                .iter()
                .any(|function| function.blocks.iter().any(|block| {
                    block.instructions.iter().any(|instruction| {
                        matches!(
                            instruction,
                            crate::resource_ir::ResourceInstruction::AllocateString { .. }
                        )
                    })
                })),
            "fixture debe contener AllocateString canónico"
        );
        assert!(
            crate::resource_c_codegen::support_error(&resources).is_some(),
            "las declaraciones genéricas deben permanecer fuera del subconjunto implementado"
        );
        let direct_error = crate::resource_c_codegen::generate(frontend, &resources)
            .expect_err("el emisor directo también debe rechazar módulos no soportados");
        assert!(
            direct_error.message.contains("sin lowering C completo"),
            "el emisor directo no debe permitir saltarse supports: {direct_error:#?}"
        );

        let errors = generate_verified_with_resources(&module, &resources, &plans)
            .expect_err("un módulo no soportado debe rechazarse, nunca compilarse desde AST");
        assert!(
            errors
                .iter()
                .any(|error| error.msg.contains("sin fallback al AST")),
            "rechazo explícito requerido: {errors:#?}"
        );
    }

    #[test]
    fn memoria_mueve_clona_y_libera_sin_fugas() {
        let src = include_str!("../ejemplos/memoria.lang");
        if let Some((stdout, stderr, ok)) = construye_y_ejecuta(src, "memoria", true) {
            assert!(ok, "{}", stderr);
            assert!(!stderr.contains("Sanitizer"), "{}", stderr);
            assert_eq!(stdout, "hola ana!\nhola bob?\n30\nx30\n");
        }
    }
}
