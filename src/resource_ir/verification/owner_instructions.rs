use super::*;

pub(super) fn verify_owner(
    context: &mut FunctionVerifier<'_, '_>,
    instruction: &ResourceInstruction,
) {
    let function = context.function;
    let local_count = context.local_count;
    let errors = &mut context.errors;
    match instruction {
        ResourceInstruction::InitializeOwner { place }
        | ResourceInstruction::ReadOwner { place }
        | ResourceInstruction::MoveOwner { place }
        | ResourceInstruction::BorrowOwner { place, .. }
        | ResourceInstruction::DropOwner { place, .. }
        | ResourceInstruction::AssumeVariant { place, .. } => {
            if place.local.0 as usize >= local_count {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: "operación de ownership referencia un local inexistente".into(),
                });
            }
        }
        ResourceInstruction::BindPattern { source, local } => {
            if source.local.0 as usize >= local_count || local.0 as usize >= local_count {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: "binding de patrón referencia un local inexistente".into(),
                });
            }
        }
        ResourceInstruction::AssignOwner { local, .. } if local.0 as usize >= local_count => {
            errors.push(ResourceIrError {
                function: function.name.clone(),
                message: "asignación referencia un local inexistente".into(),
            });
        }
        ResourceInstruction::AssignLocal { local, .. } => {
            if local.0 as usize >= local_count {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message: "AssignLocal referencia un local inexistente".into(),
                });
            } else if resource_owner(&function.locals[local.0 as usize].1) {
                errors.push(ResourceIrError {
                    function: function.name.clone(),
                    message:
                        "AssignLocal no puede escribir un slot propietario; requiere AssignOwner"
                            .into(),
                });
            }
        }
        _ => {}
    }
}
