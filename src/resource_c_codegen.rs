//! Backend C directo para el subconjunto String y List[Int] de Resource SSA.
//! No recibe AST ni reconstruye decisiones de ownership.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::resource_ir::{ResourceInstruction, ResourceSsaFunction, ResourceSsaModule};
use crate::verified_ir::{
    FrontendAccess, FrontendBinaryOp, FrontendCallable, FrontendExpression, FrontendExpressionKind,
    FrontendFunction, FrontendModule, ParamMode, Type, ValueId,
};

const MAP_TEMPLATE: &str = include_str!("map_template.h");

#[derive(Debug, Clone)]
pub struct Error {
    pub function: String,
    pub message: String,
}

type Result<T> = std::result::Result<T, Error>;

fn err(function: &str, message: impl Into<String>) -> Error {
    Error {
        function: function.into(),
        message: message.into(),
    }
}

fn ident(value: &str) -> String {
    let mut output = String::new();
    for (index, ch) in value.chars().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if index == 0 && ch.is_ascii_digit() {
                output.push('_');
            }
            output.push(ch);
        } else {
            output.push('_');
        }
    }
    if output.is_empty() {
        "_vega".into()
    } else {
        output
    }
}

fn external_symbol(name: &str) -> String {
    let normalized = name.replace("::", "_").replace('.', "_");
    format!("vega_{}", ident(&normalized))
}

fn c_bytes(bytes: &[u8]) -> String {
    let mut output = String::from("\"");
    for byte in bytes {
        output.push_str(&format!("\\{:03o}", byte));
    }
    output.push('"');
    output
}

fn owner_kind(kind: crate::owner_model::OwnerIdentityKind) -> u32 {
    match kind {
        crate::owner_model::OwnerIdentityKind::Parameter => 0,
        crate::owner_model::OwnerIdentityKind::SsaValue => 1,
        crate::owner_model::OwnerIdentityKind::Projection => 2,
        crate::owner_model::OwnerIdentityKind::Phi => 3,
        crate::owner_model::OwnerIdentityKind::LocalStorage => 4,
    }
}

fn is_list_i64(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        } if head == "List" && args.as_slice() == [Type::I64]
    )
}

fn is_list_string(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        } if head == "List" && args.as_slice() == [Type::String]
    )
}

fn is_option_i64(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega { head, args, .. }
            if head == "Option" && args.as_slice() == [Type::I64]
    )
}

fn is_map_i64_i64(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        } if head == "Map" && args.as_slice() == [Type::I64, Type::I64]
    )
}

fn is_map_string_i64(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Vega {
            head,
            args,
            ownership: crate::verified_ir::ValueOwnership::Owned,
        } if head == "Map" && args.as_slice() == [Type::String, Type::I64]
    )
}

fn is_supported_map(ty: &Type) -> bool {
    is_map_i64_i64(ty) || is_map_string_i64(ty)
}

fn map_key_type(ty: &Type) -> Option<&Type> {
    match ty {
        Type::Vega { head, args, .. } if head == "Map" && args.len() == 2 => args.first(),
        _ => None,
    }
}

fn map_mangle(ty: &Type) -> Option<String> {
    match ty {
        ty if is_map_i64_i64(ty) => Some("Map_Int_Int".into()),
        ty if is_map_string_i64(ty) => Some("Map_Str_Int".into()),
        _ => None,
    }
}

fn map_storage_type(ty: &Type) -> Option<String> {
    map_mangle(ty).map(|name| format!("lg_{name}"))
}

fn owned_map_type(ty: &Type) -> Option<String> {
    map_mangle(ty).map(|name| format!("lg_owned_{name}"))
}

fn c_type(ty: &Type, mode: Option<ParamMode>) -> Option<&'static str> {
    match ty {
        Type::String => Some(if mode == Some(ParamMode::Read) {
            "lg_str"
        } else {
            "lg_owned_str"
        }),
        Type::Bool => Some("bool"),
        Type::I64 => Some("int64_t"),
        Type::Unit => Some("lg_unit"),
        ty if is_list_i64(ty) => Some(if mode == Some(ParamMode::Read) {
            "lg_list_i64_view"
        } else {
            "lg_owned_list_i64"
        }),
        ty if is_list_string(ty) => Some(if mode == Some(ParamMode::Read) {
            "lg_list_owned_str_view"
        } else {
            "lg_owned_list_owned_str"
        }),
        ty if is_option_i64(ty) => Some("lg_option_i64"),
        _ => None,
    }
}

fn c_owned_type(ty: &Type, mode: Option<ParamMode>) -> Option<String> {
    map_storage_type(ty)
        .and_then(|storage| match mode {
            Some(ParamMode::Read) => Some(storage),
            _ => owned_map_type(ty),
        })
        .or_else(|| c_type(ty, mode).map(str::to_owned))
        .or_else(|| match ty {
            ty if is_list_string(ty) => Some(if mode == Some(ParamMode::Read) {
                "lg_list_owned_str_view".into()
            } else {
                "lg_owned_list_owned_str".into()
            }),
            Type::Resource(name) => Some(format!("lg_{}", ident(name))),
            Type::Vega {
                head,
                args,
                ownership,
                ..
            } if args.is_empty() && *ownership != crate::verified_ir::ValueOwnership::Unknown => {
                Some(format!("lg_{}", ident(head)))
            }
            _ => None,
        })
}

fn c_owned_drop(ty: &Type) -> Option<String> {
    match ty {
        ty if is_supported_map(ty) => Some(format!("lg_owned_{}_drop", map_mangle(ty)?)),
        ty if is_list_i64(ty) => Some("lg_owned_list_i64_drop".into()),
        ty if is_list_string(ty) => Some("lg_owned_list_owned_str_drop".into()),
        Type::Resource(name) => Some(format!("lg_drop_{}", ident(name))),
        Type::Vega {
            head,
            args,
            ownership,
            ..
        } if args.is_empty() && *ownership == crate::verified_ir::ValueOwnership::Owned => {
            Some(format!("lg_drop_{}", ident(head)))
        }
        _ => None,
    }
}

fn c_move_symbol(ty: &Type) -> Option<String> {
    match ty {
        ty if is_supported_map(ty) => Some(format!("lg_owned_{}_move", map_mangle(ty)?)),
        ty if is_list_i64(ty) => Some("lg_owned_list_i64_move".into()),
        ty if is_list_string(ty) => Some("lg_owned_list_owned_str_move".into()),
        Type::Resource(name) => Some(format!("lg_move_{}", ident(name))),
        Type::Vega {
            head,
            args,
            ownership,
            ..
        } if args.is_empty() && *ownership == crate::verified_ir::ValueOwnership::Owned => {
            Some(format!("lg_move_{}", ident(head)))
        }
        _ => None,
    }
}

fn local_name(local: crate::verified_ir::LocalId) -> String {
    format!("local_{}", local.0)
}

fn layout_type_c(ty: &crate::verified_ir::LayoutType) -> Option<String> {
    use crate::verified_ir::LayoutType;
    match ty {
        LayoutType::Unit => Some("lg_unit".into()),
        LayoutType::Bool => Some("bool".into()),
        LayoutType::I8 => Some("int8_t".into()),
        LayoutType::I16 => Some("int16_t".into()),
        LayoutType::I32 => Some("int32_t".into()),
        LayoutType::I64 => Some("int64_t".into()),
        LayoutType::U8 => Some("uint8_t".into()),
        LayoutType::U16 => Some("uint16_t".into()),
        LayoutType::U32 => Some("uint32_t".into()),
        LayoutType::U64 => Some("uint64_t".into()),
        LayoutType::F32 => Some("float".into()),
        LayoutType::F64 => Some("double".into()),
        LayoutType::Char => Some("uint32_t".into()),
        LayoutType::String => Some("lg_owned_str".into()),
        LayoutType::Named { name, args } => {
            if name == "String" && args.is_empty() {
                Some("lg_str".into())
            } else if args.is_empty() {
                Some(format!("lg_{}", ident(name)))
            } else {
                let mut suffixes = Vec::new();
                for arg in args {
                    suffixes.push(match arg {
                        LayoutType::String => "Str".into(),
                        LayoutType::Bool => "Bool".into(),
                        LayoutType::I64 => "Int".into(),
                        LayoutType::F64 => "Float".into(),
                        LayoutType::Named { name, args } if args.is_empty() => ident(name),
                        _ => return None,
                    });
                }
                Some(format!("lg_{}_{}", ident(name), suffixes.join("_")))
            }
        }
        LayoutType::Parameter(_) | LayoutType::View => None,
    }
}

fn layout_move_name(name: &str) -> String {
    format!("lg_move_{}", ident(name))
}

fn layout_drop_name(name: &str) -> String {
    format!("lg_drop_{}", ident(name))
}

fn emit_opaque_layouts(frontend: &FrontendModule) -> Result<String> {
    use crate::verified_ir::{DestructorContract, FrontendTypeLayoutKind};
    let mut output = String::new();
    for layout in &frontend.layouts {
        if !layout.generic_params.is_empty() {
            return Err(err(
                "<layouts>",
                format!("layout genérico sin especialización C: {}", layout.name),
            ));
        }
        if matches!(
            layout.name.as_str(),
            "Error" | "Listener" | "Conn" | "String"
        ) {
            continue;
        }
        let name = ident(&layout.name);
        let cty = format!("lg_{}", name);
        output.push_str(&format!("typedef struct {} {};\n", cty, cty));
    }
    for layout in &frontend.layouts {
        if matches!(
            layout.name.as_str(),
            "Error" | "Listener" | "Conn" | "String"
        ) {
            continue;
        }
        let name = ident(&layout.name);
        let cty = format!("lg_{}", name);
        match &layout.kind {
            FrontendTypeLayoutKind::Opaque {
                destructor: DestructorContract::C { symbol },
            } => {
                output.push_str(&format!("struct {} {{ void *ptr; }};\n", cty));
                output.push_str(&format!("extern void {}(void *);\n", symbol));
                output.push_str(&format!(
                    "static inline {} {}({} *source) {{ if (source == NULL || source->ptr == NULL) lg_panic(\"move de handle opaco inactivo\"); {} moved = *source; source->ptr = NULL; return moved; }}\n",
                    cty, layout_move_name(&layout.name), cty, cty
                ));
                output.push_str(&format!(
                    "static inline void {}({} *v) {{ if (v != NULL) lg_runtime_drop_external(&v->ptr, {}); }}\n",
                    layout_drop_name(&layout.name), cty, symbol
                ));
            }
            FrontendTypeLayoutKind::Opaque {
                destructor: DestructorContract::RustNative { type_path },
            } => {
                return Err(err(
                    "<layouts>",
                    format!(
                        "el backend C no puede destruir el tipo Rust nativo '{}'",
                        type_path
                    ),
                ));
            }
            FrontendTypeLayoutKind::Struct { fields } => {
                output.push_str(&format!("struct {} {{\n", cty));
                for field in fields {
                    let field_type = layout_type_c(&field.ty).ok_or_else(|| {
                        err(
                            "<layouts>",
                            format!(
                                "tipo de campo C no soportado: {}.{}: {:?}",
                                layout.name, field.name, field.ty
                            ),
                        )
                    })?;
                    output.push_str(&format!("    {} f_{};\n", field_type, ident(&field.name)));
                }
                output.push_str("};\n");
                output.push_str(&format!(
                    "static inline {} {}({} *source) {{ if (source == NULL) lg_panic(\"move de struct nulo\"); {} moved = *source; memset(source, 0, sizeof(*source)); return moved; }}\n",
                    cty, layout_move_name(&layout.name), cty, cty
                ));
                output.push_str(&format!(
                    "static inline void {}({} *v) {{ (void)v; }}\n",
                    layout_drop_name(&layout.name),
                    cty
                ));
            }
            FrontendTypeLayoutKind::Enum { variants } => {
                for (index, variant) in variants.iter().enumerate() {
                    output.push_str(&format!(
                        "enum {{ lg_{}_T_{} = {} }};\n",
                        name,
                        ident(&variant.name),
                        index
                    ));
                }
                output.push_str(&format!("struct {} {{ int tag; union {{\n", cty));
                for variant in variants {
                    output.push_str("    struct {\n");
                    if variant.fields.is_empty() {
                        output.push_str("        uint8_t _empty;\n");
                    }
                    for (index, field) in variant.fields.iter().enumerate() {
                        let field_type = layout_type_c(&field.ty).ok_or_else(|| {
                            err(
                                "<layouts>",
                                format!(
                                    "tipo de campo C no soportado: {}.{}: {:?}",
                                    layout.name, field.name, field.ty
                                ),
                            )
                        })?;
                        output.push_str(&format!("        {} f{};\n", field_type, index));
                    }
                    output.push_str(&format!("    }} {};\n", ident(&variant.name)));
                }
                output.push_str("} as;\n};\n");
                output.push_str(&format!(
                    "static inline {} {}({} *source) {{ if (source == NULL) lg_panic(\"move de enum nulo\"); {} moved = *source; memset(source, 0, sizeof(*source)); source->tag = -1; return moved; }}\n",
                    cty, layout_move_name(&layout.name), cty, cty
                ));
                output.push_str(&format!(
                    "static inline void {}({} *value) {{ (void)value; }}\n",
                    layout_drop_name(&layout.name),
                    cty
                ));
            }
        }
    }
    Ok(output)
}

fn emit_external_prototypes(frontend: &FrontendModule) -> Result<String> {
    let mut signatures = BTreeMap::<String, String>::new();
    for function in &frontend.functions {
        for expression in &function.expressions {
            let FrontendExpressionKind::Call {
                callee: FrontendCallable::Named(name),
                arguments,
                argument_modes,
                expected_argument_types,
                ..
            } = &expression.kind
            else {
                continue;
            };
            if !frontend.external_calls.contains(name) {
                continue;
            }
            if arguments.len() != expected_argument_types.len()
                || arguments.len() != argument_modes.len()
            {
                return Err(err(
                    &function.name,
                    format!("firma externa incompleta para {}", name),
                ));
            }
            let mut params = Vec::new();
            for (ty, mode) in expected_argument_types.iter().zip(argument_modes) {
                let cty = c_owned_type(ty, Some(*mode)).ok_or_else(|| {
                    err(
                        &function.name,
                        format!("tipo de parámetro externo no soportado: {:?}", ty),
                    )
                })?;
                params.push(cty);
            }
            let ret = c_owned_type(&expression.ty, None).ok_or_else(|| {
                err(
                    &function.name,
                    format!("retorno externo no soportado: {:?}", expression.ty),
                )
            })?;
            let symbol = external_symbol(name);
            let signature = format!(
                "extern {} {}({});\n",
                ret,
                symbol,
                if params.is_empty() {
                    "void".into()
                } else {
                    params.join(", ")
                }
            );
            if let Some(previous) = signatures.insert(symbol.clone(), signature.clone()) {
                if previous != signature {
                    return Err(err(
                        &function.name,
                        format!("firmas externas incompatibles para {}", name),
                    ));
                }
            }
        }
    }
    Ok(signatures.into_values().collect())
}

fn emit_map_instance(ty: &Type) -> String {
    let Some(mangle) = map_mangle(ty) else {
        return String::new();
    };
    let name = format!("lg_{mangle}");
    let (key, key_view, key_view_body, hash, eq, drop_key, clone_key, key_list) =
        if is_map_i64_i64(ty) {
            (
                "int64_t",
                "int64_t",
                "return key;",
                "return lg_hash_int(key);",
                "return left == right;",
                "(void)key;",
                "return key;",
                "lg_list_i64",
            )
        } else {
            (
                "lg_owned_str",
                "lg_str",
                "return lg_owned_str_borrow(&key);",
                "return lg_hash_str(key);",
                "return lg_str_eq(lg_owned_str_borrow(&left), right);",
                "lg_owned_str_drop(key);",
                "return lg_owned_str_clone_dynamic(&key);",
                "lg_list_owned_str",
            )
        };
    let mut output = format!(
        "static inline {key_view} {name}_key_view({key} key) {{ {key_view_body} }}\n\
         static inline uint64_t {name}_hash({key_view} key) {{ {hash} }}\n\
         static inline bool {name}_eq({key} left, {key_view} right) {{ {eq} }}\n\
         static inline void {name}_dropk({key} *key) {{ {drop_key} }}\n\
         static inline {key} {name}_clonek({key} key) {{ {clone_key} }}\n\
         static inline void {name}_dropv(int64_t *value) {{ (void)value; }}\n\
         static inline int64_t {name}_clonev(int64_t value) {{ return value; }}\n"
    );
    output.push_str(
        &MAP_TEMPLATE
            .replace("@N@", &name)
            .replace("@M@", &mangle)
            .replace("@K@", key)
            .replace("@KV@", key_view)
            .replace("@V@", "int64_t")
            .replace("@OPT@", "lg_option_i64")
            .replace("@LK@", key_list)
            .replace("@LV@", "lg_list_i64"),
    );
    output.push_str(&format!(
        "\ntypedef struct {{ {name} value; lg_owner_id owner; uint8_t active; }} lg_owned_{mangle};\n\
         static inline void lg_owned_{mangle}_validate(const lg_owned_{mangle} *source) {{\n\
             if (source == NULL || source->active > 1) lg_panic(\"estado de Map propietario invalido\");\n\
             if (source->active) {name}_validate(&source->value);\n\
             else if (source->value.ents != NULL || source->value.idx != NULL || source->value.n != 0 || source->value.ecap != 0 || source->value.icap != 0 || source->value.len != 0 || source->value.seed != 0 || source->owner.function != 0 || source->owner.index != 0 || source->owner.kind != 0) lg_panic(\"Map inactivo conserva almacenamiento u OwnerId\");\n\
         }}\n\
         static inline lg_owned_{mangle} lg_owned_{mangle}_init({name} value, uint32_t function, uint32_t index, uint32_t kind) {{\n\
             {name}_validate(&value);\n\
             return (lg_owned_{mangle}){{ .value = value, .owner = {{ function, index, kind }}, .active = 1 }};\n\
         }}\n\
         static inline lg_owned_{mangle} lg_owned_{mangle}_move(lg_owned_{mangle} *source) {{\n\
             lg_owned_{mangle}_validate(source);\n\
             if (!source->active) lg_panic(\"transferencia de Map inactivo\");\n\
             lg_owned_{mangle} moved = *source;\n\
             *source = (lg_owned_{mangle}){{ 0 }};\n\
             return moved;\n\
         }}\n\
         static inline void lg_owned_{mangle}_drop(lg_owned_{mangle} *source) {{\n\
             lg_owned_{mangle}_validate(source);\n\
             if (source->active) {{\n\
                 {name}_clear(&source->value);\n\
                 *source = (lg_owned_{mangle}){{ 0 }};\n\
             }}\n\
         }}\n"
    ));
    output
}

fn emit_map_helpers(frontend: &FrontendModule) -> String {
    let mut output = String::new();
    let map_i64_i64 = frontend.functions.iter().any(|function| {
        function
            .expressions
            .iter()
            .any(|expression| is_map_i64_i64(&expression.ty))
            || function
                .locals
                .iter()
                .any(|local| is_map_i64_i64(&local.ty))
            || is_map_i64_i64(&function.return_type)
    });
    let map_string_i64 = frontend.functions.iter().any(|function| {
        function
            .expressions
            .iter()
            .any(|expression| is_map_string_i64(&expression.ty))
            || function
                .locals
                .iter()
                .any(|local| is_map_string_i64(&local.ty))
            || is_map_string_i64(&function.return_type)
    });
    if map_i64_i64 {
        output.push_str(&emit_map_instance(&Type::Vega {
            head: "Map".into(),
            args: vec![Type::I64, Type::I64],
            ownership: crate::verified_ir::ValueOwnership::Owned,
        }));
    }
    if map_string_i64 {
        output.push_str(&emit_map_instance(&Type::Vega {
            head: "Map".into(),
            args: vec![Type::String, Type::I64],
            ownership: crate::verified_ir::ValueOwnership::Owned,
        }));
    }
    output
}

fn ssa_name(value: ValueId) -> String {
    format!("ssa_{}", value.0)
}

struct FunctionEmitter<'a> {
    source: &'a FrontendFunction,
    resource: &'a ResourceSsaFunction,
    functions: &'a HashMap<String, &'a FrontendFunction>,
    symbols: &'a HashMap<String, String>,
    expressions: BTreeMap<ValueId, &'a FrontendExpression>,
    emitted: BTreeSet<ValueId>,
    executed_list_mutations: BTreeSet<ValueId>,
    value_slots: HashMap<ValueId, crate::verified_ir::LocalId>,
    owned_values: BTreeSet<ValueId>,
    consumed_owned_values: BTreeSet<ValueId>,
    pending_moves: HashMap<crate::verified_ir::LocalId, Vec<String>>,
    completed_moves: HashMap<crate::verified_ir::LocalId, usize>,
    remaining_move_events: HashMap<crate::verified_ir::LocalId, usize>,
    for_exits: BTreeMap<u32, Vec<u32>>,
    next_transfer: usize,
    output: String,
    external_calls: &'a [String],
}

impl<'a> FunctionEmitter<'a> {
    fn new(
        source: &'a FrontendFunction,
        resource: &'a ResourceSsaFunction,
        functions: &'a HashMap<String, &'a FrontendFunction>,
        symbols: &'a HashMap<String, String>,
        external_calls: &'a [String],
    ) -> Self {
        let mut value_slots = resource
            .owner_model
            .temporary_values
            .iter()
            .copied()
            .collect::<HashMap<_, _>>();
        for block in &resource.blocks {
            for instruction in &block.instructions {
                match instruction {
                    ResourceInstruction::AllocateString {
                        value,
                        owner_slot: Some(slot),
                        ..
                    }
                    | ResourceInstruction::Allocate {
                        value,
                        owner_slot: Some(slot),
                        kind: crate::resource_ir::ContainerKind::List,
                        ..
                    } => {
                        value_slots.insert(*value, *slot);
                    }
                    _ => {}
                }
            }
        }
        let mut owned_values = source
            .expressions
            .iter()
            .filter(|expression| {
                (expression.ty == Type::String || is_list_i64(&expression.ty))
                    && expression.access == FrontendAccess::Own
            })
            .map(|expression| expression.id)
            .collect::<BTreeSet<_>>();
        for block in &resource.blocks {
            for instruction in &block.instructions {
                match instruction {
                    ResourceInstruction::AssignOwner { value, .. } => {
                        if source.expressions.iter().any(|expression| {
                            expression.id == *value
                                && (expression.ty == Type::String || is_list_i64(&expression.ty))
                        }) {
                            owned_values.insert(*value);
                        }
                    }
                    ResourceInstruction::Invoke { call } | ResourceInstruction::Evaluate(call) => {
                        if let Some(FrontendExpression {
                            kind:
                                FrontendExpressionKind::Call {
                                    arguments,
                                    argument_modes,
                                    ..
                                },
                            ..
                        }) = source
                            .expressions
                            .iter()
                            .find(|expression| expression.id == *call)
                        {
                            for (argument, mode) in arguments.iter().zip(argument_modes) {
                                if *mode == ParamMode::Own
                                    && source.expressions.iter().any(|expression| {
                                        expression.id == *argument
                                            && (expression.ty == Type::String
                                                || is_list_i64(&expression.ty))
                                    })
                                {
                                    owned_values.insert(*argument);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            if let crate::ownership_cfg::OwnershipTerminator::Return(Some(value)) =
                &block.terminator
            {
                if resource.owner_model.return_type == Type::String
                    || is_list_i64(&resource.owner_model.return_type)
                {
                    owned_values.insert(*value);
                }
            }
        }
        let mut remaining_move_events = HashMap::new();
        for block in &resource.blocks {
            for instruction in &block.instructions {
                if let ResourceInstruction::MoveOwner { place } = instruction {
                    *remaining_move_events.entry(place.local).or_insert(0) += 1;
                }
            }
        }
        let mut for_exits = BTreeMap::<u32, Vec<u32>>::new();
        for block in &resource.blocks {
            if let crate::ownership_cfg::OwnershipTerminator::ForNext { exit, .. } =
                &block.terminator
            {
                for_exits.entry(*exit).or_default().push(block.id);
            }
        }
        Self {
            source,
            resource,
            functions,
            symbols,
            expressions: source
                .expressions
                .iter()
                .map(|expr| (expr.id, expr))
                .collect(),
            emitted: BTreeSet::new(),
            executed_list_mutations: BTreeSet::new(),
            value_slots,
            owned_values,
            consumed_owned_values: BTreeSet::new(),
            pending_moves: HashMap::new(),
            completed_moves: HashMap::new(),
            remaining_move_events,
            for_exits,
            next_transfer: 0,
            output: String::new(),
            external_calls,
        }
    }

    fn expression(&self, id: ValueId) -> Result<&'a FrontendExpression> {
        self.expressions
            .get(&id)
            .copied()
            .ok_or_else(|| err(&self.source.name, format!("ValueId {} inexistente", id.0)))
    }

    fn local_type(
        &self,
        local: crate::verified_ir::LocalId,
    ) -> Result<(&'a Type, Option<ParamMode>)> {
        self.resource
            .locals
            .get(local.0 as usize)
            .filter(|entry| entry.0 == local)
            .map(|entry| (&entry.1, entry.2))
            .ok_or_else(|| {
                err(
                    &self.source.name,
                    format!("LocalId {} inexistente", local.0),
                )
            })
    }

    fn owner_for(&self, value: ValueId, ty: &Type) -> Result<crate::owner_model::OwnerId> {
        self.resource
            .owner_model
            .value_bindings
            .iter()
            .find(|binding| binding.value == value && &binding.ty == ty)
            .and_then(|binding| binding.owner)
            .ok_or_else(|| {
                err(
                    &self.source.name,
                    format!("ValueId {} no conserva OwnerId para {:?}", value.0, ty),
                )
            })
    }

    fn list_source(&self, value: ValueId) -> Result<String> {
        let expression = self.expression(value)?;
        if !is_list_i64(&expression.ty) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} no es List[Int]", value.0),
            ));
        }
        let local = self
            .value_slots
            .get(&value)
            .copied()
            .or(match &expression.kind {
                FrontendExpressionKind::Local(local) => Some(*local),
                _ => None,
            });
        Ok(local.map(local_name).unwrap_or_else(|| ssa_name(value)))
    }

    fn list_view_expression(&mut self, value: ValueId) -> Result<String> {
        self.emit_expression(value)?;
        let expression = self.expression(value)?;
        if let FrontendExpressionKind::Local(local) = &expression.kind {
            let (_, mode) = self.local_type(*local)?;
            if mode == Some(ParamMode::Read) {
                return Ok(local_name(*local));
            }
        }
        Ok(format!(
            "lg_owned_list_i64_borrow(&{})",
            self.list_source(value)?
        ))
    }

    fn list_mut_expression(&self, value: ValueId) -> Result<String> {
        let expression = self.expression(value)?;
        if let FrontendExpressionKind::Local(local) = &expression.kind {
            if self.local_type(*local)?.1 == Some(ParamMode::Read) {
                return Err(err(
                    &self.source.name,
                    "no se puede mutar un parámetro List[Int] read",
                ));
            }
        }
        Ok(format!(
            "lg_owned_list_i64_mut(&{})",
            self.list_source(value)?
        ))
    }

    fn list_string_source(&self, value: ValueId) -> Result<String> {
        let expression = self.expression(value)?;
        if !is_list_string(&expression.ty) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} no es List[String]", value.0),
            ));
        }
        let local = self
            .value_slots
            .get(&value)
            .copied()
            .or(match &expression.kind {
                FrontendExpressionKind::Local(local) => Some(*local),
                _ => None,
            });
        Ok(local.map(local_name).unwrap_or_else(|| ssa_name(value)))
    }

    fn list_string_view_expression(&mut self, value: ValueId) -> Result<String> {
        self.emit_expression(value)?;
        let expression = self.expression(value)?;
        if let FrontendExpressionKind::Local(local) = &expression.kind {
            if self.local_type(*local)?.1 == Some(ParamMode::Read) {
                return Ok(local_name(*local));
            }
        }
        Ok(format!(
            "lg_owned_list_owned_str_borrow(&{})",
            self.list_string_source(value)?
        ))
    }

    fn map_source(&self, value: ValueId) -> Result<String> {
        let expression = self.expression(value)?;
        if !is_supported_map(&expression.ty) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} no es un Map admitido", value.0),
            ));
        }
        let local = self
            .value_slots
            .get(&value)
            .copied()
            .or(match &expression.kind {
                FrontendExpressionKind::Local(local) => Some(*local),
                _ => None,
            });
        Ok(local.map(local_name).unwrap_or_else(|| ssa_name(value)))
    }

    fn map_view_expression(&mut self, value: ValueId) -> Result<String> {
        self.emit_expression(value)?;
        let expression = self.expression(value)?;
        let source = self.map_source(value)?;
        if let FrontendExpressionKind::Local(local) = &expression.kind {
            if self.local_type(*local)?.1 == Some(ParamMode::Read) {
                return Ok(source);
            }
        }
        Ok(format!("{}.value", source))
    }

    fn map_mut_expression(&self, value: ValueId) -> Result<String> {
        let expression = self.expression(value)?;
        if let FrontendExpressionKind::Local(local) = &expression.kind {
            if self.local_type(*local)?.1 == Some(ParamMode::Read) {
                return Err(err(
                    &self.source.name,
                    "no se puede mutar un parámetro Map read",
                ));
            }
        }
        Ok(format!("&{}.value", self.map_source(value)?))
    }

    fn emit_list_allocation(&mut self, instruction: &ResourceInstruction) -> Result<bool> {
        let ResourceInstruction::Allocate {
            value,
            owner_slot,
            kind: crate::resource_ir::ContainerKind::List,
            capacity,
            ..
        } = instruction
        else {
            return Ok(false);
        };
        let ty = &self.expression(*value)?.ty;
        if !is_list_i64(ty) {
            return Err(err(
                &self.source.name,
                format!("Allocate List para ValueId {} con tipo {:?}", value.0, ty),
            ));
        }
        let owner = self.owner_for(*value, ty)?;
        if !self.emitted.insert(*value) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} asignado más de una vez", value.0),
            ));
        }
        if let Some(slot) = owner_slot {
            self.value_slots.insert(*value, *slot);
        }
        let destination = self
            .value_slots
            .get(value)
            .copied()
            .map(local_name)
            .unwrap_or_else(|| ssa_name(*value));
        self.output.push_str(&format!(
            "    {} = lg_owned_list_i64_init(lg_list_i64_new(INT64_C({})), {}u, {}u, {}u);\n",
            destination,
            capacity,
            owner.function,
            owner.index,
            owner_kind(owner.kind)
        ));
        Ok(true)
    }

    fn emit_map_allocation(&mut self, instruction: &ResourceInstruction) -> Result<bool> {
        let ResourceInstruction::Allocate {
            value,
            owner_slot,
            kind: crate::resource_ir::ContainerKind::Map,
            capacity,
            ..
        } = instruction
        else {
            return Ok(false);
        };
        let ty = &self.expression(*value)?.ty;
        if !is_supported_map(ty) {
            return Err(err(
                &self.source.name,
                format!(
                    "Allocate Map para ValueId {} con tipo no admitido {:?}",
                    value.0, ty
                ),
            ));
        }
        let owner = self.owner_for(*value, ty)?;
        if !self.emitted.insert(*value) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} asignado más de una vez", value.0),
            ));
        }
        if let Some(slot) = owner_slot {
            self.value_slots.insert(*value, *slot);
        }
        let destination = self
            .value_slots
            .get(value)
            .copied()
            .map(local_name)
            .unwrap_or_else(|| ssa_name(*value));
        self.output.push_str(&format!(
            "    {} = lg_owned_{}_init(lg_{}_new_with_capacity(INT64_C({})), {}u, {}u, {}u);\n",
            destination,
            map_mangle(ty).expect("supported Map has a generated name"),
            map_mangle(ty).expect("supported Map has a generated name"),
            capacity,
            owner.function,
            owner.index,
            owner_kind(owner.kind)
        ));
        Ok(true)
    }

    fn emit_allocation(&mut self, instruction: &ResourceInstruction) -> Result<bool> {
        let ResourceInstruction::AllocateString {
            value,
            owner_slot,
            owner,
            bytes,
            byte_len,
            capacity,
            ..
        } = instruction
        else {
            return Ok(false);
        };
        if usize::try_from(*byte_len).ok() != Some(bytes.len())
            || *capacity < *byte_len
            || std::str::from_utf8(bytes).is_err()
        {
            return Err(err(
                &self.source.name,
                format!("AllocateString inválido para OwnerId {:?}", owner),
            ));
        }
        if !self.emitted.insert(*value) {
            return Err(err(
                &self.source.name,
                format!("ValueId {} asignado más de una vez", value.0),
            ));
        }
        let kind = owner_kind(owner.kind);
        if let Some(slot) = owner_slot {
            self.value_slots.insert(*value, *slot);
        }
        let destination = self
            .value_slots
            .get(value)
            .copied()
            .map(local_name)
            .unwrap_or_else(|| ssa_name(*value));
        self.output.push_str(&format!(
            "    {} = lg_owned_str_init(lg_lit({}, {}), {}u, {}u, {}u);\n",
            destination,
            c_bytes(bytes),
            byte_len,
            owner.function,
            owner.index,
            kind
        ));
        Ok(true)
    }

    fn emit_list_mutation(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::ListOperation,
        arguments: &[ValueId],
        inserted_id: Option<crate::resource_ir::DynamicElementId>,
    ) -> Result<()> {
        let expression = self.expression(call)?;
        let FrontendExpressionKind::Call {
            callee: FrontendCallable::Method { receiver, name },
            arguments: call_arguments,
            ..
        } = &expression.kind
        else {
            return Err(err(
                &self.source.name,
                format!(
                    "ListMutate ValueId {} no referencia una llamada de método",
                    call.0
                ),
            ));
        };
        if *receiver != container
            || call_arguments != arguments
            || !is_list_i64(&self.expression(container)?.ty)
        {
            return Err(err(
                &self.source.name,
                format!(
                    "ListMutate ValueId {} no coincide con su receptor o argumentos",
                    call.0
                ),
            ));
        }
        let target = self.list_mut_expression(container)?;
        match operation {
            crate::resource_ir::ListOperation::Push
                if matches!(name.as_str(), "push" | "append")
                    && arguments.len() == 1
                    && self.expression(arguments[0])?.ty == Type::I64
                    && inserted_id.is_some_and(|id| {
                        id.container == container
                            && id.role == crate::resource_ir::ElementRole::ListValue
                    }) =>
            {
                self.emit_expression(arguments[0])?;
                self.output.push_str(&format!(
                    "    lg_list_i64_push({}, ssa_{});\n",
                    target, arguments[0].0
                ));
            }
            crate::resource_ir::ListOperation::Pop
                if name == "pop"
                    && arguments.is_empty()
                    && is_option_i64(&expression.ty)
                    && inserted_id.is_none() =>
            {
                self.output.push_str(&format!(
                    "    {} = lg_list_i64_pop({});\n",
                    ssa_name(call),
                    target
                ));
            }
            crate::resource_ir::ListOperation::Clear
                if name == "clear" && arguments.is_empty() && inserted_id.is_none() =>
            {
                self.output
                    .push_str(&format!("    lg_list_i64_clear({});\n", target));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "operación List[Int] {:?} no soportada o incoherente para `{}`",
                        operation, name
                    ),
                ))
            }
        }
        self.executed_list_mutations.insert(call);
        self.emitted.insert(call);
        Ok(())
    }

    fn emit_list_method(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        name: &str,
        arguments: &[ValueId],
        return_type: &Type,
    ) -> Result<()> {
        if !is_list_i64(&self.expression(receiver)?.ty) {
            return Err(err(
                &self.source.name,
                format!("método `{}` requiere List[Int]", name),
            ));
        }
        let view = self.list_view_expression(receiver)?;
        match name {
            "len" if arguments.is_empty() && *return_type == Type::I64 => {
                self.output
                    .push_str(&format!("    {} = {}.len;\n", ssa_name(call), view));
            }
            "is_empty" if arguments.is_empty() && *return_type == Type::Bool => {
                self.output
                    .push_str(&format!("    {} = ({}.len == 0);\n", ssa_name(call), view));
            }
            "contains"
                if arguments.len() == 1
                    && self.expression(arguments[0])?.ty == Type::I64
                    && *return_type == Type::Bool =>
            {
                self.emit_expression(arguments[0])?;
                self.output.push_str(&format!(
                    "    {} = lg_list_i64_contains({}, ssa_{});\n",
                    ssa_name(call),
                    view,
                    arguments[0].0
                ));
            }
            "get"
                if arguments.len() == 1
                    && self.expression(arguments[0])?.ty == Type::I64
                    && is_option_i64(return_type) =>
            {
                self.emit_expression(arguments[0])?;
                self.output.push_str(&format!(
                    "    {} = lg_list_i64_get({}, ssa_{});\n",
                    ssa_name(call),
                    view,
                    arguments[0].0
                ));
            }
            "clone" => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "List.clone ValueId {} no tiene ListClone previo en Resource SSA",
                        call.0
                    ),
                ));
            }
            "push" | "append" | "pop" | "clear" => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "List.{} ValueId {} no tiene ListMutate previo en Resource SSA",
                        name, call.0
                    ),
                ));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "llamada List[Int].{} no soportada con firma {:?} -> {:?}",
                        name, arguments, return_type
                    ),
                ));
            }
        }
        Ok(())
    }

    fn emit_list_string_method(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        name: &str,
        arguments: &[ValueId],
        return_type: &Type,
    ) -> Result<()> {
        if !is_list_string(&self.expression(receiver)?.ty) {
            return Err(err(
                &self.source.name,
                format!("método `{}` requiere List[String]", name),
            ));
        }
        let view = self.list_string_view_expression(receiver)?;
        match name {
            "len" if arguments.is_empty() && *return_type == Type::I64 => {
                self.output
                    .push_str(&format!("    {} = {}.len;\n", ssa_name(call), view));
            }
            "is_empty" if arguments.is_empty() && *return_type == Type::Bool => {
                self.output
                    .push_str(&format!("    {} = ({}.len == 0);\n", ssa_name(call), view));
            }
            "contains"
                if arguments.len() == 1
                    && self.expression(arguments[0])?.ty == Type::String
                    && *return_type == Type::Bool =>
            {
                let key = self.view_expression(arguments[0])?;
                self.output.push_str(&format!(
                    "    {} = lg_list_owned_str_contains({}, {});\n",
                    ssa_name(call),
                    view,
                    key
                ));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "llamada List[String].{} no soportada con firma {:?} -> {:?}",
                        name, arguments, return_type
                    ),
                ));
            }
        }
        Ok(())
    }

    fn emit_map_insert(
        &mut self,
        container: ValueId,
        key: ValueId,
        value: ValueId,
        key_id: crate::resource_ir::DynamicElementId,
        value_id: crate::resource_ir::DynamicElementId,
    ) -> Result<()> {
        let map_type = self.expression(container)?.ty.clone();
        let key_type = map_key_type(&map_type).cloned();
        if !is_supported_map(&map_type)
            || key_type.as_ref() != Some(&self.expression(key)?.ty)
            || self.expression(value)?.ty != Type::I64
            || key_id.container != container
            || value_id.container != container
            || key_id.role != crate::resource_ir::ElementRole::MapKey
            || value_id.role != crate::resource_ir::ElementRole::MapValue
            || key_id == value_id
        {
            return Err(err(
                &self.source.name,
                "MapInsert no conserva tipos o identidades independientes de clave y valor",
            ));
        }
        let key_value = if key_type == Some(Type::String) {
            self.owned_expression(key)?
        } else {
            self.emit_expression(key)?;
            ssa_name(key)
        };
        self.emit_expression(value)?;
        let target = self.map_mut_expression(container)?;
        let name = map_mangle(&map_type).expect("supported Map has a generated name");
        self.output.push_str(&format!(
            "    lg_{}_set({}, {}, ssa_{});\n",
            name, target, key_value, value.0
        ));
        Ok(())
    }

    fn emit_map_read(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::MapReadOperation,
        arguments: &[ValueId],
    ) -> Result<()> {
        let expression = self.expression(call)?;
        let FrontendExpressionKind::Call {
            callee: FrontendCallable::Method { receiver, name },
            arguments: call_arguments,
            ..
        } = &expression.kind
        else {
            return Err(err(
                &self.source.name,
                format!(
                    "MapRead ValueId {} no referencia una llamada de método",
                    call.0
                ),
            ));
        };
        let map_type = self.expression(container)?.ty.clone();
        let key_type = map_key_type(&map_type).cloned();
        if *receiver != container || call_arguments != arguments || !is_supported_map(&map_type) {
            return Err(err(
                &self.source.name,
                format!(
                    "MapRead ValueId {} no coincide con su receptor o argumentos",
                    call.0
                ),
            ));
        }
        let map = self.map_view_expression(container)?;
        let map_name = map_mangle(&map_type).expect("supported Map has a generated name");
        match operation {
            crate::resource_ir::MapReadOperation::Get
                if name == "get"
                    && arguments.len() == 1
                    && key_type.as_ref() == Some(&self.expression(arguments[0])?.ty)
                    && is_option_i64(&expression.ty) =>
            {
                let key = if key_type == Some(Type::String) {
                    self.view_expression(arguments[0])?
                } else {
                    self.emit_expression(arguments[0])?;
                    ssa_name(arguments[0])
                };
                self.output.push_str(&format!(
                    "    {} = lg_{}_get({}, {});\n",
                    ssa_name(call),
                    map_name,
                    map,
                    key
                ));
            }
            crate::resource_ir::MapReadOperation::ContainsKey
                if name == "contains_key"
                    && arguments.len() == 1
                    && key_type.as_ref() == Some(&self.expression(arguments[0])?.ty)
                    && expression.ty == Type::Bool =>
            {
                let key = if key_type == Some(Type::String) {
                    self.view_expression(arguments[0])?
                } else {
                    self.emit_expression(arguments[0])?;
                    ssa_name(arguments[0])
                };
                self.output.push_str(&format!(
                    "    {} = lg_{}_contains_key({}, {});\n",
                    ssa_name(call),
                    map_name,
                    map,
                    key
                ));
            }
            crate::resource_ir::MapReadOperation::Keys
                if name == "keys"
                    && arguments.is_empty()
                    && ((key_type == Some(Type::String) && is_list_string(&expression.ty))
                        || (key_type == Some(Type::I64) && is_list_i64(&expression.ty))) =>
            {
                let owner = self.owner_for(call, &expression.ty)?;
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                if key_type == Some(Type::String) {
                    self.output.push_str(&format!(
                        "    {} = lg_owned_list_owned_str_init(lg_{}_keys({}), {}u, {}u, {}u);\n",
                        destination,
                        map_name,
                        map,
                        owner.function,
                        owner.index,
                        owner_kind(owner.kind)
                    ));
                } else {
                    self.output.push_str(&format!(
                        "    {} = lg_owned_list_i64_init(lg_{}_keys({}), {}u, {}u, {}u);\n",
                        destination,
                        map_name,
                        map,
                        owner.function,
                        owner.index,
                        owner_kind(owner.kind)
                    ));
                }
            }
            crate::resource_ir::MapReadOperation::Values
                if name == "values" && arguments.is_empty() && is_list_i64(&expression.ty) =>
            {
                let owner = self.owner_for(call, &expression.ty)?;
                let destination = self
                    .value_slots
                    .get(&call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(call));
                self.output.push_str(&format!(
                    "    {} = lg_owned_list_i64_init(lg_{}_values({}), {}u, {}u, {}u);\n",
                    destination,
                    map_name,
                    map,
                    owner.function,
                    owner.index,
                    owner_kind(owner.kind)
                ));
            }
            crate::resource_ir::MapReadOperation::Len
                if name == "len" && arguments.is_empty() && expression.ty == Type::I64 =>
            {
                self.output
                    .push_str(&format!("    {} = {}.len;\n", ssa_name(call), map));
            }
            crate::resource_ir::MapReadOperation::IsEmpty
                if name == "is_empty" && arguments.is_empty() && expression.ty == Type::Bool =>
            {
                self.output
                    .push_str(&format!("    {} = ({}.len == 0);\n", ssa_name(call), map));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "operación Map[Int, Int] {:?} no soportada o incoherente para `{}`",
                        operation, name
                    ),
                ));
            }
        }
        self.emitted.insert(call);
        Ok(())
    }

    fn emit_map_mutation(
        &mut self,
        call: ValueId,
        container: ValueId,
        operation: crate::resource_ir::MapOperation,
        arguments: &[ValueId],
        inserted_key_id: Option<crate::resource_ir::DynamicElementId>,
        inserted_value_id: Option<crate::resource_ir::DynamicElementId>,
    ) -> Result<()> {
        let expression = self.expression(call)?;
        let FrontendExpressionKind::Call {
            callee: FrontendCallable::Method { receiver, name },
            arguments: call_arguments,
            argument_modes,
            ..
        } = &expression.kind
        else {
            return Err(err(
                &self.source.name,
                format!(
                    "MapMutate ValueId {} no referencia una llamada de método",
                    call.0
                ),
            ));
        };
        let map_type = self.expression(container)?.ty.clone();
        let key_type = map_key_type(&map_type).cloned();
        if *receiver != container || call_arguments != arguments || !is_supported_map(&map_type) {
            return Err(err(
                &self.source.name,
                format!(
                    "MapMutate ValueId {} no coincide con su receptor o argumentos",
                    call.0
                ),
            ));
        }
        let target = self.map_mut_expression(container)?;
        let map_name = map_mangle(&map_type).expect("supported Map has a generated name");
        match operation {
            crate::resource_ir::MapOperation::Insert
                if name == "insert"
                    && arguments.len() == 2
                    && key_type.as_ref() == Some(&self.expression(arguments[0])?.ty)
                    && self.expression(arguments[1])?.ty == Type::I64
                    && expression.ty == Type::Unit
                    && argument_modes.as_slice() == [ParamMode::Own, ParamMode::Own]
                    && inserted_key_id.is_some_and(|id| {
                        id.container == container
                            && id.role == crate::resource_ir::ElementRole::MapKey
                    })
                    && inserted_value_id.is_some_and(|id| {
                        id.container == container
                            && id.role == crate::resource_ir::ElementRole::MapValue
                    })
                    && inserted_key_id != inserted_value_id =>
            {
                let key = if key_type == Some(Type::String) {
                    self.owned_expression(arguments[0])?
                } else {
                    self.emit_expression(arguments[0])?;
                    ssa_name(arguments[0])
                };
                self.emit_expression(arguments[1])?;
                self.output.push_str(&format!(
                    "    lg_{}_set({}, {}, ssa_{});\n",
                    map_name, target, key, arguments[1].0
                ));
            }
            crate::resource_ir::MapOperation::Remove
                if name == "remove"
                    && arguments.len() == 1
                    && key_type.as_ref() == Some(&self.expression(arguments[0])?.ty)
                    && is_option_i64(&expression.ty)
                    && inserted_key_id.is_none()
                    && inserted_value_id.is_none() =>
            {
                let key = if key_type == Some(Type::String) {
                    self.view_expression(arguments[0])?
                } else {
                    self.emit_expression(arguments[0])?;
                    ssa_name(arguments[0])
                };
                self.output.push_str(&format!(
                    "    {} = lg_{}_remove({}, {});\n",
                    ssa_name(call),
                    map_name,
                    target,
                    key
                ));
            }
            crate::resource_ir::MapOperation::Clear
                if name == "clear"
                    && arguments.is_empty()
                    && expression.ty == Type::Unit
                    && inserted_key_id.is_none()
                    && inserted_value_id.is_none() =>
            {
                self.output
                    .push_str(&format!("    lg_{}_clear({});\n", map_name, target));
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "operación Map admitido {:?} no soportada o incoherente para `{}`",
                        operation, name
                    ),
                ));
            }
        }
        self.emitted.insert(call);
        Ok(())
    }

    fn emit_option_i64_method(
        &mut self,
        call: ValueId,
        receiver: ValueId,
        name: &str,
        arguments: &[ValueId],
        return_type: &Type,
    ) -> Result<()> {
        if !is_option_i64(&self.expression(receiver)?.ty) || !arguments.is_empty() {
            return Err(err(
                &self.source.name,
                format!(
                    "Option[Int].{} requiere un receptor válido y cero argumentos",
                    name
                ),
            ));
        }
        self.emit_expression(receiver)?;
        match name {
            "is_some" if *return_type == Type::Bool => self.output.push_str(&format!(
                "    {} = ssa_{}.is_some;\n",
                ssa_name(call),
                receiver.0
            )),
            "unwrap" if *return_type == Type::I64 => self.output.push_str(&format!(
                "    if (!ssa_{}.is_some) lg_panic(\"unwrap de Option vacía\");\n    {} = ssa_{}.value;\n",
                receiver.0,
                ssa_name(call),
                receiver.0
            )),
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "método Option[Int].{} no soportado o con retorno {:?}",
                        name, return_type
                    ),
                ));
            }
        }
        Ok(())
    }

    fn view_expression(&mut self, id: ValueId) -> Result<String> {
        let expression = self.expression(id)?.clone();
        if expression.ty != Type::String {
            return Err(err(
                &self.source.name,
                format!("ValueId {} no es String", id.0),
            ));
        }
        if let FrontendExpressionKind::Local(local) = &expression.kind {
            let (_, mode) = self.local_type(*local)?;
            if mode == Some(ParamMode::Read) {
                return Ok(local_name(*local));
            }
            return Ok(format!("lg_owned_str_borrow(&{})", local_name(*local)));
        }
        self.emit_expression(id)?;
        if let Some(slot) = self.value_slots.get(&id) {
            return Ok(format!("lg_owned_str_borrow(&{})", local_name(*slot)));
        }
        Ok(format!("lg_owned_str_borrow(&{})", ssa_name(id)))
    }

    fn owned_expression(&mut self, id: ValueId) -> Result<String> {
        let expression = self.expression(id)?.clone();
        if expression.ty != Type::String {
            let move_symbol = c_move_symbol(&expression.ty).ok_or_else(|| {
                err(
                    &self.source.name,
                    format!(
                        "ValueId {} no tiene move C para su tipo propietario {:?}",
                        id.0, expression.ty
                    ),
                )
            })?;
            if !self.consumed_owned_values.insert(id) {
                return Err(err(
                    &self.source.name,
                    format!("ValueId propietario {} se consume más de una vez", id.0),
                ));
            }
            if is_list_i64(&expression.ty) {
                if let FrontendExpressionKind::Local(local) = expression.kind {
                    if !self.emitted.insert(id) {
                        self.output.push_str(&format!(
                            "    if (!{}.active) lg_panic(\"Resource SSA {}: ValueId {} ya consumido\");\n",
                            ssa_name(id),
                            self.source.name,
                            id.0
                        ));
                        return Ok(format!("lg_owned_list_i64_move(&{})", ssa_name(id)));
                    }
                    let source = if let Some(pending) = self
                        .pending_moves
                        .get_mut(&local)
                        .and_then(|moves| moves.pop())
                    {
                        pending
                    } else {
                        if self.remaining_move_events.get(&local).copied().unwrap_or(0) > 0 {
                            *self.completed_moves.entry(local).or_default() += 1;
                        }
                        local_name(local)
                    };
                    self.output.push_str(&format!(
                        "    if (!{}.active) lg_panic(\"Resource SSA MoveOwner en {}: slot {} inactivo\");\n",
                        source, self.source.name, source
                    ));
                    self.output.push_str(&format!(
                        "    {} = lg_owned_list_i64_move(&{});\n",
                        ssa_name(id),
                        source
                    ));
                    return Ok(format!("lg_owned_list_i64_move(&{})", ssa_name(id)));
                }
            }
            self.emit_expression(id)?;
            let source = if let Some(slot) = self.value_slots.get(&id).copied() {
                if let Some(pending) = self
                    .pending_moves
                    .get_mut(&slot)
                    .and_then(|moves| moves.pop())
                {
                    pending
                } else {
                    if self.remaining_move_events.get(&slot).copied().unwrap_or(0) > 0 {
                        *self.completed_moves.entry(slot).or_default() += 1;
                    }
                    local_name(slot)
                }
            } else {
                ssa_name(id)
            };
            return Ok(format!("{}(&{})", move_symbol, source));
        }
        if !self.consumed_owned_values.insert(id) {
            return Err(err(
                &self.source.name,
                format!("ValueId String {} se consume más de una vez", id.0),
            ));
        }
        if let FrontendExpressionKind::Local(local) = expression.kind {
            if !self.emitted.insert(id) {
                self.output.push_str(&format!(
                    "    if (!{}.active) lg_panic(\"Resource SSA {}: ValueId {} ya consumido\");\n",
                    ssa_name(id),
                    self.source.name,
                    id.0
                ));
                return Ok(format!("lg_owned_str_move(&{})", ssa_name(id)));
            }
            let source = if let Some(pending) = self
                .pending_moves
                .get_mut(&local)
                .and_then(|moves| moves.pop())
            {
                pending
            } else {
                if self.remaining_move_events.get(&local).copied().unwrap_or(0) > 0 {
                    *self.completed_moves.entry(local).or_default() += 1;
                }
                local_name(local)
            };
            self.output.push_str(&format!(
                "    if (!{}.active) lg_panic(\"Resource SSA MoveOwner en {}: slot {} inactivo\");\n",
                source, self.source.name, source
            ));
            self.output.push_str(&format!(
                "    {} = lg_owned_str_move(&{});\n",
                ssa_name(id),
                source
            ));
            return Ok(format!("lg_owned_str_move(&{})", ssa_name(id)));
        }
        self.emit_expression(id)?;
        if let Some(slot) = self.value_slots.get(&id).copied() {
            let source = if let Some(pending) = self
                .pending_moves
                .get_mut(&slot)
                .and_then(|moves| moves.pop())
            {
                pending
            } else {
                if self.remaining_move_events.get(&slot).copied().unwrap_or(0) > 0 {
                    *self.completed_moves.entry(slot).or_default() += 1;
                }
                local_name(slot)
            };
            self.output.push_str(&format!(
                "    if (!{}.active) lg_panic(\"Resource SSA MoveOwner: slot {} inactivo\");\n",
                source, source
            ));
            return Ok(format!("lg_owned_str_move(&{})", source));
        }
        self.output.push_str(&format!(
            "    if (!{}.active) lg_panic(\"Resource SSA {}: ValueId {} inactivo\");\n",
            ssa_name(id),
            self.source.name,
            id.0
        ));
        Ok(format!("lg_owned_str_move(&{})", ssa_name(id)))
    }

    fn emit_expression(&mut self, id: ValueId) -> Result<()> {
        if self.emitted.contains(&id) || self.executed_list_mutations.contains(&id) {
            return Ok(());
        }
        let expression = self.expression(id)?.clone();
        match expression.kind {
            FrontendExpressionKind::String(_) => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "literal String ValueId {} no tiene AllocateString previo en Resource SSA",
                        id.0
                    ),
                ));
            }
            FrontendExpressionKind::List(_) => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "literal List ValueId {} no tiene Allocate previo en Resource SSA",
                        id.0
                    ),
                ));
            }
            FrontendExpressionKind::Bool(value) => {
                self.output.push_str(&format!(
                    "    {} = {};\n",
                    ssa_name(id),
                    if value { "true" } else { "false" }
                ));
            }
            FrontendExpressionKind::I64(value) => {
                self.output
                    .push_str(&format!("    {} = INT64_C({});\n", ssa_name(id), value));
            }
            FrontendExpressionKind::Local(local) => {
                let (ty, mode) = self.local_type(local)?;
                match ty {
                    Type::String if expression.access == FrontendAccess::Own => {
                        if mode == Some(ParamMode::Read) {
                            return Err(err(
                                &self.source.name,
                                "no se puede mover un parámetro String read",
                            ));
                        }
                        let source = if let Some(pending) = self
                            .pending_moves
                            .get_mut(&local)
                            .and_then(|moves| moves.pop())
                        {
                            pending
                        } else {
                            if self.remaining_move_events.get(&local).copied().unwrap_or(0) > 0 {
                                *self.completed_moves.entry(local).or_default() += 1;
                            }
                            local_name(local)
                        };
                        self.output.push_str(&format!(
                            "    if (!{}.active) lg_panic(\"Resource SSA MoveOwner en {}: slot {} inactivo\");\n",
                            source, self.source.name, source
                        ));
                        self.output.push_str(&format!(
                            "    {} = lg_owned_str_move(&{});\n",
                            ssa_name(id),
                            source
                        ));
                    }
                    Type::String => return Ok(()),
                    Type::Resource(_)
                    | Type::Vega {
                        ownership: crate::verified_ir::ValueOwnership::Owned,
                        ..
                    } if expression.access == FrontendAccess::Own => {
                        if mode == Some(ParamMode::Read) {
                            return Err(err(
                                &self.source.name,
                                "no se puede mover un parámetro read",
                            ));
                        }
                        let move_symbol = c_move_symbol(ty).ok_or_else(|| {
                            err(
                                &self.source.name,
                                format!("tipo propietario sin move C: {:?}", ty),
                            )
                        })?;
                        let source = if let Some(pending) = self
                            .pending_moves
                            .get_mut(&local)
                            .and_then(|moves| moves.pop())
                        {
                            pending
                        } else {
                            if self.remaining_move_events.get(&local).copied().unwrap_or(0) > 0 {
                                *self.completed_moves.entry(local).or_default() += 1;
                            }
                            local_name(local)
                        };
                        self.output.push_str(&format!(
                            "    {} = {}(&{});\n",
                            ssa_name(id),
                            move_symbol,
                            source
                        ));
                    }
                    Type::Resource(_)
                    | Type::Vega {
                        ownership: crate::verified_ir::ValueOwnership::Owned,
                        ..
                    } => return Ok(()),
                    Type::Bool => self.output.push_str(&format!(
                        "    {} = {};\n",
                        ssa_name(id),
                        local_name(local)
                    )),
                    Type::I64 => self.output.push_str(&format!(
                        "    {} = {};\n",
                        ssa_name(id),
                        local_name(local)
                    )),
                    ty if is_option_i64(ty) => self.output.push_str(&format!(
                        "    {} = {};\n",
                        ssa_name(id),
                        local_name(local)
                    )),
                    _ => {
                        return Err(err(
                            &self.source.name,
                            format!("lectura de local no soportada: {:?}", ty),
                        ))
                    }
                }
            }
            FrontendExpressionKind::Binary { op, left, right } => {
                let left_expr = self.expression(left)?.clone();
                let right_expr = self.expression(right)?.clone();
                if expression.ty == Type::String && op == FrontendBinaryOp::Add {
                    let left_view = self.view_expression(left)?;
                    let right_view = self.view_expression(right)?;
                    let owner = self.owner_for(id, &Type::String)?;
                    let joined = format!("joined_{}", id.0);
                    self.output.push_str(&format!(
                        "    if (!lg_try_str_concat({}, {}, &{})) lg_panic(\"fallo al concatenar String\");\n",
                        left_view, right_view, joined
                    ));
                    let destination = self
                        .value_slots
                        .get(&id)
                        .copied()
                        .map(local_name)
                        .unwrap_or_else(|| ssa_name(id));
                    self.output.push_str(&format!(
                        "    {} = lg_owned_str_init({}, {}u, {}u, {}u);\n",
                        destination,
                        joined,
                        owner.function,
                        owner.index,
                        owner_kind(owner.kind)
                    ));
                } else if left_expr.ty == Type::String
                    && right_expr.ty == Type::String
                    && matches!(op, FrontendBinaryOp::Eq | FrontendBinaryOp::Ne)
                {
                    let left_view = self.view_expression(left)?;
                    let right_view = self.view_expression(right)?;
                    let comparator = format!("lg_str_eq({}, {})", left_view, right_view);
                    self.output.push_str(&format!(
                        "    {} = {};\n",
                        ssa_name(id),
                        if op == FrontendBinaryOp::Eq {
                            comparator
                        } else {
                            format!("!{}", comparator)
                        }
                    ));
                } else if left_expr.ty == Type::I64 && right_expr.ty == Type::I64 {
                    self.emit_expression(left)?;
                    self.emit_expression(right)?;
                    match op {
                        FrontendBinaryOp::Add | FrontendBinaryOp::Sub | FrontendBinaryOp::Mul => {
                            let builtin = match op {
                                FrontendBinaryOp::Add => "__builtin_add_overflow",
                                FrontendBinaryOp::Sub => "__builtin_sub_overflow",
                                FrontendBinaryOp::Mul => "__builtin_mul_overflow",
                                _ => unreachable!(),
                            };
                            self.output.push_str(&format!(
                                "    if ({}(ssa_{}, ssa_{}, &{})) lg_panic(\"desbordamiento aritmetico Int\");\n",
                                builtin, left.0, right.0, ssa_name(id)
                            ));
                        }
                        FrontendBinaryOp::Div | FrontendBinaryOp::Rem => {
                            let operator = if op == FrontendBinaryOp::Div {
                                "/"
                            } else {
                                "%"
                            };
                            self.output.push_str(&format!(
                                "    if (ssa_{} == 0 || (ssa_{} == INT64_MIN && ssa_{} == -1)) lg_panic(\"division Int invalida\");\n    {} = ssa_{} {} ssa_{};\n",
                                right.0, left.0, right.0, ssa_name(id), left.0, operator, right.0
                            ));
                        }
                        FrontendBinaryOp::Eq
                        | FrontendBinaryOp::Ne
                        | FrontendBinaryOp::Lt
                        | FrontendBinaryOp::Le
                        | FrontendBinaryOp::Gt
                        | FrontendBinaryOp::Ge => {
                            let operator = match op {
                                FrontendBinaryOp::Eq => "==",
                                FrontendBinaryOp::Ne => "!=",
                                FrontendBinaryOp::Lt => "<",
                                FrontendBinaryOp::Le => "<=",
                                FrontendBinaryOp::Gt => ">",
                                FrontendBinaryOp::Ge => ">=",
                                _ => unreachable!(),
                            };
                            self.output.push_str(&format!(
                                "    {} = ssa_{} {} ssa_{};\n",
                                ssa_name(id),
                                left.0,
                                operator,
                                right.0
                            ));
                        }
                        _ => {
                            return Err(err(
                                &self.source.name,
                                "operador Int no soportado en Resource SSA C",
                            ))
                        }
                    }
                } else {
                    return Err(err(
                        &self.source.name,
                        "operación Binary no soportada en Resource SSA C",
                    ));
                }
            }
            FrontendExpressionKind::Index { base, index } => {
                if !is_list_i64(&self.expression(base)?.ty)
                    || self.expression(index)?.ty != Type::I64
                    || expression.ty != Type::I64
                {
                    return Err(err(
                        &self.source.name,
                        "indexación C requiere List[Int] e índice Int",
                    ));
                }
                self.emit_expression(index)?;
                let view = self.list_view_expression(base)?;
                self.output.push_str(&format!(
                    "    {} = lg_list_i64_at({}, ssa_{});\n",
                    ssa_name(id),
                    view,
                    index.0
                ));
            }
            FrontendExpressionKind::Call {
                callee, arguments, ..
            } => {
                if let FrontendCallable::Method { receiver, name } = callee {
                    if is_option_i64(&self.expression(receiver)?.ty) {
                        self.emit_option_i64_method(
                            id,
                            receiver,
                            &name,
                            &arguments,
                            &expression.ty,
                        )?;
                    } else if is_list_string(&self.expression(receiver)?.ty) {
                        self.emit_list_string_method(
                            id,
                            receiver,
                            &name,
                            &arguments,
                            &expression.ty,
                        )?;
                    } else {
                        self.emit_list_method(id, receiver, &name, &arguments, &expression.ty)?;
                    }
                } else {
                    let FrontendCallable::Named(name) = callee else {
                        return Err(err(
                            &self.source.name,
                            "solo se admiten llamadas directas verificadas en Resource SSA C",
                        ));
                    };
                    if name == "print" {
                        if arguments.len() != 1 {
                            return Err(err(
                                &self.source.name,
                                "print requiere exactamente un argumento",
                            ));
                        }
                        let argument = arguments[0];
                        let argument_type = &self.expression(argument)?.ty;
                        let call = match argument_type {
                            Type::String => {
                                format!("lg_print_str({})", self.view_expression(argument)?)
                            }
                            Type::Bool => {
                                self.emit_expression(argument)?;
                                format!("lg_print_bool(ssa_{})", argument.0)
                            }
                            Type::I64 => {
                                self.emit_expression(argument)?;
                                format!("lg_print_int(ssa_{})", argument.0)
                            }
                            _ => {
                                return Err(err(
                                    &self.source.name,
                                    "tipo de print no soportado en Resource SSA C",
                                ))
                            }
                        };
                        self.output.push_str(&format!("    {};\n", call));
                    } else if self.external_calls.contains(&name) {
                        let FrontendExpressionKind::Call {
                            argument_modes,
                            expected_argument_types,
                            ..
                        } = &self.expression(id)?.kind
                        else {
                            unreachable!()
                        };
                        if arguments.len() != expected_argument_types.len()
                            || arguments.len() != argument_modes.len()
                        {
                            return Err(err(
                                &self.source.name,
                                format!("firma externa incompleta para {}", name),
                            ));
                        }
                        let mut args = Vec::new();
                        for ((argument, expected), mode) in arguments
                            .iter()
                            .zip(expected_argument_types)
                            .zip(argument_modes)
                        {
                            let actual = &self.expression(*argument)?.ty;
                            if *actual == Type::String {
                                args.push(match mode {
                                    ParamMode::Own => self.owned_expression(*argument)?,
                                    ParamMode::Read => self.view_expression(*argument)?,
                                    ParamMode::Mut => {
                                        return Err(err(
                                            &self.source.name,
                                            "parámetro externo String mut no soportado",
                                        ))
                                    }
                                });
                            } else if actual.is_resource() && *mode == ParamMode::Own {
                                args.push(self.owned_expression(*argument)?);
                            } else {
                                if c_owned_type(expected, Some(*mode)).is_none() {
                                    return Err(err(
                                        &self.source.name,
                                        format!(
                                            "tipo de argumento externo no soportado: {:?}",
                                            expected
                                        ),
                                    ));
                                }
                                self.emit_expression(*argument)?;
                                args.push(ssa_name(*argument));
                            }
                        }
                        let symbol = external_symbol(&name);
                        let invocation = format!("{}({})", symbol, args.join(", "));
                        if expression.ty == Type::Unit {
                            self.output.push_str(&format!("    {};\n", invocation));
                        } else {
                            let destination = self
                                .value_slots
                                .get(&id)
                                .copied()
                                .map(local_name)
                                .unwrap_or_else(|| ssa_name(id));
                            self.output
                                .push_str(&format!("    {} = {};\n", destination, invocation));
                        }
                    } else {
                        let callee = self.functions.get(&name).ok_or_else(|| {
                            err(
                                &self.source.name,
                                format!("llamada sin cuerpo Vega verificable: {}", name),
                            )
                        })?;
                        let symbol = self.symbols.get(&name).ok_or_else(|| {
                            err(&self.source.name, format!("símbolo ausente para {}", name))
                        })?;
                        if arguments.len() != callee.params.len() {
                            return Err(err(
                                &self.source.name,
                                format!("aridad no coincide para {}", name),
                            ));
                        }
                        let mut args = Vec::new();
                        for (index, argument) in arguments.iter().enumerate() {
                            let mode = callee.params[index].mode;
                            let arg_ty = &self.expression(*argument)?.ty;
                            if *arg_ty == Type::String {
                                args.push(match mode {
                                    ParamMode::Own => self.owned_expression(*argument)?,
                                    ParamMode::Read => self.view_expression(*argument)?,
                                    ParamMode::Mut => {
                                        return Err(err(
                                            &self.source.name,
                                            "parámetro String mut no soportado",
                                        ))
                                    }
                                });
                            } else if is_list_i64(arg_ty) {
                                args.push(match mode {
                                    ParamMode::Own => self.owned_expression(*argument)?,
                                    ParamMode::Read => self.list_view_expression(*argument)?,
                                    ParamMode::Mut => {
                                        return Err(err(
                                            &self.source.name,
                                            "parámetro List[Int] mut no soportado",
                                        ))
                                    }
                                });
                            } else if is_supported_map(arg_ty) {
                                args.push(match mode {
                                    ParamMode::Own => self.owned_expression(*argument)?,
                                    ParamMode::Read => self.map_view_expression(*argument)?,
                                    ParamMode::Mut => {
                                        return Err(err(
                                            &self.source.name,
                                            "parámetro Map[Int, Int] mut no soportado",
                                        ))
                                    }
                                });
                            } else {
                                self.emit_expression(*argument)?;
                                args.push(ssa_name(*argument));
                            }
                        }
                        let invocation = format!("{}({})", symbol, args.join(", "));
                        match &expression.ty {
                            Type::String => {
                                let destination = self
                                    .value_slots
                                    .get(&id)
                                    .copied()
                                    .map(local_name)
                                    .unwrap_or_else(|| ssa_name(id));
                                self.output
                                    .push_str(&format!("    {} = {};\n", destination, invocation));
                            }
                            ty if is_list_i64(ty) => {
                                let destination = self
                                    .value_slots
                                    .get(&id)
                                    .copied()
                                    .map(local_name)
                                    .unwrap_or_else(|| ssa_name(id));
                                self.output
                                    .push_str(&format!("    {} = {};\n", destination, invocation));
                            }
                            ty if is_supported_map(ty) => {
                                let destination = self
                                    .value_slots
                                    .get(&id)
                                    .copied()
                                    .map(local_name)
                                    .unwrap_or_else(|| ssa_name(id));
                                self.output
                                    .push_str(&format!("    {} = {};\n", destination, invocation));
                            }
                            Type::Unit => self.output.push_str(&format!("    {};\n", invocation)),
                            Type::Bool => self.output.push_str(&format!(
                                "    {} = {};\n",
                                ssa_name(id),
                                invocation
                            )),
                            Type::I64 => self.output.push_str(&format!(
                                "    {} = {};\n",
                                ssa_name(id),
                                invocation
                            )),
                            other => {
                                return Err(err(
                                    &self.source.name,
                                    format!("retorno de llamada no soportado: {:?}", other),
                                ))
                            }
                        }
                    }
                }
            }
            FrontendExpressionKind::Unary { op, operand } => {
                self.emit_expression(operand)?;
                if c_owned_type(&expression.ty, None).is_none() {
                    return Err(err(&self.source.name, "tipo Unary no soportado"));
                }
                match (op, expression.ty) {
                    (crate::verified_ir::UnaryOp::Negate, Type::I64) => self.output.push_str(&format!(
                        "    if (__builtin_sub_overflow(INT64_C(0), ssa_{}, &{})) lg_panic(\"desbordamiento aritmetico Int\");\n",
                        operand.0, ssa_name(id)
                    )),
                    (crate::verified_ir::UnaryOp::Not, Type::Bool) => self.output.push_str(&format!(
                        "    {} = !ssa_{};\n", ssa_name(id), operand.0
                    )),
                    _ => return Err(err(&self.source.name, "combinación Unary no soportada")),
                }
            }
            _ => {
                return Err(err(
                    &self.source.name,
                    format!(
                        "expresión no soportada en Resource SSA C: {:?}",
                        expression.kind
                    ),
                ))
            }
        }
        self.emitted.insert(id);
        Ok(())
    }

    fn emit_instruction(
        &mut self,
        instruction: &ResourceInstruction,
        terminator: &crate::ownership_cfg::OwnershipTerminator,
    ) -> Result<()> {
        if self.emit_list_allocation(instruction)? {
            return Ok(());
        }
        if self.emit_map_allocation(instruction)? {
            return Ok(());
        }
        if self.emit_allocation(instruction)? {
            return Ok(());
        }
        match instruction {
            ResourceInstruction::ListClone {
                call,
                source,
                owner_slot,
            } => {
                let ty = &self.expression(*call)?.ty;
                if !is_list_i64(ty) || !is_list_i64(&self.expression(*source)?.ty) {
                    return Err(err(
                        &self.source.name,
                        "ListClone requiere List[Int] de entrada y salida",
                    ));
                }
                let owner = self.owner_for(*call, ty)?;
                if let Some(slot) = owner_slot {
                    self.value_slots.insert(*call, *slot);
                }
                let destination = self
                    .value_slots
                    .get(call)
                    .copied()
                    .map(local_name)
                    .unwrap_or_else(|| ssa_name(*call));
                let source_view = self.list_view_expression(*source)?;
                self.output.push_str(&format!(
                    "    {} = lg_owned_list_i64_init(lg_list_i64_clone({}), {}u, {}u, {}u);\n",
                    destination,
                    source_view,
                    owner.function,
                    owner.index,
                    owner_kind(owner.kind)
                ));
                self.emitted.insert(*call);
                Ok(())
            }
            ResourceInstruction::ListInsert {
                container,
                element,
                id,
            } => {
                if id.container != *container
                    || id.role != crate::resource_ir::ElementRole::ListValue
                    || !is_list_i64(&self.expression(*container)?.ty)
                    || self.expression(*element)?.ty != Type::I64
                {
                    return Err(err(
                        &self.source.name,
                        "ListInsert no conserva el tipo o la identidad del elemento",
                    ));
                }
                self.emit_expression(*element)?;
                let target = self.list_mut_expression(*container)?;
                self.output.push_str(&format!(
                    "    lg_list_i64_push({}, ssa_{});\n",
                    target, element.0
                ));
                Ok(())
            }
            ResourceInstruction::MapInsert {
                container,
                key,
                value,
                key_id,
                value_id,
            } => self.emit_map_insert(*container, *key, *value, *key_id, *value_id),
            ResourceInstruction::MapRead {
                call,
                container,
                operation,
                arguments,
            } => self.emit_map_read(*call, *container, *operation, arguments),
            ResourceInstruction::MapMutate {
                call,
                container,
                operation,
                arguments,
                inserted_key_id,
                inserted_value_id,
            } => self.emit_map_mutation(
                *call,
                *container,
                *operation,
                arguments,
                *inserted_key_id,
                *inserted_value_id,
            ),
            ResourceInstruction::AssignPlace { target, value } => {
                let target_expression = self.expression(*target)?;
                let FrontendExpressionKind::Index { base, index } = &target_expression.kind else {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "AssignPlace ValueId {} no soportado fuera de List[Int] indexado",
                            target.0
                        ),
                    ));
                };
                let base = *base;
                let index = *index;
                if !is_list_i64(&self.expression(base)?.ty)
                    || self.expression(index)?.ty != Type::I64
                    || self.expression(*value)?.ty != Type::I64
                {
                    return Err(err(
                        &self.source.name,
                        "AssignPlace indexado requiere List[Int], índice Int y valor Int",
                    ));
                }
                self.emit_expression(index)?;
                self.emit_expression(*value)?;
                let list = self.list_mut_expression(base)?;
                self.output.push_str(&format!(
                    "    lg_list_i64_set({}, ssa_{}, ssa_{});\n",
                    list, index.0, value.0
                ));
                Ok(())
            }
            ResourceInstruction::ListMutate {
                call,
                container,
                operation,
                arguments,
                inserted_id,
            } => self.emit_list_mutation(*call, *container, *operation, arguments, *inserted_id),
            ResourceInstruction::InitializeOwner { .. }
            | ResourceInstruction::ReadOwner { .. }
            | ResourceInstruction::BorrowOwner { .. }
            | ResourceInstruction::EndBorrow { .. } => Ok(()),
            ResourceInstruction::AssumeVariant { place, variant } => {
                if !is_option_i64(self.local_type(place.local)?.0)
                    || !matches!(variant.as_str(), "Some" | "None")
                {
                    return Err(err(
                        &self.source.name,
                        "AssumeVariant C solo admite Some/None de Option[Int]",
                    ));
                }
                Ok(())
            }
            ResourceInstruction::MoveOwner { place } => {
                if !place.projections.is_empty() {
                    return Err(err(
                        &self.source.name,
                        "MoveOwner proyectado String no tiene lowering",
                    ));
                }
                let (ty, mode) = self.local_type(place.local)?;
                if !matches!(
                    ty,
                    Type::String
                        | Type::Resource(_)
                        | Type::Vega {
                            ownership: crate::verified_ir::ValueOwnership::Owned,
                            ..
                        }
                ) || mode == Some(ParamMode::Read)
                {
                    return Err(err(
                        &self.source.name,
                        "MoveOwner requiere un slot propietario con move C",
                    ));
                }
                if let Some(remaining) = self.remaining_move_events.get_mut(&place.local) {
                    *remaining = remaining.saturating_sub(1);
                }
                let completed = self.completed_moves.entry(place.local).or_default();
                if *completed > 0 {
                    *completed -= 1;
                } else {
                    self.pending_moves
                        .entry(place.local)
                        .or_default()
                        .push(local_name(place.local));
                }
                Ok(())
            }
            ResourceInstruction::DropOwner { place, ty, .. } => {
                if let crate::ownership_cfg::OwnershipTerminator::Return(Some(value)) = terminator {
                    if self.value_returns_from_local(*value, place.local) {
                        return Ok(());
                    }
                }
                if !place.projections.is_empty() {
                    return Err(err(
                        &self.source.name,
                        "DropOwner proyectado no tiene lowering C",
                    ));
                }
                let (local_ty, mode) = self.local_type(place.local)?;
                if local_ty != ty || mode == Some(ParamMode::Read) {
                    return Err(err(
                        &self.source.name,
                        "DropOwner apunta a un slot que no posee el tipo declarado",
                    ));
                }
                if *ty == Type::String {
                    self.output.push_str(&format!(
                        "    lg_owned_str_drop(&{});\n",
                        local_name(place.local)
                    ));
                } else {
                    let drop = c_owned_drop(ty).ok_or_else(|| {
                        err(
                            &self.source.name,
                            format!("tipo sin destructor C: {:?}", ty),
                        )
                    })?;
                    self.output
                        .push_str(&format!("    {}(&{});\n", drop, local_name(place.local)));
                }
                Ok(())
            }
            ResourceInstruction::AssignLocal { local, value } => {
                let (ty, mode) = self.local_type(*local)?;
                if mode == Some(ParamMode::Read) || ty.is_resource() {
                    return Err(err(
                        &self.source.name,
                        "AssignLocal requiere un slot escalar mutable; los propietarios usan AssignOwner",
                    ));
                }
                let value_type = &self.expression(*value)?.ty;
                if value_type != ty {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "AssignLocal cambia el tipo del slot {:?} a {:?}",
                            ty, value_type
                        ),
                    ));
                }
                self.emit_expression(*value)?;
                match ty {
                    Type::Bool | Type::I64 => self.output.push_str(&format!(
                        "    {} = {};
",
                        local_name(*local),
                        ssa_name(*value)
                    )),
                    ty if is_option_i64(ty) => self.output.push_str(&format!(
                        "    {} = {};\n",
                        local_name(*local),
                        ssa_name(*value)
                    )),
                    Type::Unit => {}
                    _ => {
                        return Err(err(
                            &self.source.name,
                            format!("AssignLocal no soportado para {:?}", ty),
                        ))
                    }
                }
                Ok(())
            }
            ResourceInstruction::AssignOwner {
                local,
                value,
                replaces_owner,
            } => {
                let (ty, mode) = self.local_type(*local)?;
                if mode == Some(ParamMode::Read) {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "AssignOwner no puede escribir el parámetro read local {} de tipo {:?}",
                            local.0, ty
                        ),
                    ));
                }
                if !ty.is_resource() {
                    if self.expression(*value)?.ty != *ty {
                        return Err(err(
                            &self.source.name,
                            "AssignOwner de valor Copy tiene tipos incompatibles",
                        ));
                    }
                    self.emit_expression(*value)?;
                    self.output.push_str(&format!(
                        "    {} = {};\n",
                        local_name(*local),
                        ssa_name(*value)
                    ));
                    return Ok(());
                }
                let source = self.owned_expression(*value)?;
                let transfer = format!("transfer_{}", self.next_transfer);
                self.next_transfer += 1;
                if *ty == Type::String {
                    self.output
                        .push_str(&format!("    lg_owned_str {} = {};\n", transfer, source));
                    if *replaces_owner {
                        self.output.push_str(&format!(
                            "    lg_owned_str_drop(&{});\n",
                            local_name(*local)
                        ));
                    }
                    self.output.push_str(&format!(
                        "    {} = lg_owned_str_move(&{});\n",
                        local_name(*local),
                        transfer
                    ));
                } else {
                    let cty = c_owned_type(ty, None).ok_or_else(|| {
                        err(
                            &self.source.name,
                            "tipo de AssignOwner sin representación C",
                        )
                    })?;
                    let drop = c_owned_drop(ty).ok_or_else(|| {
                        err(&self.source.name, "tipo de AssignOwner sin destructor C")
                    })?;
                    let move_symbol = c_move_symbol(ty)
                        .ok_or_else(|| err(&self.source.name, "tipo de AssignOwner sin move C"))?;
                    self.output
                        .push_str(&format!("    {} {} = {};\n", cty, transfer, source));
                    if *replaces_owner {
                        self.output
                            .push_str(&format!("    {}(&{});\n", drop, local_name(*local)));
                    }
                    self.output.push_str(&format!(
                        "    {} = {}(&{});\n",
                        local_name(*local),
                        move_symbol,
                        transfer
                    ));
                }
                Ok(())
            }
            ResourceInstruction::Invoke { call } | ResourceInstruction::Evaluate(call) => {
                self.emit_expression(*call)
            }
            _ => Err(err(
                &self.source.name,
                format!("instrucción Resource SSA sin lowering C: {:?}", instruction),
            )),
        }
    }

    fn value_returns_from_local(&self, value: ValueId, local: crate::verified_ir::LocalId) -> bool {
        let Ok(expression) = self.expression(value) else {
            return false;
        };
        if !expression.ty.is_resource() {
            return false;
        }
        match &expression.kind {
            FrontendExpressionKind::Local(source) => *source == local,
            _ => self.value_slots.get(&value).copied() == Some(local),
        }
    }

    fn emit_terminator(
        &mut self,
        block_id: u32,
        terminator: &crate::ownership_cfg::OwnershipTerminator,
    ) -> Result<()> {
        use crate::ownership_cfg::OwnershipTerminator as Term;
        match terminator {
            Term::Jump(target) => {
                if let Some(headers) = self.for_exits.get(target) {
                    for header in headers {
                        self.output.push_str(&format!(
                            "    for_started_{} = false;\n    for_index_{} = 0;\n",
                            header, header
                        ));
                    }
                }
                self.output
                    .push_str(&format!("    goto vega_block_{};\n", target));
            }
            Term::Branch {
                condition,
                then_block,
                else_block,
            } => {
                self.emit_expression(*condition)?;
                self.output.push_str(&format!(
                    "    if (ssa_{}) goto vega_block_{}; else goto vega_block_{};\n",
                    condition.0, then_block, else_block
                ));
            }
            Term::Match {
                scrutinee,
                arms,
                otherwise,
            } => {
                if !is_option_i64(&self.expression(*scrutinee)?.ty) {
                    return Err(err(
                        &self.source.name,
                        "Match C solo admite Option[Int] de get/pop de List[Int]",
                    ));
                }
                self.emit_expression(*scrutinee)?;
                let mut seen_some = false;
                let mut seen_none = false;
                let mut seen_wildcard = false;
                for (pattern, target) in arms {
                    match pattern {
                        crate::verified_ir::FrontendPattern::Variant { name, args }
                            if name == "Some" && args.len() == 1 && !seen_some =>
                        {
                            seen_some = true;
                            match &args[0] {
                                crate::verified_ir::FrontendPattern::Bind(local) => {
                                    if self.local_type(*local)?.0 != &Type::I64 {
                                        return Err(err(
                                            &self.source.name,
                                            "Some(value) de Option[Int] requiere binding Int",
                                        ));
                                    }
                                    self.output.push_str(&format!(
                                        "    if (ssa_{}.is_some) {{ {} = ssa_{}.value; goto vega_block_{}; }}\n",
                                        scrutinee.0,
                                        local_name(*local),
                                        scrutinee.0,
                                        target
                                    ));
                                }
                                crate::verified_ir::FrontendPattern::Wildcard => {
                                    self.output.push_str(&format!(
                                        "    if (ssa_{}.is_some) goto vega_block_{};\n",
                                        scrutinee.0, target
                                    ));
                                }
                                _ => {
                                    return Err(err(
                                        &self.source.name,
                                        "patrón Some no soportado para Option[Int]",
                                    ));
                                }
                            }
                        }
                        crate::verified_ir::FrontendPattern::Variant { name, args }
                            if name == "None" && args.is_empty() && !seen_none =>
                        {
                            seen_none = true;
                            self.output.push_str(&format!(
                                "    if (!ssa_{}.is_some) goto vega_block_{};\n",
                                scrutinee.0, target
                            ));
                        }
                        crate::verified_ir::FrontendPattern::Wildcard if !seen_wildcard => {
                            seen_wildcard = true;
                            self.output
                                .push_str(&format!("    goto vega_block_{};\n", target));
                        }
                        _ => {
                            return Err(err(
                                &self.source.name,
                                "patrones Match duplicados o no soportados para Option[Int]",
                            ));
                        }
                    }
                }
                self.output
                    .push_str(&format!("    goto vega_block_{};\n", otherwise));
            }
            Term::ForNext {
                iterable,
                pattern,
                body,
                exit,
                ..
            } => {
                if !is_list_i64(&self.expression(*iterable)?.ty) {
                    return Err(err(&self.source.name, "ForNext C solo admite List[Int]"));
                }
                let binding = match pattern {
                    crate::verified_ir::FrontendPattern::Bind(local) => {
                        if self.local_type(*local)?.0 != &Type::I64 {
                            return Err(err(
                                &self.source.name,
                                "iteración List[Int] requiere binding Int",
                            ));
                        }
                        Some(*local)
                    }
                    crate::verified_ir::FrontendPattern::Wildcard => None,
                    _ => {
                        return Err(err(
                            &self.source.name,
                            "patrón de iteración no soportado para List[Int]",
                        ));
                    }
                };
                let view = self.list_view_expression(*iterable)?;
                self.output.push_str(&format!(
                    "    if (!for_started_{}) {{ for_index_{} = 0; for_started_{} = true; }}\n",
                    block_id, block_id, block_id
                ));
                self.output.push_str(&format!(
                    "    if (for_index_{} < {}.len) {{\n",
                    block_id, view
                ));
                if let Some(local) = binding {
                    self.output.push_str(&format!(
                        "        {} = lg_list_i64_at({}, for_index_{});\n",
                        local_name(local),
                        view,
                        block_id
                    ));
                }
                self.output.push_str(&format!(
                    "        ++for_index_{};\n        goto vega_block_{};\n    }} else {{\n        for_started_{} = false;\n        for_index_{} = 0;\n        goto vega_block_{};\n    }}\n",
                    block_id, body, block_id, block_id, exit
                ));
            }
            Term::Return(Some(value)) if self.resource.owner_model.return_type.is_resource() => {
                let returned = self.owned_expression(*value)?;
                self.output.push_str(&format!("    return {};\n", returned));
            }
            Term::Return(Some(value)) if self.resource.owner_model.return_type == Type::Unit => {
                self.emit_expression(*value)?;
                self.output.push_str("    return 0;\n");
            }
            Term::Return(Some(value)) => {
                self.emit_expression(*value)?;
                self.output
                    .push_str(&format!("    return ssa_{};\n", value.0));
            }
            Term::Return(None) if self.resource.owner_model.return_type == Type::Unit => {
                self.output.push_str("    return 0;\n");
            }
            Term::Return(None) => {
                return Err(err(
                    &self.source.name,
                    "retorno vacío en función con tipo de retorno no Unit",
                ));
            }
            Term::Unreachable => self.output.push_str("    __builtin_unreachable();\n"),
            other => {
                return Err(err(
                    &self.source.name,
                    format!("terminador sin lowering C Resource SSA: {:?}", other),
                ))
            }
        }
        Ok(())
    }

    fn emit(mut self) -> Result<String> {
        let mut parameter_locals = BTreeSet::new();
        for parameter in &self.source.params {
            parameter_locals.insert(parameter.local);
        }
        let return_type =
            c_owned_type(&self.resource.owner_model.return_type, None).ok_or_else(|| {
                err(
                    &self.source.name,
                    "tipo de retorno fuera del subconjunto Resource SSA C",
                )
            })?;
        let c_return = if self.source.name == "main" {
            "int".to_string()
        } else {
            return_type
        };
        let mut parameters = Vec::new();
        for parameter in &self.source.params {
            let (ty, _mode) = self.local_type(parameter.local)?;
            let cty = c_owned_type(ty, Some(parameter.mode)).ok_or_else(|| {
                err(
                    &self.source.name,
                    "tipo de parámetro fuera del subconjunto Resource SSA C",
                )
            })?;
            if parameter.mode == ParamMode::Mut {
                return Err(err(
                    &self.source.name,
                    "parámetro mut String/scalar no soportado por Resource SSA C",
                ));
            }
            parameters.push(format!("{} {}", cty, local_name(parameter.local)));
        }
        if self.source.name == "main" && !parameters.is_empty() {
            return Err(err(&self.source.name, "main no puede recibir parámetros"));
        }
        let symbol = if self.source.name == "main" {
            "main".into()
        } else {
            format!("vega_{}", ident(&self.source.name))
        };
        self.output.push_str(&format!(
            "{} {}({}) {{\n",
            c_return,
            symbol,
            if parameters.is_empty() {
                "void".into()
            } else {
                parameters.join(", ")
            }
        ));
        for (local, ty, mode) in &self.resource.locals {
            if parameter_locals.contains(local) {
                continue;
            }
            let cty = c_owned_type(ty, *mode).ok_or_else(|| {
                err(
                    &self.source.name,
                    format!("local {} no soportado: {:?}", local.0, ty),
                )
            })?;
            let initializer = match ty {
                Type::String => "{0}",
                Type::Bool => "false",
                Type::I64 => "0",
                Type::Unit => "0",
                _ => "{0}",
            };
            self.output.push_str(&format!(
                "    {} {} = {};\n",
                cty,
                local_name(*local),
                initializer
            ));
        }
        for expression in &self.source.expressions {
            match &expression.ty {
                Type::String => {
                    let needs_owned_temp = match &expression.kind {
                        FrontendExpressionKind::Local(_) => {
                            self.owned_values.contains(&expression.id)
                        }
                        _ => !self.value_slots.contains_key(&expression.id),
                    };
                    if needs_owned_temp {
                        self.output.push_str(&format!(
                            "    lg_owned_str {} = {{0}};\n",
                            ssa_name(expression.id)
                        ));
                    }
                }
                Type::Bool => self
                    .output
                    .push_str(&format!("    bool {} = false;\n", ssa_name(expression.id))),
                Type::I64 => self
                    .output
                    .push_str(&format!("    int64_t {} = 0;\n", ssa_name(expression.id))),
                other if is_option_i64(other) => self.output.push_str(&format!(
                    "    lg_option_i64 {} = {{0}};\n",
                    ssa_name(expression.id)
                )),
                Type::Unit => {}
                other if other.is_resource() => {
                    let cty = c_owned_type(other, None).ok_or_else(|| {
                        err(
                            &self.source.name,
                            format!("tipo SSA propietario sin C type: {:?}", other),
                        )
                    })?;
                    self.output.push_str(&format!(
                        "    {} {} = {{0}};\n",
                        cty,
                        ssa_name(expression.id)
                    ));
                }
                other => {
                    return Err(err(
                        &self.source.name,
                        format!(
                            "ValueId {} con tipo fuera del subconjunto Resource SSA C: {:?}",
                            expression.id.0, other
                        ),
                    ))
                }
            }
            if expression.ty == Type::String
                && matches!(
                    &expression.kind,
                    FrontendExpressionKind::Binary {
                        op: FrontendBinaryOp::Add,
                        ..
                    }
                )
            {
                self.output
                    .push_str(&format!("    lg_str joined_{} = {{0}};\n", expression.id.0));
            }
        }
        for block in &self.resource.blocks {
            if matches!(
                &block.terminator,
                crate::ownership_cfg::OwnershipTerminator::ForNext { .. }
            ) {
                self.output.push_str(&format!(
                    "    bool for_started_{} = false;\n    int64_t for_index_{} = 0;\n",
                    block.id, block.id
                ));
            }
        }
        self.output
            .push_str(&format!("    goto vega_block_{};\n", self.resource.entry));
        for block in &self.resource.blocks {
            self.output
                .push_str(&format!("vega_block_{}: ;\n", block.id));
            for instruction in &block.instructions {
                self.emit_instruction(instruction, &block.terminator)?;
            }
            self.emit_terminator(block.id, &block.terminator)?;
        }
        let has_list_values = self
            .source
            .expressions
            .iter()
            .any(|expression| is_list_i64(&expression.ty))
            || self
                .resource
                .locals
                .iter()
                .any(|(_, ty, _)| is_list_i64(ty));
        if has_list_values {
            for (local, _, _) in &self.resource.locals {
                self.output
                    .push_str(&format!("    (void){};\n", local_name(*local)));
            }
            for expression in &self.source.expressions {
                let has_ssa_storage = match (&expression.ty, &expression.kind) {
                    (Type::Unit, _) => false,
                    (Type::String, FrontendExpressionKind::Local(_)) => {
                        self.owned_values.contains(&expression.id)
                    }
                    (Type::String, _) => !self.value_slots.contains_key(&expression.id),
                    _ => true,
                };
                if has_ssa_storage {
                    self.output
                        .push_str(&format!("    (void){};\n", ssa_name(expression.id)));
                }
            }
        }
        if self.pending_moves.values().any(|moves| !moves.is_empty())
            || self.completed_moves.values().any(|count| *count != 0)
            || self.remaining_move_events.values().any(|count| *count != 0)
        {
            return Err(err(&self.source.name, format!(
                "MoveOwner sin correspondencia de consumo en Resource SSA C: pending={:?}, completed={:?}, remaining={:?}",
                self.pending_moves, self.completed_moves, self.remaining_move_events
            )));
        }
        self.output.push_str("}\n\n");
        Ok(self.output)
    }
}

pub fn generate(frontend: &FrontendModule, resources: &ResourceSsaModule) -> Result<String> {
    // Keep the public emitter fail-closed as well: callers must not be able to
    // bypass the capability check and obtain partially emitted C. This is an
    // AST-free backend; unsupported declarations/instructions are never
    // reconstructed from the source tree.
    if let Some(reason) = support_error(frontend, resources) {
        return Err(err(
            "<Resource SSA C>",
            format!("sin lowering C completo: {}", reason),
        ));
    }
    crate::resource_ir::verify(resources).map_err(|errors| {
        err(
            "<Resource SSA>",
            errors
                .into_iter()
                .map(|e| format!("{}: {}", e.function, e.message))
                .collect::<Vec<_>>()
                .join("; "),
        )
    })?;
    if frontend.functions.len() != resources.functions.len() {
        return Err(err(
            "<módulo>",
            "Resource SSA no contiene exactamente las funciones frontend",
        ));
    }
    let functions = frontend
        .functions
        .iter()
        .map(|f| (f.name.clone(), f))
        .collect::<HashMap<_, _>>();
    let mut symbols = HashMap::new();
    let mut used = BTreeSet::new();
    for function in &frontend.functions {
        let symbol = if function.name == "main" {
            "main".into()
        } else {
            format!("vega_{}", ident(&function.name))
        };
        if !used.insert(symbol.clone()) {
            return Err(err(
                &function.name,
                format!("colisión de símbolo C {}", symbol),
            ));
        }
        symbols.insert(function.name.clone(), symbol);
    }

    let mut output = emit_opaque_layouts(frontend)?;
    output.push_str(&emit_map_helpers(frontend));
    output.push_str(&emit_external_prototypes(frontend)?);
    for function in &frontend.functions {
        let resource = resources
            .functions
            .iter()
            .find(|candidate| candidate.name == function.name)
            .ok_or_else(|| err(&function.name, "función ausente en Resource SSA"))?;
        let return_type =
            c_owned_type(&resource.owner_model.return_type, None).ok_or_else(|| {
                err(
                    &function.name,
                    "tipo de retorno no soportado por Resource SSA C",
                )
            })?;
        let c_return = if function.name == "main" {
            "int".to_string()
        } else {
            return_type
        };
        let mut params = Vec::new();
        for parameter in &function.params {
            let local = resource
                .locals
                .get(parameter.local.0 as usize)
                .ok_or_else(|| err(&function.name, "parámetro con LocalId inexistente"))?;
            let ty = c_owned_type(&local.1, Some(parameter.mode)).ok_or_else(|| {
                err(
                    &function.name,
                    "tipo de parámetro no soportado por Resource SSA C",
                )
            })?;
            params.push(format!("{} {}", ty, local_name(parameter.local)));
        }
        output.push_str(&format!(
            "{} {}({});\n",
            c_return,
            symbols[&function.name],
            if params.is_empty() {
                "void".into()
            } else {
                params.join(", ")
            }
        ));
    }
    output.push('\n');
    for function in &frontend.functions {
        let resource = resources
            .functions
            .iter()
            .find(|candidate| candidate.name == function.name)
            .ok_or_else(|| err(&function.name, "función ausente en Resource SSA"))?;
        output.push_str(
            &FunctionEmitter::new(
                function,
                resource,
                &functions,
                &symbols,
                &frontend.external_calls,
            )
            .emit()?,
        );
    }
    Ok(output)
}

/// Selects the AST-free emitter only when every declaration, expression,
/// terminator and Resource SSA instruction belongs to the implemented subset.
/// This is a capability predicate, not permission to fall back to AST codegen.
pub fn support_error(frontend: &FrontendModule, resources: &ResourceSsaModule) -> Option<String> {
    use crate::ownership_cfg::OwnershipTerminator as Term;
    use crate::verified_ir::{
        DestructorContract, FrontendDeclarationKind, FrontendTypeLayoutKind, ValueOwnership,
    };
    if frontend.functions.len() != resources.functions.len() {
        return Some("cantidad de funciones frontend/Resource SSA distinta".into());
    }
    if let Some(declaration) = frontend.declarations.iter().find(|declaration| {
        declaration.kind == FrontendDeclarationKind::Extern
            && declaration.abi == Some(crate::verified_ir::FrontendAbi::Rust)
    }) {
        return Some(format!(
            "ABI Rust para el módulo `{}` no puede emitirse como C; usa --build para compilar llamadas Rust nativas mediante Cargo",
            declaration.name
        ));
    }
    if let Some(declaration) = frontend.declarations.iter().find(|declaration| {
        !matches!(
            declaration.kind,
            FrontendDeclarationKind::Import | FrontendDeclarationKind::Extern
        )
    }) {
        return Some(format!(
            "declaración {:?} '{}' sin lowering C Resource SSA",
            declaration.kind, declaration.name
        ));
    }
    if let Some(layout) = frontend.layouts.iter().find(|layout| {
        !layout.generic_params.is_empty()
            || matches!(
                &layout.kind,
                FrontendTypeLayoutKind::Opaque {
                    destructor: DestructorContract::RustNative { .. }
                }
            )
    }) {
        return Some(format!(
            "layout '{}' requiere especialización o destructor no ejecutable desde C",
            layout.name
        ));
    }
    let opaque_names = frontend
        .layouts
        .iter()
        .map(|layout| layout.name.as_str())
        .collect::<BTreeSet<_>>();
    let allowed_type = |ty: &Type| match ty {
        Type::String | Type::Bool | Type::I64 | Type::Unit => true,
        Type::Resource(name) => opaque_names.contains(name.as_str()),
        Type::Vega {
            head,
            args,
            ownership,
        } => {
            (*ownership == ValueOwnership::Owned
                && head == "List"
                && args.as_slice() == [Type::I64])
                || (head == "Option" && args.as_slice() == [Type::I64])
                || is_supported_map(ty)
                || is_list_string(ty)
                || (args.is_empty()
                    && *ownership == ValueOwnership::Owned
                    && opaque_names.contains(head.as_str()))
        }
        _ => false,
    };
    let map_rejection = |ty: &Type| match ty {
        Type::Vega { head, args, .. } if head == "Map" && !is_supported_map(ty) => Some(
            if args
                .first()
                .is_some_and(|key| *key != Type::I64 && *key != Type::String)
            {
                format!(
                    "Map key type {:?} has no verified Hash/Eq implementation in Resource SSA C",
                    args.first()
                )
            } else {
                format!(
                    "Map value type {:?} has no verified Resource SSA C lowering",
                    args.get(1)
                )
            },
        ),
        _ => None,
    };
    let known_functions = frontend
        .functions
        .iter()
        .map(|function| function.name.as_str())
        .collect::<BTreeSet<_>>();
    for source in &frontend.functions {
        let Some(resource) = resources
            .functions
            .iter()
            .find(|candidate| candidate.name == source.name)
        else {
            return Some(format!("función '{}' ausente en Resource SSA", source.name));
        };
        if let Some((_, ty, _)) = resource
            .locals
            .iter()
            .find(|(_, ty, _)| map_rejection(ty).is_some())
        {
            return map_rejection(ty);
        }
        if let Some(reason) = map_rejection(&resource.owner_model.return_type) {
            return Some(reason);
        }
        if resource
            .locals
            .iter()
            .any(|(_, ty, mode)| is_supported_map(ty) && *mode == Some(ParamMode::Mut))
        {
            return Some("parámetros Map[Int, Int] mut no tienen lowering C".into());
        }
        if !allowed_type(&resource.owner_model.return_type) {
            return Some(format!(
                "retorno no soportado en '{}': {:?}",
                source.name, resource.owner_model.return_type
            ));
        }
        if let Some((local, ty, _)) = resource.locals.iter().find(|(_, ty, _)| !allowed_type(ty)) {
            return Some(format!(
                "local {} de '{}' tiene tipo no soportado: {:?}",
                local.0, source.name, ty
            ));
        }
        for expression in &source.expressions {
            if !allowed_type(&expression.ty) {
                return Some(format!(
                    "ValueId {} de '{}' tiene tipo no soportado: {:?}",
                    expression.id.0, source.name, expression.ty
                ));
            }
            match &expression.kind {
                FrontendExpressionKind::Bool(_)
                | FrontendExpressionKind::I64(_)
                | FrontendExpressionKind::String(_)
                | FrontendExpressionKind::Local(_) => {}
                FrontendExpressionKind::List(items) => {
                    if !is_list_i64(&expression.ty)
                        || items.iter().any(|item| {
                            source
                                .expressions
                                .get(item.0 as usize)
                                .is_none_or(|element| element.ty != Type::I64)
                        })
                    {
                        return Some(format!(
                            "literal List ValueId {} no es List[Int]",
                            expression.id.0
                        ));
                    }
                }
                FrontendExpressionKind::Map(entries) => {
                    if !is_supported_map(&expression.ty)
                        || entries.iter().any(|(key, value)| {
                            source
                                .expressions
                                .get(key.0 as usize)
                                .is_none_or(|key| map_key_type(&expression.ty) != Some(&key.ty))
                                || source
                                    .expressions
                                    .get(value.0 as usize)
                                    .is_none_or(|value| value.ty != Type::I64)
                        })
                    {
                        return Some(format!(
                            "literal Map ValueId {} no es Map[Int, Int]",
                            expression.id.0
                        ));
                    }
                }
                FrontendExpressionKind::Index { base, index } => {
                    if source
                        .expressions
                        .get(base.0 as usize)
                        .is_none_or(|base| !is_list_i64(&base.ty))
                        || source
                            .expressions
                            .get(index.0 as usize)
                            .is_none_or(|index| index.ty != Type::I64)
                        || expression.ty != Type::I64
                    {
                        return Some(format!(
                            "Index ValueId {} no es List[Int][Int]",
                            expression.id.0
                        ));
                    }
                }
                FrontendExpressionKind::Unary { .. } => {
                    if !matches!(expression.ty, Type::Bool | Type::I64) {
                        return Some(format!("Unary ValueId {} no soportado", expression.id.0));
                    }
                }
                FrontendExpressionKind::Binary { op, left, right } => {
                    let Some(left) = source.expressions.get(left.0 as usize) else {
                        return Some(format!(
                            "Binary ValueId {} referencia operando izquierdo inexistente",
                            expression.id.0
                        ));
                    };
                    let Some(right) = source.expressions.get(right.0 as usize) else {
                        return Some(format!(
                            "Binary ValueId {} referencia operando derecho inexistente",
                            expression.id.0
                        ));
                    };
                    let string_binary = left.ty == Type::String
                        && right.ty == Type::String
                        && matches!(
                            op,
                            FrontendBinaryOp::Add | FrontendBinaryOp::Eq | FrontendBinaryOp::Ne
                        )
                        && (expression.ty == Type::String || expression.ty == Type::Bool);
                    let integer_binary = left.ty == Type::I64
                        && right.ty == Type::I64
                        && matches!(
                            op,
                            FrontendBinaryOp::Add
                                | FrontendBinaryOp::Sub
                                | FrontendBinaryOp::Mul
                                | FrontendBinaryOp::Div
                                | FrontendBinaryOp::Rem
                                | FrontendBinaryOp::Eq
                                | FrontendBinaryOp::Ne
                                | FrontendBinaryOp::Lt
                                | FrontendBinaryOp::Le
                                | FrontendBinaryOp::Gt
                                | FrontendBinaryOp::Ge
                        );
                    if !string_binary && !integer_binary {
                        return Some(format!(
                            "Binary ValueId {} no soportado: {:?} {:?} {:?}",
                            expression.id.0, left.ty, op, right.ty
                        ));
                    }
                }
                FrontendExpressionKind::Call {
                    callee: FrontendCallable::Named(name),
                    arguments,
                    ..
                } => {
                    if name != "print"
                        && !known_functions.contains(name.as_str())
                        && !frontend.external_calls.contains(name)
                    {
                        return Some(format!(
                            "llamada '{}' sin cuerpo Vega ni contrato externo",
                            name
                        ));
                    }
                    if frontend.external_calls.contains(name)
                        && arguments.iter().any(|argument| {
                            source
                                .expressions
                                .get(argument.0 as usize)
                                .is_some_and(|argument| {
                                    is_list_i64(&argument.ty) || is_supported_map(&argument.ty)
                                })
                        })
                    {
                        return Some(format!(
                            "List[Int] y Map[Int, Int] no se cruzan por llamadas externas C en '{}'",
                            name
                        ));
                    }
                }
                FrontendExpressionKind::Call {
                    callee: FrontendCallable::Method { receiver, name },
                    arguments,
                    receiver_mode,
                    ..
                } => {
                    let Some(receiver) = source.expressions.get(receiver.0 as usize) else {
                        return Some(format!(
                            "método List ValueId {} referencia un receptor inexistente",
                            expression.id.0
                        ));
                    };
                    let args_are_i64 = arguments.iter().all(|argument| {
                        source
                            .expressions
                            .get(argument.0 as usize)
                            .is_some_and(|argument| argument.ty == Type::I64)
                    });
                    let map_key = map_key_type(&receiver.ty);
                    let args_match_map_key = arguments.len() == 1
                        && map_key.is_some_and(|key| {
                            source
                                .expressions
                                .get(arguments[0].0 as usize)
                                .is_some_and(|argument| &argument.ty == key)
                        });
                    let supported = is_list_i64(&receiver.ty)
                        && match name.as_str() {
                            "len" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && expression.ty == Type::I64
                            }
                            "is_empty" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && expression.ty == Type::Bool
                            }
                            "contains" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.len() == 1
                                    && args_are_i64
                                    && expression.ty == Type::Bool
                            }
                            "get" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.len() == 1
                                    && args_are_i64
                                    && is_option_i64(&expression.ty)
                            }
                            "clone" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && is_list_i64(&expression.ty)
                            }
                            "push" | "append" => {
                                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                                    && arguments.len() == 1
                                    && args_are_i64
                                    && expression.ty == Type::Unit
                            }
                            "pop" => {
                                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                                    && arguments.is_empty()
                                    && is_option_i64(&expression.ty)
                            }
                            "clear" => {
                                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                                    && arguments.is_empty()
                                    && expression.ty == Type::Unit
                            }
                            _ => false,
                        };
                    let supported_list_string = is_list_string(&receiver.ty)
                        && match name.as_str() {
                            "len" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && expression.ty == Type::I64
                            }
                            "is_empty" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && expression.ty == Type::Bool
                            }
                            "contains" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.len() == 1
                                    && source
                                        .expressions
                                        .get(arguments[0].0 as usize)
                                        .is_some_and(|argument| argument.ty == Type::String)
                                    && expression.ty == Type::Bool
                            }
                            _ => false,
                        };
                    let supported_map = is_supported_map(&receiver.ty)
                        && match name.as_str() {
                            "get" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && args_match_map_key
                                    && is_option_i64(&expression.ty)
                            }
                            "contains_key" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && args_match_map_key
                                    && expression.ty == Type::Bool
                            }
                            "keys" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && if map_key == Some(&Type::String) {
                                        is_list_string(&expression.ty)
                                    } else {
                                        is_list_i64(&expression.ty)
                                    }
                            }
                            "values" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && is_list_i64(&expression.ty)
                            }
                            "len" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && expression.ty == Type::I64
                            }
                            "is_empty" => {
                                *receiver_mode == Some(ParamMode::Read)
                                    && arguments.is_empty()
                                    && expression.ty == Type::Bool
                            }
                            "insert" => {
                                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                                    && arguments.len() == 2
                                    && map_key.is_some_and(|key| {
                                        source
                                            .expressions
                                            .get(arguments[0].0 as usize)
                                            .is_some_and(|argument| &argument.ty == key)
                                    })
                                    && source
                                        .expressions
                                        .get(arguments[1].0 as usize)
                                        .is_some_and(|argument| argument.ty == Type::I64)
                                    && expression.ty == Type::Unit
                            }
                            "remove" => {
                                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                                    && args_match_map_key
                                    && is_option_i64(&expression.ty)
                            }
                            "clear" => {
                                matches!(receiver_mode, Some(ParamMode::Mut | ParamMode::Own))
                                    && arguments.is_empty()
                                    && expression.ty == Type::Unit
                            }
                            _ => false,
                        };
                    let supported_option = is_option_i64(&receiver.ty)
                        && arguments.is_empty()
                        && match name.as_str() {
                            "is_some" => expression.ty == Type::Bool,
                            "unwrap" => expression.ty == Type::I64,
                            _ => false,
                        };
                    if !supported && !supported_list_string && !supported_map && !supported_option {
                        return Some(format!(
                            "método List/Map/Option del subconjunto C {} no soportado o con firma incompatible",
                            name
                        ));
                    }
                }
                other => return Some(format!("expresión {:?} sin lowering C Resource SSA", other)),
            }
        }
        for block in &resource.blocks {
            match &block.terminator {
                Term::Jump(_) | Term::Branch { .. } | Term::Return(_) | Term::Unreachable => {}
                Term::Match {
                    scrutinee, arms, ..
                } => {
                    if source
                        .expressions
                        .get(scrutinee.0 as usize)
                        .is_none_or(|value| !is_option_i64(&value.ty))
                        || arms.iter().any(|(pattern, _)| match pattern {
                            crate::verified_ir::FrontendPattern::Wildcard => false,
                            crate::verified_ir::FrontendPattern::Variant { name, args } => {
                                !((name == "Some"
                                    && args.len() == 1
                                    && matches!(
                                        args.first(),
                                        Some(
                                            crate::verified_ir::FrontendPattern::Bind(_)
                                                | crate::verified_ir::FrontendPattern::Wildcard
                                        )
                                    ))
                                    || (name == "None" && args.is_empty()))
                            }
                            _ => true,
                        })
                    {
                        return Some(format!(
                            "Match de '{}' fuera del subconjunto Option[Int]",
                            source.name
                        ));
                    }
                }
                Term::ForNext {
                    iterable, pattern, ..
                } => {
                    let valid_pattern = match pattern {
                        crate::verified_ir::FrontendPattern::Wildcard => true,
                        crate::verified_ir::FrontendPattern::Bind(local) => resource
                            .locals
                            .get(local.0 as usize)
                            .is_some_and(|(_, ty, _)| *ty == Type::I64),
                        _ => false,
                    };
                    if source
                        .expressions
                        .get(iterable.0 as usize)
                        .is_none_or(|value| !is_list_i64(&value.ty))
                        || !valid_pattern
                    {
                        return Some(format!(
                            "ForNext de '{}' fuera del subconjunto List[Int]",
                            source.name
                        ));
                    }
                }
                other => {
                    return Some(format!(
                        "terminador {:?} sin lowering en '{}'",
                        other, source.name
                    ));
                }
            }
            for instruction in &block.instructions {
                let supported = match instruction {
                    ResourceInstruction::Allocate {
                        value,
                        kind: crate::resource_ir::ContainerKind::List,
                        ..
                    } => source
                        .expressions
                        .get(value.0 as usize)
                        .is_some_and(|value| is_list_i64(&value.ty)),
                    ResourceInstruction::Allocate {
                        value,
                        kind: crate::resource_ir::ContainerKind::Map,
                        ..
                    } => source
                        .expressions
                        .get(value.0 as usize)
                        .is_some_and(|value| is_supported_map(&value.ty)),
                    ResourceInstruction::AllocateString { .. }
                    | ResourceInstruction::InitializeOwner { .. }
                    | ResourceInstruction::ReadOwner { .. }
                    | ResourceInstruction::MoveOwner { .. }
                    | ResourceInstruction::BorrowOwner { .. }
                    | ResourceInstruction::EndBorrow { .. }
                    | ResourceInstruction::DropOwner { .. }
                    | ResourceInstruction::AssumeVariant { .. }
                    | ResourceInstruction::AssignOwner { .. }
                    | ResourceInstruction::AssignLocal { .. }
                    | ResourceInstruction::Invoke { .. }
                    | ResourceInstruction::Evaluate(_) => true,
                    ResourceInstruction::ListInsert {
                        container,
                        element,
                        id,
                    } => {
                        id.container == *container
                            && id.role == crate::resource_ir::ElementRole::ListValue
                            && source
                                .expressions
                                .get(container.0 as usize)
                                .is_some_and(|value| is_list_i64(&value.ty))
                            && source
                                .expressions
                                .get(element.0 as usize)
                                .is_some_and(|value| value.ty == Type::I64)
                    }
                    ResourceInstruction::ListClone {
                        call, source: base, ..
                    } => {
                        source.expressions.get(call.0 as usize).is_some_and(|call| {
                            is_list_i64(&call.ty)
                                && matches!(
                                    &call.kind,
                                    FrontendExpressionKind::Call {
                                        callee: FrontendCallable::Method {
                                            receiver,
                                            name,
                                        },
                                        arguments,
                                        ..
                                    } if *receiver == *base
                                        && name == "clone"
                                        && arguments.is_empty()
                                )
                        }) && source
                            .expressions
                            .get(base.0 as usize)
                            .is_some_and(|value| is_list_i64(&value.ty))
                    }
                    ResourceInstruction::ListMutate { operation, .. } => matches!(
                        operation,
                        crate::resource_ir::ListOperation::Push
                            | crate::resource_ir::ListOperation::Pop
                            | crate::resource_ir::ListOperation::Clear
                    ),
                    ResourceInstruction::MapInsert {
                        container,
                        key,
                        value,
                        key_id,
                        value_id,
                    } => {
                        key_id.container == *container
                            && value_id.container == *container
                            && key_id.role == crate::resource_ir::ElementRole::MapKey
                            && value_id.role == crate::resource_ir::ElementRole::MapValue
                            && key_id != value_id
                            && source
                                .expressions
                                .get(container.0 as usize)
                                .is_some_and(|map| is_supported_map(&map.ty))
                            && source
                                .expressions
                                .get(key.0 as usize)
                                .zip(
                                    source
                                        .expressions
                                        .get(container.0 as usize)
                                        .and_then(|map| map_key_type(&map.ty)),
                                )
                                .is_some_and(|(key, expected)| &key.ty == expected)
                            && source
                                .expressions
                                .get(value.0 as usize)
                                .is_some_and(|value| value.ty == Type::I64)
                    }
                    ResourceInstruction::MapRead { call, .. } => source
                        .expressions
                        .get(call.0 as usize)
                        .is_some_and(|call| {
                            matches!(
                                &call.kind,
                                FrontendExpressionKind::Call {
                                    callee: FrontendCallable::Method { receiver, name },
                                    ..
                                } if source.expressions.get(receiver.0 as usize)
                                    .is_some_and(|receiver| is_supported_map(&receiver.ty))
                                    && matches!(
                                        name.as_str(),
                                        "get" | "contains_key" | "keys" | "values" | "len" | "is_empty"
                                    )
                            )
                        }),
                    ResourceInstruction::MapMutate { call, .. } => source
                        .expressions
                        .get(call.0 as usize)
                        .is_some_and(|call| {
                            matches!(
                                &call.kind,
                                FrontendExpressionKind::Call {
                                    callee: FrontendCallable::Method { receiver, name },
                                    ..
                                } if source.expressions.get(receiver.0 as usize)
                                    .is_some_and(|receiver| is_supported_map(&receiver.ty))
                                    && matches!(name.as_str(), "insert" | "remove" | "clear")
                            )
                        }),
                    ResourceInstruction::AssignPlace { target, value } => {
                        source
                            .expressions
                            .get(target.0 as usize)
                            .is_some_and(|target| {
                                matches!(
                                    &target.kind,
                                    FrontendExpressionKind::Index { base, index }
                                        if source.expressions.get(base.0 as usize)
                                            .is_some_and(|base| is_list_i64(&base.ty))
                                            && source.expressions.get(index.0 as usize)
                                                .is_some_and(|index| index.ty == Type::I64)
                                )
                            })
                            && source
                                .expressions
                                .get(value.0 as usize)
                                .is_some_and(|value| value.ty == Type::I64)
                    }
                    _ => false,
                };
                if !supported {
                    return Some(format!(
                        "instrucción {:?} sin lowering C Resource SSA para '{}'",
                        instruction, source.name
                    ));
                }
            }
        }
    }
    None
}
