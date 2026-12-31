use crate::frontend_model::FrontendModule;
use crate::resource_ir::{ResourceDeclarationKind, ResourceIrError, ResourceSsaModule};

pub(super) fn verify(
    source: &FrontendModule,
    resources: &ResourceSsaModule,
    errors: &mut Vec<ResourceIrError>,
) {
    let metadata = &resources.metadata;
    let declarations_match = source.declarations.len() == metadata.declarations.len()
        && source
            .declarations
            .iter()
            .zip(&metadata.declarations)
            .all(|(source, lowered)| {
                source.name == lowered.name
                    && source.abi == lowered.abi
                    && match source.kind {
                        crate::frontend_model::FrontendDeclarationKind::Import => {
                            lowered.kind == ResourceDeclarationKind::Import
                        }
                        crate::frontend_model::FrontendDeclarationKind::Struct => {
                            lowered.kind == ResourceDeclarationKind::Struct
                        }
                        crate::frontend_model::FrontendDeclarationKind::Enum => {
                            lowered.kind == ResourceDeclarationKind::Enum
                        }
                        crate::frontend_model::FrontendDeclarationKind::Trait => {
                            lowered.kind == ResourceDeclarationKind::Trait
                        }
                        crate::frontend_model::FrontendDeclarationKind::Impl => {
                            lowered.kind == ResourceDeclarationKind::Impl
                        }
                        crate::frontend_model::FrontendDeclarationKind::Extern => {
                            lowered.kind == ResourceDeclarationKind::Extern
                        }
                    }
            });
    let generics_match = source.external_generics.len() == metadata.external_generics.len()
        && source
            .external_generics
            .iter()
            .zip(&metadata.external_generics)
            .all(|(source, lowered)| {
                source.name == lowered.name
                    && source.generic_params == lowered.generic_params
                    && source.parameter_types == lowered.parameter_types
                    && source.return_type == lowered.return_type
            });
    let conversions_match = source.from_conversions.len() == metadata.from_conversions.len()
        && source
            .from_conversions
            .iter()
            .zip(&metadata.from_conversions)
            .all(|(source, lowered)| {
                source.source == lowered.source
                    && source.destination == lowered.destination
                    && source.function == lowered.function
                    && source.parameter_mode == lowered.parameter_mode
            });
    let contracts_match = source.borrow_contracts.len() == metadata.borrow_contracts.len()
        && source
            .borrow_contracts
            .iter()
            .zip(&metadata.borrow_contracts)
            .all(|(source, lowered)| {
                source.callee == lowered.callee
                    && source.params == lowered.params
                    && source.return_origin == lowered.return_origin
            });
    let specializations_match = source.specializations.len() == metadata.specializations.len()
        && source
            .specializations
            .iter()
            .zip(&metadata.specializations)
            .all(|(source, lowered)| {
                source.function == lowered.function && source.type_args == lowered.type_args
            });
    if !declarations_match
        || source.layouts != metadata.layouts
        || source.external_calls != metadata.external_calls
        || !generics_match
        || !conversions_match
        || !contracts_match
        || !specializations_match
        || source.monomorphized_instances != metadata.monomorphized_instances
    {
        errors.push(ResourceIrError {
            function: "<módulo>".into(),
            message: "metadata, layouts o especializaciones Resource SSA no preservan el frontend"
                .into(),
        });
    }
    for specialization in &source.specializations {
        let matches = resources
            .functions
            .iter()
            .filter(|function| function.name == specialization.function)
            .collect::<Vec<_>>();
        if matches.len() != 1 || !matches[0].generic_params.is_empty() {
            errors.push(ResourceIrError {
                function: specialization.function.clone(),
                message: "especialización Resource SSA sin una única función concreta".into(),
            });
        }
    }
}
