use super::imports::{
    collect_runtime_types, fail, is_error_type, is_supported_list_type, is_supported_map_type,
    is_supported_option_type, is_supported_result_type, is_supported_struct_type, layout_type,
    map_types, result_types, struct_fields_for_type, AllocationId, BTreeMap, BTreeSet, HashMap,
    LayoutType, Literal, ParamMode, ResourceInstruction, Type,
};
use crate::resource_ir::ResourceInstructionKind;

pub(super) struct ResourceModulePlan {
    pub(super) symbols: HashMap<String, String>,
    pub(super) literals: HashMap<AllocationId, Literal>,
    pub(super) contains_string: bool,
    pub(super) contains_map: bool,
    pub(super) runtime_maps: BTreeSet<Type>,
    pub(super) runtime_lists: BTreeSet<Type>,
}

pub(super) fn build_module_plan(
    resources: &crate::resource_ir::ResourceSsaModule,
    drop_plans: &BTreeMap<LayoutType, crate::drop_glue::DropGluePlan>,
) -> Result<ResourceModulePlan, Vec<String>> {
    let mut symbols = HashMap::new();
    let mut used_symbols = BTreeSet::new();
    let mut literals = HashMap::<AllocationId, Literal>::new();
    let mut contains_string = false;
    let mut contains_map = false;
    let mut contains_list = false;
    let mut contains_struct = false;
    let mut contains_result = false;
    let mut runtime_maps = BTreeSet::new();
    let mut runtime_lists = BTreeSet::new();
    for function in &resources.functions {
        let resource_function = function;
        let assembly_symbol = crate::asm_codegen::symbol(&function.name);
        if symbols
            .insert(function.name.clone(), assembly_symbol.clone())
            .is_some()
            || !used_symbols.insert(assembly_symbol)
        {
            return Err(vec![fail(function, "colisión de símbolo")]);
        }
        if !function.generic_params.is_empty()
            || !function.generic_bounds.is_empty()
            || function.is_async
            || !function.attributes.is_empty()
            || function.return_origin.is_some()
        {
            return Err(vec![fail(
                function,
                "firma, atributos o ejecución async sin lowering String nativo",
            )]);
        }
        if !matches!(
            function.return_type,
            Type::Unit | Type::Bool | Type::I64 | Type::String
        ) && !is_supported_map_type(&function.return_type)
            && !is_supported_list_type(&function.return_type)
            && !is_supported_option_type(&function.return_type)
            && !is_supported_struct_type(&function.return_type, drop_plans)
            && !is_supported_result_type(&function.return_type, drop_plans)
            && !is_error_type(&function.return_type)
        {
            let message = match &function.return_type {
                Type::Vega { head, .. } if head == "Map" => format!(
                    "Map ASM no tiene representación verificada para {:?}",
                    function.return_type
                ),
                Type::Vega { head, .. } if head == "List" => format!(
                    "List ASM no tiene representación verificada para {:?}",
                    function.return_type
                ),
                _ => "tipo de retorno no soportado por ASM Resource".into(),
            };
            return Err(vec![fail(function, message)]);
        }
        for (_, local_ty, local_parameter) in &function.locals {
            if !matches!(local_ty, Type::Unit | Type::Bool | Type::I64 | Type::String)
                && !is_supported_map_type(local_ty)
                && !is_supported_list_type(local_ty)
                && !is_supported_option_type(local_ty)
                && !is_supported_struct_type(local_ty, drop_plans)
                && !is_supported_result_type(local_ty, drop_plans)
                && !is_error_type(local_ty)
            {
                let message = if matches!(
                    local_ty,
                    Type::Vega { head, .. } if head == "Map"
                ) {
                    if map_types(local_ty)
                        .is_some_and(|(key, _)| !matches!(key, Type::I64 | Type::String))
                    {
                        format!(
                            "Hash/Eq ASM no está verificado para la clave {:?}",
                            map_types(local_ty).unwrap().0
                        )
                    } else {
                        format!(
                            "Map ASM no tiene representación verificada para {:?}",
                            local_ty
                        )
                    }
                } else if matches!(
                    local_ty,
                    Type::Vega { head, .. } if head == "List"
                ) {
                    format!(
                        "List ASM no implementado para la representación verificada {:?}",
                        local_ty
                    )
                } else {
                    format!("tipo local no soportado: {:?}", local_ty)
                };
                return Err(vec![fail(function, message)]);
            }
            if *local_parameter == Some(ParamMode::Mut) {
                return Err(vec![fail(
                    function,
                    "parámetros mut no tienen ABI String nativo",
                )]);
            }
            if is_supported_map_type(local_ty) && *local_parameter == Some(ParamMode::Mut) {
                return Err(vec![fail(function, "parámetro Map mut no soportado")]);
            }
            contains_string |= *local_ty == Type::String;
            contains_map |= is_supported_map_type(local_ty);
            contains_list |= is_supported_list_type(local_ty);
            contains_struct |= is_supported_struct_type(local_ty, drop_plans);
            contains_result |= is_supported_result_type(local_ty, drop_plans);
            contains_string |= is_supported_result_type(local_ty, drop_plans)
                && result_types(local_ty).is_some_and(|(ok, error)| {
                    *ok == Type::String || *error == Type::String || is_error_type(error)
                });
            if is_supported_struct_type(local_ty, drop_plans) {
                contains_string |=
                    struct_fields_for_type(local_ty, drop_plans).is_some_and(|fields| {
                        fields.iter().any(|field| field.ty == LayoutType::String)
                    });
            }
            collect_runtime_types(
                local_ty,
                &mut runtime_maps,
                &mut runtime_lists,
                &mut contains_string,
                drop_plans,
            );
        }
        contains_string |= function.return_type == Type::String;
        contains_map |= is_supported_map_type(&function.return_type);
        contains_list |= is_supported_list_type(&function.return_type);
        contains_struct |= is_supported_struct_type(&function.return_type, drop_plans);
        contains_result |= is_supported_result_type(&function.return_type, drop_plans);
        contains_string |= is_supported_result_type(&function.return_type, drop_plans)
            && result_types(&function.return_type).is_some_and(|(ok, error)| {
                *ok == Type::String || *error == Type::String || is_error_type(error)
            });
        contains_string |= resource_function
            .values
            .iter()
            .any(|expression| expression.ty == Type::String);
        contains_map |= resource_function
            .values
            .iter()
            .any(|expression| is_supported_map_type(&expression.ty));
        contains_list |= resource_function
            .values
            .iter()
            .any(|expression| is_supported_list_type(&expression.ty));
        contains_struct |= resource_function
            .values
            .iter()
            .any(|expression| is_supported_struct_type(&expression.ty, drop_plans));
        contains_result |= resource_function
            .values
            .iter()
            .any(|expression| is_supported_result_type(&expression.ty, drop_plans));
        contains_string |= resource_function.values.iter().any(|expression| {
            is_supported_result_type(&expression.ty, drop_plans)
                && result_types(&expression.ty).is_some_and(|(ok, error)| {
                    *ok == Type::String || *error == Type::String || is_error_type(error)
                })
        });
        collect_runtime_types(
            &function.return_type,
            &mut runtime_maps,
            &mut runtime_lists,
            &mut contains_string,
            drop_plans,
        );
        for expression in &resource_function.values {
            collect_runtime_types(
                &expression.ty,
                &mut runtime_maps,
                &mut runtime_lists,
                &mut contains_string,
                drop_plans,
            );
        }
        if resource_function
            .owner_model
            .definitions
            .iter()
            .any(|definition| {
                definition.ty != Type::String
                    && !is_supported_map_type(&definition.ty)
                    && !is_supported_list_type(&definition.ty)
                    && !is_supported_option_type(&definition.ty)
                    && !is_supported_struct_type(&definition.ty, drop_plans)
                    && !is_supported_result_type(&definition.ty, drop_plans)
                    && !is_error_type(&definition.ty)
            })
        {
            return Err(vec![fail(
                function,
                "Resource SSA contiene propietarios sin representación ASM",
            )]);
        }
        for block in &resource_function.blocks {
            for instruction in &block.instructions {
                if let ResourceInstruction {
                    kind:
                        ResourceInstructionKind::AllocateString {
                            allocation, bytes, ..
                        },
                    ..
                } = instruction
                {
                    let label = format!(".Lvega_string_{}", allocation.0);
                    if literals
                        .insert(
                            *allocation,
                            Literal {
                                label,
                                bytes: bytes.clone(),
                            },
                        )
                        .is_some()
                    {
                        return Err(vec![fail(function, "AllocationId String duplicado")]);
                    }
                }
            }
        }
    }
    let supported_layouts = resources
        .functions
        .iter()
        .flat_map(|function| {
            function
                .locals
                .iter()
                .map(|(_, ty, _)| ty)
                .chain(function.values.iter().map(|expression| &expression.ty))
                .chain(std::iter::once(&function.return_type))
        })
        .filter_map(|ty| {
            (ty == &Type::String
                || is_error_type(ty)
                || is_supported_map_type(ty)
                || is_supported_list_type(ty)
                || is_supported_option_type(ty)
                || is_supported_struct_type(ty, drop_plans)
                || is_supported_result_type(ty, drop_plans))
            .then(|| layout_type(ty))
            .flatten()
        })
        .collect::<BTreeSet<_>>();
    if drop_plans
        .values()
        .any(|plan| plan.root != LayoutType::String && !supported_layouts.contains(&plan.root))
    {
        return Err(vec![
            "backend ASM Resource no tiene Drop glue para el tipo propietario solicitado".into(),
        ]);
    }
    if !contains_string && !contains_map && !contains_list && !contains_struct && !contains_result {
        return Err(vec![
            "backend ASM Resource se invocó sin recursos String o Map compatibles".into(),
        ]);
    }
    if !symbols.contains_key("main") {
        return Err(vec!["backend ASM: falta fn main()".into()]);
    }
    let main = resources
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("symbol table contains main");
    if !main.params.is_empty() || !matches!(main.return_type, Type::Unit | Type::I64) {
        return Err(vec![
            "backend ASM: main debe recibir cero parámetros y retornar Unit o Int".into(),
        ]);
    }

    Ok(ResourceModulePlan {
        symbols,
        literals,
        contains_string,
        contains_map,
        runtime_maps,
        runtime_lists,
    })
}
