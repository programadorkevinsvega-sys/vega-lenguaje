use super::*;

pub(super) fn emit_scalar_function_bodies(
    module: &crate::verified_ir::ScalarLowLevelModule,
    symbols: &HashMap<String, String>,
) -> Result<String, Vec<CodegenError>> {
    use crate::verified_ir::Terminator as Term;
    let mut output = String::new();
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
                emit_scalar_instruction(&mut output, function, instruction, &value_types, symbols)?;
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
