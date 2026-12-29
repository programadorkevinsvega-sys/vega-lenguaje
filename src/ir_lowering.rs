//! Lowering from the checked Vega AST and its existing semantic facts into
//! the AST-independent frontend portion of verified_ir::Module.

use std::collections::{HashMap, HashSet};

use crate::ast::{
    self, Expr, FnDecl, Item, Literal, Mode, Pattern, Program, Stmt, StmtKind, TypeRef,
};
use crate::checker::{OwnershipAccess, OwnershipFacts};
use crate::typeck::{Type as CheckedType, TypeFacts, VarKind};
use crate::verified_ir::{
    self, FrontendAccess, FrontendBinaryOp, FrontendCallable, FrontendExpression,
    FrontendExpressionKind, FrontendFunction, FrontendLocal, FrontendModule, FrontendParameter,
    FrontendPattern, FrontendStatement, FrontendStatementKind, LocalId, ParamMode, Type, ValueId,
    ValueOwnership,
};

fn register_statement_expr_pairs(
    original: &[Stmt],
    lowered: &[Stmt],
    origins: &mut HashMap<usize, usize>,
) {
    for (original, lowered) in original.iter().zip(lowered) {
        match (&original.kind, &lowered.kind) {
            (StmtKind::Let { value: a, .. }, StmtKind::Let { value: b, .. }) => {
                register_expr_pair(a, b, origins);
            }
            (
                StmtKind::Assign {
                    target: at,
                    value: av,
                },
                StmtKind::Assign {
                    target: bt,
                    value: bv,
                },
            ) => {
                register_expr_pair(at, bt, origins);
                register_expr_pair(av, bv, origins);
            }
            (StmtKind::Return(Some(a)), StmtKind::Return(Some(b)))
            | (StmtKind::Expr(a), StmtKind::Expr(b)) => register_expr_pair(a, b, origins),
            (
                StmtKind::If {
                    branches: ab,
                    else_body: ae,
                },
                StmtKind::If {
                    branches: bb,
                    else_body: be,
                },
            ) => {
                for ((ac, abody), (bc, bbody)) in ab.iter().zip(bb) {
                    register_expr_pair(ac, bc, origins);
                    register_statement_expr_pairs(abody, bbody, origins);
                }
                if let (Some(a), Some(b)) = (ae, be) {
                    register_statement_expr_pairs(a, b, origins);
                }
            }
            (StmtKind::While { cond: ac, body: ab }, StmtKind::While { cond: bc, body: bb }) => {
                register_expr_pair(ac, bc, origins);
                register_statement_expr_pairs(ab, bb, origins);
            }
            (
                StmtKind::For {
                    iter: ai, body: ab, ..
                },
                StmtKind::For {
                    iter: bi, body: bb, ..
                },
            ) => {
                register_expr_pair(ai, bi, origins);
                register_statement_expr_pairs(ab, bb, origins);
            }
            (
                StmtKind::Match {
                    scrutinee: ae,
                    arms: aa,
                },
                StmtKind::Match {
                    scrutinee: be,
                    arms: ba,
                },
            ) => {
                register_expr_pair(ae, be, origins);
                for (a, b) in aa.iter().zip(ba) {
                    register_statement_expr_pairs(&a.body, &b.body, origins);
                }
            }
            (StmtKind::Return(None), StmtKind::Return(None))
            | (StmtKind::Break, StmtKind::Break)
            | (StmtKind::Continue, StmtKind::Continue) => {}
            _ => {}
        }
    }
}

fn register_expr_pair(original: &Expr, lowered: &Expr, origins: &mut HashMap<usize, usize>) {
    origins.insert(
        lowered as *const Expr as usize,
        original as *const Expr as usize,
    );
    match (original, lowered) {
        (Expr::Unary { expr: a, .. }, Expr::Unary { expr: b, .. })
        | (Expr::Try(a), Expr::Try(b))
        | (Expr::Await(a), Expr::Await(b)) => register_expr_pair(a, b, origins),
        (
            Expr::Binary {
                lhs: al, rhs: ar, ..
            },
            Expr::Binary {
                lhs: bl, rhs: br, ..
            },
        ) => {
            register_expr_pair(al, bl, origins);
            register_expr_pair(ar, br, origins);
        }
        (
            Expr::Call {
                callee: ac,
                args: aa,
            },
            Expr::Call {
                callee: bc,
                args: ba,
            },
        ) => {
            register_expr_pair(ac, bc, origins);
            for (a, b) in aa.iter().zip(ba) {
                register_expr_pair(&a.value, &b.value, origins);
            }
        }
        (Expr::Field { obj: a, .. }, Expr::Field { obj: b, .. }) => {
            register_expr_pair(a, b, origins);
        }
        (Expr::Index { obj: ao, index: ai }, Expr::Index { obj: bo, index: bi }) => {
            register_expr_pair(ao, bo, origins);
            register_expr_pair(ai, bi, origins);
        }
        (Expr::Lambda { body: a, .. }, Expr::Lambda { body: b, .. }) => {
            register_expr_pair(a, b, origins);
        }
        (Expr::List(a), Expr::List(b)) => {
            for (a, b) in a.iter().zip(b) {
                register_expr_pair(a, b, origins);
            }
        }
        (Expr::Map(a), Expr::Map(b)) => {
            for ((ak, av), (bk, bv)) in a.iter().zip(b) {
                register_expr_pair(ak, bk, origins);
                register_expr_pair(av, bv, origins);
            }
        }
        (Expr::Lit(_) | Expr::Name(_), Expr::Lit(_) | Expr::Name(_)) => {}
        _ => {}
    }
}

pub fn lower(
    program: &Program,
    type_facts: &TypeFacts,
    ownership_facts: &OwnershipFacts,
) -> Result<verified_ir::Module, Vec<verified_ir::Diagnostic>> {
    let copy_types = collect_copy_types(program);
    let module_names = collect_module_names(program);
    let borrow_contracts = collect_borrow_contracts(program);
    let declarations = collect_declarations(program);
    let external_calls = collect_external_calls(program);
    let external_generics = collect_external_generics(program);
    let layouts = collect_type_layouts(program);
    let mut functions = Vec::new();
    let mut errors = Vec::new();

    for item in &program.items {
        match item {
            Item::Fn(function) if function.body.is_some() => {
                let lowerer = FunctionLowerer::new(
                    function,
                    function.name.clone(),
                    None,
                    type_facts,
                    ownership_facts,
                    &copy_types,
                    &module_names,
                );
                match lowerer.lower() {
                    Ok(function) => functions.push(function),
                    Err(mut diagnostics) => errors.append(&mut diagnostics),
                }
            }
            Item::Impl(implementation) => {
                let owner = implementation
                    .for_type
                    .as_ref()
                    .unwrap_or(&implementation.target);
                let label_head = owner.name.clone();
                for function in &implementation.fns {
                    if function.body.is_none() {
                        continue;
                    }
                    let label = implementation.method_identity(function);
                    let lowerer = FunctionLowerer::new(
                        function,
                        label,
                        Some(owner),
                        type_facts,
                        ownership_facts,
                        &copy_types,
                        &module_names,
                    );
                    match lowerer.lower() {
                        Ok(function) => functions.push(function),
                        Err(mut diagnostics) => errors.append(&mut diagnostics),
                    }
                }
                if let Some(trait_type) = &implementation.for_type {
                    if let Some(Item::Trait(trait_decl)) = program.items.iter().find(|item| {
                        matches!(item, Item::Trait(declaration) if declaration.name == implementation.target.name)
                    }) {
                        for method in &trait_decl.fns {
                            if method.body.is_none()
                                || implementation
                                    .fns
                                    .iter()
                                    .any(|implemented| implemented.name == method.name)
                            {
                                continue;
                            }
                            let trait_label = format!("{}.{}", label_head, method.name);
                            let lowerer = FunctionLowerer::new(
                                method,
                                trait_label,
                                Some(trait_type),
                                type_facts,
                                ownership_facts,
                                &copy_types,
                                &module_names,
                            );
                            match lowerer.lower() {
                                Ok(function) => functions.push(function),
                                Err(mut diagnostics) => errors.append(&mut diagnostics),
                            }
                        }
                    }
                }
            }
            // Trait declarations are templates. Their bodies are specialized
            // through concrete impls by the existing frontend/codegen; they
            // do not become standalone runtime functions in this IR version.
            Item::Import(_)
            | Item::Struct(_)
            | Item::Enum(_)
            | Item::Trait(_)
            | Item::Extern(_) => {}
            Item::Fn(_) => {}
        }
    }

    if !errors.is_empty() {
        errors.sort_by(|left, right| {
            (&left.function, &left.message).cmp(&(&right.function, &right.message))
        });
        errors.dedup();
        return Err(errors);
    }

    // Las plantillas genéricas no llegan a CFG ni a los backends. Primero
    // resolvemos cada llamada comprobada a una instancia concreta y luego
    // construimos ownership CFG para las funciones ya monomorfizadas.
    let specialization_output = crate::monomorphize::specialize_functions_with_metadata(functions)
        .map_err(|messages| {
            messages
                .into_iter()
                .map(|message| verified_ir::Diagnostic {
                    function: "<monomorphization>".into(),
                    block: None,
                    instruction: None,
                    message,
                })
                .collect::<Vec<_>>()
        })?;
    functions = specialization_output.functions;

    let from_conversions = collect_from_conversions(type_facts, &functions)?;

    for index in 0..functions.len() {
        match crate::ownership_cfg::lower_function_with_conversions(
            &functions[index],
            &functions,
            &borrow_contracts,
            &from_conversions,
        ) {
            Ok(cfg) => functions[index].ownership_cfg = cfg,
            Err(messages) => {
                errors.extend(messages.into_iter().map(|message| verified_ir::Diagnostic {
                    function: functions[index].name.clone(),
                    block: None,
                    instruction: None,
                    message,
                }));
            }
        }
    }
    if !errors.is_empty() {
        errors.sort_by(|left, right| {
            (&left.function, &left.message).cmp(&(&right.function, &right.message))
        });
        errors.dedup();
        return Err(errors);
    }

    let mut frontend = FrontendModule {
        functions,
        declarations,
        layouts,
        borrow_contracts,
        external_calls,
        external_generics,
        from_conversions,
        monomorphized_instances: Vec::new(),
    };
    let target = crate::drop_glue::TargetDataLayout::x86_64_sysv();
    // Resource SSA is the source for target-specific layout/Drop planning.
    // Do not let Drop planning consume the frontend snapshot: the Resource
    // module carries the layouts and concrete functions it needs itself.
    let mut resource_ssa = crate::resource_ir::lower_and_verify(&frontend).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| verified_ir::Diagnostic {
                function: error.function,
                block: None,
                instruction: None,
                message: format!("Resource SSA: {}", error.message),
            })
            .collect::<Vec<_>>()
    })?;
    let drop_plans = crate::drop_glue::build_resource_module_drop_plans(&resource_ssa, &target)
        .map_err(|messages| {
            messages
                .into_iter()
                .map(|message| verified_ir::Diagnostic {
                    function: "<Drop/layout>".into(),
                    block: None,
                    instruction: None,
                    message,
                })
                .collect::<Vec<_>>()
        })?;
    frontend.monomorphized_instances = crate::monomorphize::build_runtime_instances(
        &specialization_output.instances,
        &frontend,
        &drop_plans,
        &target,
    )
    .map_err(|messages| {
        messages
            .into_iter()
            .map(|message| verified_ir::Diagnostic {
                function: "<monomorphization>".into(),
                block: None,
                instruction: None,
                message,
            })
            .collect::<Vec<_>>()
    })?;
    resource_ssa.metadata.monomorphized_instances = frontend.monomorphized_instances.clone();
    crate::resource_ir::verify(&resource_ssa).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| verified_ir::Diagnostic {
                function: error.function,
                block: None,
                instruction: None,
                message: format!("Resource SSA tras especialización: {}", error.message),
            })
            .collect::<Vec<_>>()
    })?;

    let mut module = verified_ir::Module {
        functions: Vec::new(),
        frontend: Some(frontend),
        resource_ssa: Some(resource_ssa),
        resource_low_level: None,
    };
    let resource_ssa = module.resource_ssa.as_ref().expect("Resource SSA adjunta");
    module.resource_low_level = Some(crate::resource_ir::lower_to_low_level(resource_ssa));
    Ok(module)
}

fn collect_declarations(program: &Program) -> Vec<verified_ir::FrontendDeclaration> {
    program
        .items
        .iter()
        .filter_map(|item| {
            use verified_ir::{FrontendAbi, FrontendDeclaration, FrontendDeclarationKind as Kind};
            let (kind, name, abi) = match item {
                Item::Fn(_) => return None,
                Item::Import(path) => (Kind::Import, path.join("."), None),
                Item::Struct(declaration) => (Kind::Struct, declaration.name.clone(), None),
                Item::Enum(declaration) => (Kind::Enum, declaration.name.clone(), None),
                Item::Trait(declaration) => (Kind::Trait, declaration.name.clone(), None),
                Item::Impl(declaration) => (
                    Kind::Impl,
                    if let Some(for_type) = &declaration.for_type {
                        format!(
                            "{} for {}",
                            declaration.target.identity_key(),
                            for_type.identity_key()
                        )
                    } else {
                        declaration.target.identity_key()
                    },
                    None,
                ),
                Item::Extern(declaration) => (
                    Kind::Extern,
                    declaration.module.clone(),
                    Some(match declaration.abi {
                        crate::ast::ExternAbi::C => FrontendAbi::C,
                        crate::ast::ExternAbi::Rust => FrontendAbi::Rust,
                    }),
                ),
            };
            Some(FrontendDeclaration { kind, name, abi })
        })
        .collect()
}

fn collect_external_calls(program: &Program) -> Vec<String> {
    let mut names = std::collections::BTreeSet::new();
    for item in &program.items {
        let Item::Extern(external) = item else {
            continue;
        };
        for function in &external.functions {
            let receiver = function
                .params
                .iter()
                .find(|parameter| parameter.name == "self")
                .and_then(|parameter| parameter.ty.as_ref());
            let name = match receiver {
                Some(receiver) => format!("{}::{}", receiver.name, function.name),
                None => format!("{}::{}", external.module, function.name),
            };
            names.insert(name);
        }
    }
    names.into_iter().collect()
}

fn collect_external_generics(program: &Program) -> Vec<verified_ir::FrontendExternalGeneric> {
    fn pattern_type(ty: &TypeRef, generic_params: &[String]) -> verified_ir::Type {
        use verified_ir::{Type, ValueOwnership};
        if generic_params.iter().any(|parameter| parameter == &ty.name) && ty.args.is_empty() {
            return Type::Unknown(ty.name.clone());
        }
        if ty.name == "str" {
            return Type::Ref {
                kind: verified_ir::BorrowKind::Shared,
                pointee: Box::new(Type::String),
            };
        }
        let args = ty
            .args
            .iter()
            .map(|argument| pattern_type(argument, generic_params))
            .collect::<Vec<_>>();
        match (ty.name.as_str(), args.as_slice()) {
            ("Unit", []) => Type::Unit,
            ("Bool", []) => Type::Bool,
            ("Int" | "Int64", []) => Type::I64,
            ("Float" | "Float64", []) => Type::F64,
            ("String", []) => Type::String,
            ("Error", []) => Type::Resource("Error".into()),
            _ => Type::Vega {
                head: ty.name.clone(),
                args,
                ownership: ValueOwnership::Owned,
            },
        }
    }
    let mut output = Vec::new();
    for item in &program.items {
        let Item::Extern(external) = item else {
            continue;
        };
        if external.abi != crate::ast::ExternAbi::C {
            continue;
        }
        for function in &external.functions {
            if function.generics.is_empty()
                || function
                    .params
                    .iter()
                    .any(|parameter| parameter.name == "self")
            {
                continue;
            }
            let generic_params = function
                .generics
                .iter()
                .map(|parameter| parameter.name.clone())
                .collect::<Vec<_>>();
            let parameter_types = function
                .params
                .iter()
                .filter_map(|parameter| parameter.ty.as_ref())
                .map(|ty| pattern_type(ty, &generic_params))
                .collect();
            let return_type = function
                .ret
                .as_ref()
                .map(|ty| pattern_type(ty, &generic_params))
                .unwrap_or(verified_ir::Type::Unit);
            output.push(verified_ir::FrontendExternalGeneric {
                name: format!("{}::{}", external.module, function.name),
                generic_params,
                parameter_types,
                return_type,
            });
        }
    }
    output.sort_by(|left, right| left.name.cmp(&right.name));
    output
}

fn checked_conversion_type(ty: &CheckedType) -> Type {
    match ty {
        CheckedType::Con(name, args) => {
            let args = args.iter().map(checked_conversion_type).collect::<Vec<_>>();
            match (name.as_str(), args.as_slice()) {
                ("Unit", []) => Type::Unit,
                ("Bool", []) => Type::Bool,
                ("Int" | "Int64", []) => Type::I64,
                ("Float" | "Float64", []) => Type::F64,
                ("String", []) => Type::String,
                ("Error", []) => Type::Resource("Error".into()),
                _ => Type::Vega {
                    head: name.clone(),
                    args,
                    ownership: ValueOwnership::Owned,
                },
            }
        }
        CheckedType::Fn(params, result) => Type::Function {
            params: params.iter().map(checked_conversion_type).collect(),
            result: Box::new(checked_conversion_type(result)),
        },
        CheckedType::Never => Type::Unit,
        CheckedType::Var(index) => Type::Unknown(format!("tipo sin resolver {index}")),
        CheckedType::Dyn => Type::Unknown("dyn".into()),
    }
}

fn collect_from_conversions(
    facts: &TypeFacts,
    functions: &[FrontendFunction],
) -> Result<Vec<verified_ir::FrontendFromConversion>, Vec<verified_ir::Diagnostic>> {
    let mut conversions = Vec::new();
    let mut diagnostics = Vec::new();
    for ((source_type, destination_type), function_name) in &facts.from_conversions {
        let Some(function) = functions
            .iter()
            .find(|function| &function.name == function_name)
        else {
            diagnostics.push(verified_ir::Diagnostic {
                function: function_name.clone(),
                block: None,
                instruction: None,
                message: "typeck resolvió From a una función que no llegó a la IR".into(),
            });
            continue;
        };
        let Some(parameter) = function.params.first() else {
            diagnostics.push(verified_ir::Diagnostic {
                function: function_name.clone(),
                block: None,
                instruction: None,
                message: "From verificado no tiene parámetro fuente".into(),
            });
            continue;
        };
        let Some(source) = function
            .locals
            .get(parameter.local.0 as usize)
            .filter(|local| local.id == parameter.local)
            .map(|local| local.ty.clone())
        else {
            diagnostics.push(verified_ir::Diagnostic {
                function: function_name.clone(),
                block: None,
                instruction: None,
                message: "From verificado referencia un parámetro inexistente".into(),
            });
            continue;
        };
        let destination = function.return_type.clone();
        if function.params.len() != 1
            || source != checked_conversion_type(source_type)
            || destination != checked_conversion_type(destination_type)
            || !source.is_resource()
            || !destination.is_resource()
        {
            diagnostics.push(verified_ir::Diagnostic {
                function: function_name.clone(),
                block: None,
                instruction: None,
                message: format!(
                    "firma From {:?} -> {:?} no coincide con {:?} -> {:?}",
                    source, destination, source_type, destination_type
                ),
            });
            continue;
        }
        conversions.push(verified_ir::FrontendFromConversion {
            source,
            destination,
            function: function_name.clone(),
            parameter_mode: parameter.mode,
        });
    }
    if diagnostics.is_empty() {
        conversions.sort_by(|left, right| {
            (&left.source, &left.destination, &left.function).cmp(&(
                &right.source,
                &right.destination,
                &right.function,
            ))
        });
        Ok(conversions)
    } else {
        Err(diagnostics)
    }
}

fn collect_type_layouts(program: &Program) -> Vec<verified_ir::FrontendTypeLayout> {
    use verified_ir::{
        DestructorContract, FrontendTypeLayout, FrontendTypeLayoutKind, LayoutField,
        LayoutGenericParameter, LayoutType, LayoutVariant,
    };

    fn lower_type(ty: &TypeRef, parameters: &HashSet<String>) -> LayoutType {
        if ty.args.is_empty() && parameters.contains(&ty.name) {
            return LayoutType::Parameter(ty.name.clone());
        }
        match (ty.name.as_str(), ty.args.len()) {
            ("Unit", 0) => LayoutType::Unit,
            ("Bool", 0) => LayoutType::Bool,
            ("Int8", 0) => LayoutType::I8,
            ("Int16", 0) => LayoutType::I16,
            ("Int32", 0) => LayoutType::I32,
            ("Int" | "Int64", 0) => LayoutType::I64,
            ("UInt8", 0) => LayoutType::U8,
            ("UInt16", 0) => LayoutType::U16,
            ("UInt32", 0) => LayoutType::U32,
            ("UInt" | "UInt64", 0) => LayoutType::U64,
            ("Float32", 0) => LayoutType::F32,
            ("Float" | "Float64", 0) => LayoutType::F64,
            ("Char", 0) => LayoutType::Char,
            ("String", 0) => LayoutType::String,
            ("str" | "Slice", _) => LayoutType::View,
            _ => LayoutType::Named {
                name: ty.name.clone(),
                args: ty
                    .args
                    .iter()
                    .map(|argument| lower_type(argument, parameters))
                    .collect(),
            },
        }
    }

    fn generic_parameters(parameters: &[ast::GenericParam]) -> Vec<LayoutGenericParameter> {
        parameters
            .iter()
            .map(|parameter| LayoutGenericParameter {
                name: parameter.name.clone(),
                bounds: parameter
                    .bounds
                    .iter()
                    .map(|bound| bound.name.clone())
                    .collect(),
            })
            .collect()
    }

    let mut layouts = Vec::new();

    // Builtin network Request is injected by typeck for import net and the
    // C backend already represents it as four owned lg_str fields. Preserve
    // the same verified layout unless the source explicitly defines Request.
    let declares_request = program
        .items
        .iter()
        .any(|item| matches!(item, Item::Struct(declaration) if declaration.name == "Request"));
    if !declares_request {
        layouts.push(FrontendTypeLayout {
            name: "Request".to_string(),
            generic_params: Vec::new(),
            derives_copy: false,
            kind: FrontendTypeLayoutKind::Struct {
                fields: ["method", "path", "body", "headers"]
                    .into_iter()
                    .map(|name| LayoutField {
                        name: name.to_string(),
                        ty: LayoutType::String,
                    })
                    .collect(),
            },
        });
    }

    for item in &program.items {
        match item {
            Item::Struct(declaration) => {
                let parameters = generic_parameters(&declaration.generics);
                let parameter_names = parameters
                    .iter()
                    .map(|parameter| parameter.name.clone())
                    .collect::<HashSet<_>>();
                layouts.push(FrontendTypeLayout {
                    name: declaration.name.clone(),
                    generic_params: parameters,
                    derives_copy: derives_copy(&declaration.attrs),
                    kind: FrontendTypeLayoutKind::Struct {
                        fields: declaration
                            .fields
                            .iter()
                            .map(|field| LayoutField {
                                name: field.name.clone(),
                                ty: lower_type(&field.ty, &parameter_names),
                            })
                            .collect(),
                    },
                });
            }
            Item::Enum(declaration) => {
                let parameters = generic_parameters(&declaration.generics);
                let parameter_names = parameters
                    .iter()
                    .map(|parameter| parameter.name.clone())
                    .collect::<HashSet<_>>();
                layouts.push(FrontendTypeLayout {
                    name: declaration.name.clone(),
                    generic_params: parameters,
                    derives_copy: derives_copy(&declaration.attrs),
                    kind: FrontendTypeLayoutKind::Enum {
                        variants: declaration
                            .variants
                            .iter()
                            .map(|variant| LayoutVariant {
                                name: variant.name.clone(),
                                fields: variant
                                    .fields
                                    .iter()
                                    .enumerate()
                                    .map(|(index, field)| LayoutField {
                                        name: field
                                            .name
                                            .clone()
                                            .unwrap_or_else(|| format!("f{index}")),
                                        ty: lower_type(&field.ty, &parameter_names),
                                    })
                                    .collect(),
                            })
                            .collect(),
                    },
                });
            }
            Item::Extern(external) => {
                for declaration in &external.types {
                    let name = format!("{}.{}", external.module, declaration.name);
                    let kind =
                        if external.abi == ast::ExternAbi::Rust || declaration.fields.is_empty() {
                            // Rust ABI layouts belong to rustc even when the source
                            // contract documents fields; never reinterpret them as C.
                            let destructor = match external.abi {
                                ast::ExternAbi::C => DestructorContract::C {
                                    symbol: crate::ffi_manifest::ffi_drop_symbol(&format!(
                                        "{}.{}",
                                        external.module, declaration.name,
                                    )),
                                },
                                ast::ExternAbi::Rust => DestructorContract::RustNative {
                                    type_path: format!(
                                        "{}::{}",
                                        external.module.replace('.', "::"),
                                        declaration.name
                                    ),
                                },
                            };
                            FrontendTypeLayoutKind::Opaque { destructor }
                        } else {
                            FrontendTypeLayoutKind::Struct {
                                fields: declaration
                                    .fields
                                    .iter()
                                    .map(|field| LayoutField {
                                        name: field.name.clone(),
                                        ty: lower_type(&field.ty, &HashSet::new()),
                                    })
                                    .collect(),
                            }
                        };
                    layouts.push(FrontendTypeLayout {
                        name,
                        generic_params: Vec::new(),
                        derives_copy: false,
                        kind,
                    });
                }
            }
            _ => {}
        }
    }
    layouts.sort_by(|left, right| left.name.cmp(&right.name));
    layouts
}

fn collect_borrow_contracts(program: &Program) -> Vec<verified_ir::FrontendBorrowContract> {
    let mut contracts = Vec::new();
    for item in &program.items {
        let Item::Extern(external) = item else {
            continue;
        };
        for function in &external.functions {
            let Some(return_origin) = function.from.as_ref() else {
                continue;
            };
            let params: Vec<String> = function
                .params
                .iter()
                .map(|parameter| parameter.name.clone())
                .collect();
            if let Some(receiver) = function
                .params
                .iter()
                .find(|parameter| parameter.name == "self")
            {
                if let Some(receiver_ty) = receiver.ty.as_ref() {
                    let base = receiver_ty.name.clone();
                    for callee in [
                        format!("{base}.{}", function.name),
                        format!("{}.{}.{}", external.module, base, function.name),
                    ] {
                        contracts.push(verified_ir::FrontendBorrowContract {
                            callee,
                            params: params.clone(),
                            return_origin: return_origin.clone(),
                        });
                    }
                }
            } else {
                for callee in [
                    format!("{}::{}", external.module, function.name),
                    format!("{}.{}", external.module, function.name),
                ] {
                    contracts.push(verified_ir::FrontendBorrowContract {
                        callee,
                        params: params.clone(),
                        return_origin: return_origin.clone(),
                    });
                }
            }
        }
    }
    contracts.sort_by(|left, right| left.callee.cmp(&right.callee));
    contracts.dedup_by(|left, right| left.callee == right.callee);
    contracts
}

fn collect_module_names(program: &Program) -> HashSet<String> {
    let mut modules = HashSet::new();
    for item in &program.items {
        match item {
            Item::Import(path) => {
                if let Some(module) = path.first() {
                    modules.insert(module.clone());
                }
            }
            Item::Extern(external) => {
                modules.insert(external.module.clone());
            }
            _ => {}
        }
    }
    modules
}

fn collect_copy_types(program: &Program) -> HashSet<String> {
    let mut names: HashSet<String> = [
        "Unit", "Bool", "Int", "Int8", "Int16", "Int32", "Int64", "UInt", "UInt8", "UInt16",
        "UInt32", "UInt64", "Float", "Float32", "Float64", "Char",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    for item in &program.items {
        match item {
            Item::Struct(declaration) if derives_copy(&declaration.attrs) => {
                names.insert(declaration.name.clone());
            }
            Item::Enum(declaration) if derives_copy(&declaration.attrs) => {
                names.insert(declaration.name.clone());
            }
            _ => {}
        }
    }
    names
}

fn derives_copy(attrs: &[ast::Attr]) -> bool {
    attrs.iter().any(|attribute| {
        attribute.name == "derive" && attribute.args.iter().any(|trait_name| trait_name == "Copy")
    })
}

fn param_mode(mode: Mode) -> ParamMode {
    match mode {
        Mode::Read => ParamMode::Read,
        Mode::Mut => ParamMode::Mut,
        Mode::Own => ParamMode::Own,
    }
}

fn param_mode_from_access(access: OwnershipAccess) -> ParamMode {
    match access {
        OwnershipAccess::Read => ParamMode::Read,
        OwnershipAccess::Mut => ParamMode::Mut,
        OwnershipAccess::Own => ParamMode::Own,
    }
}

fn frontend_access(access: OwnershipAccess) -> FrontendAccess {
    match access {
        OwnershipAccess::Read => FrontendAccess::Read,
        OwnershipAccess::Mut => FrontendAccess::Mut,
        OwnershipAccess::Own => FrontendAccess::Own,
    }
}

fn is_upper(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_uppercase)
}

struct FunctionLowerer<'a> {
    source: &'a FnDecl,
    label: String,
    owner_type: Option<&'a TypeRef>,
    type_facts: &'a TypeFacts,
    ownership_facts: &'a OwnershipFacts,
    copy_types: &'a HashSet<String>,
    module_names: HashSet<String>,
    copy_generics: HashSet<String>,
    scopes: Vec<HashMap<String, LocalId>>,
    locals: Vec<FrontendLocal>,
    params: Vec<FrontendParameter>,
    expressions: Vec<FrontendExpression>,
    temporary_values: Vec<(ValueId, LocalId)>,
    /// Clone -> nodo equivalente del AST original, para consultar los hechos
    /// efímeros de typeck/ownership sin perder su identidad.
    expression_origins: HashMap<usize, usize>,
    loop_depth: usize,
    errors: Vec<verified_ir::Diagnostic>,
}

impl<'a> FunctionLowerer<'a> {
    fn new(
        source: &'a FnDecl,
        label: String,
        owner_type: Option<&'a TypeRef>,
        type_facts: &'a TypeFacts,
        ownership_facts: &'a OwnershipFacts,
        copy_types: &'a HashSet<String>,
        module_names: &HashSet<String>,
    ) -> Self {
        let mut copy_generics = HashSet::new();
        for generic in &source.generics {
            if generic.bounds.iter().any(|bound| bound.name == "Copy") {
                copy_generics.insert(generic.name.clone());
            }
        }
        Self {
            source,
            label,
            owner_type,
            type_facts,
            ownership_facts,
            copy_types,
            module_names: module_names.clone(),
            copy_generics,
            scopes: vec![HashMap::new()],
            locals: Vec::new(),
            params: Vec::new(),
            expressions: Vec::new(),
            temporary_values: Vec::new(),
            expression_origins: HashMap::new(),
            loop_depth: 0,
            errors: Vec::new(),
        }
    }

    fn lower(mut self) -> Result<FrontendFunction, Vec<verified_ir::Diagnostic>> {
        let source_body = self.source.body.clone().unwrap_or_default();
        if let Some(original_body) = self.source.body.as_deref() {
            register_statement_expr_pairs(
                original_body,
                &source_body,
                &mut self.expression_origins,
            );
        }
        let mut return_type = self
            .source
            .ret
            .as_ref()
            .map(|ty| self.type_ref(ty))
            .unwrap_or(Type::Unit);
        if let Some(kind) = self.type_facts.return_kinds.get(&self.label).copied() {
            return_type = Self::with_ownership_kind(return_type, kind);
        }
        let return_origin = self.source.from.clone();

        for parameter in &self.source.params {
            let ty = match &parameter.ty {
                Some(ty) => self.type_ref(ty),
                None if parameter.name == "self" => self
                    .owner_type
                    .map(|ty| self.type_ref(ty))
                    .unwrap_or_else(|| Type::Unknown("Self".into())),
                None => Type::Unknown(format!("parámetro {}", parameter.name)),
            };
            let ty = self.binding_type(&parameter.name, ty);
            let mode = param_mode(parameter.mode);
            let local = self.add_local(
                &parameter.name,
                ty,
                parameter.mode != Mode::Read,
                Some(mode),
            );
            self.params.push(FrontendParameter { local, mode });
        }

        let body = self.lower_statements_with_tail(&source_body, false, return_type != Type::Unit);
        if !self.errors.is_empty() {
            return Err(self.errors);
        }

        if !self.ownership_facts.checked_functions.contains(&self.label) {
            return Err(vec![self.diagnostic(
                "el frontend no entregó un hecho de verificación de ownership para esta función",
            )]);
        }

        Ok(FrontendFunction {
            name: self.label,
            params: self.params,
            generic_params: self
                .source
                .generics
                .iter()
                .map(|generic| generic.name.clone())
                .collect(),
            generic_bounds: self
                .source
                .generics
                .iter()
                .map(|generic| {
                    (
                        generic.name.clone(),
                        generic
                            .bounds
                            .iter()
                            .map(|bound| bound.name.clone())
                            .collect(),
                    )
                })
                .collect(),
            attributes: self
                .source
                .attrs
                .iter()
                .map(|attribute| (attribute.name.clone(), attribute.args.clone()))
                .collect(),
            is_async: self.source.is_async,
            return_type,
            return_origin,
            locals: self.locals,
            expressions: self.expressions,
            temporary_values: self.temporary_values,
            body,
            ownership_cfg: crate::ownership_cfg::OwnershipCfg::default(),
            ownership_checked: true,
        })
    }

    fn diagnostic(&self, message: impl Into<String>) -> verified_ir::Diagnostic {
        verified_ir::Diagnostic {
            function: self.label.clone(),
            block: None,
            instruction: None,
            message: message.into(),
        }
    }

    fn add_local(
        &mut self,
        name: &str,
        ty: Type,
        mutable: bool,
        parameter: Option<ParamMode>,
    ) -> LocalId {
        let id = LocalId(self.locals.len() as u32);
        self.locals.push(FrontendLocal {
            id,
            name: name.to_string(),
            ty,
            mutable,
            parameter,
        });
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), id);
        }
        id
    }

    fn lookup_local(&self, name: &str) -> Option<LocalId> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    fn type_ref(&self, ty: &TypeRef) -> Type {
        if ty.name == "str" {
            return Type::Ref {
                kind: verified_ir::BorrowKind::Shared,
                pointee: Box::new(Type::String),
            };
        }
        if ty.name == "Slice" {
            let args = ty.args.iter().map(|arg| self.type_ref(arg)).collect();
            return Type::Vega {
                head: "Slice".into(),
                args,
                ownership: ValueOwnership::View,
            };
        }
        let args = ty
            .args
            .iter()
            .map(|arg| self.type_ref(arg))
            .collect::<Vec<_>>();
        self.named_type(&ty.name, args)
    }

    fn checked_type(&self, ty: &CheckedType) -> Type {
        match ty {
            CheckedType::Con(name, args) => {
                let args = args
                    .iter()
                    .map(|arg| self.checked_type(arg))
                    .collect::<Vec<_>>();
                if name == "str" {
                    Type::Ref {
                        kind: verified_ir::BorrowKind::Shared,
                        pointee: Box::new(Type::String),
                    }
                } else if name == "Slice" {
                    Type::Vega {
                        head: name.clone(),
                        args,
                        ownership: ValueOwnership::View,
                    }
                } else {
                    self.named_type(name, args)
                }
            }
            CheckedType::Fn(params, result) => Type::Function {
                params: params
                    .iter()
                    .map(|param| self.checked_type(param))
                    .collect(),
                result: Box::new(self.checked_type(result)),
            },
            CheckedType::Never => Type::Unit,
            CheckedType::Var(index) => Type::Unknown(format!("tipo sin resolver {index}")),
            CheckedType::Dyn => Type::Unknown("dyn".into()),
        }
    }

    fn named_type(&self, name: &str, args: Vec<Type>) -> Type {
        match name {
            "Unit" => Type::Unit,
            "Bool" => Type::Bool,
            "Int" | "Int64" => Type::I64,
            "Float" | "Float64" => Type::F64,
            "String" => Type::String,
            _ => {
                let ownership = if self.copy_types.contains(name)
                    || self.copy_generics.contains(name)
                    || ((name == "Option" || name == "Result") && args.iter().all(Type::is_copy))
                {
                    ValueOwnership::Copy
                } else {
                    ValueOwnership::Owned
                };
                Type::Vega {
                    head: name.to_string(),
                    args,
                    ownership,
                }
            }
        }
    }

    fn expression_type(&self, expression: &Expr) -> Option<Type> {
        let key = self.fact_key(expression);
        self.type_facts.expression_types.get(&key).map(|ty| {
            let checked = self.checked_type(ty);
            match self.type_facts.expression_kinds.get(&key).copied() {
                Some(kind) => Self::with_ownership_kind(checked, kind),
                None => checked,
            }
        })
    }

    fn binding_type(&self, name: &str, fallback: Type) -> Type {
        let key = (self.label.clone(), name.to_string());
        let ty = self
            .type_facts
            .variable_types
            .get(&key)
            .map(|ty| self.checked_type(ty))
            .unwrap_or(fallback);
        match self.type_facts.kinds.get(&key).copied() {
            Some(kind) => Self::with_ownership_kind(ty, kind),
            None => ty,
        }
    }

    fn with_ownership_kind(ty: Type, kind: VarKind) -> Type {
        match ty {
            Type::Vega { head, args, .. } => Type::Vega {
                head,
                args,
                ownership: match kind {
                    VarKind::Copy => ValueOwnership::Copy,
                    VarKind::Owned => ValueOwnership::Owned,
                    VarKind::Unknown => ValueOwnership::Unknown,
                },
            },
            other => other,
        }
    }

    fn checked_argument_type(&self, ty: &CheckedType, mode: ParamMode, kind: VarKind) -> Type {
        let checked = match ty {
            CheckedType::Dyn if mode == ParamMode::Read => Type::AnyRead,
            _ => self.checked_type(ty),
        };
        Self::with_ownership_kind(checked, kind)
    }

    fn access_for(
        &self,
        expression: &Expr,
        override_access: Option<OwnershipAccess>,
    ) -> Result<FrontendAccess, verified_ir::Diagnostic> {
        if let Some(access) = override_access {
            return Ok(frontend_access(access));
        }
        let key = self.fact_key(expression);
        match self.ownership_facts.expression_accesses.get(&key).copied() {
            Some(OwnershipAccess::Own)
                if self
                    .expression_type(expression)
                    .is_some_and(|ty| ty.is_copy()) =>
            {
                // Ctx::Move del checker describe el contexto sintáctico. Un
                // valor Copy se lee/copia realmente y no transfiere ownership.
                Ok(FrontendAccess::Read)
            }
            Some(access) => Ok(frontend_access(access)),
            None if matches!(expression, Expr::Lit(_)) => Ok(FrontendAccess::Read),
            None => Err(self.diagnostic(format!(
                "ownership no produjo un modo de acceso para la expresión {:?}",
                expression
            ))),
        }
    }

    fn lower_statements(&mut self, statements: &[Stmt], scoped: bool) -> Vec<FrontendStatement> {
        self.lower_statements_with_tail(statements, scoped, false)
    }

    fn lower_statements_with_tail(
        &mut self,
        statements: &[Stmt],
        scoped: bool,
        implicit_return: bool,
    ) -> Vec<FrontendStatement> {
        if scoped {
            self.push_scope();
        }
        let mut lowered = Vec::new();
        for (index, statement) in statements.iter().enumerate() {
            let is_tail = implicit_return && index + 1 == statements.len();
            if let Some(statement) = self.lower_statement(statement, is_tail) {
                lowered.push(statement);
            }
        }
        if scoped {
            self.pop_scope();
        }
        lowered
    }

    fn lower_statement(
        &mut self,
        statement: &Stmt,
        implicit_return: bool,
    ) -> Option<FrontendStatement> {
        let kind = match &statement.kind {
            StmtKind::Let {
                name,
                mutable,
                ty,
                value,
            } => {
                let value_id = self.lower_expression(value, None)?;
                let value_type = self.expression_ir(value_id)?.ty.clone();
                let local_type = self.binding_type(
                    name,
                    ty.as_ref()
                        .map(|annotation| self.type_ref(annotation))
                        .unwrap_or(value_type),
                );
                let local = self.add_local(name, local_type, *mutable, None);
                FrontendStatementKind::Declare {
                    local,
                    value: value_id,
                }
            }
            StmtKind::Assign { target, value } => {
                let value_id = self.lower_expression(value, None)?;
                match target {
                    Expr::Name(name) => match self.lookup_local(name) {
                        Some(local) => FrontendStatementKind::AssignLocal {
                            local,
                            value: value_id,
                        },
                        None => {
                            let value_type = self.expression_ir(value_id)?.ty.clone();
                            let local = self.add_local(name, value_type, false, None);
                            FrontendStatementKind::Declare {
                                local,
                                value: value_id,
                            }
                        }
                    },
                    _ => {
                        let target_id =
                            self.lower_expression(target, Some(OwnershipAccess::Mut))?;
                        FrontendStatementKind::AssignPlace {
                            target: target_id,
                            value: value_id,
                        }
                    }
                }
            }
            StmtKind::Return(value) => FrontendStatementKind::Return(match value {
                Some(expression) => Some(self.lower_expression(expression, None)?),
                None => None,
            }),
            StmtKind::If {
                branches,
                else_body,
            } => {
                let mut lowered_branches = Vec::new();
                for (condition, body) in branches {
                    let condition = self.lower_expression(condition, None)?;
                    let body = self.lower_statements_with_tail(body, true, implicit_return);
                    lowered_branches.push((condition, body));
                }
                let else_body = else_body
                    .as_ref()
                    .map(|body| self.lower_statements_with_tail(body, true, implicit_return));
                FrontendStatementKind::If {
                    branches: lowered_branches,
                    else_body,
                }
            }
            StmtKind::While { cond, body } => {
                let condition = self.lower_expression(cond, None)?;
                self.loop_depth += 1;
                let body = self.lower_statements(body, true);
                self.loop_depth -= 1;
                FrontendStatementKind::While { condition, body }
            }
            StmtKind::For {
                pattern,
                mutable,
                iter,
                body,
            } => {
                let iterable = self.lower_expression(iter, None)?;
                self.loop_depth += 1;
                self.push_scope();
                let pattern = self.lower_pattern(pattern);
                let body = self.lower_statements(body, false);
                self.pop_scope();
                self.loop_depth -= 1;
                FrontendStatementKind::For {
                    pattern,
                    mutable: *mutable,
                    iterable,
                    body,
                }
            }
            StmtKind::Match { scrutinee, arms } => {
                let scrutinee = self.lower_expression(scrutinee, None)?;
                let mut lowered_arms = Vec::new();
                for arm in arms {
                    self.push_scope();
                    let pattern = self.lower_pattern(&arm.pattern);
                    let body = self.lower_statements_with_tail(&arm.body, false, implicit_return);
                    self.pop_scope();
                    lowered_arms.push((pattern, body));
                }
                FrontendStatementKind::Match {
                    scrutinee,
                    arms: lowered_arms,
                }
            }
            StmtKind::Break => {
                if self.loop_depth == 0 {
                    self.errors
                        .push(self.diagnostic("break fuera de un bucle durante lowering"));
                }
                FrontendStatementKind::Break
            }
            StmtKind::Continue => {
                if self.loop_depth == 0 {
                    self.errors
                        .push(self.diagnostic("continue fuera de un bucle durante lowering"));
                }
                FrontendStatementKind::Continue
            }
            StmtKind::Expr(expression) => {
                let value = self.lower_expression(expression, None)?;
                if implicit_return {
                    FrontendStatementKind::Return(Some(value))
                } else {
                    FrontendStatementKind::Evaluate(value)
                }
            }
        };
        Some(FrontendStatement { kind })
    }

    fn lower_pattern(&mut self, pattern: &Pattern) -> FrontendPattern {
        match pattern {
            Pattern::Wildcard => FrontendPattern::Wildcard,
            Pattern::Lit(Literal::Bool(value)) => FrontendPattern::Bool(*value),
            Pattern::Lit(Literal::Int(value)) => FrontendPattern::I64(*value),
            Pattern::Lit(Literal::Float(value)) => FrontendPattern::F64Bits(value.to_bits()),
            Pattern::Lit(Literal::Str(value)) => FrontendPattern::String(value.clone()),
            Pattern::Bind(name) if is_upper(name) => FrontendPattern::Variant {
                name: name.clone(),
                args: Vec::new(),
            },
            Pattern::Bind(name) => {
                let ty = self.local_type_from_facts(name);
                let local = self.add_local(name, ty, false, None);
                FrontendPattern::Bind(local)
            }
            Pattern::Variant { name, args } => FrontendPattern::Variant {
                name: name.clone(),
                args: args.iter().map(|arg| self.lower_pattern(arg)).collect(),
            },
        }
    }

    fn local_type_from_facts(&self, name: &str) -> Type {
        let key = (self.label.clone(), name.to_string());
        if let Some(ty) = self.type_facts.variable_types.get(&key) {
            let checked = self.checked_type(ty);
            return match self.type_facts.kinds.get(&key).copied() {
                Some(kind) => Self::with_ownership_kind(checked, kind),
                None => checked,
            };
        }
        let Some(head) = self.type_facts.heads.get(&key) else {
            return Type::Unknown(format!("patrón {name}"));
        };
        if head == "?" {
            return Type::Unknown(format!("patrón {name}"));
        }
        match self.type_facts.kinds.get(&key).copied() {
            Some(VarKind::Copy) => Type::Vega {
                head: head.clone(),
                args: Vec::new(),
                ownership: ValueOwnership::Copy,
            },
            Some(VarKind::Owned) => Type::Vega {
                head: head.clone(),
                args: Vec::new(),
                ownership: ValueOwnership::Owned,
            },
            Some(VarKind::Unknown) | None => Type::Unknown(format!("patrón {name}")),
        }
    }

    fn expression_ir(&self, id: ValueId) -> Option<&FrontendExpression> {
        self.expressions.get(id.0 as usize)
    }

    fn lower_expression(
        &mut self,
        expression: &Expr,
        access_override: Option<OwnershipAccess>,
    ) -> Option<ValueId> {
        let ty = match self.expression_type(expression) {
            Some(ty) => ty,
            None => match expression {
                Expr::Name(name) => self
                    .lookup_local(name)
                    .and_then(|local| self.locals.get(local.0 as usize))
                    .map(|local| local.ty.clone())
                    .unwrap_or_else(|| Type::Unknown(format!("símbolo {name}"))),
                _ => {
                    self.errors.push(self.diagnostic(format!(
                        "typeck no produjo el tipo de la expresión {:?}",
                        expression
                    )));
                    return None;
                }
            },
        };
        let access = match self.access_for(expression, access_override) {
            Ok(access) => access,
            Err(error) => {
                self.errors.push(error);
                return None;
            }
        };
        let kind = match expression {
            Expr::Lit(Literal::Bool(value)) => FrontendExpressionKind::Bool(*value),
            Expr::Lit(Literal::Int(value)) => FrontendExpressionKind::I64(*value),
            Expr::Lit(Literal::Float(value)) => FrontendExpressionKind::F64Bits(value.to_bits()),
            Expr::Lit(Literal::Str(value)) => FrontendExpressionKind::String(value.clone()),
            Expr::Name(name) => match self.lookup_local(name) {
                Some(local) => FrontendExpressionKind::Local(local),
                None => FrontendExpressionKind::Symbol(name.clone()),
            },
            Expr::Unary { op, expr } => {
                let operand = self.lower_expression(expr, None)?;
                FrontendExpressionKind::Unary {
                    op: match op {
                        ast::UnOp::Neg => verified_ir::UnaryOp::Negate,
                        ast::UnOp::Not => verified_ir::UnaryOp::Not,
                    },
                    operand,
                }
            }
            Expr::Binary { op, lhs, rhs } => {
                let left = self.lower_expression(lhs, None)?;
                let right = self.lower_expression(rhs, None)?;
                FrontendExpressionKind::Binary {
                    op: match op {
                        ast::BinOp::Add => FrontendBinaryOp::Add,
                        ast::BinOp::Sub => FrontendBinaryOp::Sub,
                        ast::BinOp::Mul => FrontendBinaryOp::Mul,
                        ast::BinOp::Div => FrontendBinaryOp::Div,
                        ast::BinOp::Rem => FrontendBinaryOp::Rem,
                        ast::BinOp::Eq => FrontendBinaryOp::Eq,
                        ast::BinOp::Ne => FrontendBinaryOp::Ne,
                        ast::BinOp::Lt => FrontendBinaryOp::Lt,
                        ast::BinOp::Le => FrontendBinaryOp::Le,
                        ast::BinOp::Gt => FrontendBinaryOp::Gt,
                        ast::BinOp::Ge => FrontendBinaryOp::Ge,
                        ast::BinOp::And => FrontendBinaryOp::And,
                        ast::BinOp::Or => FrontendBinaryOp::Or,
                    },
                    left,
                    right,
                }
            }
            Expr::Call { callee, args } => {
                let (callable, receiver_mode) = match &**callee {
                    Expr::Name(name) => match self.lookup_local(name) {
                        Some(_) => (
                            FrontendCallable::Value(
                                self.lower_expression(callee, Some(OwnershipAccess::Read))?,
                            ),
                            None,
                        ),
                        None => (FrontendCallable::Named(name.clone()), None),
                    },
                    Expr::Field {
                        obj: namespace,
                        name,
                    } if matches!(&**namespace, Expr::Name(module) if self.module_names.contains(module) && self.lookup_local(module).is_none()) =>
                    {
                        let Expr::Name(module) = &**namespace else {
                            unreachable!("la guarda anterior exige un nombre de módulo");
                        };
                        (FrontendCallable::Named(format!("{module}::{name}")), None)
                    }
                    Expr::Field { obj, name } => {
                        let receiver = self.lower_expression(obj, None)?;
                        let mode = match self.mode_for_access(obj) {
                            Ok(mode) => mode,
                            Err(error) => {
                                self.errors.push(error);
                                return None;
                            }
                        };
                        (
                            FrontendCallable::Method {
                                receiver,
                                name: name.clone(),
                            },
                            Some(mode),
                        )
                    }
                    other => (
                        FrontendCallable::Value(self.lower_expression(other, None)?),
                        None,
                    ),
                };
                let mut arguments = Vec::new();
                let mut argument_modes = Vec::new();
                let mut expected_argument_types = Vec::new();
                for argument in args {
                    let value = self.lower_expression(&argument.value, None)?;
                    let mode = match self.mode_for_access(&argument.value) {
                        Ok(mode) => mode,
                        Err(error) => {
                            self.errors.push(error);
                            return None;
                        }
                    };
                    let argument_key = self.fact_key(&argument.value);
                    let expected = match (
                        self.type_facts.expected_argument_types.get(&argument_key),
                        self.type_facts.expected_argument_kinds.get(&argument_key),
                    ) {
                        (Some(ty), Some(kind)) => self.checked_argument_type(ty, mode, *kind),
                        _ => {
                            self.errors.push(self.diagnostic(
                                "typeck no conservó el tipo y la clasificación del argumento de llamada",
                            ));
                            return None;
                        }
                    };
                    arguments.push(value);
                    argument_modes.push(mode);
                    expected_argument_types.push(expected);
                }
                FrontendExpressionKind::Call {
                    callee: callable,
                    arguments,
                    argument_modes,
                    expected_argument_types,
                    receiver_mode,
                }
            }
            Expr::Field { obj, name } => {
                let base = self.lower_expression(obj, Some(OwnershipAccess::Read))?;
                FrontendExpressionKind::Field {
                    base,
                    name: name.clone(),
                }
            }
            Expr::Index { obj, index } => {
                let base = self.lower_expression(obj, Some(OwnershipAccess::Read))?;
                let index = self.lower_expression(index, None)?;
                FrontendExpressionKind::Index { base, index }
            }
            Expr::Try(inner) => FrontendExpressionKind::Try(self.lower_expression(inner, None)?),
            Expr::Await(inner) => {
                FrontendExpressionKind::Await(self.lower_expression(inner, None)?)
            }
            Expr::Lambda { params, body } => {
                self.push_scope();
                for parameter in params {
                    let ty = self.local_type_from_facts(parameter);
                    self.add_local(parameter, ty, false, None);
                }
                let body = self.lower_expression(body, None)?;
                self.pop_scope();
                FrontendExpressionKind::Lambda {
                    parameters: params.clone(),
                    body,
                }
            }
            Expr::List(items) => {
                let mut lowered = Vec::new();
                for item in items {
                    lowered.push(self.lower_expression(item, None)?);
                }
                FrontendExpressionKind::List(lowered)
            }
            Expr::Map(entries) => {
                let mut lowered = Vec::new();
                for (key, value) in entries {
                    lowered.push((
                        self.lower_expression(key, None)?,
                        self.lower_expression(value, None)?,
                    ));
                }
                FrontendExpressionKind::Map(lowered)
            }
        };
        let id = ValueId(self.expressions.len() as u32);
        let needs_temporary = ty.is_resource()
            && !matches!(
                &kind,
                FrontendExpressionKind::Local(_)
                    | FrontendExpressionKind::Field { .. }
                    | FrontendExpressionKind::Index { .. }
            );
        self.expressions.push(FrontendExpression {
            id,
            ty: ty.clone(),
            access,
            kind,
        });
        if needs_temporary {
            let local = LocalId(self.locals.len() as u32);
            self.locals.push(FrontendLocal {
                id: local,
                name: format!("$tmp_{}", id.0),
                ty,
                mutable: true,
                parameter: None,
            });
            self.temporary_values.push((id, local));
        }
        Some(id)
    }

    fn fact_key(&self, expression: &Expr) -> usize {
        let lowered_key = expression as *const Expr as usize;
        self.expression_origins
            .get(&lowered_key)
            .copied()
            .unwrap_or(lowered_key)
    }

    fn mode_for_access(&self, expression: &Expr) -> Result<ParamMode, verified_ir::Diagnostic> {
        let key = self.fact_key(expression);
        self.ownership_facts
            .expression_accesses
            .get(&key)
            .copied()
            .map(param_mode_from_access)
            .ok_or_else(|| {
                self.diagnostic(format!(
                    "la llamada no conserva el modo ownership del argumento {:?}",
                    expression
                ))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{checker, lexer::Lexer, parser::Parser};

    fn lower_and_verify_source(source: &str) -> Result<verified_ir::Module, Vec<String>> {
        let tokens = Lexer::new(source)
            .tokenize()
            .map_err(|error| vec![error.to_string()])?;
        let program = Parser::new(tokens)
            .parse_program()
            .map_err(|error| vec![error.to_string()])?;

        let (type_errors, type_facts) = crate::typeck::analyze(&program);
        if !type_errors.is_empty() {
            return Err(type_errors.iter().map(ToString::to_string).collect());
        }
        let (ownership_errors, ownership_facts) =
            checker::check_program_with_facts(&program, type_facts.clone());
        if !ownership_errors.is_empty() {
            return Err(ownership_errors
                .into_iter()
                .map(|error| error.msg)
                .collect());
        }

        let module = lower(&program, &type_facts, &ownership_facts).map_err(|errors| {
            errors
                .into_iter()
                .map(|error| error.message)
                .collect::<Vec<String>>()
        })?;
        verified_ir::verify(&module).map_err(|errors| {
            errors
                .into_iter()
                .map(|error| error.message)
                .collect::<Vec<String>>()
        })?;
        Ok(module)
    }

    fn verify_source(source: &str) -> Result<(), Vec<String>> {
        lower_and_verify_source(source).map(|_| ())
    }

    fn compile_and_run_verified_c(
        c_source: &str,
        name: &str,
    ) -> Result<(String, String, bool), String> {
        static NEXT_TEMP_ID: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);

        let directory = std::env::temp_dir().join(format!(
            "vega_{name}_{}_{}",
            std::process::id(),
            NEXT_TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).map_err(|error| error.to_string())?;
        let result = (|| {
            let source_path = directory.join("generated.c");
            let executable = directory.join("generated");
            std::fs::write(&source_path, c_source).map_err(|error| error.to_string())?;
            let compile = std::process::Command::new("cc")
                .args(["-std=gnu11", "-g", "-fsanitize=address,undefined", "-o"])
                .arg(&executable)
                .arg(&source_path)
                .output()
                .map_err(|error| format!("no se pudo ejecutar cc: {error}"))?;
            if !compile.status.success() {
                return Err(format!(
                    "cc falló al compilar C generado:\n{}",
                    String::from_utf8_lossy(&compile.stderr)
                ));
            }
            let run = std::process::Command::new(&executable)
                .env("ASAN_OPTIONS", "detect_leaks=1")
                .env("UBSAN_OPTIONS", "halt_on_error=1")
                .output()
                .map_err(|error| format!("no se pudo ejecutar C generado: {error}"))?;
            Ok((
                String::from_utf8_lossy(&run.stdout).into_owned(),
                String::from_utf8_lossy(&run.stderr).into_owned(),
                run.status.success(),
            ))
        })();
        let cleanup = std::fs::remove_dir_all(&directory)
            .map_err(|error| format!("no se pudo limpiar {}: {error}", directory.display()));
        match (result, cleanup) {
            (Ok(output), Ok(())) => Ok(output),
            (Err(error), Ok(())) => Err(error),
            (Ok(_), Err(error)) => Err(error),
            (Err(error), Err(cleanup_error)) => Err(format!("{error}; además, {cleanup_error}")),
        }
    }

    #[test]
    fn lowers_calls_and_implicit_scalar_returns() {
        let source = r#"
fn answer() -> Int:
    40 + 2

fn main():
    print(answer())
"#;
        verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
    }

    #[test]
    fn resource_ssa_preserves_scalar_local_assignments_across_loop_backedges() {
        let source = r#"
fn main():
    var i = 0
    while i < 2:
        i = i + 1
    print(i)
"#;
        let module = lower_and_verify_source(source)
            .unwrap_or_else(|errors| panic!("lowering escalar: {errors:#?}"));
        let frontend = module.frontend.as_ref().expect("frontend verificada");
        let resource = crate::resource_ir::lower_and_verify(frontend)
            .unwrap_or_else(|errors| panic!("Resource SSA: {errors:#?}"));
        let assignments = resource
            .functions
            .iter()
            .flat_map(|function| &function.blocks)
            .flat_map(|block| &block.instructions)
            .filter(|instruction| {
                matches!(
                    instruction,
                    crate::resource_ir::ResourceInstruction::AssignLocal { .. }
                )
            })
            .count();
        assert!(
            assignments >= 2,
            "Resource SSA debe conservar inicialización y actualización del local; obtuvo {assignments}"
        );
    }

    #[test]
    fn resource_ssa_models_map_accesses_and_mutations_explicitly() {
        let source = r#"
fn main():
    var values: Map[Int, Int] = {1: 2}
    values.insert(1, 3)
    present = values.contains_key(1)
    found = values.get(1)
    removed = values.remove(1)
    keys = values.keys()
    copied_values = values.values()
    length = values.len()
    empty = values.is_empty()
    values.clear()
    print(present)
"#;
        let module = lower_and_verify_source(source)
            .unwrap_or_else(|errors| panic!("lowering de Map: {errors:#?}"));
        let frontend = module.frontend.as_ref().expect("frontend verificada");
        let resource = crate::resource_ir::lower_and_verify(frontend)
            .unwrap_or_else(|errors| panic!("Resource SSA Map: {errors:#?}"));
        let function = &frontend.functions[0];
        let resource_function = resource
            .functions
            .iter()
            .find(|candidate| candidate.name == function.name)
            .expect("Resource SSA de main");
        let instructions = resource_function
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .collect::<Vec<_>>();
        let call_id = |method: &str| {
            function.expressions.iter().find_map(|expression| {
                matches!(
                    &expression.kind,
                    verified_ir::FrontendExpressionKind::Call {
                        callee: verified_ir::FrontendCallable::Method { name, .. },
                        ..
                    } if name == method
                )
                .then_some(expression.id)
            })
        };

        for (method, operation) in [
            (
                "contains_key",
                crate::resource_ir::MapReadOperation::ContainsKey,
            ),
            ("get", crate::resource_ir::MapReadOperation::Get),
            ("keys", crate::resource_ir::MapReadOperation::Keys),
            ("values", crate::resource_ir::MapReadOperation::Values),
            ("len", crate::resource_ir::MapReadOperation::Len),
            ("is_empty", crate::resource_ir::MapReadOperation::IsEmpty),
        ] {
            let call = call_id(method).unwrap_or_else(|| panic!("falta llamada {method}"));
            assert!(
                instructions.iter().any(|instruction| matches!(
                    instruction,
                    crate::resource_ir::ResourceInstruction::MapRead {
                        call: lowered_call,
                        operation: lowered_operation,
                        ..
                    } if *lowered_call == call && *lowered_operation == operation
                )),
                "Map Resource SSA no modela {method} como {operation:?}"
            );
        }
        for (method, operation) in [
            ("insert", crate::resource_ir::MapOperation::Insert),
            ("remove", crate::resource_ir::MapOperation::Remove),
            ("clear", crate::resource_ir::MapOperation::Clear),
        ] {
            let call = call_id(method).unwrap_or_else(|| panic!("falta llamada {method}"));
            assert!(
                instructions.iter().any(|instruction| matches!(
                    instruction,
                    crate::resource_ir::ResourceInstruction::MapMutate {
                        call: lowered_call,
                        operation: lowered_operation,
                        ..
                    } if *lowered_call == call && *lowered_operation == operation
                )),
                "Map Resource SSA no modela {method} como {operation:?}"
            );
        }
        assert!(
            instructions.iter().any(|instruction| matches!(
                instruction,
                crate::resource_ir::ResourceInstruction::MapInsert {
                    key_id,
                    value_id,
                    ..
                } if key_id.container == value_id.container
                    && key_id.ordinal == value_id.ordinal
                    && key_id.role == crate::resource_ir::ElementRole::MapKey
                    && value_id.role == crate::resource_ir::ElementRole::MapValue
                    && key_id != value_id
            )),
            "Map literal must keep distinct key and value element identities"
        );
        let insert_call = call_id("insert").expect("insert call");
        assert!(
            instructions.iter().any(|instruction| matches!(
                instruction,
                crate::resource_ir::ResourceInstruction::MapMutate {
                    call,
                    inserted_key_id: Some(key_id),
                    inserted_value_id: Some(value_id),
                    ..
                } if *call == insert_call
                    && key_id.ordinal == insert_call.0
                    && value_id.ordinal == insert_call.0
                    && key_id.role == crate::resource_ir::ElementRole::MapKey
                    && value_id.role == crate::resource_ir::ElementRole::MapValue
                    && key_id != value_id
            )),
            "Map insert must retain distinct key and value identities"
        );
    }

    #[test]
    fn resource_ssa_c_backend_emits_and_runs_map_operations() {
        let source = r#"
fn main():
    var values: Map[Int, Int] = {1: 10, 2: 20}
    values.insert(3, 30)
    values.insert(4, 40)
    values.insert(5, 50)
    values.insert(6, 60)
    values.insert(7, 70)
    values.insert(8, 80)
    values.insert(9, 90)
    values.insert(10, 100)
    values.insert(1, 11)
    found = values.get(1)
    removed = values.remove(2)
    keys = values.keys()
    copied_values = values.values()
    print(values.len())
    print(values.contains_key(2))
    print(found.is_some())
    print(found.unwrap())
    print(keys.len())
    print(copied_values.len())
    print(removed.is_some())
    print(removed.unwrap())
    values.clear()
    print(values.is_empty())
"#;
        let module = lower_and_verify_source(source)
            .unwrap_or_else(|errors| panic!("lowering de Map: {errors:#?}"));
        let frontend = module.frontend.as_ref().expect("frontend verificada");
        let plans = crate::drop_glue::build_module_drop_plans(
            frontend,
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .unwrap_or_else(|errors| panic!("Drop plans Map: {errors:#?}"));
        let generated = crate::codegen::generate_verified(&module, &plans)
            .unwrap_or_else(|errors| panic!("C desde Resource SSA Map: {errors:#?}"));
        let generated = format!(
            "#define LG_TEST_MEMORY_ACCOUNTING\n{generated}\n\
             static void __attribute__((destructor)) verify_map_runtime_accounting(void) {{\n\
                 if (lg_test_allocations != lg_test_frees || lg_test_dynamic_ids_created != lg_test_dynamic_ids_retired) {{\n\
                     fprintf(stderr, \"Map runtime accounting mismatch: allocations=%zu frees=%zu ids_created=%llu ids_retired=%llu\\n\", lg_test_allocations, lg_test_frees, (unsigned long long)lg_test_dynamic_ids_created, (unsigned long long)lg_test_dynamic_ids_retired);\n\
                     _Exit(2);\n\
                 }}\n\
             }}\n"
        );

        assert!(generated.contains("C generado directamente desde Resource SSA verificada"));
        let (stdout, stderr, success) = compile_and_run_verified_c(&generated, "map_resource_ssa")
            .unwrap_or_else(|error| panic!("C runtime Map: {error}"));
        assert!(success, "C generado falló:\n{stderr}");
        assert_eq!(stdout, "9\nfalse\ntrue\n11\n9\n9\ntrue\n20\ntrue\n");
    }

    #[test]
    fn resource_ssa_c_backend_runs_generic_enums_traits_and_option_string_under_sanitizers() {
        let source = include_str!("../ejemplos/genericos.lang");
        let module = lower_and_verify_source(source)
            .unwrap_or_else(|errors| panic!("lowering de genéricos: {errors:#?}"));
        let frontend = module.frontend.as_ref().expect("frontend verificada");
        let plans = crate::drop_glue::build_module_drop_plans(
            frontend,
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .unwrap_or_else(|errors| panic!("Drop plans de genéricos: {errors:#?}"));
        let generated = crate::codegen::generate_verified(&module, &plans)
            .unwrap_or_else(|errors| panic!("C desde Resource SSA genérico: {errors:#?}"));
        let (stdout, stderr, success) =
            compile_and_run_verified_c(&generated, "generic_enum_trait_option_string")
                .unwrap_or_else(|error| panic!("C/ASan genérico: {error}"));
        assert!(success, "ejemplo genérico falló:\n{stderr}");
        assert_eq!(
            stdout,
            "2,1\ny2x1\npersona anapersona ana\n5\n9\nprimero ab\n"
        );
        assert!(!stderr.contains("AddressSanitizer"), "{stderr}");
        assert!(!stderr.contains("runtime error:"), "{stderr}");
    }

    #[test]
    fn resource_ssa_c_backend_owns_string_map_keys_and_keys_results() {
        let source = r#"
fn main():
    var values: Map[String, Int] = {}
    values.insert("uno", 1)
    values.insert("dos", 2)
    values.insert("uno", 11)
    found = values.get("uno")
    removed = values.remove("dos")
    keys = values.keys()
    copied_values = values.values()
    print(values.len())
    print(values.contains_key("dos"))
    print(found.unwrap())
    print(keys.len())
    print(keys.contains("uno"))
    print(keys.contains("dos"))
    print(copied_values.len())
    print(copied_values.contains(11))
    print(removed.unwrap())
    values.clear()
    print(values.is_empty())
"#;
        let module = lower_and_verify_source(source)
            .unwrap_or_else(|errors| panic!("lowering de Map[String, Int]: {errors:#?}"));
        let frontend = module.frontend.as_ref().expect("frontend verificada");
        let plans = crate::drop_glue::build_module_drop_plans(
            frontend,
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .unwrap_or_else(|errors| panic!("Drop plans Map[String, Int]: {errors:#?}"));
        let generated = crate::codegen::generate_verified(&module, &plans)
            .unwrap_or_else(|errors| panic!("C desde Resource SSA Map[String, Int]: {errors:#?}"));
        let generated = format!(
            "#define LG_TEST_MEMORY_ACCOUNTING\n{generated}\n\
             static void __attribute__((destructor)) verify_string_map_runtime_accounting(void) {{\n\
                 if (lg_test_allocations != lg_test_frees || lg_test_dynamic_ids_created != lg_test_dynamic_ids_retired) {{\n\
                     fprintf(stderr, \"String Map accounting mismatch: allocations=%zu frees=%zu ids_created=%llu ids_retired=%llu\\n\", lg_test_allocations, lg_test_frees, (unsigned long long)lg_test_dynamic_ids_created, (unsigned long long)lg_test_dynamic_ids_retired);\n\
                     _Exit(2);\n\
                 }}\n\
             }}\n"
        );
        assert!(generated.contains("lg_Map_Str_Int_set"));
        let (stdout, stderr, success) =
            compile_and_run_verified_c(&generated, "map_string_keys_resource_ssa")
                .unwrap_or_else(|error| panic!("C runtime Map[String, Int]: {error}"));
        assert!(success, "C generado falló:\n{stderr}");
        assert_eq!(stdout, "1\nfalse\n11\n1\ntrue\nfalse\n1\ntrue\n2\ntrue\n");
    }

    #[test]
    fn resource_ssa_c_backend_owns_nested_and_specialized_map_values() {
        let source = r#"
fn relay[T](value: own T) -> T:
    return value

fn main():
    var values: Map[String, String] = {}
    values.insert("owned" + "", "first" + " value")
    values.insert("owned" + "", "updated" + " value")
    print(values.len())
    copied_values = values.values()
    print(copied_values.contains("updated" + " value"))
    found = values.get("owned")
    print(found.is_some())
    print(found.unwrap())
    removed = values.remove("owned")
    print(removed.is_some())
    print(removed.unwrap())
    values.insert("drop" + "", "on clear" + "")
    var transferred = relay(values)
    transferred.clear()

    var nested: Map[Int, List[Int]] = {}
    var first: List[Int] = []
    first.push(1)
    nested.insert(1, first)
    var second: List[Int] = []
    second.push(2)
    nested.insert(1, second)
    found_nested_list = nested.get(1)
    print(found_nested_list.is_some())
    found_nested_list_value = found_nested_list.unwrap()
    print(found_nested_list_value.len())
    print(found_nested_list_value.contains(2))
    var third: List[Int] = []
    third.push(3)
    nested.insert(2, third)
    removed_nested_list = nested.remove(2)
    print(removed_nested_list.is_some())
    removed_nested_list_value = removed_nested_list.unwrap()
    print(removed_nested_list_value.len())
    print(removed_nested_list_value.contains(3))
    nested.clear()

    var specialized: Map[String, List[Int]] = {}
    var fourth: List[Int] = []
    fourth.push(4)
    specialized.insert("list", fourth)
    var fifth: List[Int] = []
    fifth.push(5)
    specialized.insert("list", fifth)
    specialized_values = specialized.values()
    print(specialized_values.len())
    found_specialized = specialized.get("list")
    found_specialized_value = found_specialized.unwrap()
    print(found_specialized_value.contains(5))
    removed_specialized = specialized.remove("list")
    removed_specialized_value = removed_specialized.unwrap()
    print(removed_specialized_value.contains(5))
    var sixth: List[Int] = []
    sixth.push(6)
    specialized.insert("clear", sixth)
    var transferred_specialized = relay(specialized)
    transferred_specialized.clear()

    var flags: Map[Int, Bool] = {}
    flags.insert(1, true)
    flags.insert(1, false)
    found_flag = flags.get(1)
    print(found_flag.unwrap())
    flags.insert(2, true)
    flag_values = flags.values()
    print(flag_values.len())
    removed_flag = flags.remove(2)
    print(removed_flag.unwrap())
    flags.clear()

    var inner_map: Map[Int, String] = {}
    inner_map.insert(7, "nested" + " value")
    var outer_map: Map[Int, Map[Int, String]] = {}
    outer_map.insert(1, inner_map)
    outer_values = outer_map.values()
    print(outer_values.len())
    found_inner_map = outer_map.get(1)
    print(found_inner_map.is_some())
    found_inner_map_value = found_inner_map.unwrap()
    found_nested_string = found_inner_map_value.get(7)
    print(found_nested_string.unwrap())
    var removable_inner_map: Map[Int, String] = {}
    removable_inner_map.insert(8, "remove nested")
    outer_map.insert(2, removable_inner_map)
    removed_inner_map = outer_map.remove(2)
    print(removed_inner_map.is_some())
    removed_inner_map_value = removed_inner_map.unwrap()
    removed_nested_string = removed_inner_map_value.get(8)
    print(removed_nested_string.unwrap())
    outer_map.clear()
"#;
        let module = lower_and_verify_source(source)
            .unwrap_or_else(|errors| panic!("lowering de Map propietario/anidado: {errors:#?}"));
        let frontend = module.frontend.as_ref().expect("frontend verificado");
        let resources = crate::resource_ir::lower_and_verify(frontend)
            .unwrap_or_else(|errors| panic!("Resource SSA Map propietario/anidado: {errors:#?}"));
        let plans = crate::drop_glue::build_module_drop_plans(
            frontend,
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .unwrap_or_else(|errors| panic!("Drop plans Map propietario/anidado: {errors:#?}"));
        let generated =
            crate::codegen::generate_verified_with_resources(&module, &resources, &plans)
                .unwrap_or_else(|errors| {
                    panic!("C desde Resource SSA Map propietario/anidado: {errors:#?}")
                });
        let generated = format!(
            "#define LG_TEST_MEMORY_ACCOUNTING\n{generated}\n\
             static void __attribute__((destructor)) verify_owned_map_runtime_accounting(void) {{\n\
                 if (lg_test_allocations != lg_test_frees || lg_test_dynamic_ids_created != lg_test_dynamic_ids_retired) {{\n\
                     fprintf(stderr, \"Owned Map accounting mismatch: allocations=%zu frees=%zu ids_created=%llu ids_retired=%llu\\n\", lg_test_allocations, lg_test_frees, (unsigned long long)lg_test_dynamic_ids_created, (unsigned long long)lg_test_dynamic_ids_retired);\n\
                     _Exit(2);\n\
                 }}\n\
             }}\n"
        );
        assert!(generated.contains("lg_Map_Str_Str_set"));
        assert!(generated.contains("lg_Map_Int_List_Int_set"));
        assert!(generated.contains("lg_Map_Int_Map_Int_Str_set"));
        let (stdout, stderr, success) =
            compile_and_run_verified_c(&generated, "map_owned_nested_resource_ssa")
                .unwrap_or_else(|error| panic!("C runtime Map propietario/anidado: {error}"));
        assert!(success, "C generado falló:\n{stderr}");
        assert_eq!(
            stdout,
            "1\ntrue\ntrue\nupdated value\ntrue\nupdated value\ntrue\n1\ntrue\ntrue\n1\ntrue\n1\ntrue\ntrue\nfalse\n2\ntrue\n1\ntrue\nnested value\ntrue\nremove nested\n"
        );
    }

    #[test]
    fn resource_ssa_c_backend_rejects_map_keys_without_verified_hash_eq() {
        let module = lower_and_verify_source(
            "fn main():\n    var values: Map[Int, Int] = {}\n    values.insert(1, 2)\n",
        )
        .unwrap_or_else(|errors| panic!("lowering de Map[Int, Int]: {errors:#?}"));
        let frontend = module.frontend.as_ref().expect("frontend verificado");
        let mut resources = crate::resource_ir::lower_and_verify(frontend)
            .unwrap_or_else(|errors| panic!("Resource SSA Map: {errors:#?}"));
        let map_type = crate::verified_ir::Type::Vega {
            head: "Map".into(),
            args: vec![
                crate::verified_ir::Type::Bool,
                crate::verified_ir::Type::I64,
            ],
            ownership: crate::verified_ir::ValueOwnership::Owned,
        };
        let (_, ty, _) = resources.functions[0]
            .locals
            .iter_mut()
            .find(|(_, ty, _)| {
                matches!(ty, crate::verified_ir::Type::Vega { head, .. } if head == "Map")
            })
            .expect("Map local");
        *ty = map_type;
        let error = crate::resource_c_codegen::generate(frontend, &resources)
            .expect_err("Map con clave Bool debe rechazarse");
        assert!(
            error.message.contains("no verified Hash/Eq implementation"),
            "{}",
            error.message
        );
    }

    #[test]
    fn resource_ssa_c_emitter_rejects_valid_ir_from_another_frontend() {
        let module = lower_and_verify_source("fn main():\n    print(\"a\")\n")
            .unwrap_or_else(|errors| panic!("lowering de String: {errors:#?}"));
        let frontend = module.frontend.as_ref().expect("frontend verificado");
        let mut resources = crate::resource_ir::lower_and_verify(frontend)
            .unwrap_or_else(|errors| panic!("Resource SSA String: {errors:#?}"));
        let allocation = resources.functions[0]
            .blocks
            .iter_mut()
            .flat_map(|block| &mut block.instructions)
            .find_map(|instruction| match instruction {
                crate::resource_ir::ResourceInstruction::AllocateString { bytes, .. } => {
                    Some(bytes)
                }
                _ => None,
            })
            .expect("AllocateString");
        allocation[0] = b'b';
        crate::resource_ir::verify(&resources)
            .expect("la alteración conserva la validez interna de Resource SSA");

        let error = crate::resource_c_codegen::generate(frontend, &resources)
            .expect_err("el emisor no debe consumir Resource SSA ajena al frontend");
        assert!(
            error
                .message
                .contains("no corresponde exactamente al frontend"),
            "{}",
            error.message
        );
    }

    #[test]
    fn canonical_gate_rejects_mismatched_map_calls_or_containers() {
        let source = r#"
fn main():
    var values: Map[Int, Int] = {1: 2}
    found = values.get(1)
    values.insert(2, 3)
"#;
        let module = lower_and_verify_source(source)
            .unwrap_or_else(|errors| panic!("lowering de Map: {errors:#?}"));
        let frontend = module.frontend.as_ref().expect("frontend verificada");
        let resource = crate::resource_ir::lower_and_verify(frontend)
            .unwrap_or_else(|errors| panic!("Resource SSA Map: {errors:#?}"));

        let mut wrong_read_call = resource.clone();
        let read = wrong_read_call.functions[0]
            .blocks
            .iter_mut()
            .flat_map(|block| &mut block.instructions)
            .find_map(|instruction| match instruction {
                crate::resource_ir::ResourceInstruction::MapRead { call, .. } => Some(call),
                _ => None,
            })
            .expect("MapRead");
        *read = ValueId(u32::MAX);
        assert!(
            verified_ir::verify_with_resources(&module, &wrong_read_call).is_err(),
            "el gate canónico debe rechazar un call MapRead inexistente"
        );

        let mut wrong_mutation_container = resource;
        let mutation = wrong_mutation_container.functions[0]
            .blocks
            .iter_mut()
            .flat_map(|block| &mut block.instructions)
            .find_map(|instruction| match instruction {
                crate::resource_ir::ResourceInstruction::MapMutate {
                    container,
                    operation: crate::resource_ir::MapOperation::Insert,
                    ..
                } => Some(container),
                _ => None,
            })
            .expect("MapMutate Insert");
        *mutation = ValueId(0);
        assert!(
            verified_ir::verify_with_resources(&module, &wrong_mutation_container).is_err(),
            "el gate canónico debe rechazar un contenedor MapMutate alterado"
        );
    }

    #[test]
    fn lowers_own_parameter_of_copy_type_as_copy_not_move() {
        let source = r#"
fn consume(value: own Int) -> Int:
    value

fn main():
    print(consume(2))
"#;
        verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
    }

    #[test]
    fn lowers_owned_arguments_and_read_only_intrinsics() {
        let source = r#"
fn consume(value: own String):
    print(value)

fn main():
    var greeting = "Vega"
    consume(greeting)
"#;
        verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
    }

    #[test]
    fn owner_identities_are_distinct_from_locals_ssa_values_and_allocations_in_pipeline() {
        let source = r#"
fn consume(value: own String):
    print(value)

fn main():
    print(1)
    var greeting = "Vega"
    var items = ["allocation"]
    consume(greeting)
"#;
        let module = lower_and_verify_source(source)
            .unwrap_or_else(|errors| panic!("pipeline rechazó el programa válido: {errors:#?}"));
        let frontend = module.frontend.as_ref().expect("frontend verificado");
        let resource = crate::resource_ir::lower_and_verify(frontend)
            .unwrap_or_else(|errors| panic!("Resource SSA/OwnerModel: {errors:#?}"));

        let mut identities = std::collections::BTreeSet::new();
        let mut kinds = std::collections::BTreeSet::new();
        let mut saw_ssa_identity_independent_of_value_id = false;
        let mut direct_value_bindings = 0usize;
        let mut location_alias_bindings = 0usize;
        for function in &resource.functions {
            for definition in &function.owner_model.definitions {
                assert_eq!(definition.id.function, function.owner_model.function_index);
                assert!(definition.ty.is_resource());
                assert!(
                    identities.insert(definition.id),
                    "identidad repetida: {:?}",
                    definition.id
                );
                kinds.insert(definition.id.kind);
                match &definition.origin {
                    crate::owner_model::OwnerOrigin::OwnParameter { .. } => {
                        assert_eq!(
                            definition.id.kind,
                            crate::owner_model::OwnerIdentityKind::Parameter
                        );
                    }
                    crate::owner_model::OwnerOrigin::SsaValue { value } => {
                        assert_eq!(
                            definition.id.kind,
                            crate::owner_model::OwnerIdentityKind::SsaValue
                        );
                        saw_ssa_identity_independent_of_value_id |= definition.id.index != value.0;
                        assert!(frontend.functions.iter().any(|candidate| {
                            candidate
                                .expressions
                                .iter()
                                .any(|expression| expression.id == *value)
                        }));
                    }
                    crate::owner_model::OwnerOrigin::Field { value, parent, .. } => {
                        assert_eq!(
                            definition.id.kind,
                            crate::owner_model::OwnerIdentityKind::SsaValue
                        );
                        saw_ssa_identity_independent_of_value_id |= definition.id.index != value.0;
                        assert!(frontend.functions.iter().any(|candidate| {
                            candidate.expressions.iter().any(|expression| {
                                expression.id == *value || expression.id == *parent
                            })
                        }));
                    }
                    crate::owner_model::OwnerOrigin::LocalStorage { .. } => {
                        assert_eq!(
                            definition.id.kind,
                            crate::owner_model::OwnerIdentityKind::LocalStorage
                        );
                    }
                    _ => {}
                }
            }
        }
        assert!(kinds.contains(&crate::owner_model::OwnerIdentityKind::Parameter));
        assert!(kinds.contains(&crate::owner_model::OwnerIdentityKind::SsaValue));
        assert!(kinds.contains(&crate::owner_model::OwnerIdentityKind::LocalStorage));
        for function in &resource.functions {
            for binding in &function.owner_model.value_bindings {
                assert!(binding.ty.is_resource());
                if let Some(owner) = binding.owner {
                    direct_value_bindings += 1;
                    let definition = function
                        .owner_model
                        .definitions
                        .iter()
                        .find(|definition| definition.id == owner)
                        .expect("binding directo tiene definición");
                    assert_eq!(definition.location, binding.location);
                    assert_eq!(definition.ty, binding.ty);
                } else {
                    location_alias_bindings += 1;
                    assert!(matches!(
                        binding.location,
                        crate::owner_model::OwnerLocation::Local(_)
                    ));
                }
            }
        }
        assert!(
            direct_value_bindings > 0,
            "faltan asociaciones SSA -> OwnerId"
        );
        assert!(
            location_alias_bindings > 0,
            "faltan asociaciones SSA -> ubicación propietaria"
        );
        assert!(
            saw_ssa_identity_independent_of_value_id,
            "OwnerId no debe reutilizar el índice de ValueId"
        );
        assert!(resource
            .functions
            .iter()
            .flat_map(|function| &function.blocks)
            .flat_map(|block| &block.instructions)
            .any(|instruction| matches!(
                instruction,
                crate::resource_ir::ResourceInstruction::Allocate { .. }
            )));
    }

    #[test]
    fn invalid_owner_identity_is_rejected_before_both_backends() {
        let source = r#"
fn consume(value: own String):
    print(value)

fn main():
    var greeting = "Vega"
    consume(greeting)
"#;
        let tokens = Lexer::new(source).tokenize().expect("tokens");
        let program = Parser::new(tokens).parse_program().expect("AST");
        let (type_errors, type_facts) = crate::typeck::analyze(&program);
        assert!(type_errors.is_empty(), "{type_errors:#?}");
        let (ownership_errors, ownership_facts) =
            checker::check_program_with_facts(&program, type_facts.clone());
        assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");
        let module = lower(&program, &type_facts, &ownership_facts)
            .unwrap_or_else(|errors| panic!("lowering: {errors:#?}"));
        let frontend = module.frontend.as_ref().expect("frontend");
        let mut resources = crate::resource_ir::lower_and_verify(frontend)
            .unwrap_or_else(|errors| panic!("Resource SSA: {errors:#?}"));
        let owner_function = resources
            .functions
            .iter_mut()
            .find(|function| function.name == "consume")
            .expect("consume OwnerModel");
        let duplicate = owner_function
            .owner_model
            .definitions
            .first()
            .expect("own parameter identity")
            .clone();
        owner_function.owner_model.definitions.push(duplicate);

        let verified = verified_ir::verify_with_resources(&module, &resources);
        assert!(
            verified.is_err(),
            "el verificador aceptó un OwnerId duplicado"
        );
        let c = crate::codegen::generate_verified_with_resources(
            &module,
            &resources,
            &std::collections::BTreeMap::new(),
        );
        assert!(c.is_err(), "backend C aceptó un OwnerId inválido");
        let asm = crate::asm_codegen::generate_verified_with_resources(
            &module,
            &resources,
            &std::collections::BTreeMap::new(),
        );
        assert!(asm.is_err(), "backend ASM aceptó un OwnerId inválido");
    }

    #[test]
    fn c_backend_emits_the_canonical_owner_identity_manifest() {
        let source = r#"
fn consume(value: own String):
    print(value)

fn main():
    var greeting = "Vega"
    consume(greeting)
"#;
        let tokens = Lexer::new(source).tokenize().expect("tokens");
        let program = Parser::new(tokens).parse_program().expect("AST");
        let (type_errors, type_facts) = crate::typeck::analyze(&program);
        assert!(type_errors.is_empty(), "{type_errors:#?}");
        let (ownership_errors, ownership_facts) =
            checker::check_program_with_facts(&program, type_facts.clone());
        assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");
        let module = lower(&program, &type_facts, &ownership_facts)
            .unwrap_or_else(|errors| panic!("lowering: {errors:#?}"));
        let frontend = module.frontend.as_ref().expect("frontend");
        let resources = crate::resource_ir::lower_and_verify(frontend)
            .unwrap_or_else(|errors| panic!("Resource SSA: {errors:#?}"));
        let plans = crate::drop_glue::build_module_drop_plans(
            frontend,
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .unwrap_or_else(|errors| panic!("Drop plans: {errors:#?}"));
        let generated =
            crate::codegen::generate_verified_with_resources(&module, &resources, &plans)
                .unwrap_or_else(|errors| panic!("C backend: {errors:#?}"));
        assert!(generated.contains("vega_owner_identity_manifest"));
        assert!(
            generated.contains("{0u, 0u, 0u}"),
            "el OwnerId del parámetro own debe conservarse"
        );
    }

    #[test]
    fn resource_ssa_c_backend_transfers_string_own_parameters_and_returns() {
        let source = include_str!("../tests/seguridad/positivos/resource_ssa_string_transfer.lang");
        let module = lower_and_verify_source(source)
            .unwrap_or_else(|errors| panic!("lowering String own/return: {errors:#?}"));
        let frontend = module.frontend.as_ref().expect("frontend verificado");
        let resources = crate::resource_ir::lower_and_verify(frontend)
            .unwrap_or_else(|errors| panic!("Resource SSA String: {errors:#?}"));
        let plans = crate::drop_glue::build_module_drop_plans(
            frontend,
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .unwrap_or_else(|errors| panic!("Drop plans String: {errors:#?}"));
        let generated =
            crate::codegen::generate_verified_with_resources(&module, &resources, &plans)
                .unwrap_or_else(|errors| panic!("C Resource SSA String: {errors:#?}"));
        assert!(generated.contains("C generado directamente desde Resource SSA verificada"));
        assert!(generated.contains("lg_owned_str_init"));
        assert!(generated.contains("lg_owned_str_move"));
        assert!(generated.contains("lg_owned_str_drop"));
    }

    #[test]
    fn lowers_the_repository_option_result_example_with_copy_receivers() {
        let source = include_str!("../tests/seguridad/positivos/option_result.lang");
        verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
    }

    #[test]
    fn lowers_try_into_explicit_propagation_edges_with_cleanup() {
        let source = include_str!("../tests/seguridad/positivos/option_result.lang");
        let module = lower_and_verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
        let frontend = module.frontend.expect("frontend module");
        assert!(frontend.functions.iter().any(|function| {
            function.ownership_cfg.blocks.iter().any(|block| {
                matches!(
                    &block.terminator,
                    crate::ownership_cfg::OwnershipTerminator::Try { .. }
                )
            })
        }));
        assert!(frontend.functions.iter().any(|function| {
            function.ownership_cfg.blocks.iter().any(|block| {
                matches!(
                    &block.terminator,
                    crate::ownership_cfg::OwnershipTerminator::Propagate { .. }
                )
            })
        }));
    }

    #[test]
    fn tracks_owned_expression_temporaries_and_moves_them_into_bindings() {
        let source = r#"
fn build() -> String:
    "Vega" + " language"

fn main():
    value = build()
    print(value)
"#;
        let module = lower_and_verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
        let frontend = module.frontend.expect("frontend module");
        let main = frontend
            .functions
            .iter()
            .find(|function| function.name == "main")
            .expect("main");
        assert!(!main.temporary_values.is_empty());
        let temporary_locals: std::collections::BTreeSet<_> = main
            .temporary_values
            .iter()
            .map(|(_, local)| *local)
            .collect();
        assert!(temporary_locals.iter().any(|local| {
            main.locals
                .get(local.0 as usize)
                .is_some_and(|decl| decl.name.starts_with("$tmp_"))
        }));
        let events: Vec<_> = main
            .ownership_cfg
            .blocks
            .iter()
            .flat_map(|block| block.events())
            .collect();
        assert!(events.iter().any(|event| matches!(
            event,
            crate::ownership_cfg::OwnershipEvent::Move { place }
                if temporary_locals.contains(&place.local)
        )));
        assert!(events.iter().any(|event| matches!(
            event,
            crate::ownership_cfg::OwnershipEvent::Drop { place, .. }
                if temporary_locals.contains(&place.local)
        )));
    }

    #[test]
    fn lowers_the_repository_maps_example_with_typed_keys() {
        let source = include_str!("../ejemplos/mapas.lang");
        verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
    }

    #[test]
    fn lowers_the_repository_hola_example_with_copy_parameters() {
        let source = include_str!("../ejemplos/hola.lang");
        verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
    }

    #[test]
    fn lowers_the_repository_generic_example() {
        let source = include_str!("../ejemplos/genericos.lang");
        verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
    }

    #[test]
    fn monomorphized_functions_receive_concrete_drop_layouts() {
        let module = lower_and_verify_source(include_str!("../ejemplos/genericos.lang"))
            .unwrap_or_else(|errors| panic!("{errors:#?}"));
        let frontend = module.frontend.expect("frontend module");

        assert!(frontend
            .functions
            .iter()
            .all(|function| function.generic_params.is_empty()));
        assert!(frontend
            .functions
            .iter()
            .any(|function| function.name.starts_with("intercambiar__")));
        assert!(frontend
            .functions
            .iter()
            .any(|function| function.name.starts_with("primero__")));
        assert!(frontend
            .functions
            .iter()
            .any(|function| function.name.starts_with("valor_o__")));

        let int_instance = frontend
            .monomorphized_instances
            .iter()
            .find(|instance| instance.function == "intercambiar__Int")
            .expect("instancia concreta intercambiar[Int]");
        assert_eq!(
            int_instance.type_args,
            vec![crate::runtime_semantics::ConcreteType::I64],
        );
        assert!(!int_instance.requires_drop_glue());
        assert!(!int_instance.layout_fingerprint.is_empty());

        let string_instance = frontend
            .monomorphized_instances
            .iter()
            .find(|instance| instance.function == "intercambiar__Str")
            .expect("instancia concreta intercambiar[String]");
        assert_eq!(
            string_instance.type_args,
            vec![crate::runtime_semantics::ConcreteType::String],
        );
        assert!(string_instance.requires_drop_glue());
        assert!(string_instance
            .drop_fingerprint
            .as_deref()
            .is_some_and(|value| !value.is_empty()));

        let plans = crate::drop_glue::build_module_drop_plans(
            &frontend,
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .unwrap_or_else(|errors| panic!("planes Drop concretos: {errors:#?}"));
        let concrete = crate::verified_ir::LayoutType::Named {
            name: "Par".into(),
            args: vec![crate::verified_ir::LayoutType::String],
        };
        assert!(
            plans.contains_key(&concrete),
            "Par[String] debe tener un plan Drop"
        );
        let plan = plans.get(&concrete).expect("Drop plan para Par[String]");
        assert!(plan.is_fully_executable());
        assert!(plan
            .functions
            .contains_key(&crate::verified_ir::LayoutType::String));
        let verified = crate::drop_glue::verify_type_layouts(&frontend.layouts)
            .expect("layouts fuente verificados");
        let physical = crate::drop_glue::compute_type_layout(
            &verified,
            &concrete,
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .expect("layout físico de Par[String]");
        assert!(physical.size >= 2 * 24);
    }

    #[test]
    fn resolves_nested_generic_result_return_from_context() {
        let source = r#"
fn build() -> Result[Int, Error]:
    Ok(42)

fn main():
    print(1)
"#;
        verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
    }

    #[test]
    fn lowers_implicit_returns_through_if_branches() {
        let source = r#"
fn choose(flag: Bool) -> Int:
    if flag:
        10
    else:
        20

fn main():
    print(choose(true))
"#;
        verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
    }

    #[test]
    fn stdlib_network_request_gets_its_verified_recursive_string_layout() {
        let module = lower_and_verify_source(include_str!("../ejemplos/servidor.lang"))
            .unwrap_or_else(|errors| panic!("{errors:#?}"));
        let frontend = module.frontend.as_ref().expect("frontend module");
        let request = frontend
            .layouts
            .iter()
            .find(|layout| layout.name == "Request")
            .expect("builtin Request layout");
        let crate::verified_ir::FrontendTypeLayoutKind::Struct { fields } = &request.kind else {
            panic!("Request de net debe ser un struct");
        };
        assert_eq!(
            fields
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            vec!["method", "path", "body", "headers"],
        );
        assert!(fields
            .iter()
            .all(|field| field.ty == crate::verified_ir::LayoutType::String));

        let verified = crate::drop_glue::verify_type_layouts(&frontend.layouts).unwrap();
        let request_layout = crate::drop_glue::compute_type_layout(
            &verified,
            &crate::verified_ir::LayoutType::Named {
                name: "Request".into(),
                args: vec![],
            },
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .unwrap();
        assert_eq!((request_layout.size, request_layout.align), (96, 8));
        let plan = crate::drop_glue::DropGluePlan::build(
            &verified,
            crate::verified_ir::LayoutType::Named {
                name: "Request".into(),
                args: vec![],
            },
        )
        .unwrap()
        .unwrap();
        let crate::drop_glue::DropGlueBody::Struct { fields } =
            plan.functions.get(&plan.root).expect("Request Drop glue")
        else {
            panic!("Request debe tener glue estructural");
        };
        assert_eq!(fields.len(), 4);
        assert!(fields
            .iter()
            .all(|field| field.ty == crate::verified_ir::LayoutType::String));
        assert!(plan.is_fully_executable());
    }

    #[test]
    fn source_lowering_preserves_and_verifies_struct_enum_and_external_layouts() {
        let source = r#"import probe
extern probe:
    type Token
struct Inner:
    token: probe.Token
    text: String
enum Envelope:
    Data(Inner, probe.Token)
    Empty
fn main():
    print("ok")
"#;
        let tokens = crate::lexer::Lexer::new(source).tokenize().unwrap();
        let program = crate::parser::Parser::new(tokens).parse_program().unwrap();
        let (type_errors, type_facts) = crate::typeck::analyze(&program);
        assert!(type_errors.is_empty(), "{type_errors:#?}");
        let (ownership_errors, ownership_facts) =
            crate::checker::check_program_with_facts(&program, type_facts.clone());
        assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");
        let module = lower(&program, &type_facts, &ownership_facts).unwrap();
        let frontend = module.frontend.as_ref().expect("frontend module");
        assert_eq!(frontend.layouts.len(), 4);
        assert!(frontend
            .layouts
            .iter()
            .any(|layout| layout.name == "Request"));
        assert!(frontend.layouts.iter().any(|layout| layout.name == "Inner"));
        assert!(frontend
            .layouts
            .iter()
            .any(|layout| layout.name == "Envelope"));
        assert!(frontend.layouts.iter().any(|layout| {
            layout.name == "probe.Token"
                && matches!(
                    &layout.kind,
                    crate::verified_ir::FrontendTypeLayoutKind::Opaque {
                        destructor: crate::verified_ir::DestructorContract::C { symbol }
                    } if symbol == "vega_probe_Token_drop"
                )
        }));
        crate::verified_ir::verify(&module).unwrap_or_else(|errors| panic!("{errors:#?}"));
    }

    #[test]
    fn resource_ir_rejects_struct_constructor_fields_with_mismatched_types() {
        let module = lower_and_verify_source(
            "struct Pair:\n    text: String\n    count: Int\nfn main():\n    pair = Pair(\"owned\", 7)\n    print(pair.count)\n",
        )
        .expect("programa Vega válido");
        let frontend = module.frontend.as_ref().expect("frontend tipado");
        let mut resources = crate::resource_ir::lower_and_verify(frontend)
            .expect("Resource SSA de constructor válido");
        let arguments = resources.functions[0]
            .blocks
            .iter_mut()
            .flat_map(|block| &mut block.instructions)
            .find_map(|instruction| match instruction {
                crate::resource_ir::ResourceInstruction::ConstructStruct { arguments, .. } => {
                    Some(arguments)
                }
                _ => None,
            })
            .expect("ConstructStruct");
        arguments.swap(0, 1);

        let errors = crate::resource_ir::verify(&resources)
            .expect_err("el IR debe rechazar campos con tipos permutados");
        assert!(errors
            .iter()
            .any(|error| { error.message.contains("no coincide con el layout concreto") }));
    }

    #[test]
    fn collects_external_from_contracts_for_free_functions_and_methods() {
        let source = r#"
extern "Rust" rust_math:
    type TextSource
    fn prefix(text: read String) -> str from text
    fn source_view(self: read rust_math.TextSource) -> str from self
"#;
        let tokens = crate::lexer::Lexer::new(source).tokenize().expect("lexer");
        let program = crate::parser::Parser::new(tokens)
            .parse_program()
            .expect("parser");
        let contracts = collect_borrow_contracts(&program);
        assert!(contracts.iter().any(|contract| {
            contract.callee == "rust_math::prefix"
                && contract.params == vec!["text".to_string()]
                && contract.return_origin == "text"
        }));
        assert!(contracts.iter().any(|contract| {
            contract.callee == "rust_math.TextSource.source_view"
                && contract.params == vec!["self".to_string()]
                && contract.return_origin == "self"
        }));
    }

    #[test]
    fn verified_ir_preserves_exact_utf8_string_bytes_and_byte_lengths() {
        let source = r#"
fn main():
    print("")
    print("Aé🙂")
"#;
        let module = lower_and_verify_source(source)
            .unwrap_or_else(|errors| panic!("String UTF-8 lowering: {errors:#?}"));
        let frontend = module.frontend.expect("frontend IR");
        let main = frontend
            .functions
            .iter()
            .find(|function| function.name == "main")
            .expect("main");

        let literals: Vec<_> = main
            .expressions
            .iter()
            .filter_map(|expression| {
                expression.kind.string_utf8_bytes().map(|bytes| {
                    (
                        expression.ty.clone(),
                        bytes.to_vec(),
                        expression.kind.string_byte_len(),
                    )
                })
            })
            .collect();

        assert_eq!(
            literals.len(),
            2,
            "ambos literales deben sobrevivir al lowering"
        );
        assert_eq!(literals[0].0, verified_ir::Type::String);
        assert_eq!(literals[0].1, b"");
        assert_eq!(literals[0].2, Some(0));
        assert_eq!(literals[1].0, verified_ir::Type::String);
        assert_eq!(literals[1].1, "Aé🙂".as_bytes());
        assert_eq!(literals[1].2, Some("Aé🙂".len()));
        assert_eq!("Aé🙂".len(), 7, "UTF-8 usa longitud en bytes");
    }
}
