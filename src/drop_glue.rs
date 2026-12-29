//! Verified type layouts and recursive, target-independent Drop glue.
//!
//! This layer deliberately does not enable a backend. It validates by-value
//! layout recursion and produces an explicit graph of destructor calls that a
//! backend or the execution harness can consume.

use std::collections::{BTreeMap, BTreeSet};

use crate::verified_ir::{
    DestructorContract, FrontendFunction, FrontendModule, FrontendTypeLayout,
    FrontendTypeLayoutKind, LayoutField, LayoutType, LocalId,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedTypeLayouts {
    layouts: BTreeMap<String, FrontendTypeLayout>,
}

impl VerifiedTypeLayouts {
    pub fn get(&self, name: &str) -> Option<&FrontendTypeLayout> {
        self.layouts.get(name)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &FrontendTypeLayout)> {
        self.layouts.iter()
    }
}

pub fn verify_type_layouts(
    layouts: &[FrontendTypeLayout],
) -> Result<VerifiedTypeLayouts, Vec<String>> {
    let mut errors = Vec::new();
    let mut by_name = BTreeMap::new();

    for layout in layouts {
        if layout.name.trim().is_empty() {
            errors.push("layout con nombre vacío".to_string());
            continue;
        }
        if by_name
            .insert(layout.name.clone(), layout.clone())
            .is_some()
        {
            errors.push(format!("layout duplicado para '{}'", layout.name));
        }

        let mut generic_names = BTreeSet::new();
        for parameter in &layout.generic_params {
            if parameter.name.trim().is_empty() || !generic_names.insert(parameter.name.clone()) {
                errors.push(format!(
                    "parámetro genérico vacío o duplicado en layout '{}'",
                    layout.name
                ));
            }
            let mut bounds = BTreeSet::new();
            if parameter
                .bounds
                .iter()
                .any(|bound| !bounds.insert(bound.clone()))
            {
                errors.push(format!(
                    "cota genérica duplicada para '{}.{}'",
                    layout.name, parameter.name
                ));
            }
        }

        match &layout.kind {
            FrontendTypeLayoutKind::Struct { fields } => {
                verify_fields(&layout.name, fields, &generic_names, &mut errors);
            }
            FrontendTypeLayoutKind::Enum { variants } => {
                let mut variant_names = BTreeSet::new();
                for variant in variants {
                    if variant.name.trim().is_empty() || !variant_names.insert(variant.name.clone())
                    {
                        errors.push(format!(
                            "variante vacía o duplicada en enum '{}'",
                            layout.name
                        ));
                    }
                    verify_fields(
                        &format!("{}::{}", layout.name, variant.name),
                        &variant.fields,
                        &generic_names,
                        &mut errors,
                    );
                }
                if variants.is_empty() {
                    errors.push(format!("enum '{}' no tiene variantes", layout.name));
                }
            }
            FrontendTypeLayoutKind::Opaque { destructor } => {
                if !layout.generic_params.is_empty() {
                    errors.push(format!(
                        "tipo opaco '{}' no puede declarar parámetros genéricos",
                        layout.name
                    ));
                }
                match destructor {
                    DestructorContract::C { symbol } if !valid_c_symbol(symbol) => {
                        errors.push(format!(
                            "símbolo destructor C inválido para '{}'",
                            layout.name
                        ));
                    }
                    DestructorContract::RustNative { type_path } if type_path.trim().is_empty() => {
                        errors.push(format!(
                            "ruta de destructor Rust vacía para '{}'",
                            layout.name
                        ));
                    }
                    _ => {}
                }
            }
        }
    }

    for layout in layouts {
        if layout.derives_copy {
            let parameter_bounds = layout
                .generic_params
                .iter()
                .map(|parameter| {
                    (
                        parameter.name.as_str(),
                        parameter.bounds.iter().any(|bound| bound == "Copy"),
                    )
                })
                .collect::<BTreeMap<_, _>>();
            match &layout.kind {
                FrontendTypeLayoutKind::Struct { fields } => {
                    for field in fields {
                        if !layout_type_is_copy(&field.ty, &parameter_bounds, &by_name) {
                            errors.push(format!(
                                "layout '{}': deriva Copy pero el campo '{}' no es Copy",
                                layout.name, field.name
                            ));
                        }
                    }
                }
                FrontendTypeLayoutKind::Enum { variants } => {
                    for variant in variants {
                        for field in &variant.fields {
                            if !layout_type_is_copy(&field.ty, &parameter_bounds, &by_name) {
                                errors.push(format!(
                                    "layout '{}': deriva Copy pero '{}.{}' no es Copy",
                                    layout.name, variant.name, field.name
                                ));
                            }
                        }
                    }
                }
                FrontendTypeLayoutKind::Opaque { .. } => {
                    errors.push(format!(
                        "tipo opaco '{}' no puede derivar Copy",
                        layout.name
                    ));
                }
            }
        }
    }
    for layout in layouts {
        let parameters = layout
            .generic_params
            .iter()
            .map(|p| p.name.clone())
            .collect::<BTreeSet<_>>();
        let mut check = |ty: &LayoutType, where_: &str| {
            validate_layout_type(ty, &parameters, &by_name, where_, &mut errors);
        };
        match &layout.kind {
            FrontendTypeLayoutKind::Struct { fields } => {
                for field in fields {
                    check(&field.ty, &format!("{}.{}", layout.name, field.name));
                }
            }
            FrontendTypeLayoutKind::Enum { variants } => {
                for variant in variants {
                    for field in &variant.fields {
                        check(
                            &field.ty,
                            &format!("{}::{}.{}", layout.name, variant.name, field.name),
                        );
                    }
                }
            }
            FrontendTypeLayoutKind::Opaque { .. } => {}
        }
    }

    if errors.is_empty() {
        let verified = VerifiedTypeLayouts { layouts: by_name };
        verify_no_inline_recursion(&verified, &mut errors);
        if errors.is_empty() {
            let target = TargetDataLayout::x86_64_sysv();
            for layout in verified
                .layouts
                .values()
                .filter(|layout| layout.generic_params.is_empty())
            {
                let ty = LayoutType::Named {
                    name: layout.name.clone(),
                    args: Vec::new(),
                };
                if layout_contains_rust_native_abi(&verified, &ty) {
                    // rustc, no el perfil C/System V de Vega, es la autoridad
                    // sobre el layout de un tipo Rust nativo.
                    continue;
                }
                if let Err(error) = compute_type_layout(&verified, &ty, &target) {
                    errors.push(format!(
                        "layout '{}' no se puede materializar: {error}",
                        layout.name
                    ));
                }
            }
        }
        if errors.is_empty() {
            Ok(verified)
        } else {
            errors.sort();
            errors.dedup();
            Err(errors)
        }
    } else {
        errors.sort();
        errors.dedup();
        Err(errors)
    }
}

fn verify_fields(
    owner: &str,
    fields: &[LayoutField],
    parameters: &BTreeSet<String>,
    errors: &mut Vec<String>,
) {
    let mut names = BTreeSet::new();
    for field in fields {
        if field.name.trim().is_empty() || !names.insert(field.name.clone()) {
            errors.push(format!("campo vacío o duplicado en layout '{}'", owner));
        }
        if matches!(&field.ty, LayoutType::View) {
            errors.push(format!(
                "layout '{}': el campo '{}' almacena una vista/referencia",
                owner, field.name
            ));
        }
        if let LayoutType::Parameter(name) = &field.ty {
            if !parameters.contains(name) {
                errors.push(format!(
                    "layout '{}': parámetro genérico '{}' no declarado en campo '{}'",
                    owner, name, field.name
                ));
            }
        }
    }
}

fn valid_c_symbol(symbol: &str) -> bool {
    let mut chars = symbol.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn builtin_arity(name: &str) -> Option<usize> {
    match name {
        "Option" | "List" | "Future" => Some(1),
        "Result" | "Map" => Some(2),
        "Unit" | "Bool" | "Int8" | "Int16" | "Int32" | "Int" | "Int64" | "UInt8" | "UInt16"
        | "UInt32" | "UInt" | "UInt64" | "Char" | "Float32" | "Float" | "Float64" | "String"
        | "Error" | "Listener" | "Conn" => Some(0),
        _ => None,
    }
}

fn validate_layout_type(
    ty: &LayoutType,
    parameters: &BTreeSet<String>,
    layouts: &BTreeMap<String, FrontendTypeLayout>,
    where_: &str,
    errors: &mut Vec<String>,
) {
    match ty {
        LayoutType::Parameter(name) => {
            if !parameters.contains(name) {
                errors.push(format!(
                    "{}: parámetro genérico '{}' fuera de alcance",
                    where_, name
                ));
            }
        }
        LayoutType::View => {
            errors.push(format!(
                "{}: una vista no puede almacenarse en un layout propietario",
                where_
            ));
        }
        LayoutType::Named { name, args } => {
            if let Some(arity) = builtin_arity(name) {
                if args.len() != arity {
                    errors.push(format!(
                        "{}: '{}' requiere {} argumentos de tipo, recibió {}",
                        where_,
                        name,
                        arity,
                        args.len()
                    ));
                }
            } else if let Some(layout) = layouts.get(name) {
                if args.len() != layout.generic_params.len() {
                    errors.push(format!(
                        "{}: '{}' requiere {} argumentos genéricos, recibió {}",
                        where_,
                        name,
                        layout.generic_params.len(),
                        args.len()
                    ));
                }
            } else {
                errors.push(format!(
                    "{}: tipo '{}' no tiene layout declarado ni builtin conocido",
                    where_, name
                ));
            }
            for argument in args {
                validate_layout_type(argument, parameters, layouts, where_, errors);
            }
        }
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
        | LayoutType::String => {}
    }
}

fn layout_type_is_copy(
    ty: &LayoutType,
    parameters: &BTreeMap<&str, bool>,
    layouts: &BTreeMap<String, FrontendTypeLayout>,
) -> bool {
    match ty {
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
        | LayoutType::Char => true,
        LayoutType::Parameter(name) => parameters.get(name.as_str()).copied().unwrap_or(false),
        LayoutType::Named { name, args } if name == "Option" || name == "Result" => args
            .iter()
            .all(|arg| layout_type_is_copy(arg, parameters, layouts)),
        LayoutType::Named { name, args } => {
            let Some(layout) = layouts.get(name) else {
                return false;
            };
            if !layout.derives_copy {
                return false;
            }
            if args
                .iter()
                .any(|arg| !layout_type_is_copy(arg, parameters, layouts))
            {
                return false;
            }
            true
        }
        LayoutType::String | LayoutType::View => false,
    }
}

fn verify_no_inline_recursion(layouts: &VerifiedTypeLayouts, errors: &mut Vec<String>) {
    fn visit(
        ty: &LayoutType,
        layouts: &VerifiedTypeLayouts,
        stack: &mut Vec<LayoutType>,
        depth: usize,
        errors: &mut Vec<String>,
    ) {
        if depth > 128 {
            errors.push(format!(
                "layout recursivo sin indirección supera el límite de expansión en {:?}",
                ty
            ));
            return;
        }
        match ty {
            LayoutType::Named { name, args: _ }
                if name == "Future" || name == "List" || name == "Map" =>
            {
                // Estos contenedores almacenan sus elementos fuera del layout
                // inline. La recursión de elementos se destruye en runtime.
            }
            LayoutType::Named { name, args } if name == "Option" || name == "Result" => {
                for argument in args {
                    visit(argument, layouts, stack, depth + 1, errors);
                }
            }
            LayoutType::Named { name, args } if builtin_arity(name).is_some() => {
                let _ = args;
            }
            LayoutType::Named { name, args } => {
                let key = LayoutType::Named {
                    name: name.clone(),
                    args: args.clone(),
                };
                if stack.contains(&key) {
                    errors.push(format!(
                        "layout con recursión por valor sin indirección: '{}'",
                        name
                    ));
                    return;
                }
                let Some(layout) = layouts.get(name) else {
                    return;
                };
                let substitutions = layout
                    .generic_params
                    .iter()
                    .zip(args.iter())
                    .map(|(parameter, argument)| (parameter.name.clone(), argument.clone()))
                    .collect::<BTreeMap<_, _>>();
                stack.push(key);
                match &layout.kind {
                    FrontendTypeLayoutKind::Struct { fields } => {
                        for field in fields {
                            visit(
                                &substitute(&field.ty, &substitutions),
                                layouts,
                                stack,
                                depth + 1,
                                errors,
                            );
                        }
                    }
                    FrontendTypeLayoutKind::Enum { variants } => {
                        for variant in variants {
                            for field in &variant.fields {
                                visit(
                                    &substitute(&field.ty, &substitutions),
                                    layouts,
                                    stack,
                                    depth + 1,
                                    errors,
                                );
                            }
                        }
                    }
                    FrontendTypeLayoutKind::Opaque { .. } => {}
                }
                stack.pop();
            }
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
            | LayoutType::String
            | LayoutType::Parameter(_)
            | LayoutType::View => {}
        }
    }

    for layout in layouts.layouts.values() {
        let root = LayoutType::Named {
            name: layout.name.clone(),
            args: layout
                .generic_params
                .iter()
                .map(|parameter| LayoutType::Parameter(parameter.name.clone()))
                .collect(),
        };
        visit(&root, layouts, &mut Vec::new(), 0, errors);
    }
}

fn substitute(ty: &LayoutType, substitutions: &BTreeMap<String, LayoutType>) -> LayoutType {
    match ty {
        LayoutType::Parameter(name) => substitutions
            .get(name)
            .cloned()
            .unwrap_or_else(|| ty.clone()),
        LayoutType::Named { name, args } => LayoutType::Named {
            name: name.clone(),
            args: args
                .iter()
                .map(|argument| substitute(argument, substitutions))
                .collect(),
        },
        _ => ty.clone(),
    }
}

/// Concrete target data model used by verified physical-layout calculation.
/// A profile describes storage layout only; it does not imply that a code
/// generator, calling convention or production runtime supports that target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetDataLayout {
    pub pointer_size: u64,
    pub pointer_align: u64,
    pub usize_size: u64,
    pub usize_align: u64,
    pub bool_size: u64,
    pub bool_align: u64,
    pub enum_tag_size: u64,
    pub enum_tag_align: u64,
    pub file_descriptor_size: u64,
    pub file_descriptor_align: u64,
}

impl TargetDataLayout {
    pub fn x86_64_sysv() -> Self {
        Self {
            pointer_size: 8,
            pointer_align: 8,
            usize_size: 8,
            usize_align: 8,
            bool_size: 1,
            bool_align: 1,
            enum_tag_size: 4,
            enum_tag_align: 4,
            file_descriptor_size: 4,
            file_descriptor_align: 4,
        }
    }

    /// AArch64 Linux LP64 storage profile. This permits target-specific layout
    /// verification only; the native ASM backend remains x86-64 System V.
    pub fn aarch64_linux_aapcs64() -> Self {
        Self {
            pointer_size: 8,
            pointer_align: 8,
            usize_size: 8,
            usize_align: 8,
            bool_size: 1,
            bool_align: 1,
            enum_tag_size: 4,
            enum_tag_align: 4,
            file_descriptor_size: 4,
            file_descriptor_align: 4,
        }
    }

    pub(crate) fn verify(&self) -> Result<(), String> {
        for (name, size, align) in [
            ("pointer", self.pointer_size, self.pointer_align),
            ("usize", self.usize_size, self.usize_align),
            ("bool", self.bool_size, self.bool_align),
            ("enum tag", self.enum_tag_size, self.enum_tag_align),
            (
                "file descriptor",
                self.file_descriptor_size,
                self.file_descriptor_align,
            ),
        ] {
            if size == 0 || align == 0 || !align.is_power_of_two() {
                return Err(format!(
                    "TargetDataLayout inválido para {name}: size={size}, align={align}"
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComputedFieldLayout {
    pub name: String,
    pub ty: LayoutType,
    pub offset: u64,
    pub size: u64,
    pub align: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComputedVariantLayout {
    pub name: String,
    pub fields: Vec<ComputedFieldLayout>,
    pub size: u64,
    pub align: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComputedLayoutKind {
    Scalar,
    String,
    Error,
    Opaque,
    BuiltinHandle,
    Struct {
        fields: Vec<ComputedFieldLayout>,
    },
    Enum {
        tag_offset: u64,
        payload_offset: Option<u64>,
        variants: Vec<ComputedVariantLayout>,
    },
    Option {
        tag_offset: u64,
        payload_offset: u64,
    },
    Result {
        tag_offset: u64,
        payload_offset: u64,
    },
    List,
    Map {
        entry_fields: Vec<ComputedFieldLayout>,
        entry_size: u64,
        entry_align: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComputedTypeLayout {
    pub ty: LayoutType,
    pub size: u64,
    pub align: u64,
    pub kind: ComputedLayoutKind,
}

pub fn compute_type_layout(
    layouts: &VerifiedTypeLayouts,
    ty: &LayoutType,
    target: &TargetDataLayout,
) -> Result<ComputedTypeLayout, String> {
    target.verify()?;
    if layout_contains_deferred_async(layouts, ty) {
        return Err(format!(
            "el layout de {:?} depende de Future y se difiere al lowering de la state machine async",
            ty
        ));
    }
    if layout_contains_rust_native_abi(layouts, ty) {
        return Err(format!(
            "el layout de {:?} pertenece a Rust nativo y debe resolverlo rustc; no se materializa como ABI C/ASM",
            ty
        ));
    }
    compute_type_layout_inner(layouts, ty, target, &mut Vec::new(), 0)
}

pub fn layout_contains_deferred_async(layouts: &VerifiedTypeLayouts, ty: &LayoutType) -> bool {
    fn visit(
        layouts: &VerifiedTypeLayouts,
        ty: &LayoutType,
        seen: &mut BTreeSet<LayoutType>,
        depth: usize,
    ) -> bool {
        if depth > 128 || !seen.insert(ty.clone()) {
            return false;
        }
        match ty {
            LayoutType::Named { name, args: _ } if name == "Future" => true,
            LayoutType::Named { name, args } => {
                if args.iter().any(|arg| visit(layouts, arg, seen, depth + 1)) {
                    return true;
                }
                match name.as_str() {
                    "List" | "Map" | "Option" | "Result" => false,
                    _ => {
                        let Some(layout) = layouts.get(name) else {
                            return false;
                        };
                        match &layout.kind {
                            FrontendTypeLayoutKind::Struct { fields } => fields
                                .iter()
                                .any(|field| visit(layouts, &field.ty, seen, depth + 1)),
                            FrontendTypeLayoutKind::Enum { variants } => variants
                                .iter()
                                .flat_map(|variant| variant.fields.iter())
                                .any(|field| visit(layouts, &field.ty, seen, depth + 1)),
                            FrontendTypeLayoutKind::Opaque { .. } => false,
                        }
                    }
                }
            }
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
            | LayoutType::String
            | LayoutType::Parameter(_)
            | LayoutType::View => false,
        }
    }
    visit(layouts, ty, &mut BTreeSet::new(), 0)
}

pub fn layout_contains_rust_native_abi(layouts: &VerifiedTypeLayouts, ty: &LayoutType) -> bool {
    fn visit(
        layouts: &VerifiedTypeLayouts,
        ty: &LayoutType,
        seen: &mut BTreeSet<LayoutType>,
        depth: usize,
    ) -> bool {
        if depth > 128 || !seen.insert(ty.clone()) {
            return false;
        }
        match ty {
            LayoutType::Named { name, args } => {
                if args.iter().any(|arg| visit(layouts, arg, seen, depth + 1)) {
                    return true;
                }
                match name.as_str() {
                    "List" | "Map" | "Option" | "Result" => false,
                    _ => {
                        let Some(layout) = layouts.get(name) else {
                            return false;
                        };
                        match &layout.kind {
                            FrontendTypeLayoutKind::Opaque {
                                destructor: DestructorContract::RustNative { .. },
                            } => true,
                            FrontendTypeLayoutKind::Struct { fields } => fields
                                .iter()
                                .any(|field| visit(layouts, &field.ty, seen, depth + 1)),
                            FrontendTypeLayoutKind::Enum { variants } => variants
                                .iter()
                                .flat_map(|variant| variant.fields.iter())
                                .any(|field| visit(layouts, &field.ty, seen, depth + 1)),
                            FrontendTypeLayoutKind::Opaque { .. } => false,
                        }
                    }
                }
            }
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
            | LayoutType::String
            | LayoutType::Parameter(_)
            | LayoutType::View => false,
        }
    }
    visit(layouts, ty, &mut BTreeSet::new(), 0)
}

fn align_up(value: u64, align: u64) -> Result<u64, String> {
    if align == 0 || !align.is_power_of_two() {
        return Err(format!("alineación inválida {align}"));
    }
    let mask = align - 1;
    value
        .checked_add(mask)
        .map(|value| value & !mask)
        .ok_or_else(|| "overflow al alinear un layout".to_string())
}

fn layout_fields(
    layouts: &VerifiedTypeLayouts,
    fields: &[LayoutField],
    substitutions: &BTreeMap<String, LayoutType>,
    target: &TargetDataLayout,
    stack: &mut Vec<LayoutType>,
    depth: usize,
) -> Result<(Vec<ComputedFieldLayout>, u64, u64), String> {
    let mut computed = Vec::with_capacity(fields.len());
    let mut offset = 0u64;
    let mut aggregate_align = 1u64;
    for field in fields {
        let field_ty = substitute(&field.ty, substitutions);
        let field_layout = compute_type_layout_inner(layouts, &field_ty, target, stack, depth + 1)?;
        offset = align_up(offset, field_layout.align)?;
        computed.push(ComputedFieldLayout {
            name: field.name.clone(),
            ty: field_ty,
            offset,
            size: field_layout.size,
            align: field_layout.align,
        });
        offset = offset
            .checked_add(field_layout.size)
            .ok_or_else(|| "overflow en el tamaño de un campo".to_string())?;
        aggregate_align = aggregate_align.max(field_layout.align);
    }
    if fields.is_empty() {
        // El backend C v0 materializa structs vacíos con un byte de relleno.
        return Ok((computed, 1, 1));
    }
    Ok((
        computed,
        align_up(offset, aggregate_align)?,
        aggregate_align,
    ))
}

fn compute_type_layout_inner(
    layouts: &VerifiedTypeLayouts,
    ty: &LayoutType,
    target: &TargetDataLayout,
    stack: &mut Vec<LayoutType>,
    depth: usize,
) -> Result<ComputedTypeLayout, String> {
    if depth > 128 {
        return Err(format!(
            "layout concreto supera el límite de expansión: {ty:?}"
        ));
    }
    if stack.contains(ty) {
        return Err(format!(
            "recursión inline al calcular layout concreto de {ty:?}"
        ));
    }

    let scalar = |size, align| ComputedTypeLayout {
        ty: ty.clone(),
        size,
        align,
        kind: ComputedLayoutKind::Scalar,
    };
    match ty {
        LayoutType::Unit => Ok(scalar(1, 1)),
        LayoutType::Bool | LayoutType::U8 | LayoutType::I8 => Ok(scalar(1, 1)),
        LayoutType::I16 | LayoutType::U16 => Ok(scalar(2, 2)),
        LayoutType::I32 | LayoutType::U32 | LayoutType::F32 | LayoutType::Char => Ok(scalar(4, 4)),
        LayoutType::I64 | LayoutType::U64 | LayoutType::F64 => Ok(scalar(8, 8)),
        LayoutType::String => {
            // runtime.h: const char *ptr; int64_t len; uint8_t heap; tail padding.
            let len_offset = align_up(target.pointer_size, target.usize_align)?;
            let heap_offset = align_up(
                len_offset
                    .checked_add(target.usize_size)
                    .ok_or_else(|| "overflow en String".to_string())?,
                target.bool_align,
            )?;
            let align = target
                .pointer_align
                .max(target.usize_align)
                .max(target.bool_align);
            let size = align_up(
                heap_offset
                    .checked_add(target.bool_size)
                    .ok_or_else(|| "overflow en String".to_string())?,
                align,
            )?;
            Ok(ComputedTypeLayout {
                ty: ty.clone(),
                size,
                align,
                kind: ComputedLayoutKind::String,
            })
        }
        LayoutType::View => Err("no se calcula layout propietario para una vista".into()),
        LayoutType::Parameter(name) => Err(format!(
            "no se puede materializar el layout genérico sin especializar '{name}'"
        )),
        LayoutType::Named { name, args } => {
            match name.as_str() {
                "Future" => {
                    return Err(
                        "Future no tiene layout físico hasta bajar su state machine async".into(),
                    );
                }
                "String" => {
                    return compute_type_layout_inner(
                        layouts,
                        &LayoutType::String,
                        target,
                        stack,
                        depth + 1,
                    );
                }
                "Error" => {
                    let string_layout = compute_type_layout_inner(
                        layouts,
                        &LayoutType::String,
                        target,
                        stack,
                        depth + 1,
                    )?;
                    return Ok(ComputedTypeLayout {
                        ty: ty.clone(),
                        size: string_layout.size,
                        align: string_layout.align,
                        kind: ComputedLayoutKind::Error,
                    });
                }
                "Listener" | "Conn" => {
                    return Ok(ComputedTypeLayout {
                        ty: ty.clone(),
                        size: target.file_descriptor_size,
                        align: target.file_descriptor_align,
                        kind: ComputedLayoutKind::BuiltinHandle,
                    });
                }
                "List" => {
                    if args.len() != 1 {
                        return Err("List necesita exactamente un argumento".into());
                    }
                    // ptr, len, cap, ids; cada slot conserva la identidad
                    // dinámica del elemento además de su valor.
                    let fields = [
                        (target.pointer_size, target.pointer_align),
                        (target.usize_size, target.usize_align),
                        (target.usize_size, target.usize_align),
                        (target.pointer_size, target.pointer_align),
                    ];
                    let mut offset = 0u64;
                    let mut aggregate_align = 1u64;
                    for (field_size, field_align) in fields {
                        offset = align_up(offset, field_align)?;
                        offset = offset
                            .checked_add(field_size)
                            .ok_or_else(|| "overflow en List".to_string())?;
                        aggregate_align = aggregate_align.max(field_align);
                    }
                    let size = align_up(offset, aggregate_align)?;
                    return Ok(ComputedTypeLayout {
                        ty: ty.clone(),
                        size,
                        align: aggregate_align,
                        kind: ComputedLayoutKind::List,
                    });
                }
                "Map" => {
                    if args.len() != 2 {
                        return Err("Map necesita exactamente dos argumentos".into());
                    }
                    // ents*, n, ecap, idx*, icap, len (map_template.h).
                    // The backing entry separately stores key, value, hash,
                    // key_id, value_id and live; its physical layout is kept
                    // explicit so key/value ownership is not abstracted away.
                    let pointer = target.pointer_size;
                    let word = target.usize_size;
                    let header_fields = [
                        (pointer, target.pointer_align),
                        (word, target.usize_align),
                        (word, target.usize_align),
                        (pointer, target.pointer_align),
                        (word, target.usize_align),
                        (word, target.usize_align),
                    ];
                    let mut header_offset = 0u64;
                    let mut header_align = 1u64;
                    for (field_size, field_align) in header_fields {
                        header_offset = align_up(header_offset, field_align)?;
                        header_offset = header_offset
                            .checked_add(field_size)
                            .ok_or_else(|| "overflow en Map".to_string())?;
                        header_align = header_align.max(field_align);
                    }

                    stack.push(ty.clone());
                    let key_layout =
                        compute_type_layout_inner(layouts, &args[0], target, stack, depth + 1)?;
                    let value_layout =
                        compute_type_layout_inner(layouts, &args[1], target, stack, depth + 1)?;
                    let u64_layout = compute_type_layout_inner(
                        layouts,
                        &LayoutType::U64,
                        target,
                        stack,
                        depth + 1,
                    )?;
                    let bool_layout = compute_type_layout_inner(
                        layouts,
                        &LayoutType::Bool,
                        target,
                        stack,
                        depth + 1,
                    )?;
                    stack.pop();

                    let entry_members = [
                        ("key", args[0].clone(), key_layout),
                        ("value", args[1].clone(), value_layout),
                        ("hash", LayoutType::U64, u64_layout.clone()),
                        ("key_id", LayoutType::U64, u64_layout.clone()),
                        ("value_id", LayoutType::U64, u64_layout),
                        ("live", LayoutType::Bool, bool_layout),
                    ];
                    let mut entry_fields = Vec::with_capacity(entry_members.len());
                    let mut entry_offset = 0u64;
                    let mut entry_align = 1u64;
                    for (field_name, field_ty, field_layout) in entry_members {
                        entry_offset = align_up(entry_offset, field_layout.align)?;
                        entry_fields.push(ComputedFieldLayout {
                            name: field_name.to_string(),
                            ty: field_ty,
                            offset: entry_offset,
                            size: field_layout.size,
                            align: field_layout.align,
                        });
                        entry_offset = entry_offset
                            .checked_add(field_layout.size)
                            .ok_or_else(|| "overflow en Map entry".to_string())?;
                        entry_align = entry_align.max(field_layout.align);
                    }
                    let entry_size = align_up(entry_offset, entry_align)?;
                    return Ok(ComputedTypeLayout {
                        ty: ty.clone(),
                        size: align_up(header_offset, header_align)?,
                        align: header_align,
                        kind: ComputedLayoutKind::Map {
                            entry_fields,
                            entry_size,
                            entry_align,
                        },
                    });
                }
                "Option" => {
                    if args.len() != 1 {
                        return Err("Option necesita exactamente un argumento".into());
                    }
                    stack.push(ty.clone());
                    let payload =
                        compute_type_layout_inner(layouts, &args[0], target, stack, depth + 1)?;
                    stack.pop();
                    let payload_offset = align_up(target.bool_size, payload.align)?;
                    let align = target.bool_align.max(payload.align);
                    let size = align_up(
                        payload_offset
                            .checked_add(payload.size)
                            .ok_or_else(|| "overflow en Option".to_string())?,
                        align,
                    )?;
                    return Ok(ComputedTypeLayout {
                        ty: ty.clone(),
                        size,
                        align,
                        kind: ComputedLayoutKind::Option {
                            tag_offset: 0,
                            payload_offset,
                        },
                    });
                }
                "Result" => {
                    if args.len() != 2 {
                        return Err("Result necesita exactamente dos argumentos".into());
                    }
                    stack.push(ty.clone());
                    let ok =
                        compute_type_layout_inner(layouts, &args[0], target, stack, depth + 1)?;
                    let error =
                        compute_type_layout_inner(layouts, &args[1], target, stack, depth + 1)?;
                    stack.pop();
                    let union_size = ok.size.max(error.size);
                    let union_align = ok.align.max(error.align);
                    let payload_offset = align_up(target.bool_size, union_align)?;
                    let align = target.bool_align.max(union_align);
                    let size = align_up(
                        payload_offset
                            .checked_add(union_size)
                            .ok_or_else(|| "overflow en Result".to_string())?,
                        align,
                    )?;
                    return Ok(ComputedTypeLayout {
                        ty: ty.clone(),
                        size,
                        align,
                        kind: ComputedLayoutKind::Result {
                            tag_offset: 0,
                            payload_offset,
                        },
                    });
                }
                _ => {}
            }

            let Some(layout) = layouts.get(name) else {
                return Err(format!("no existe layout para '{name}'"));
            };
            if args.len() != layout.generic_params.len() {
                return Err(format!(
                    "layout '{}': se esperaban {} argumentos y llegaron {}",
                    name,
                    layout.generic_params.len(),
                    args.len()
                ));
            }
            let substitutions = layout
                .generic_params
                .iter()
                .zip(args.iter())
                .map(|(parameter, argument)| (parameter.name.clone(), argument.clone()))
                .collect::<BTreeMap<_, _>>();
            stack.push(ty.clone());
            let computed = match &layout.kind {
                FrontendTypeLayoutKind::Opaque {
                    destructor: DestructorContract::C { .. },
                } => ComputedTypeLayout {
                    ty: ty.clone(),
                    size: target.pointer_size,
                    align: target.pointer_align,
                    kind: ComputedLayoutKind::Opaque,
                },
                FrontendTypeLayoutKind::Opaque {
                    destructor: DestructorContract::RustNative { .. },
                } => {
                    return Err(format!(
                        "el tipo opaco Rust '{}' no tiene layout C materializable",
                        name
                    ))
                }
                FrontendTypeLayoutKind::Struct { fields } => {
                    let (fields, size, align) =
                        layout_fields(layouts, fields, &substitutions, target, stack, depth)?;
                    ComputedTypeLayout {
                        ty: ty.clone(),
                        size,
                        align,
                        kind: ComputedLayoutKind::Struct { fields },
                    }
                }
                FrontendTypeLayoutKind::Enum { variants } => {
                    let mut computed_variants = Vec::with_capacity(variants.len());
                    let mut union_size = 0u64;
                    let mut union_align = 1u64;
                    for variant in variants {
                        let (fields, size, align) = layout_fields(
                            layouts,
                            &variant.fields,
                            &substitutions,
                            target,
                            stack,
                            depth,
                        )?;
                        union_size = union_size.max(size);
                        union_align = union_align.max(align);
                        computed_variants.push(ComputedVariantLayout {
                            name: variant.name.clone(),
                            fields,
                            size,
                            align,
                        });
                    }
                    let has_payload = variants.iter().any(|variant| !variant.fields.is_empty());
                    let payload_offset = if has_payload {
                        Some(align_up(target.enum_tag_size, union_align)?)
                    } else {
                        None
                    };
                    let align =
                        target
                            .enum_tag_align
                            .max(if has_payload { union_align } else { 1 });
                    let unpadded_size = match payload_offset {
                        Some(offset) => offset
                            .checked_add(union_size)
                            .ok_or_else(|| "overflow en enum".to_string())?,
                        None => target.enum_tag_size,
                    };
                    ComputedTypeLayout {
                        ty: ty.clone(),
                        size: align_up(unpadded_size, align)?,
                        align,
                        kind: ComputedLayoutKind::Enum {
                            tag_offset: 0,
                            payload_offset,
                            variants: computed_variants,
                        },
                    }
                }
            };
            stack.pop();
            Ok(computed)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DropGluePlan {
    pub root: LayoutType,
    pub functions: BTreeMap<LayoutType, DropGlueBody>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropGlueBody {
    String,
    Error,
    External(DestructorContract),
    BuiltinHandle {
        name: String,
    },
    Struct {
        fields: Vec<DropFieldCall>,
    },
    Enum {
        variants: Vec<DropVariantCall>,
    },
    Option {
        payload: Option<LayoutType>,
    },
    Result {
        ok: Option<LayoutType>,
        error: Option<LayoutType>,
    },
    List {
        element: Option<LayoutType>,
    },
    Map {
        key: Option<LayoutType>,
        value: Option<LayoutType>,
    },
    /// Future is a compiler-generated async state machine. Its fields and
    /// cancellation/drop sequence do not exist until async lowering.
    DeferredAsyncFuture {
        output: LayoutType,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DropFieldCall {
    pub name: String,
    pub ty: LayoutType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DropVariantCall {
    pub name: String,
    pub field_count: usize,
    pub fields: Vec<(usize, LayoutType)>,
}

pub fn layout_type_from_ir_type(ty: &crate::verified_ir::Type) -> Result<LayoutType, String> {
    use crate::verified_ir::{Type, ValueOwnership};
    match ty {
        Type::Unit => Ok(LayoutType::Unit),
        Type::Bool => Ok(LayoutType::Bool),
        Type::I64 => Ok(LayoutType::I64),
        Type::F64 => Ok(LayoutType::F64),
        Type::String => Ok(LayoutType::String),
        Type::Resource(name) => Ok(LayoutType::Named {
            name: name.clone(),
            args: Vec::new(),
        }),
        Type::Vega {
            head,
            args,
            ownership,
        } => {
            if *ownership == ValueOwnership::View {
                return Ok(LayoutType::View);
            }
            Ok(LayoutType::Named {
                name: head.clone(),
                args: args
                    .iter()
                    .map(layout_type_from_ir_type)
                    .collect::<Result<Vec<_>, _>>()?,
            })
        }
        Type::Ref { .. } => Ok(LayoutType::View),
        Type::Function { .. } => Err("un Drop glue no acepta un tipo Function".into()),
        Type::Unknown(name) => Err(format!("tipo desconocido '{}' en Drop glue", name)),
        Type::AnyRead => Err("AnyRead no puede tener Drop glue".into()),
    }
}

pub fn compute_layout_for_ir_type(
    layouts: &VerifiedTypeLayouts,
    ty: &crate::verified_ir::Type,
    target: &TargetDataLayout,
) -> Result<ComputedTypeLayout, String> {
    let layout_type = layout_type_from_ir_type(ty)?;
    compute_type_layout(layouts, &layout_type, target)
}

pub fn build_drop_glue_for_type(
    layouts: &VerifiedTypeLayouts,
    ty: &crate::verified_ir::Type,
) -> Result<Option<DropGluePlan>, Vec<String>> {
    let root = layout_type_from_ir_type(ty).map_err(|message| vec![message])?;
    DropGluePlan::build(layouts, root)
}

/// Builds concrete recursive Drop plans for every owner that survives
/// monomorphization in a frontend module. This is the bridge from the
/// compiler's concrete local/parameter types to verified layouts and plans;
/// backend-specific emission still has to consume the returned plans.
pub fn build_module_drop_plans(
    module: &FrontendModule,
    target: &TargetDataLayout,
) -> Result<BTreeMap<LayoutType, DropGluePlan>, Vec<String>> {
    let verified_layouts = verify_type_layouts(&module.layouts)?;
    let mut roots = BTreeSet::new();
    for function in &module.functions {
        let mut types = Vec::new();
        types.push(&function.return_type);
        types.extend(function.locals.iter().map(|local| &local.ty));
        types.extend(function.expressions.iter().map(|expression| &expression.ty));

        for ty in types {
            if !ty.is_resource() {
                continue;
            }
            let root = layout_type_from_ir_type(ty).map_err(|message| {
                vec![format!("Drop glue en '{}': {}", function.name, message)]
            })?;
            if root == LayoutType::View {
                return Err(vec![format!(
                    "Drop glue: '{}' contiene una vista clasificada erróneamente como propietaria",
                    function.name
                )]);
            }
            roots.insert(root);
        }
    }

    build_drop_plans_for_roots(&verified_layouts, roots, target)
}

/// Validates type-layout facts carried by the self-contained Resource module.
/// The conversion is structural and does not consult an AST or frontend
/// snapshot.
pub fn verify_resource_type_layouts(
    layouts: &[crate::resource_ir::ResourceTypeLayout],
) -> Result<VerifiedTypeLayouts, Vec<String>> {
    let frontend_layouts = layouts
        .iter()
        .map(|layout| FrontendTypeLayout {
            name: layout.name.clone(),
            generic_params: layout.generic_params.clone(),
            derives_copy: layout.derives_copy,
            kind: match &layout.kind {
                crate::resource_ir::ResourceTypeLayoutKind::Struct { fields } => {
                    FrontendTypeLayoutKind::Struct {
                        fields: fields.clone(),
                    }
                }
                crate::resource_ir::ResourceTypeLayoutKind::Enum { variants } => {
                    FrontendTypeLayoutKind::Enum {
                        variants: variants.clone(),
                    }
                }
                crate::resource_ir::ResourceTypeLayoutKind::Opaque { destructor } => {
                    FrontendTypeLayoutKind::Opaque {
                        destructor: destructor.clone(),
                    }
                }
            },
        })
        .collect::<Vec<_>>();
    verify_type_layouts(&frontend_layouts)
}

/// Builds concrete Drop plans only from the verified Resource SSA function
/// signatures/locals/values and its extracted layout metadata.
pub fn build_resource_module_drop_plans(
    module: &crate::resource_ir::ResourceSsaModule,
    target: &TargetDataLayout,
) -> Result<BTreeMap<LayoutType, DropGluePlan>, Vec<String>> {
    let verified_layouts = verify_resource_type_layouts(&module.metadata.layouts)?;
    let mut roots = BTreeSet::new();
    for function in &module.functions {
        let types = std::iter::once(&function.return_type)
            .chain(function.locals.iter().map(|local| &local.1))
            .chain(function.values.iter().map(|value| &value.ty));
        for ty in types {
            if !ty.is_resource() {
                continue;
            }
            let root = layout_type_from_ir_type(ty).map_err(|message| {
                vec![format!("Drop glue en '{}': {}", function.name, message)]
            })?;
            if root == LayoutType::View {
                return Err(vec![format!(
                    "Drop glue: '{}' contiene una vista clasificada erróneamente como propietaria",
                    function.name
                )]);
            }
            roots.insert(root);
        }
    }
    build_drop_plans_for_roots(&verified_layouts, roots, target)
}

fn build_drop_plans_for_roots(
    verified_layouts: &VerifiedTypeLayouts,
    roots: BTreeSet<LayoutType>,
    target: &TargetDataLayout,
) -> Result<BTreeMap<LayoutType, DropGluePlan>, Vec<String>> {
    target.verify().map_err(|error| vec![error])?;

    let mut plans = BTreeMap::new();
    let mut errors = Vec::new();
    for root in roots {
        let plan = match DropGluePlan::build(verified_layouts, root.clone()) {
            Ok(plan) => plan,
            Err(mut plan_errors) => {
                errors.append(&mut plan_errors);
                continue;
            }
        };

        // Rust-native opaque resources and generated Future state machines are
        // deliberately not assigned a guessed C/ASM physical layout.
        if !layout_contains_rust_native_abi(verified_layouts, &root)
            && !layout_contains_deferred_async(verified_layouts, &root)
        {
            if let Err(error) = compute_type_layout(verified_layouts, &root, target) {
                errors.push(format!(
                    "layout físico de {:?} no verificable para el destino: {}",
                    root, error
                ));
                continue;
            }
        }
        // Preserve a concrete aggregate layout for owner structs whose fields
        // need no destructor. Backends still need the verified field offsets
        // and move width even though dropping this specialization is a no-op.
        if let Some(plan) = plan {
            plans.insert(root, plan);
        } else if let LayoutType::Named { name, args } = &root {
            if let Some(FrontendTypeLayout {
                generic_params,
                kind: FrontendTypeLayoutKind::Struct { fields },
                ..
            }) = verified_layouts.get(name)
            {
                let substitutions = generic_params
                    .iter()
                    .zip(args.iter())
                    .map(|(parameter, argument)| (parameter.name.clone(), argument.clone()))
                    .collect::<BTreeMap<_, _>>();
                let fields = fields
                    .iter()
                    .map(|field| DropFieldCall {
                        name: field.name.clone(),
                        ty: substitute(&field.ty, &substitutions),
                    })
                    .collect();
                plans.insert(
                    root.clone(),
                    DropGluePlan {
                        root: root.clone(),
                        functions: BTreeMap::from([(root, DropGlueBody::Struct { fields })]),
                    },
                );
            }
        }
    }

    if errors.is_empty() {
        Ok(plans)
    } else {
        errors.sort();
        errors.dedup();
        Err(errors)
    }
}

impl DropGluePlan {
    pub fn is_fully_executable(&self) -> bool {
        self.functions
            .values()
            .all(|body| !matches!(body, DropGlueBody::DeferredAsyncFuture { .. }))
    }

    pub fn build(
        layouts: &VerifiedTypeLayouts,
        root: LayoutType,
    ) -> Result<Option<Self>, Vec<String>> {
        let mut builder = PlanBuilder {
            layouts,
            functions: BTreeMap::new(),
            building: BTreeSet::new(),
            errors: Vec::new(),
        };
        let has_drop = builder.register(&root, 0);
        if !builder.errors.is_empty() {
            builder.errors.sort();
            builder.errors.dedup();
            return Err(builder.errors);
        }
        if has_drop {
            Ok(Some(Self {
                root,
                functions: builder.functions,
            }))
        } else {
            Ok(None)
        }
    }
}

struct PlanBuilder<'a> {
    layouts: &'a VerifiedTypeLayouts,
    functions: BTreeMap<LayoutType, DropGlueBody>,
    building: BTreeSet<LayoutType>,
    errors: Vec<String>,
}

impl PlanBuilder<'_> {
    fn register(&mut self, ty: &LayoutType, depth: usize) -> bool {
        if depth > 128 {
            self.errors.push(format!(
                "Drop glue supera el límite de expansión para {:?}",
                ty
            ));
            return false;
        }
        if self.functions.contains_key(ty) || self.building.contains(ty) {
            return true;
        }
        match ty {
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
            | LayoutType::Parameter(_)
            | LayoutType::View => false,
            LayoutType::String => {
                self.functions.insert(ty.clone(), DropGlueBody::String);
                true
            }
            LayoutType::Named { name, args } => {
                if let Some(arity) = builtin_arity(name) {
                    if args.len() != arity {
                        self.errors.push(format!(
                            "Drop glue: '{}' esperaba {} argumentos, recibió {}",
                            name,
                            arity,
                            args.len()
                        ));
                        return false;
                    }
                    return self.register_builtin(name, args, ty, depth);
                }
                self.register_user_type(name, args, ty, depth)
            }
        }
    }

    fn register_builtin(
        &mut self,
        name: &str,
        args: &[LayoutType],
        key: &LayoutType,
        depth: usize,
    ) -> bool {
        match name {
            "Future" => {
                self.functions.insert(
                    key.clone(),
                    DropGlueBody::DeferredAsyncFuture {
                        output: args[0].clone(),
                    },
                );
                true
            }
            "Error" => {
                self.register(&LayoutType::String, depth + 1);
                self.functions.insert(key.clone(), DropGlueBody::Error);
                true
            }
            "String" => {
                self.functions.insert(key.clone(), DropGlueBody::String);
                true
            }
            "Listener" | "Conn" => {
                self.functions.insert(
                    key.clone(),
                    DropGlueBody::BuiltinHandle {
                        name: name.to_string(),
                    },
                );
                true
            }
            "List" => {
                self.building.insert(key.clone());
                let element = self.register(&args[0], depth + 1).then(|| args[0].clone());
                self.building.remove(key);
                self.functions
                    .insert(key.clone(), DropGlueBody::List { element });
                true
            }
            "Map" => {
                self.building.insert(key.clone());
                let key_drop = self.register(&args[0], depth + 1).then(|| args[0].clone());
                let value_drop = self.register(&args[1], depth + 1).then(|| args[1].clone());
                self.building.remove(key);
                self.functions.insert(
                    key.clone(),
                    DropGlueBody::Map {
                        key: key_drop,
                        value: value_drop,
                    },
                );
                true
            }
            "Option" => {
                self.building.insert(key.clone());
                let payload = self.register(&args[0], depth + 1).then(|| args[0].clone());
                self.building.remove(key);
                if payload.is_some() {
                    self.functions
                        .insert(key.clone(), DropGlueBody::Option { payload });
                    true
                } else {
                    false
                }
            }
            "Result" => {
                self.building.insert(key.clone());
                let ok = self.register(&args[0], depth + 1).then(|| args[0].clone());
                let error = self.register(&args[1], depth + 1).then(|| args[1].clone());
                self.building.remove(key);
                if ok.is_some() || error.is_some() {
                    self.functions
                        .insert(key.clone(), DropGlueBody::Result { ok, error });
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    fn register_user_type(
        &mut self,
        name: &str,
        args: &[LayoutType],
        key: &LayoutType,
        depth: usize,
    ) -> bool {
        let Some(layout) = self.layouts.get(name).cloned() else {
            self.errors
                .push(format!("Drop glue: no existe layout para '{}'", name));
            return false;
        };
        if args.len() != layout.generic_params.len() {
            self.errors.push(format!(
                "Drop glue: '{}' requiere {} argumentos, recibió {}",
                name,
                layout.generic_params.len(),
                args.len()
            ));
            return false;
        }
        let substitutions = layout
            .generic_params
            .iter()
            .zip(args.iter())
            .map(|(parameter, argument)| (parameter.name.clone(), argument.clone()))
            .collect::<BTreeMap<_, _>>();
        self.building.insert(key.clone());
        let body = match &layout.kind {
            FrontendTypeLayoutKind::Opaque { destructor } => {
                Some(DropGlueBody::External(destructor.clone()))
            }
            FrontendTypeLayoutKind::Struct { fields } => {
                let mut calls = Vec::new();
                for field in fields {
                    let field_ty = substitute(&field.ty, &substitutions);
                    if self.register(&field_ty, depth + 1) {
                        calls.push(DropFieldCall {
                            name: field.name.clone(),
                            ty: field_ty,
                        });
                    }
                }
                (!calls.is_empty()).then_some(DropGlueBody::Struct { fields: calls })
            }
            FrontendTypeLayoutKind::Enum { variants } => {
                let mut calls = Vec::new();
                let mut any = false;
                for variant in variants {
                    let mut fields_to_drop = Vec::new();
                    for (index, field) in variant.fields.iter().enumerate() {
                        let field_ty = substitute(&field.ty, &substitutions);
                        if self.register(&field_ty, depth + 1) {
                            any = true;
                            fields_to_drop.push((index, field_ty));
                        }
                    }
                    calls.push(DropVariantCall {
                        name: variant.name.clone(),
                        field_count: variant.fields.len(),
                        fields: fields_to_drop,
                    });
                }
                any.then_some(DropGlueBody::Enum { variants: calls })
            }
        };
        self.building.remove(key);
        if let Some(body) = body {
            self.functions.insert(key.clone(), body);
            true
        } else {
            false
        }
    }
}

/// Emits a small native C probe from a verified Drop plan. This is an
/// executable conformance harness, not a production backend: unsupported
/// builtin/container representations are rejected rather than approximated.
pub fn emit_c_drop_glue_probe(
    layouts: &VerifiedTypeLayouts,
    plan: &DropGluePlan,
) -> Result<String, String> {
    fn ident(name: &str) -> String {
        let mut out = String::new();
        for (index, character) in name.chars().enumerate() {
            if character.is_ascii_alphanumeric() || character == '_' {
                if index == 0 && character.is_ascii_digit() {
                    out.push('_');
                }
                out.push(character);
            } else {
                out.push('_');
            }
        }
        if out.is_empty() {
            "_".into()
        } else {
            out
        }
    }

    fn type_name(ty: &LayoutType) -> Result<String, String> {
        match ty {
            LayoutType::Unit => Ok("uint8_t".into()),
            LayoutType::Bool => Ok("bool".into()),
            LayoutType::I8 => Ok("int8_t".into()),
            LayoutType::I16 => Ok("int16_t".into()),
            LayoutType::I32 => Ok("int32_t".into()),
            LayoutType::I64 => Ok("int64_t".into()),
            LayoutType::U8 => Ok("uint8_t".into()),
            LayoutType::U16 => Ok("uint16_t".into()),
            LayoutType::U32 => Ok("uint32_t".into()),
            LayoutType::U64 => Ok("uint64_t".into()),
            LayoutType::F32 => Ok("float".into()),
            LayoutType::F64 => Ok("double".into()),
            LayoutType::Char => Ok("uint32_t".into()),
            LayoutType::String => Ok("vdl_String".into()),
            LayoutType::Named { name, args } if name == "String" && args.is_empty() => {
                Ok("vdl_String".into())
            }
            LayoutType::Named { name, args } if args.is_empty() => {
                Ok(format!("vdl_{}", ident(name)))
            }
            LayoutType::Named { name, .. } => Err(format!(
                "el probe C todavía no especializa el tipo genérico '{name}'"
            )),
            LayoutType::Parameter(name) => Err(format!(
                "el probe C no puede emitir el parámetro genérico '{name}' sin especializarlo"
            )),
            LayoutType::View => Err("el probe C no emite vistas como campos propietarios".into()),
        }
    }

    fn emit_type_definition(
        ty: &LayoutType,
        layouts: &VerifiedTypeLayouts,
        emitted: &mut BTreeSet<LayoutType>,
        visiting: &mut BTreeSet<LayoutType>,
        out: &mut String,
    ) -> Result<(), String> {
        if emitted.contains(ty) {
            return Ok(());
        }
        match ty {
            LayoutType::String => {
                out.push_str(
                    "typedef struct { const char *ptr; int64_t len; uint8_t heap; } vdl_String;\n",
                );
                emitted.insert(ty.clone());
                return Ok(());
            }
            LayoutType::Named { name, args } if name == "String" && args.is_empty() => {
                return emit_type_definition(&LayoutType::String, layouts, emitted, visiting, out);
            }
            LayoutType::Named { name, args } if name == "Error" && args.is_empty() => {
                emit_type_definition(&LayoutType::String, layouts, emitted, visiting, out)?;
                out.push_str("typedef struct { vdl_String msg; } vdl_Error;\n");
                emitted.insert(ty.clone());
                return Ok(());
            }
            LayoutType::Named { name, args } if args.is_empty() => {}
            LayoutType::Named { name, .. } => {
                return Err(format!(
                    "el probe C no admite el tipo genérico '{name}' sin especializar"
                ));
            }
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
            | LayoutType::Parameter(_)
            | LayoutType::View => return Ok(()),
        }

        if !visiting.insert(ty.clone()) {
            return Err(format!("recursión C por valor no admitida en {:?}", ty));
        }
        let LayoutType::Named { name, .. } = ty else {
            unreachable!()
        };
        let layout = layouts
            .get(name)
            .ok_or_else(|| format!("no existe el layout '{}'", name))?;
        match &layout.kind {
            FrontendTypeLayoutKind::Opaque { .. } => {
                out.push_str(&format!(
                    "typedef struct {{ void *ptr; }} vdl_{};\n",
                    ident(name)
                ));
            }
            FrontendTypeLayoutKind::Struct { fields } => {
                for field in fields {
                    emit_type_definition(&field.ty, layouts, emitted, visiting, out)?;
                }
                out.push_str(&format!("typedef struct vdl_{} {{\n", ident(name)));
                if fields.is_empty() {
                    out.push_str("    uint8_t empty_;\n");
                } else {
                    for field in fields {
                        out.push_str(&format!(
                            "    {} f_{};\n",
                            type_name(&field.ty)?,
                            ident(&field.name)
                        ));
                    }
                }
                out.push_str(&format!("}} vdl_{};\n", ident(name)));
            }
            FrontendTypeLayoutKind::Enum { variants } => {
                for variant in variants {
                    for field in &variant.fields {
                        emit_type_definition(&field.ty, layouts, emitted, visiting, out)?;
                    }
                }
                out.push_str(&format!(
                    "typedef struct vdl_{} {{\n    int tag;\n",
                    ident(name)
                ));
                if variants.iter().any(|variant| !variant.fields.is_empty()) {
                    out.push_str("    union {\n");
                    for variant in variants {
                        if variant.fields.is_empty() {
                            continue;
                        }
                        out.push_str("        struct {\n");
                        for (index, field) in variant.fields.iter().enumerate() {
                            out.push_str(&format!(
                                "            {} f{};\n",
                                type_name(&field.ty)?,
                                index
                            ));
                        }
                        out.push_str(&format!("        }} {};\n", ident(&variant.name)));
                    }
                    out.push_str("    } as;\n");
                }
                out.push_str(&format!("}} vdl_{};\n", ident(name)));
                out.push_str("enum {\n");
                for (index, variant) in variants.iter().enumerate() {
                    out.push_str(&format!(
                        "    VDL_{}_TAG_{} = {},\n",
                        ident(name).to_ascii_uppercase(),
                        ident(&variant.name).to_ascii_uppercase(),
                        index
                    ));
                }
                out.push_str("};\n");
            }
        }
        visiting.remove(ty);
        emitted.insert(ty.clone());
        Ok(())
    }

    let mut out = String::from(
        "#include <stdbool.h>\n#include <stdint.h>\n#include <stddef.h>\n#include <stdlib.h>\n#include <string.h>\n\n\
         typedef struct { const char *ptr; int64_t len; uint8_t heap; } vdl_String;\n\
         extern void vega_drop_string(vdl_String *);\n"
    );
    let mut emitted = BTreeSet::from([LayoutType::String]);
    let mut visiting = BTreeSet::new();
    // Create every concrete storage type required by the Drop graph.
    for ty in plan.functions.keys() {
        emit_type_definition(ty, layouts, &mut emitted, &mut visiting, &mut out)?;
    }
    // External C destructors are declared from their verified contracts;
    // the harness/linker must provide the exact symbol.
    for body in plan.functions.values() {
        if let DropGlueBody::External(DestructorContract::C { symbol }) = body {
            out.push_str(&format!("extern void {}(void *);\n", symbol));
        }
    }
    // A prototype pass makes nested glue independent of declaration ordering.
    for (ty, body) in &plan.functions {
        let name = match ty {
            LayoutType::String => "String".to_string(),
            LayoutType::Named { name, args } if args.is_empty() => name.clone(),
            _ => continue,
        };
        match body {
            DropGlueBody::String
            | DropGlueBody::Error
            | DropGlueBody::External(_)
            | DropGlueBody::BuiltinHandle { .. }
            | DropGlueBody::Struct { .. }
            | DropGlueBody::Enum { .. } => {
                let cty = type_name(ty)?;
                out.push_str(&format!(
                    "static void vdl_drop_{}({} *v);\n",
                    ident(&name),
                    cty
                ));
            }
            _ => {
                return Err(format!(
                    "el probe C no implementa el glue builtin de {:?}",
                    ty
                ))
            }
        }
    }
    out.push('\n');

    for (ty, body) in &plan.functions {
        let name = match ty {
            LayoutType::String => "String".to_string(),
            LayoutType::Named { name, args } if args.is_empty() => name.clone(),
            _ => continue,
        };
        let cty = type_name(ty)?;
        out.push_str(&format!(
            "static void vdl_drop_{}({} *v) {{\n",
            ident(&name),
            cty
        ));
        match body {
            DropGlueBody::String => {
                // lg_drop_str is guarded by heap, and leaves ptr untouched.
                // Checking ptr would call the destructor again on every pass.
                out.push_str("    if (v->heap) { vega_drop_string(v); }\n");
            }
            DropGlueBody::Error => {
                out.push_str("    vdl_drop_String(&v->msg);\n");
            }
            DropGlueBody::External(DestructorContract::C { symbol }) => {
                out.push_str(&format!(
                    "    if (v->ptr != NULL) {{ {}(v->ptr); v->ptr = NULL; }}\n",
                    symbol
                ));
            }
            DropGlueBody::External(DestructorContract::RustNative { .. }) => {
                return Err(format!(
                    "el probe C no invoca destructores Rust nativos para '{}'",
                    name
                ));
            }
            DropGlueBody::BuiltinHandle { .. } => {
                return Err(format!(
                    "el probe C no emite handles builtin para '{}'",
                    name
                ));
            }
            DropGlueBody::Struct { fields } => {
                for field in fields {
                    out.push_str(&format!(
                        "    vdl_drop_{}(&v->f_{});\n",
                        ident(&match &field.ty {
                            LayoutType::String => "String".to_string(),
                            LayoutType::Named { name, .. } => name.clone(),
                            _ => String::new(),
                        }),
                        ident(&field.name)
                    ));
                }
            }
            DropGlueBody::Enum { variants } => {
                let LayoutType::Named {
                    name: type_head, ..
                } = ty
                else {
                    unreachable!()
                };
                let descriptor = layouts
                    .get(type_head)
                    .ok_or_else(|| format!("no existe enum '{}'", type_head))?;
                let FrontendTypeLayoutKind::Enum { variants: declared } = &descriptor.kind else {
                    return Err(format!("'{}' no es enum en su layout", type_head));
                };
                out.push_str("    switch (v->tag) {\n");
                for variant in variants {
                    let tag = declared
                        .iter()
                        .position(|candidate| candidate.name == variant.name)
                        .ok_or_else(|| format!("variante '{}' desapareció", variant.name))?;
                    out.push_str(&format!(
                        "    case VDL_{}_TAG_{}:\n",
                        ident(type_head).to_ascii_uppercase(),
                        ident(&variant.name).to_ascii_uppercase()
                    ));
                    for (index, field_ty) in &variant.fields {
                        let child_name = match field_ty {
                            LayoutType::String => "String".to_string(),
                            LayoutType::Named { name, .. } => name.clone(),
                            _ => {
                                return Err(format!(
                                    "campo de enum no propietario sin glue: {field_ty:?}"
                                ))
                            }
                        };
                        out.push_str(&format!(
                            "        vdl_drop_{}(&v->as.{}.f{});\n",
                            ident(&child_name),
                            ident(&variant.name),
                            index
                        ));
                    }
                    out.push_str("        break;\n");
                    let _ = tag;
                }
                out.push_str("    default: break;\n    }\n");
            }
            _ => return Err(format!("glue no implementado en probe C: {:?}", body)),
        }
        out.push_str("}\n\n");
    }
    Ok(out)
}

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

pub fn execute_drop_glue(
    plan: &DropGluePlan,
    value: DropValue,
    runtime: &mut impl DropRuntime,
) -> Result<(), String> {
    execute_type(&plan.root, value, &plan.functions, runtime)
}

/// Slot instrumentado de un local propietario durante la ejecución de una ruta
/// CFG elegida. None representa un valor ya movido o destruido; un evento Drop
/// condicional no vuelve a invocar su destructor en ese estado.
pub type DropPathSlots = BTreeMap<LocalId, Option<DropValue>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropPathExit {
    Return,
    Propagate,
    Unreachable,
}

/// Valor extraído de su lugar de origen por un Move del CFG. El arnés lo
/// devuelve al llamador para que pueda instalarlo en el titular de destino y
/// ejecutar su Drop posterior; nunca lo destruye en el lugar de origen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropPathDestination {
    /// El valor pasa a un binding o a una proyección del mismo CFG.
    Place(crate::ownership_cfg::PlacePath),
    /// El valor sale como resultado propietario de la función.
    Return,
    /// El resultado de ? abandona la función por la rama de error.
    Propagate,
    /// El valor pasa a un argumento `own` de una llamada.
    CallArgument {
        call: crate::verified_ir::ValueId,
        index: usize,
    },
    /// El valor pasa al receptor `own self` de una llamada.
    CallReceiver { call: crate::verified_ir::ValueId },
}

#[derive(Debug)]
pub struct DropPathTransfer {
    pub source: crate::ownership_cfg::PlacePath,
    pub destination: Option<DropPathDestination>,
    pub value: DropValue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DropPathTransferRecord {
    pub source: crate::ownership_cfg::PlacePath,
    pub destination: crate::ownership_cfg::PlacePath,
}

#[derive(Debug)]
pub struct DropPathResult {
    pub exit: DropPathExit,
    /// Transferencias que salen de esta ejecución, por ejemplo un return o
    /// un argumento own cuyo cuerpo se ejecutará en otra función.
    pub transfers: Vec<DropPathTransfer>,
    /// Transferencias instaladas en el nuevo titular dentro de esta ruta.
    pub installed_transfers: Vec<DropPathTransferRecord>,
}

/// Ejecuta los eventos Drop de una ruta concreta del CFG ya verificado.
/// path contiene los IDs de bloque realmente recorridos, comenzando por entry
/// y terminando en Return, Propagate o Unreachable. Cada arista se contrasta
/// con el terminador; no hay fallthrough implícito.
///
/// El harness ejecuta los eventos Drop y Move sobre valores instrumentados.
/// No emite código de producción ni sustituye el intérprete/backend. Rechaza
/// proyecciones dinámicas porque el CFG actual no codifica el índice concreto.
pub fn execute_verified_drop_path(
    function: &FrontendFunction,
    path: &[u32],
    slots: &mut DropPathSlots,
    plans: &BTreeMap<LayoutType, DropGluePlan>,
    runtime: &mut impl DropRuntime,
) -> Result<DropPathResult, String> {
    crate::ownership_cfg::verify(function, &function.ownership_cfg)
        .map_err(|errors| format!("CFG de ownership no verificado: {}", errors.join("; ")))?;

    let cfg = &function.ownership_cfg;
    if path.is_empty() || path[0] != cfg.entry {
        return Err("la ruta Drop debe comenzar en el bloque entry del CFG".into());
    }
    let mut transfers = Vec::new();
    let mut installed_transfers = Vec::new();
    let mut pending_transfers: Vec<(
        crate::ownership_cfg::PlacePath,
        crate::ownership_cfg::PlacePath,
        DropValue,
    )> = Vec::new();

    for (position, block_id) in path.iter().copied().enumerate() {
        let block = cfg
            .blocks
            .get(block_id as usize)
            .filter(|block| block.id == block_id)
            .ok_or_else(|| format!("ruta Drop referencia bloque inexistente {block_id}"))?;

        for (instruction_index, instruction) in block.instructions.iter().enumerate() {
            match instruction {
                crate::ownership_cfg::OwnershipInstruction::Event(
                    crate::ownership_cfg::OwnershipEvent::Move { place },
                ) => {
                    let slot = slots.get_mut(&place.local).ok_or_else(|| {
                        format!("falta el slot instrumentado para LocalId {}", place.local.0)
                    })?;
                    let value =
                        take_drop_value_at_path(slot, &place.projections)?.ok_or_else(|| {
                            format!(
                                "Move en bloque {} no encontró un valor vivo en LocalId {}",
                                block_id, place.local.0
                            )
                        })?;
                    match infer_drop_path_move_destination(
                        function,
                        block,
                        instruction_index,
                        place,
                    ) {
                        Some(DropPathDestination::Place(destination)) => {
                            if drop_path_places_overlap(place, &destination) {
                                return Err(format!(
                                    "Move en bloque {} tiene origen y destino solapados: {:?} -> {:?}",
                                    block_id, place, destination
                                ));
                            }
                            pending_transfers.push((place.clone(), destination, value));
                        }
                        destination => {
                            transfers.push(DropPathTransfer {
                                source: place.clone(),
                                destination,
                                value,
                            });
                        }
                    }
                }
                crate::ownership_cfg::OwnershipInstruction::Event(
                    crate::ownership_cfg::OwnershipEvent::Init { place },
                ) => {
                    if let Some(index) = pending_transfers
                        .iter()
                        .rposition(|(_, destination, _)| destination == place)
                    {
                        let (source, destination, value) = pending_transfers.remove(index);
                        let slot = slots.get_mut(&destination.local).ok_or_else(|| {
                            format!(
                                "falta el slot instrumentado del nuevo titular LocalId {}",
                                destination.local.0
                            )
                        })?;
                        put_drop_value_at_path(slot, &destination.projections, value)?;
                        installed_transfers.push(DropPathTransferRecord {
                            source,
                            destination,
                        });
                    }
                }
                crate::ownership_cfg::OwnershipInstruction::Event(
                    crate::ownership_cfg::OwnershipEvent::Drop { place, ty },
                ) => {
                    let slot = slots.get_mut(&place.local).ok_or_else(|| {
                        format!("falta el slot instrumentado para LocalId {}", place.local.0)
                    })?;
                    let Some(value) = take_drop_value_at_path(slot, &place.projections)? else {
                        continue;
                    };
                    let root = layout_type_from_ir_type(ty)?;
                    let plan = plans
                        .get(&root)
                        .ok_or_else(|| format!("falta DropGluePlan verificado para {:?}", root))?;
                    if plan.root != root || !plan.is_fully_executable() {
                        return Err(format!("DropGluePlan inválido o diferido para {:?}", root));
                    }
                    execute_drop_glue(plan, value, runtime)?;
                }
                crate::ownership_cfg::OwnershipInstruction::Event(_) => {}
                crate::ownership_cfg::OwnershipInstruction::Operation(_) => {}
            }
        }

        let terminal = match &block.terminator {
            crate::ownership_cfg::OwnershipTerminator::Return(_) => Some(DropPathExit::Return),
            crate::ownership_cfg::OwnershipTerminator::Propagate { .. } => {
                Some(DropPathExit::Propagate)
            }
            crate::ownership_cfg::OwnershipTerminator::Unreachable => {
                Some(DropPathExit::Unreachable)
            }
            _ => None,
        };

        if let Some(exit) = terminal {
            if position + 1 != path.len() {
                return Err(format!(
                    "la ruta continúa después del terminador del bloque {block_id}"
                ));
            }
            if !pending_transfers.is_empty() {
                return Err(format!(
                    "la ruta termina con {} transferencias locales sin instalar en su nuevo titular",
                    pending_transfers.len()
                ));
            }
            return Ok(DropPathResult {
                exit,
                transfers,
                installed_transfers,
            });
        }

        let next = path
            .get(position + 1)
            .copied()
            .ok_or_else(|| format!("la ruta termina antes del terminador del bloque {block_id}"))?;
        let valid_edge = match &block.terminator {
            crate::ownership_cfg::OwnershipTerminator::Jump(target) => *target == next,
            crate::ownership_cfg::OwnershipTerminator::Branch {
                then_block,
                else_block,
                ..
            } => *then_block == next || *else_block == next,
            crate::ownership_cfg::OwnershipTerminator::Match {
                arms, otherwise, ..
            } => *otherwise == next || arms.iter().any(|(_, target)| *target == next),
            crate::ownership_cfg::OwnershipTerminator::ForNext { body, exit, .. } => {
                *body == next || *exit == next
            }
            crate::ownership_cfg::OwnershipTerminator::Try { success, error, .. } => {
                *success == next || *error == next
            }
            crate::ownership_cfg::OwnershipTerminator::Return(_)
            | crate::ownership_cfg::OwnershipTerminator::Propagate { .. }
            | crate::ownership_cfg::OwnershipTerminator::Unreachable => false,
        };
        if !valid_edge {
            return Err(format!(
                "arista {block_id} -> {next} no corresponde al terminador CFG"
            ));
        }
    }

    Err("la ruta Drop no alcanzó una salida terminal".into())
}

pub(crate) fn drop_path_place_of(
    function: &FrontendFunction,
    value: crate::verified_ir::ValueId,
) -> Option<crate::ownership_cfg::PlacePath> {
    use crate::ownership_cfg::{PlacePath, Projection};
    use crate::verified_ir::FrontendExpressionKind;

    let expression = function
        .expressions
        .get(value.0 as usize)
        .filter(|expression| expression.id == value)?;
    match &expression.kind {
        FrontendExpressionKind::Local(local) => Some(PlacePath::root(*local)),
        FrontendExpressionKind::Field { base, name } => {
            let mut place = drop_path_place_of(function, *base)?;
            place.projections.push(Projection::Field(name.clone()));
            Some(place)
        }
        FrontendExpressionKind::Index { base, .. } => {
            let mut place = drop_path_place_of(function, *base)?;
            place.projections.push(Projection::DynamicIndex);
            Some(place)
        }
        _ => function
            .temporary_values
            .iter()
            .find(|(temporary, _)| *temporary == value)
            .map(|(_, local)| PlacePath::root(*local)),
    }
}

fn infer_call_transfer_destination(
    function: &FrontendFunction,
    call: crate::verified_ir::ValueId,
    source: &crate::ownership_cfg::PlacePath,
) -> Option<DropPathDestination> {
    use crate::verified_ir::{FrontendCallable, FrontendExpressionKind, ParamMode};

    let expression = function
        .expressions
        .get(call.0 as usize)
        .filter(|expression| expression.id == call)?;
    let FrontendExpressionKind::Call {
        callee,
        arguments,
        argument_modes,
        receiver_mode,
        ..
    } = &expression.kind
    else {
        return None;
    };

    for (index, argument) in arguments.iter().enumerate() {
        if argument_modes.get(index) == Some(&ParamMode::Own)
            && drop_path_place_of(function, *argument).as_ref() == Some(source)
        {
            return Some(DropPathDestination::CallArgument { call, index });
        }
    }

    if *receiver_mode == Some(ParamMode::Own) {
        if let FrontendCallable::Method { receiver, .. } = callee {
            if drop_path_place_of(function, *receiver).as_ref() == Some(source) {
                return Some(DropPathDestination::CallReceiver { call });
            }
        }
    }
    None
}

pub(crate) fn infer_drop_path_move_destination(
    function: &FrontendFunction,
    block: &crate::ownership_cfg::OwnershipBlock,
    instruction_index: usize,
    source: &crate::ownership_cfg::PlacePath,
) -> Option<DropPathDestination> {
    use crate::ownership_cfg::{
        OwnershipInstruction, OwnershipOperation, OwnershipTerminator, PlacePath,
    };

    for instruction in block.instructions.iter().skip(instruction_index + 1) {
        let OwnershipInstruction::Operation(operation) = instruction else {
            continue;
        };
        if let OwnershipOperation::BindPattern {
            source: bound_source,
            local,
        } = operation
        {
            if bound_source == source {
                return Some(DropPathDestination::Place(PlacePath::root(*local)));
            }
            continue;
        }
        let (value, direct_destination) = match operation {
            OwnershipOperation::Declare { local, value }
            | OwnershipOperation::AssignLocal { local, value } => {
                (*value, Some(PlacePath::root(*local)))
            }
            OwnershipOperation::AssignPlace { target, value } => {
                (*value, drop_path_place_of(function, *target))
            }
            OwnershipOperation::Invoke { call } => (*call, None),
            OwnershipOperation::Evaluate(value) => (*value, None),
            OwnershipOperation::BindPattern { .. } => continue,
        };

        if let Some(destination) = infer_call_transfer_destination(function, value, source) {
            return Some(destination);
        }
        if drop_path_place_of(function, value).as_ref() == Some(source) {
            return direct_destination.map(DropPathDestination::Place);
        }
    }

    if let OwnershipTerminator::Return(Some(value)) = &block.terminator {
        if let Some(destination) = infer_call_transfer_destination(function, *value, source) {
            return Some(destination);
        }
        let return_place = drop_path_place_of(function, *value).or_else(|| {
            function
                .temporary_values
                .iter()
                .find(|(temporary_value, _)| temporary_value == value)
                .map(|(_, local)| PlacePath::root(*local))
        });
        if return_place.as_ref() == Some(source) {
            return Some(DropPathDestination::Return);
        }
    }
    if let OwnershipTerminator::Propagate { operand, .. } = &block.terminator {
        let operand_place = drop_path_place_of(function, *operand).or_else(|| {
            function
                .temporary_values
                .iter()
                .find(|(temporary_value, _)| temporary_value == operand)
                .map(|(_, local)| PlacePath::root(*local))
        });
        if operand_place.as_ref() == Some(source) {
            return Some(DropPathDestination::Propagate);
        }
    }

    // Pattern bindings and assignments to projections encode their destination
    // directly as Init(place), without necessarily emitting a binding Operation.
    for instruction in block.instructions.iter().skip(instruction_index + 1) {
        match instruction {
            OwnershipInstruction::Event(crate::ownership_cfg::OwnershipEvent::Init { place }) => {
                return Some(DropPathDestination::Place(place.clone()))
            }
            OwnershipInstruction::Operation(_) => break,
            OwnershipInstruction::Event(crate::ownership_cfg::OwnershipEvent::Move { .. }) => break,
            _ => {}
        }
    }
    None
}

pub(crate) fn drop_path_places_overlap(
    left: &crate::ownership_cfg::PlacePath,
    right: &crate::ownership_cfg::PlacePath,
) -> bool {
    if left.local != right.local {
        return false;
    }
    left.projections
        .iter()
        .zip(&right.projections)
        .all(|(a, b)| a == b)
}

pub(crate) fn put_drop_value_at_path(
    root: &mut Option<DropValue>,
    projections: &[crate::ownership_cfg::Projection],
    value: DropValue,
) -> Result<(), String> {
    use crate::ownership_cfg::Projection;

    fn put_nested(
        current: &mut DropValue,
        projections: &[Projection],
        value: DropValue,
    ) -> Result<(), String> {
        let Some((projection, rest)) = projections.split_first() else {
            return Err("el destino Move debe identificar un campo concreto".into());
        };
        let slot = match projection {
            Projection::Field(name) => {
                let DropValue::Struct(fields) = current else {
                    return Err(format!(
                        "destino Field('{name}') sobre un valor que no es Struct"
                    ));
                };
                fields.get_mut(name).ok_or_else(|| {
                    format!("destino Move: campo '{name}' inexistente en el valor")
                })?
            }
            Projection::VariantField { variant, index } => {
                let DropValue::Enum {
                    variant: active,
                    fields,
                } = current
                else {
                    return Err(format!(
                        "destino de variante '{variant}' sobre un valor que no es Enum"
                    ));
                };
                if active != variant {
                    return Err(format!(
                        "destino Move requiere variante '{variant}', pero está activa '{active}'"
                    ));
                }
                fields.get_mut(*index as usize).ok_or_else(|| {
                    format!("destino Move: campo {index} inexistente en variante '{variant}'")
                })?
            }
            Projection::DynamicIndex => {
                return Err(
                    "el harness Drop no puede instalar un índice dinámico sin índice concreto"
                        .into(),
                )
            }
        };

        if rest.is_empty() {
            if slot.is_some() {
                return Err(
                    "Move intentó sobrescribir un destino que todavía conserva un propietario"
                        .into(),
                );
            }
            *slot = Some(Box::new(value));
            Ok(())
        } else {
            let child = slot.as_deref_mut().ok_or_else(|| {
                "Move intentó instalar un campo dentro de un destino no inicializado".to_string()
            })?;
            put_nested(child, rest, value)
        }
    }

    if projections.is_empty() {
        if root.is_some() {
            return Err(
                "Move intentó sobrescribir un titular que todavía conserva un propietario".into(),
            );
        }
        *root = Some(value);
        return Ok(());
    }
    let current = root.as_mut().ok_or_else(|| {
        "Move intentó instalar un campo dentro de un titular no inicializado".to_string()
    })?;
    put_nested(current, projections, value)
}

pub(crate) fn take_drop_value_at_path(
    root: &mut Option<DropValue>,
    projections: &[crate::ownership_cfg::Projection],
) -> Result<Option<DropValue>, String> {
    use crate::ownership_cfg::Projection;

    fn take_nested(
        current: &mut DropValue,
        projections: &[Projection],
    ) -> Result<Option<DropValue>, String> {
        let Some((projection, rest)) = projections.split_first() else {
            return Err("una proyección Drop debe identificar un campo concreto".into());
        };
        match projection {
            Projection::Field(name) => {
                let DropValue::Struct(fields) = current else {
                    return Err(format!(
                        "proyección Field('{name}') sobre un valor que no es Struct"
                    ));
                };
                let slot = fields
                    .get_mut(name)
                    .ok_or_else(|| format!("Drop path: campo '{name}' inexistente en el valor"))?;
                if rest.is_empty() {
                    Ok(slot.take().map(|value| *value))
                } else {
                    match slot.as_deref_mut() {
                        Some(child) => take_nested(child, rest),
                        None => Ok(None),
                    }
                }
            }
            Projection::VariantField { variant, index } => {
                let DropValue::Enum {
                    variant: active,
                    fields,
                } = current
                else {
                    return Err(format!(
                        "proyección de variante '{variant}' sobre un valor que no es Enum"
                    ));
                };
                if active != variant {
                    return Ok(None);
                }
                let slot = fields.get_mut(*index as usize).ok_or_else(|| {
                    format!("Drop path: campo {index} inexistente en variante '{variant}'")
                })?;
                if rest.is_empty() {
                    Ok(slot.take().map(|value| *value))
                } else {
                    match slot.as_deref_mut() {
                        Some(child) => take_nested(child, rest),
                        None => Ok(None),
                    }
                }
            }
            Projection::DynamicIndex => Err(
                "el harness Drop no puede ejecutar un índice dinámico sin índice concreto".into(),
            ),
        }
    }

    if projections.is_empty() {
        return Ok(root.take());
    }
    match root.as_mut() {
        Some(value) => take_nested(value, projections),
        None => Ok(None),
    }
}

fn execute_type(
    ty: &LayoutType,
    value: DropValue,
    functions: &BTreeMap<LayoutType, DropGlueBody>,
    runtime: &mut impl DropRuntime,
) -> Result<(), String> {
    let Some(body) = functions.get(ty) else {
        return Ok(());
    };
    match (body, value) {
        (DropGlueBody::DeferredAsyncFuture { .. }, _) => {
            return Err("Drop de Future diferido: falta el lowering de state machine async".into());
        }
        (DropGlueBody::String, DropValue::String(value)) => runtime.drop_string(value),
        (DropGlueBody::String, DropValue::StringBuffer { allocation, len: _ }) => {
            runtime.release_allocation(allocation)?
        }
        (DropGlueBody::Error, DropValue::Error(message)) => runtime.drop_string(message),
        (DropGlueBody::External(DestructorContract::C { symbol }), DropValue::External(handle)) => {
            runtime.drop_external(symbol, handle);
        }
        (
            DropGlueBody::External(DestructorContract::RustNative { type_path }),
            DropValue::External(handle),
        ) => {
            runtime.drop_rust_native(type_path, handle);
        }
        (DropGlueBody::BuiltinHandle { name }, DropValue::External(handle)) => {
            runtime.drop_builtin_handle(name, handle);
        }
        (DropGlueBody::Struct { fields }, DropValue::Struct(mut values)) => {
            for field in fields {
                let slot = values.remove(&field.name).ok_or_else(|| {
                    format!("Drop glue: falta el campo '{}' en el valor", field.name)
                })?;
                if let Some(value) = slot {
                    execute_type(&field.ty, *value, functions, runtime)?;
                }
            }
        }
        (DropGlueBody::Enum { variants }, DropValue::Enum { variant, fields }) => {
            let active = variants
                .iter()
                .find(|candidate| candidate.name == variant)
                .ok_or_else(|| format!("Drop glue: variante '{}' inexistente", variant))?;
            if fields.len() != active.field_count {
                return Err(format!(
                    "Drop glue: variante '{}' esperaba {} campos, recibió {}",
                    variant,
                    active.field_count,
                    fields.len()
                ));
            }
            let mut fields = fields;
            for (index, field_ty) in &active.fields {
                if let Some(value) = fields[*index].take() {
                    execute_type(field_ty, *value, functions, runtime)?;
                }
            }
        }
        (DropGlueBody::Option { payload }, DropValue::Option(value)) => {
            if let (Some(payload_ty), Some(value)) = (payload, value) {
                execute_type(payload_ty, *value, functions, runtime)?;
            }
        }
        (DropGlueBody::Result { ok, error }, DropValue::Result(value)) => match value {
            Ok(value) => {
                if let Some(ok_ty) = ok {
                    execute_type(ok_ty, *value, functions, runtime)?;
                }
            }
            Err(value) => {
                if let Some(error_ty) = error {
                    execute_type(error_ty, *value, functions, runtime)?;
                }
            }
        },
        (DropGlueBody::List { element }, DropValue::List(values)) => {
            let len = values.len();
            if let Some(element_ty) = element {
                for value in values {
                    execute_type(element_ty, value, functions, runtime)?;
                }
            }
            runtime.release_container(ContainerKind::List, len);
        }
        (DropGlueBody::List { element }, DropValue::ListBuffer { storage, elements }) => {
            let len = elements.len();
            for element_value in elements {
                runtime.retire_dynamic_id(element_value.id)?;
                if let Some(element_ty) = element {
                    execute_type(element_ty, element_value.value, functions, runtime)?;
                }
            }
            runtime.release_allocation(storage)?;
            runtime.release_container(ContainerKind::List, len);
        }
        (DropGlueBody::Map { key, value }, DropValue::Map(entries)) => {
            let len = entries.len();
            for (entry_key, entry_value) in entries {
                if let Some(key_ty) = key {
                    execute_type(key_ty, entry_key, functions, runtime)?;
                }
                if let Some(value_ty) = value {
                    execute_type(value_ty, entry_value, functions, runtime)?;
                }
            }
            runtime.release_container(ContainerKind::Map, len);
        }
        (
            DropGlueBody::Map { key, value },
            DropValue::MapBuffer {
                entries_storage,
                index_storage,
                entries,
            },
        ) => {
            let len = entries.len();
            for (key_value, mapped_value) in entries {
                runtime.retire_dynamic_id(key_value.id)?;
                if let Some(key_ty) = key {
                    execute_type(key_ty, key_value.value, functions, runtime)?;
                }
                runtime.retire_dynamic_id(mapped_value.id)?;
                if let Some(value_ty) = value {
                    execute_type(value_ty, mapped_value.value, functions, runtime)?;
                }
            }
            runtime.release_allocation(entries_storage)?;
            runtime.release_allocation(index_storage)?;
            runtime.release_container(ContainerKind::Map, len);
        }
        (_, value) => {
            return Err(format!(
                "Drop glue: valor de runtime incompatible con el tipo {:?}: {:?}",
                ty,
                value_kind(&value)
            ));
        }
    }
    Ok(())
}

fn value_kind(value: &DropValue) -> &'static str {
    match value {
        DropValue::Unit => "Unit",
        DropValue::Bool(_) => "Bool",
        DropValue::I64(_) => "Int",
        DropValue::F64(_) => "Float",
        DropValue::String(_) | DropValue::StringBuffer { .. } => "String",
        DropValue::Error(_) => "Error",
        DropValue::External(_) => "External",
        DropValue::Struct(_) => "Struct",
        DropValue::Enum { .. } => "Enum",
        DropValue::Future { .. } => "Future",
        DropValue::Option(_) => "Option",
        DropValue::Result(_) => "Result",
        DropValue::List(_) | DropValue::ListBuffer { .. } => "List",
        DropValue::Map(_) | DropValue::MapBuffer { .. } => "Map",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verified_ir::{
        DestructorContract, FrontendTypeLayout, FrontendTypeLayoutKind, LayoutField,
        LayoutGenericParameter, LayoutType, LayoutVariant,
    };
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    fn field(name: &str, ty: LayoutType) -> LayoutField {
        LayoutField {
            name: name.into(),
            ty,
        }
    }

    fn opaque(name: &str, symbol: &str) -> FrontendTypeLayout {
        FrontendTypeLayout {
            name: name.into(),
            generic_params: Vec::new(),
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Opaque {
                destructor: DestructorContract::C {
                    symbol: symbol.into(),
                },
            },
        }
    }

    fn layouts_fixture() -> Vec<FrontendTypeLayout> {
        vec![
            opaque("probe.Token", "vega_probe_Token_drop"),
            FrontendTypeLayout {
                name: "Inner".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Struct {
                    fields: vec![
                        field(
                            "token",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                        field("text", LayoutType::String),
                    ],
                },
            },
            FrontendTypeLayout {
                name: "Envelope".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Enum {
                    variants: vec![
                        LayoutVariant {
                            name: "Data".into(),
                            fields: vec![
                                field(
                                    "inner",
                                    LayoutType::Named {
                                        name: "Inner".into(),
                                        args: vec![],
                                    },
                                ),
                                field(
                                    "second",
                                    LayoutType::Named {
                                        name: "probe.Token".into(),
                                        args: vec![],
                                    },
                                ),
                            ],
                        },
                        LayoutVariant {
                            name: "Failed".into(),
                            fields: vec![field(
                                "error",
                                LayoutType::Named {
                                    name: "probe.Token".into(),
                                    args: vec![],
                                },
                            )],
                        },
                        LayoutVariant {
                            name: "Empty".into(),
                            fields: vec![],
                        },
                    ],
                },
            },
        ]
    }

    #[derive(Clone)]
    struct CountingRuntime {
        external_drops: Arc<AtomicUsize>,
        strings_dropped: Arc<AtomicUsize>,
        released_lists: Arc<AtomicUsize>,
        order: Vec<u64>,
    }

    impl DropRuntime for CountingRuntime {
        fn drop_string(&mut self, value: String) {
            self.strings_dropped.fetch_add(1, Ordering::SeqCst);
            drop(value);
        }

        fn drop_external(&mut self, symbol: &str, handle: u64) {
            assert_eq!(symbol, "vega_probe_Token_drop");
            self.external_drops.fetch_add(1, Ordering::SeqCst);
            self.order.push(handle);
        }

        fn drop_rust_native(&mut self, type_path: &str, _handle: u64) {
            panic!("destructor Rust inesperado en fixture C: {type_path}");
        }

        fn drop_builtin_handle(&mut self, name: &str, _handle: u64) {
            panic!("handle builtin inesperado en fixture: {name}");
        }

        fn release_container(&mut self, kind: ContainerKind, elements: usize) {
            if kind == ContainerKind::List {
                self.released_lists.fetch_add(elements, Ordering::SeqCst);
            }
        }
    }

    fn struct_value(entries: Vec<(&str, DropValue)>) -> DropValue {
        DropValue::Struct(
            entries
                .into_iter()
                .map(|(name, value)| (name.into(), Some(Box::new(value))))
                .collect(),
        )
    }

    fn drop_path_function(
        resource_type: crate::verified_ir::Type,
        ownership_cfg: crate::ownership_cfg::OwnershipCfg,
    ) -> FrontendFunction {
        use crate::verified_ir::{
            FrontendAccess, FrontendExpression, FrontendExpressionKind, FrontendLocal,
            FrontendParameter, FrontendStatement, ParamMode, Type, ValueId,
        };
        FrontendFunction {
            name: "drop_path_fixture".into(),
            params: vec![
                FrontendParameter {
                    local: LocalId(0),
                    mode: ParamMode::Read,
                },
                FrontendParameter {
                    local: LocalId(1),
                    mode: ParamMode::Own,
                },
            ],
            generic_params: Vec::new(),
            generic_bounds: Vec::new(),
            attributes: Vec::new(),
            is_async: false,
            return_type: Type::Unit,
            return_origin: None,
            locals: vec![
                FrontendLocal {
                    id: LocalId(0),
                    name: "condition".into(),
                    ty: Type::Bool,
                    mutable: false,
                    parameter: Some(ParamMode::Read),
                },
                FrontendLocal {
                    id: LocalId(1),
                    name: "owner".into(),
                    ty: resource_type,
                    mutable: true,
                    parameter: Some(ParamMode::Own),
                },
            ],
            expressions: vec![FrontendExpression {
                id: ValueId(0),
                ty: Type::Bool,
                access: FrontendAccess::Read,
                kind: FrontendExpressionKind::Local(LocalId(0)),
            }],
            temporary_values: Vec::new(),
            body: vec![FrontendStatement {
                kind: crate::verified_ir::FrontendStatementKind::Return(None),
            }],
            ownership_cfg,
            ownership_checked: true,
        }
    }

    fn pair_value(left: Option<DropValue>, right: Option<DropValue>) -> DropValue {
        DropValue::Struct(BTreeMap::from([
            ("left".into(), left.map(Box::new)),
            ("right".into(), right.map(Box::new)),
        ]))
    }

    fn counting_runtime() -> CountingRuntime {
        CountingRuntime {
            external_drops: Arc::new(AtomicUsize::new(0)),
            strings_dropped: Arc::new(AtomicUsize::new(0)),
            released_lists: Arc::new(AtomicUsize::new(0)),
            order: Vec::new(),
        }
    }

    #[derive(Default)]
    struct PhysicalRuntime {
        events: Vec<String>,
    }

    impl DropRuntime for PhysicalRuntime {
        fn drop_string(&mut self, _value: String) {
            panic!("String instrumentado no esperado en prueba física");
        }
        fn drop_external(&mut self, _symbol: &str, _handle: u64) {
            panic!("destructor externo no esperado en prueba física");
        }
        fn drop_rust_native(&mut self, _type_path: &str, _handle: u64) {
            panic!("destructor Rust no esperado en prueba física");
        }
        fn drop_builtin_handle(&mut self, _name: &str, _handle: u64) {
            panic!("handle builtin no esperado en prueba física");
        }
        fn release_container(&mut self, kind: ContainerKind, elements: usize) {
            self.events.push(format!("container:{kind:?}:{elements}"));
        }
        fn release_allocation(&mut self, allocation: RuntimeAllocation) -> Result<(), String> {
            self.events.push(format!("free:{}", allocation.id.0));
            Ok(())
        }
        fn retire_dynamic_id(&mut self, id: DynamicElementId) -> Result<(), String> {
            self.events.push(format!("retire:{}", id.0));
            Ok(())
        }
    }

    #[test]
    fn execute_drop_glue_releases_real_list_storage_and_each_dynamic_id() {
        let verified = verify_type_layouts(&layouts_fixture()).expect("layouts verificados");
        let root = LayoutType::Named {
            name: "List".into(),
            args: vec![LayoutType::String],
        };
        let plan = DropGluePlan::build(&verified, root).unwrap().unwrap();
        let allocation = |id| RuntimeAllocation {
            id: AllocationId(id),
            bytes: 64,
            align: 8,
        };
        let value = DropValue::ListBuffer {
            storage: allocation(100),
            elements: vec![
                DynamicDropElement {
                    id: DynamicElementId(1),
                    value: DropValue::StringBuffer {
                        allocation: allocation(101),
                        len: 5,
                    },
                },
                DynamicDropElement {
                    id: DynamicElementId(2),
                    value: DropValue::StringBuffer {
                        allocation: allocation(102),
                        len: 7,
                    },
                },
            ],
        };
        let mut runtime = PhysicalRuntime::default();
        execute_drop_glue(&plan, value, &mut runtime).expect("Drop físico");
        assert_eq!(
            runtime.events,
            vec![
                "retire:1",
                "free:101",
                "retire:2",
                "free:102",
                "free:100",
                "container:List:2",
            ]
        );
    }

    #[test]
    fn verified_cfg_join_drops_a_nested_owner_exactly_once_on_both_branch_paths() {
        use crate::ownership_cfg::{
            OwnershipBlock, OwnershipCfg, OwnershipEvent, OwnershipInstruction, OwnershipTerminator,
        };
        use crate::verified_ir::{FrontendTypeLayout, FrontendTypeLayoutKind, Type, ValueId};

        let layouts = vec![
            opaque("probe.Token", "vega_probe_Token_drop"),
            FrontendTypeLayout {
                name: "Pair".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Struct {
                    fields: vec![
                        field(
                            "left",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                        field(
                            "right",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                    ],
                },
            },
        ];
        let verified = verify_type_layouts(&layouts).expect("layouts verificados");
        let root = LayoutType::Named {
            name: "Pair".into(),
            args: vec![],
        };
        let plan = DropGluePlan::build(&verified, root.clone())
            .unwrap()
            .unwrap();
        let plans = BTreeMap::from([(root, plan)]);

        // Una rama destruye el recurso antes de la unión; la otra lo deja
        // vivo. El Drop común debe actuar solo en la rama que aún lo posee.
        let place = crate::ownership_cfg::PlacePath::root(LocalId(1));
        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![
                OwnershipBlock {
                    id: 0,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Branch {
                        condition: ValueId(0),
                        then_block: 1,
                        else_block: 2,
                    },
                },
                OwnershipBlock {
                    id: 1,
                    instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                        place: place.clone(),
                        ty: Type::Resource("Pair".into()),
                    })],
                    terminator: OwnershipTerminator::Jump(3),
                },
                OwnershipBlock {
                    id: 2,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Jump(3),
                },
                OwnershipBlock {
                    id: 3,
                    instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                        place,
                        ty: Type::Resource("Pair".into()),
                    })],
                    terminator: OwnershipTerminator::Return(None),
                },
            ],
        };
        let function = drop_path_function(Type::Resource("Pair".into()), cfg);

        for path in [&[0, 1, 3][..], &[0, 2, 3][..]] {
            let mut slots = BTreeMap::from([(
                LocalId(1),
                Some(pair_value(
                    Some(DropValue::External(11)),
                    Some(DropValue::External(22)),
                )),
            )]);
            let mut runtime = counting_runtime();

            let exit =
                execute_verified_drop_path(&function, path, &mut slots, &plans, &mut runtime)
                    .expect("ruta CFG y Drop glue válidos");

            assert_eq!(exit.exit, DropPathExit::Return);
            assert!(exit.transfers.is_empty());
            assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
            assert_eq!(runtime.order, vec![11, 22]);
            assert!(
                slots[&LocalId(1)].is_none(),
                "el slot debe quedar consumido"
            );
        }
    }

    #[test]
    fn verified_cfg_drop_skips_a_partially_moved_field_and_drops_the_rest_once() {
        use crate::ownership_cfg::{
            OwnershipBlock, OwnershipCfg, OwnershipEvent, OwnershipInstruction, OwnershipTerminator,
        };
        use crate::verified_ir::{FrontendTypeLayout, FrontendTypeLayoutKind, Type};

        let layouts = vec![
            opaque("probe.Token", "vega_probe_Token_drop"),
            FrontendTypeLayout {
                name: "Pair".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Struct {
                    fields: vec![
                        field(
                            "left",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                        field(
                            "right",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                    ],
                },
            },
        ];
        let verified = verify_type_layouts(&layouts).unwrap();
        let root = LayoutType::Named {
            name: "Pair".into(),
            args: vec![],
        };
        let plan = DropGluePlan::build(&verified, root.clone())
            .unwrap()
            .unwrap();
        let token_root = LayoutType::Named {
            name: "probe.Token".into(),
            args: vec![],
        };
        let token_plan = DropGluePlan::build(&verified, token_root.clone())
            .unwrap()
            .unwrap();
        let plans = BTreeMap::from([(root, plan), (token_root.clone(), token_plan)]);
        let place = crate::ownership_cfg::PlacePath {
            local: LocalId(1),
            projections: vec![crate::ownership_cfg::Projection::Field("left".into())],
        };
        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![
                OwnershipBlock {
                    id: 0,
                    instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Move {
                        place: place.clone(),
                    })],
                    terminator: OwnershipTerminator::Jump(1),
                },
                OwnershipBlock {
                    id: 1,
                    instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                        place: crate::ownership_cfg::PlacePath::root(LocalId(1)),
                        ty: Type::Resource("Pair".into()),
                    })],
                    terminator: OwnershipTerminator::Return(None),
                },
            ],
        };
        let function = drop_path_function(Type::Resource("Pair".into()), cfg);
        let mut slots = BTreeMap::from([(
            LocalId(1),
            Some(pair_value(
                Some(DropValue::External(11)),
                Some(DropValue::External(22)),
            )),
        )]);
        let mut runtime = counting_runtime();

        let result =
            execute_verified_drop_path(&function, &[0, 1], &mut slots, &plans, &mut runtime)
                .expect("Move parcial y Drop recursivo");

        assert_eq!(result.exit, DropPathExit::Return);
        assert_eq!(
            result.transfers.len(),
            1,
            "el campo movido debe pasar al nuevo dueño"
        );
        assert_eq!(result.transfers[0].source, place);
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 1);
        assert_eq!(
            runtime.order,
            vec![22],
            "la limpieza de Pair solo destruye el campo restante"
        );

        let transferred = result.transfers.into_iter().next().unwrap();
        execute_drop_glue(&plans[&token_root], transferred.value, &mut runtime)
            .expect("el nuevo titular destruye el valor movido");
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
        assert_eq!(
            runtime.order,
            vec![22, 11],
            "cada titular ejecuta su destructor una vez"
        );
        assert!(slots[&LocalId(1)].is_none());
    }

    #[test]
    fn verified_cfg_move_installs_the_value_in_its_new_owner_and_drops_it_there() {
        use crate::ownership_cfg::{
            OwnershipBlock, OwnershipCfg, OwnershipEvent, OwnershipInstruction, OwnershipOperation,
            OwnershipTerminator, PlacePath, Projection,
        };
        use crate::verified_ir::{
            FrontendAccess, FrontendExpression, FrontendExpressionKind, FrontendLocal, Type,
            ValueId,
        };

        let layouts = vec![
            opaque("probe.Token", "vega_probe_Token_drop"),
            FrontendTypeLayout {
                name: "Pair".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Struct {
                    fields: vec![
                        field(
                            "left",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                        field(
                            "right",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                    ],
                },
            },
        ];
        let verified = verify_type_layouts(&layouts).expect("layouts verificados");
        let pair_root = LayoutType::Named {
            name: "Pair".into(),
            args: vec![],
        };
        let token_root = LayoutType::Named {
            name: "probe.Token".into(),
            args: vec![],
        };
        let pair_plan = DropGluePlan::build(&verified, pair_root).unwrap().unwrap();
        let token_plan = DropGluePlan::build(&verified, token_root.clone())
            .unwrap()
            .unwrap();
        let plans = BTreeMap::from([
            (token_root, token_plan),
            (
                LayoutType::Named {
                    name: "Pair".into(),
                    args: vec![],
                },
                pair_plan,
            ),
        ]);

        let source = PlacePath {
            local: LocalId(1),
            projections: vec![Projection::Field("left".into())],
        };
        let destination = PlacePath::root(LocalId(2));
        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![
                OwnershipBlock {
                    id: 0,
                    instructions: vec![
                        OwnershipInstruction::Event(OwnershipEvent::Move {
                            place: source.clone(),
                        }),
                        OwnershipInstruction::Event(OwnershipEvent::Init {
                            place: destination.clone(),
                        }),
                        OwnershipInstruction::Operation(OwnershipOperation::Declare {
                            local: LocalId(2),
                            value: ValueId(2),
                        }),
                    ],
                    terminator: OwnershipTerminator::Jump(1),
                },
                OwnershipBlock {
                    id: 1,
                    instructions: vec![
                        OwnershipInstruction::Event(OwnershipEvent::Drop {
                            place: PlacePath::root(LocalId(1)),
                            ty: Type::Resource("Pair".into()),
                        }),
                        OwnershipInstruction::Event(OwnershipEvent::Drop {
                            place: destination.clone(),
                            ty: Type::Resource("probe.Token".into()),
                        }),
                    ],
                    terminator: OwnershipTerminator::Return(None),
                },
            ],
        };

        let mut function = drop_path_function(Type::Resource("Pair".into()), cfg);
        function.locals.push(FrontendLocal {
            id: LocalId(2),
            name: "new_owner".into(),
            ty: Type::Resource("probe.Token".into()),
            mutable: false,
            parameter: None,
        });
        function.expressions.extend([
            FrontendExpression {
                id: ValueId(1),
                ty: Type::Resource("Pair".into()),
                access: FrontendAccess::Read,
                kind: FrontendExpressionKind::Local(LocalId(1)),
            },
            FrontendExpression {
                id: ValueId(2),
                ty: Type::Resource("probe.Token".into()),
                access: FrontendAccess::Own,
                kind: FrontendExpressionKind::Field {
                    base: ValueId(1),
                    name: "left".into(),
                },
            },
        ]);

        let mut slots = BTreeMap::from([
            (
                LocalId(1),
                Some(pair_value(
                    Some(DropValue::External(11)),
                    Some(DropValue::External(22)),
                )),
            ),
            (LocalId(2), None),
        ]);
        let mut runtime = counting_runtime();

        let result =
            execute_verified_drop_path(&function, &[0, 1], &mut slots, &plans, &mut runtime)
                .expect("la transferencia al nuevo titular y sus dos Drop son válidos");

        assert_eq!(result.exit, DropPathExit::Return);
        assert!(
            result.transfers.is_empty(),
            "el valor ya no queda fuera del CFG"
        );
        assert_eq!(result.installed_transfers.len(), 1);
        assert_eq!(result.installed_transfers[0].source, source);
        assert_eq!(result.installed_transfers[0].destination, destination);
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
        assert_eq!(
            runtime.order,
            vec![22, 11],
            "Pair destruye el campo restante y el nuevo titular destruye el campo transferido"
        );
        assert!(slots[&LocalId(1)].is_none());
        assert!(slots[&LocalId(2)].is_none());
    }

    #[test]
    fn verified_drop_path_drops_owners_on_return_and_question_propagation() {
        use crate::ownership_cfg::{
            OwnershipBlock, OwnershipCfg, OwnershipEvent, OwnershipInstruction,
            OwnershipTerminator, PlacePath,
        };
        use crate::verified_ir::{
            FrontendAccess, FrontendExpression, FrontendExpressionKind, Type, ValueId,
            ValueOwnership,
        };

        let layouts = vec![
            opaque("probe.Token", "vega_probe_Token_drop"),
            FrontendTypeLayout {
                name: "Pair".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Struct {
                    fields: vec![
                        field(
                            "left",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                        field(
                            "right",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                    ],
                },
            },
        ];
        let verified = verify_type_layouts(&layouts).expect("layouts verificados");
        let pair_root = LayoutType::Named {
            name: "Pair".into(),
            args: vec![],
        };
        let pair_plan = DropGluePlan::build(&verified, pair_root.clone())
            .unwrap()
            .unwrap();
        let plans = BTreeMap::from([(pair_root, pair_plan)]);
        let owner = PlacePath::root(LocalId(1));
        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![
                OwnershipBlock {
                    id: 0,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Try {
                        operand: ValueId(1),
                        result: ValueId(2),
                        error_conversion: None,
                        success: 1,
                        error: 2,
                    },
                },
                OwnershipBlock {
                    id: 1,
                    instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                        place: owner.clone(),
                        ty: Type::Resource("Pair".into()),
                    })],
                    terminator: OwnershipTerminator::Return(None),
                },
                OwnershipBlock {
                    id: 2,
                    instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                        place: owner,
                        ty: Type::Resource("Pair".into()),
                    })],
                    terminator: OwnershipTerminator::Propagate {
                        operand: ValueId(1),
                        result: ValueId(2),
                        error_conversion: None,
                    },
                },
            ],
        };
        let mut function = drop_path_function(Type::Resource("Pair".into()), cfg);
        function.expressions.push(FrontendExpression {
            id: ValueId(1),
            ty: Type::Vega {
                head: "Result".into(),
                args: vec![Type::I64, Type::Resource("ProbeError".into())],
                ownership: ValueOwnership::Owned,
            },
            access: FrontendAccess::Read,
            kind: FrontendExpressionKind::Symbol("result".into()),
        });
        function.expressions.push(FrontendExpression {
            id: ValueId(2),
            ty: Type::I64,
            access: FrontendAccess::Read,
            kind: FrontendExpressionKind::Try(ValueId(1)),
        });

        for (path, expected_exit) in [
            (&[0, 1][..], DropPathExit::Return),
            (&[0, 2][..], DropPathExit::Propagate),
        ] {
            let mut slots = BTreeMap::from([(
                LocalId(1),
                Some(pair_value(
                    Some(DropValue::External(11)),
                    Some(DropValue::External(22)),
                )),
            )]);
            let mut runtime = counting_runtime();
            let result =
                execute_verified_drop_path(&function, path, &mut slots, &plans, &mut runtime)
                    .expect("el camino de Return/? debe limpiar el propietario");

            assert_eq!(result.exit, expected_exit);
            assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
            assert_eq!(runtime.order, vec![11, 22]);
            assert!(slots[&LocalId(1)].is_none());
        }
    }

    #[test]
    fn verified_drop_path_follows_nested_loop_continue_and_break_edges() {
        use crate::ownership_cfg::{
            OwnershipBlock, OwnershipCfg, OwnershipEvent, OwnershipInstruction,
            OwnershipTerminator, PlacePath,
        };
        use crate::verified_ir::{Type, ValueId};

        let layouts = vec![
            opaque("probe.Token", "vega_probe_Token_drop"),
            FrontendTypeLayout {
                name: "Pair".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Struct {
                    fields: vec![
                        field(
                            "left",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                        field(
                            "right",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                    ],
                },
            },
        ];
        let verified = verify_type_layouts(&layouts).expect("layouts verificados");
        let root = LayoutType::Named {
            name: "Pair".into(),
            args: vec![],
        };
        let plan = DropGluePlan::build(&verified, root.clone())
            .unwrap()
            .unwrap();
        let plans = BTreeMap::from([(root, plan)]);
        let owner = PlacePath::root(LocalId(1));

        // 3 -> 4 -> 2 is continue del bucle interior; 2 -> 5 es break
        // interior; 6 -> 0 es continue exterior; 0 -> 7 sale del bucle exterior.
        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![
                OwnershipBlock {
                    id: 0,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Branch {
                        condition: ValueId(0),
                        then_block: 1,
                        else_block: 7,
                    },
                },
                OwnershipBlock {
                    id: 1,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Jump(2),
                },
                OwnershipBlock {
                    id: 2,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Branch {
                        condition: ValueId(0),
                        then_block: 3,
                        else_block: 5,
                    },
                },
                OwnershipBlock {
                    id: 3,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Jump(4),
                },
                OwnershipBlock {
                    id: 4,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Jump(2),
                },
                OwnershipBlock {
                    id: 5,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Jump(6),
                },
                OwnershipBlock {
                    id: 6,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Jump(0),
                },
                OwnershipBlock {
                    id: 7,
                    instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                        place: owner,
                        ty: Type::Resource("Pair".into()),
                    })],
                    terminator: OwnershipTerminator::Return(None),
                },
            ],
        };
        let function = drop_path_function(Type::Resource("Pair".into()), cfg);
        let mut slots = BTreeMap::from([(
            LocalId(1),
            Some(pair_value(
                Some(DropValue::External(11)),
                Some(DropValue::External(22)),
            )),
        )]);
        let mut runtime = counting_runtime();

        let result = execute_verified_drop_path(
            &function,
            &[0, 1, 2, 3, 4, 2, 5, 6, 0, 7],
            &mut slots,
            &plans,
            &mut runtime,
        )
        .expect("la ruta debe seguir exclusivamente aristas del CFG anidado");

        assert_eq!(result.exit, DropPathExit::Return);
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
        assert_eq!(runtime.order, vec![11, 22]);
        assert!(slots[&LocalId(1)].is_none());
    }

    #[test]
    fn verified_drop_path_cleans_before_explicit_unreachable_termination() {
        use crate::ownership_cfg::{
            OwnershipBlock, OwnershipCfg, OwnershipEvent, OwnershipInstruction,
            OwnershipTerminator, PlacePath,
        };
        use crate::verified_ir::Type;

        let layouts = vec![
            opaque("probe.Token", "vega_probe_Token_drop"),
            FrontendTypeLayout {
                name: "Pair".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Struct {
                    fields: vec![
                        field(
                            "left",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                        field(
                            "right",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                    ],
                },
            },
        ];
        let verified = verify_type_layouts(&layouts).expect("layouts verificados");
        let root = LayoutType::Named {
            name: "Pair".into(),
            args: vec![],
        };
        let plan = DropGluePlan::build(&verified, root.clone())
            .unwrap()
            .unwrap();
        let plans = BTreeMap::from([(root, plan)]);
        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![OwnershipBlock {
                id: 0,
                instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                    place: PlacePath::root(LocalId(1)),
                    ty: Type::Resource("Pair".into()),
                })],
                terminator: OwnershipTerminator::Unreachable,
            }],
        };
        let function = drop_path_function(Type::Resource("Pair".into()), cfg);
        let mut slots = BTreeMap::from([(
            LocalId(1),
            Some(pair_value(
                Some(DropValue::External(11)),
                Some(DropValue::External(22)),
            )),
        )]);
        let mut runtime = counting_runtime();

        let result = execute_verified_drop_path(&function, &[0], &mut slots, &plans, &mut runtime)
            .expect("Unreachable no puede omitir la limpieza explícita");

        assert_eq!(result.exit, DropPathExit::Unreachable);
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
        assert!(slots[&LocalId(1)].is_none());
    }

    #[test]
    fn verified_drop_path_returns_owner_to_caller_for_single_destruction() {
        use crate::ownership_cfg::{
            OwnershipBlock, OwnershipCfg, OwnershipEvent, OwnershipInstruction,
            OwnershipTerminator, PlacePath,
        };
        use crate::verified_ir::{
            FrontendAccess, FrontendExpression, FrontendExpressionKind, Type, ValueId,
        };

        let layouts = vec![
            opaque("probe.Token", "vega_probe_Token_drop"),
            FrontendTypeLayout {
                name: "Pair".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Struct {
                    fields: vec![
                        field(
                            "left",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                        field(
                            "right",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                    ],
                },
            },
        ];
        let verified = verify_type_layouts(&layouts).expect("layouts verificados");
        let root = LayoutType::Named {
            name: "Pair".into(),
            args: vec![],
        };
        let plan = DropGluePlan::build(&verified, root.clone())
            .unwrap()
            .unwrap();
        let plans = BTreeMap::from([(root, plan)]);
        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![OwnershipBlock {
                id: 0,
                instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Move {
                    place: PlacePath::root(LocalId(1)),
                })],
                terminator: OwnershipTerminator::Return(Some(ValueId(1))),
            }],
        };
        let mut function = drop_path_function(Type::Resource("Pair".into()), cfg);
        function.return_type = Type::Resource("Pair".into());
        function.expressions.push(FrontendExpression {
            id: ValueId(1),
            ty: Type::Resource("Pair".into()),
            access: FrontendAccess::Own,
            kind: FrontendExpressionKind::Local(LocalId(1)),
        });

        let mut slots = BTreeMap::from([(
            LocalId(1),
            Some(pair_value(
                Some(DropValue::External(11)),
                Some(DropValue::External(22)),
            )),
        )]);
        let mut runtime = counting_runtime();
        let returned =
            execute_verified_drop_path(&function, &[0], &mut slots, &plans, &mut runtime)
                .expect("el propietario debe salir por Return como transferencia");

        assert_eq!(returned.exit, DropPathExit::Return);
        assert_eq!(returned.transfers.len(), 1);
        assert_eq!(
            returned.transfers[0].destination,
            Some(DropPathDestination::Return)
        );
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 0);
        assert!(slots[&LocalId(1)].is_none());

        let callee_cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![OwnershipBlock {
                id: 0,
                instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                    place: PlacePath::root(LocalId(1)),
                    ty: Type::Resource("Pair".into()),
                })],
                terminator: OwnershipTerminator::Return(None),
            }],
        };
        let callee = drop_path_function(Type::Resource("Pair".into()), callee_cfg);
        let transfer = returned.transfers.into_iter().next().unwrap();
        let mut callee_slots = BTreeMap::from([(LocalId(1), Some(transfer.value))]);
        let caller_result =
            execute_verified_drop_path(&callee, &[0], &mut callee_slots, &plans, &mut runtime)
                .expect("el caller destruye el valor retornado bajo su propia titularidad");

        assert_eq!(caller_result.exit, DropPathExit::Return);
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
        assert_eq!(runtime.order, vec![11, 22]);
        assert!(callee_slots[&LocalId(1)].is_none());
    }

    #[test]
    fn verified_drop_path_hands_own_call_argument_to_callee_and_callee_drops_it() {
        use crate::ownership_cfg::{
            OwnershipBlock, OwnershipCfg, OwnershipEvent, OwnershipInstruction,
            OwnershipTerminator, PlacePath,
        };
        use crate::verified_ir::{
            FrontendAccess, FrontendCallable, FrontendExpression, FrontendExpressionKind,
            ParamMode, Type, ValueId,
        };

        let layouts = vec![
            opaque("probe.Token", "vega_probe_Token_drop"),
            FrontendTypeLayout {
                name: "Pair".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Struct {
                    fields: vec![
                        field(
                            "left",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                        field(
                            "right",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                    ],
                },
            },
        ];
        let verified = verify_type_layouts(&layouts).expect("layouts verificados");
        let root = LayoutType::Named {
            name: "Pair".into(),
            args: vec![],
        };
        let plan = DropGluePlan::build(&verified, root.clone())
            .unwrap()
            .unwrap();
        let plans = BTreeMap::from([(root, plan)]);
        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![OwnershipBlock {
                id: 0,
                instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Move {
                    place: PlacePath::root(LocalId(1)),
                })],
                terminator: OwnershipTerminator::Return(Some(ValueId(2))),
            }],
        };
        let mut function = drop_path_function(Type::Resource("Pair".into()), cfg);
        function.return_type = Type::Resource("Pair".into());
        function.expressions.extend([
            FrontendExpression {
                id: ValueId(1),
                ty: Type::Resource("Pair".into()),
                access: FrontendAccess::Own,
                kind: FrontendExpressionKind::Local(LocalId(1)),
            },
            FrontendExpression {
                id: ValueId(2),
                ty: Type::Resource("Pair".into()),
                access: FrontendAccess::Own,
                kind: FrontendExpressionKind::Call {
                    callee: FrontendCallable::Named("consume".into()),
                    arguments: vec![ValueId(1)],
                    argument_modes: vec![ParamMode::Own],
                    expected_argument_types: vec![Type::Resource("Pair".into())],
                    receiver_mode: None,
                },
            },
        ]);

        let mut caller_slots = BTreeMap::from([(
            LocalId(1),
            Some(pair_value(
                Some(DropValue::External(11)),
                Some(DropValue::External(22)),
            )),
        )]);
        let mut runtime = counting_runtime();
        let call =
            execute_verified_drop_path(&function, &[0], &mut caller_slots, &plans, &mut runtime)
                .expect("la llamada debe identificar el parámetro own de destino");

        assert_eq!(call.transfers.len(), 1);
        assert_eq!(
            call.transfers[0].destination,
            Some(DropPathDestination::CallArgument {
                call: ValueId(2),
                index: 0,
            })
        );
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 0);
        assert!(caller_slots[&LocalId(1)].is_none());

        let callee_cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![OwnershipBlock {
                id: 0,
                instructions: vec![OwnershipInstruction::Event(OwnershipEvent::Drop {
                    place: PlacePath::root(LocalId(1)),
                    ty: Type::Resource("Pair".into()),
                })],
                terminator: OwnershipTerminator::Return(None),
            }],
        };
        let callee = drop_path_function(Type::Resource("Pair".into()), callee_cfg);
        let transfer = call.transfers.into_iter().next().unwrap();
        let mut callee_slots = BTreeMap::from([(LocalId(1), Some(transfer.value))]);
        let result =
            execute_verified_drop_path(&callee, &[0], &mut callee_slots, &plans, &mut runtime)
                .expect("la función receptora debe destruir el argumento own una sola vez");

        assert_eq!(result.exit, DropPathExit::Return);
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
        assert_eq!(runtime.order, vec![11, 22]);
        assert!(callee_slots[&LocalId(1)].is_none());
    }

    #[test]
    fn verified_drop_path_rejects_an_edge_not_present_in_the_cfg() {
        use crate::ownership_cfg::{OwnershipBlock, OwnershipCfg, OwnershipTerminator};
        use crate::verified_ir::Type;

        let cfg = OwnershipCfg {
            entry: 0,
            blocks: vec![
                OwnershipBlock {
                    id: 0,
                    instructions: Vec::new(),
                    terminator: OwnershipTerminator::Jump(1),
                },
                OwnershipBlock {
                    id: 1,
                    instructions: vec![crate::ownership_cfg::OwnershipInstruction::Event(
                        crate::ownership_cfg::OwnershipEvent::Drop {
                            place: crate::ownership_cfg::PlacePath::root(LocalId(1)),
                            ty: Type::Resource("Pair".into()),
                        },
                    )],
                    terminator: OwnershipTerminator::Return(None),
                },
            ],
        };
        let function = drop_path_function(Type::Resource("Pair".into()), cfg);
        let error = execute_verified_drop_path(
            &function,
            &[0, 0, 1],
            &mut BTreeMap::new(),
            &BTreeMap::new(),
            &mut counting_runtime(),
        )
        .expect_err("el harness no debe inventar una arista");
        assert!(error.contains("arista"));
    }

    #[test]
    fn nested_struct_and_active_enum_variant_drop_each_owner_once_in_declaration_order() {
        let verified = verify_type_layouts(&layouts_fixture()).expect("layouts válidos");
        let root = LayoutType::Named {
            name: "Envelope".into(),
            args: vec![],
        };
        let plan = DropGluePlan::build(&verified, root)
            .expect("plan")
            .expect("enum propietario");
        let mut runtime = CountingRuntime {
            external_drops: Arc::new(AtomicUsize::new(0)),
            strings_dropped: Arc::new(AtomicUsize::new(0)),
            released_lists: Arc::new(AtomicUsize::new(0)),
            order: Vec::new(),
        };
        let value = DropValue::Enum {
            variant: "Data".into(),
            fields: vec![
                Some(Box::new(struct_value(vec![
                    ("token", DropValue::External(11)),
                    ("text", DropValue::String("owned".into())),
                ]))),
                Some(Box::new(DropValue::External(22))),
            ],
        };
        execute_drop_glue(&plan, value, &mut runtime).expect("drop recursivo");
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
        assert_eq!(runtime.strings_dropped.load(Ordering::SeqCst), 1);
        assert_eq!(runtime.order, vec![11, 22]);
    }

    #[test]
    fn enum_drop_touches_only_the_active_variant_and_moved_fields_are_skipped() {
        let verified = verify_type_layouts(&layouts_fixture()).expect("layouts válidos");
        let root = LayoutType::Named {
            name: "Envelope".into(),
            args: vec![],
        };
        let plan = DropGluePlan::build(&verified, root).unwrap().unwrap();
        let mut runtime = CountingRuntime {
            external_drops: Arc::new(AtomicUsize::new(0)),
            strings_dropped: Arc::new(AtomicUsize::new(0)),
            released_lists: Arc::new(AtomicUsize::new(0)),
            order: Vec::new(),
        };
        execute_drop_glue(
            &plan,
            DropValue::Enum {
                variant: "Failed".into(),
                fields: vec![Some(Box::new(DropValue::External(99)))],
            },
            &mut runtime,
        )
        .unwrap();
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 1);
        assert_eq!(runtime.order, vec![99]);

        let mut moved_runtime = CountingRuntime {
            external_drops: Arc::new(AtomicUsize::new(0)),
            strings_dropped: Arc::new(AtomicUsize::new(0)),
            released_lists: Arc::new(AtomicUsize::new(0)),
            order: Vec::new(),
        };
        execute_drop_glue(
            &plan,
            DropValue::Enum {
                variant: "Data".into(),
                fields: vec![
                    Some(Box::new(DropValue::Struct(BTreeMap::from([
                        ("token".into(), None),
                        ("text".into(), None),
                    ])))),
                    None,
                ],
            },
            &mut moved_runtime,
        )
        .unwrap();
        assert_eq!(moved_runtime.external_drops.load(Ordering::SeqCst), 0);
        assert_eq!(moved_runtime.strings_dropped.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn generic_layouts_are_instantiated_and_list_indirection_allows_recursive_nodes() {
        let layouts = vec![FrontendTypeLayout {
            name: "Node".into(),
            generic_params: vec![LayoutGenericParameter {
                name: "T".into(),
                bounds: vec![],
            }],
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Struct {
                fields: vec![
                    field("value", LayoutType::Parameter("T".into())),
                    field(
                        "children",
                        LayoutType::Named {
                            name: "List".into(),
                            args: vec![LayoutType::Named {
                                name: "Node".into(),
                                args: vec![LayoutType::Parameter("T".into())],
                            }],
                        },
                    ),
                ],
            },
        }];
        let verified = verify_type_layouts(&layouts).expect("List corta recursión inline");
        let root = LayoutType::Named {
            name: "Node".into(),
            args: vec![LayoutType::String],
        };
        let plan = DropGluePlan::build(&verified, root).unwrap().unwrap();
        assert!(plan
            .functions
            .keys()
            .any(|ty| matches!(ty, LayoutType::Named { name, .. } if name == "List")));
    }

    #[test]
    fn by_value_recursion_is_rejected_but_heap_indirection_is_accepted() {
        let recursive = vec![FrontendTypeLayout {
            name: "Cycle".into(),
            generic_params: Vec::new(),
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Struct {
                fields: vec![field(
                    "next",
                    LayoutType::Named {
                        name: "Cycle".into(),
                        args: vec![],
                    },
                )],
            },
        }];
        let errors = verify_type_layouts(&recursive).expect_err("recursión inline infinita");
        assert!(errors
            .iter()
            .any(|error| error.contains("recursión por valor")));

        let indirect = vec![FrontendTypeLayout {
            name: "Link".into(),
            generic_params: Vec::new(),
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Struct {
                fields: vec![field(
                    "children",
                    LayoutType::Named {
                        name: "List".into(),
                        args: vec![LayoutType::Named {
                            name: "Link".into(),
                            args: vec![],
                        }],
                    },
                )],
            },
        }];
        verify_type_layouts(&indirect).expect("List es indirección de heap");
    }

    #[test]
    fn x86_64_sysv_layouts_compute_padding_offsets_enum_payloads_and_builtin_containers() {
        let layouts = vec![
            opaque("probe.Token", "vega_probe_Token_drop"),
            FrontendTypeLayout {
                name: "Aligned".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Struct {
                    fields: vec![
                        field("flag", LayoutType::Bool),
                        field("count", LayoutType::I64),
                        field("text", LayoutType::String),
                        field(
                            "token",
                            LayoutType::Named {
                                name: "probe.Token".into(),
                                args: vec![],
                            },
                        ),
                    ],
                },
            },
            FrontendTypeLayout {
                name: "Payload".into(),
                generic_params: Vec::new(),
                derives_copy: false,
                kind: FrontendTypeLayoutKind::Enum {
                    variants: vec![
                        LayoutVariant {
                            name: "Empty".into(),
                            fields: vec![],
                        },
                        LayoutVariant {
                            name: "Text".into(),
                            fields: vec![field("text", LayoutType::String)],
                        },
                        LayoutVariant {
                            name: "Pair".into(),
                            fields: vec![
                                field("id", LayoutType::I64),
                                field(
                                    "token",
                                    LayoutType::Named {
                                        name: "probe.Token".into(),
                                        args: vec![],
                                    },
                                ),
                            ],
                        },
                    ],
                },
            },
        ];
        let verified = verify_type_layouts(&layouts).unwrap();
        let target = TargetDataLayout::x86_64_sysv();

        let aligned = compute_type_layout(
            &verified,
            &LayoutType::Named {
                name: "Aligned".into(),
                args: vec![],
            },
            &target,
        )
        .unwrap();
        assert_eq!((aligned.size, aligned.align), (48, 8));
        let ComputedLayoutKind::Struct { fields } = aligned.kind else {
            panic!("Aligned debe materializarse como struct");
        };
        assert_eq!(
            fields
                .iter()
                .map(|field| (field.name.as_str(), field.offset))
                .collect::<Vec<_>>(),
            vec![("flag", 0), ("count", 8), ("text", 16), ("token", 40)],
        );

        let payload = compute_type_layout(
            &verified,
            &LayoutType::Named {
                name: "Payload".into(),
                args: vec![],
            },
            &target,
        )
        .unwrap();
        assert_eq!((payload.size, payload.align), (32, 8));
        let ComputedLayoutKind::Enum {
            tag_offset,
            payload_offset,
            variants,
        } = payload.kind
        else {
            panic!("Payload debe materializarse como enum");
        };
        assert_eq!(tag_offset, 0);
        assert_eq!(payload_offset, Some(8));
        let pair = variants
            .iter()
            .find(|variant| variant.name == "Pair")
            .unwrap();
        assert_eq!(
            pair.fields
                .iter()
                .map(|field| (field.name.as_str(), field.offset))
                .collect::<Vec<_>>(),
            vec![("id", 0), ("token", 8)],
        );

        for (ty, expected_size, expected_align) in [
            (LayoutType::String, 24, 8),
            (
                LayoutType::Named {
                    name: "Option".into(),
                    args: vec![LayoutType::String],
                },
                32,
                8,
            ),
            (
                LayoutType::Named {
                    name: "Result".into(),
                    args: vec![LayoutType::I64, LayoutType::String],
                },
                32,
                8,
            ),
            (
                LayoutType::Named {
                    name: "List".into(),
                    args: vec![LayoutType::String],
                },
                32,
                8,
            ),
            (
                LayoutType::Named {
                    name: "Map".into(),
                    args: vec![LayoutType::String, LayoutType::I64],
                },
                48,
                8,
            ),
            (
                LayoutType::Named {
                    name: "probe.Token".into(),
                    args: vec![],
                },
                8,
                8,
            ),
        ] {
            let computed = compute_type_layout(&verified, &ty, &target).unwrap();
            assert_eq!(
                (computed.size, computed.align),
                (expected_size, expected_align),
                "{ty:?}"
            );
        }
    }

    #[test]
    fn aarch64_linux_lp64_profile_computes_verified_storage_layouts() {
        let verified =
            verify_type_layouts(&layouts_fixture()).expect("layouts de prueba verificables");
        let target = TargetDataLayout::aarch64_linux_aapcs64();
        target.verify().expect("perfil AAPCS64 válido");

        assert_eq!(
            (
                target.pointer_size,
                target.pointer_align,
                target.usize_size,
                target.usize_align,
                target.bool_size,
                target.bool_align,
                target.enum_tag_size,
                target.enum_tag_align,
                target.file_descriptor_size,
                target.file_descriptor_align,
            ),
            (8, 8, 8, 8, 1, 1, 4, 4, 4, 4),
        );

        let envelope = compute_type_layout(
            &verified,
            &LayoutType::Named {
                name: "Envelope".into(),
                args: Vec::new(),
            },
            &target,
        )
        .expect("layout AArch64 de Envelope");
        assert_eq!((envelope.size, envelope.align), (48, 8));

        let string = compute_type_layout(&verified, &LayoutType::String, &target)
            .expect("layout AArch64 de String");
        assert_eq!((string.size, string.align), (24, 8));

        let list = compute_type_layout(
            &verified,
            &LayoutType::Named {
                name: "List".into(),
                args: vec![LayoutType::String],
            },
            &target,
        )
        .expect("layout AArch64 de List[String]");
        assert_eq!((list.size, list.align), (32, 8));
    }

    #[test]
    fn generic_layout_drop_glue_specializes_from_a_concrete_type_argument() {
        let layouts = vec![FrontendTypeLayout {
            name: "Holder".into(),
            generic_params: vec![LayoutGenericParameter {
                name: "T".into(),
                bounds: Vec::new(),
            }],
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Struct {
                fields: vec![field("value", LayoutType::Parameter("T".into()))],
            },
        }];
        let verified = verify_type_layouts(&layouts).expect("plantilla genérica verificable");
        let concrete = LayoutType::Named {
            name: "Holder".into(),
            args: vec![LayoutType::String],
        };

        let physical = compute_type_layout(&verified, &concrete, &TargetDataLayout::x86_64_sysv())
            .expect("layout de Holder[String]");
        assert_eq!((physical.size, physical.align), (24, 8));

        let plan = DropGluePlan::build(&verified, concrete.clone())
            .expect("plan genérico especializado")
            .expect("Holder[String] contiene un recurso");
        assert_eq!(plan.root, concrete);
        assert!(plan.functions.contains_key(&LayoutType::String));
        assert!(plan.functions.values().any(|body| matches!(
            body,
            DropGlueBody::Struct { fields }
                if fields.len() == 1 && fields[0].ty == LayoutType::String
        )));
        assert!(!plan
            .functions
            .keys()
            .any(|ty| matches!(ty, LayoutType::Parameter(_))));
    }

    #[test]
    fn generated_c_drop_glue_executes_real_destructors_exactly_once() {
        use std::process::Command;

        if Command::new("cc").arg("--version").output().is_err() {
            return;
        }

        let verified = verify_type_layouts(&layouts_fixture()).expect("layouts verificados");
        let root = LayoutType::Named {
            name: "Envelope".into(),
            args: vec![],
        };
        let plan = DropGluePlan::build(&verified, root).unwrap().unwrap();
        let mut c = emit_c_drop_glue_probe(&verified, &plan).expect("emisión C del Drop glue");
        c.push_str(
            r#"
#include <stdio.h>

static int external_drop_count;
static int string_drop_count;
static int drop_order[8];

void vega_probe_Token_drop(void *raw) {
    int *handle = (int *)raw;
    drop_order[external_drop_count++] = *handle;
}

void vega_drop_string(vdl_String *value) {
    if (value->heap) {
        string_drop_count++;
        free((void *)value->ptr);
        value->heap = 0;
    }
}

int main(void) {
    int first = 11;
    int second = 22;
    int third = 33;
    int fourth = 44;

    _Static_assert(sizeof(vdl_String) == 24, "String ABI size mismatch");
    _Static_assert(sizeof(vdl_Inner) == 32, "Inner ABI size mismatch");
    _Static_assert(offsetof(vdl_Inner, f_text) == 8, "Inner field offset mismatch");
    _Static_assert(offsetof(vdl_Envelope, as) == 8, "enum payload offset mismatch");
    _Static_assert(sizeof(vdl_Envelope) == 48, "Envelope ABI size mismatch");

    vdl_Envelope full = {0};
    full.tag = VDL_ENVELOPE_TAG_DATA;
    full.as.Data.f0.f_token.ptr = &first;
    char *owned_text = (char *)malloc(6);
    if (owned_text == NULL) return 10;
    memcpy(owned_text, "owned", 6);
    full.as.Data.f0.f_text.ptr = owned_text;
    full.as.Data.f0.f_text.len = 5;
    full.as.Data.f0.f_text.heap = 1;
    full.as.Data.f1.ptr = &second;
    vdl_drop_Envelope(&full);
    /* A duplicate invocation must not call either nested destructor twice. */
    vdl_drop_Envelope(&full);

    /* The first field, including both of its owners, was moved out. */
    vdl_Envelope partial = {0};
    partial.tag = VDL_ENVELOPE_TAG_DATA;
    partial.as.Data.f0.f_token.ptr = NULL;
    partial.as.Data.f0.f_text.ptr = NULL;
    partial.as.Data.f1.ptr = &third;
    vdl_drop_Envelope(&partial);
    vdl_drop_Envelope(&partial);

    /* Only the payload of Failed is active; Data and Empty are not visited. */
    vdl_Envelope failed = {0};
    failed.tag = VDL_ENVELOPE_TAG_FAILED;
    failed.as.Failed.f0.ptr = &fourth;
    vdl_drop_Envelope(&failed);
    vdl_drop_Envelope(&failed);

    vdl_Envelope empty = {0};
    empty.tag = VDL_ENVELOPE_TAG_EMPTY;
    vdl_drop_Envelope(&empty);

    printf("%d %d %d %d %d %d\n",
        external_drop_count, string_drop_count,
        drop_order[0], drop_order[1], drop_order[2], drop_order[3]);
    return 0;
}
"#,
        );

        let directory =
            std::env::temp_dir().join(format!("vega_drop_glue_c_probe_{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let source = directory.join("probe.c");
        let executable = directory.join("probe");
        std::fs::write(&source, c).unwrap();
        let compiled = Command::new("cc")
            .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-o"])
            .arg(&executable)
            .arg(&source)
            .output()
            .unwrap();
        assert!(
            compiled.status.success(),
            "C Drop probe did not compile:\n{}",
            String::from_utf8_lossy(&compiled.stderr)
        );
        let run = Command::new(&executable).output().unwrap();
        assert!(
            run.status.success(),
            "C Drop probe failed:\n{}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&run.stdout),
            "4 1 11 22 33 44\n",
            "cada dueño debe destruirse una vez; campos movidos no se destruyen"
        );
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn unresolved_generic_layout_is_never_assigned_a_guessed_size() {
        let layouts = vec![FrontendTypeLayout {
            name: "Box".into(),
            generic_params: vec![LayoutGenericParameter {
                name: "T".into(),
                bounds: vec![],
            }],
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Struct {
                fields: vec![field("value", LayoutType::Parameter("T".into()))],
            },
        }];
        let verified = verify_type_layouts(&layouts).unwrap();
        let unresolved = LayoutType::Named {
            name: "Box".into(),
            args: vec![LayoutType::Parameter("T".into())],
        };
        assert!(
            compute_type_layout(&verified, &unresolved, &TargetDataLayout::x86_64_sysv(),)
                .unwrap_err()
                .contains("especializar")
        );
        let concrete = LayoutType::Named {
            name: "Box".into(),
            args: vec![LayoutType::String],
        };
        let computed =
            compute_type_layout(&verified, &concrete, &TargetDataLayout::x86_64_sysv()).unwrap();
        assert_eq!((computed.size, computed.align), (24, 8));
    }

    #[test]
    fn future_drop_remains_explicitly_deferred_until_async_state_machine_lowering() {
        let verified = verify_type_layouts(&[]).unwrap();
        let future = LayoutType::Named {
            name: "Future".into(),
            args: vec![LayoutType::Named {
                name: "Result".into(),
                args: vec![
                    LayoutType::I64,
                    LayoutType::Named {
                        name: "Error".into(),
                        args: vec![],
                    },
                ],
            }],
        };

        assert!(layout_contains_deferred_async(&verified, &future));
        assert!(
            compute_type_layout(&verified, &future, &TargetDataLayout::x86_64_sysv(),)
                .unwrap_err()
                .contains("state machine async")
        );

        let plan = DropGluePlan::build(&verified, future).unwrap().unwrap();
        assert!(!plan.is_fully_executable());
        assert!(matches!(
            plan.functions.get(&plan.root),
            Some(DropGlueBody::DeferredAsyncFuture { .. })
        ));

        let mut runtime = CountingRuntime {
            external_drops: Arc::new(AtomicUsize::new(0)),
            strings_dropped: Arc::new(AtomicUsize::new(0)),
            released_lists: Arc::new(AtomicUsize::new(0)),
            order: Vec::new(),
        };
        let error = execute_drop_glue(&plan, DropValue::Future { handle: 7 }, &mut runtime)
            .expect_err("no se debe simular Drop de un future sin state machine");
        assert!(error.contains("falta el lowering de state machine async"));
        assert!(emit_c_drop_glue_probe(&verified, &plan).is_err());
    }

    #[test]
    fn rust_native_opaque_drop_is_preserved_without_inventing_a_c_layout() {
        let native = FrontendTypeLayout {
            name: "rust_math.Counter".into(),
            generic_params: Vec::new(),
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Opaque {
                destructor: DestructorContract::RustNative {
                    type_path: "rust_math::Counter".into(),
                },
            },
        };
        let wrapper = FrontendTypeLayout {
            name: "CounterBox".into(),
            generic_params: Vec::new(),
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Struct {
                fields: vec![field(
                    "counter",
                    LayoutType::Named {
                        name: "rust_math.Counter".into(),
                        args: vec![],
                    },
                )],
            },
        };
        let verified = verify_type_layouts(&[native, wrapper]).unwrap();
        let root = LayoutType::Named {
            name: "CounterBox".into(),
            args: vec![],
        };
        assert!(layout_contains_rust_native_abi(&verified, &root));
        assert!(
            compute_type_layout(&verified, &root, &TargetDataLayout::x86_64_sysv(),)
                .unwrap_err()
                .contains("Rust nativo")
        );

        let plan = DropGluePlan::build(&verified, root).unwrap().unwrap();
        assert!(plan.functions.values().any(|body| matches!(
            body,
            DropGlueBody::External(DestructorContract::RustNative { type_path })
                if type_path == "rust_math::Counter"
        )));
        assert!(emit_c_drop_glue_probe(&verified, &plan).is_err());
    }

    #[test]
    fn copy_layout_with_owner_and_unknown_or_missing_types_are_rejected() {
        let invalid_copy = vec![FrontendTypeLayout {
            name: "BadCopy".into(),
            generic_params: Vec::new(),
            derives_copy: true,
            kind: FrontendTypeLayoutKind::Struct {
                fields: vec![field("text", LayoutType::String)],
            },
        }];
        assert!(verify_type_layouts(&invalid_copy).is_err());

        let unknown_field = vec![FrontendTypeLayout {
            name: "Broken".into(),
            generic_params: Vec::new(),
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Struct {
                fields: vec![field(
                    "value",
                    LayoutType::Named {
                        name: "NotDeclared".into(),
                        args: vec![],
                    },
                )],
            },
        }];
        assert!(verify_type_layouts(&unknown_field).is_err());
    }

    #[test]
    fn builtin_error_drop_releases_its_owned_message_once() {
        let verified = verify_type_layouts(&[]).unwrap();
        let root = LayoutType::Named {
            name: "Error".into(),
            args: vec![],
        };
        let plan = DropGluePlan::build(&verified, root).unwrap().unwrap();
        let mut runtime = CountingRuntime {
            external_drops: Arc::new(AtomicUsize::new(0)),
            strings_dropped: Arc::new(AtomicUsize::new(0)),
            released_lists: Arc::new(AtomicUsize::new(0)),
            order: Vec::new(),
        };
        execute_drop_glue(&plan, DropValue::Error("owned error".into()), &mut runtime).unwrap();
        assert_eq!(runtime.strings_dropped.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn list_and_map_layouts_include_dynamic_element_identity_storage() {
        let verified = verify_type_layouts(&[]).unwrap();
        let target = TargetDataLayout::x86_64_sysv();

        let list = LayoutType::Named {
            name: "List".into(),
            args: vec![LayoutType::String],
        };
        let list_layout = compute_type_layout(&verified, &list, &target).unwrap();
        assert_eq!((list_layout.size, list_layout.align), (32, 8));

        let map = LayoutType::Named {
            name: "Map".into(),
            args: vec![LayoutType::I64, LayoutType::String],
        };
        let map_layout = compute_type_layout(&verified, &map, &target).unwrap();
        assert_eq!((map_layout.size, map_layout.align), (48, 8));
        let ComputedLayoutKind::Map {
            entry_fields,
            entry_size,
            entry_align,
        } = map_layout.kind
        else {
            panic!("Map debe conservar el layout independiente de sus entradas");
        };
        assert_eq!((entry_size, entry_align), (64, 8));
        assert_eq!(
            entry_fields
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            vec!["key", "value", "hash", "key_id", "value_id", "live"],
        );
        assert_eq!(entry_fields[3].offset, 40);
        assert_eq!(entry_fields[4].offset, 48);
    }

    #[test]
    fn list_and_result_drop_children_and_release_the_container_once() {
        let layouts = vec![opaque("probe.Token", "vega_probe_Token_drop")];
        let verified = verify_type_layouts(&layouts).unwrap();
        let root = LayoutType::Named {
            name: "Result".into(),
            args: vec![
                LayoutType::Named {
                    name: "List".into(),
                    args: vec![LayoutType::Named {
                        name: "probe.Token".into(),
                        args: vec![],
                    }],
                },
                LayoutType::String,
            ],
        };
        let plan = DropGluePlan::build(&verified, root).unwrap().unwrap();
        let mut runtime = CountingRuntime {
            external_drops: Arc::new(AtomicUsize::new(0)),
            strings_dropped: Arc::new(AtomicUsize::new(0)),
            released_lists: Arc::new(AtomicUsize::new(0)),
            order: Vec::new(),
        };
        execute_drop_glue(
            &plan,
            DropValue::Result(Ok(Box::new(DropValue::List(vec![
                DropValue::External(1),
                DropValue::External(2),
            ])))),
            &mut runtime,
        )
        .unwrap();
        assert_eq!(runtime.external_drops.load(Ordering::SeqCst), 2);
        assert_eq!(runtime.released_lists.load(Ordering::SeqCst), 2);
        assert_eq!(runtime.strings_dropped.load(Ordering::SeqCst), 0);
    }
}
