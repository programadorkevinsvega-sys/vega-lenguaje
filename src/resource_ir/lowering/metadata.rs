use super::*;

pub(super) fn module_metadata(source: &FrontendModule) -> ResourceModuleMetadata {
    use crate::frontend_model::{
        FrontendDeclarationKind as Decl, FrontendTypeLayoutKind as Layout,
    };
    ResourceModuleMetadata {
        declarations: source
            .declarations
            .iter()
            .map(|item| ResourceDeclaration {
                kind: match item.kind {
                    Decl::Import => ResourceDeclarationKind::Import,
                    Decl::Struct => ResourceDeclarationKind::Struct,
                    Decl::Enum => ResourceDeclarationKind::Enum,
                    Decl::Trait => ResourceDeclarationKind::Trait,
                    Decl::Impl => ResourceDeclarationKind::Impl,
                    Decl::Extern => ResourceDeclarationKind::Extern,
                },
                name: item.name.clone(),
                abi: item.abi,
            })
            .collect(),
        layouts: source
            .layouts
            .iter()
            .map(|layout| ResourceTypeLayout {
                name: layout.name.clone(),
                generic_params: layout.generic_params.clone(),
                derives_copy: layout.derives_copy,
                kind: match &layout.kind {
                    Layout::Struct { fields } => ResourceTypeLayoutKind::Struct {
                        fields: fields.clone(),
                    },
                    Layout::Enum { variants } => ResourceTypeLayoutKind::Enum {
                        variants: variants.clone(),
                    },
                    Layout::Opaque { destructor } => ResourceTypeLayoutKind::Opaque {
                        destructor: destructor.clone(),
                    },
                },
            })
            .collect(),
        external_calls: source.external_calls.clone(),
        external_generics: source
            .external_generics
            .iter()
            .map(|item| ResourceExternalGeneric {
                name: item.name.clone(),
                generic_params: item.generic_params.clone(),
                parameter_types: item.parameter_types.clone(),
                return_type: item.return_type.clone(),
            })
            .collect(),
        from_conversions: source
            .from_conversions
            .iter()
            .map(|item| ResourceFromConversion {
                source: item.source.clone(),
                destination: item.destination.clone(),
                function: item.function.clone(),
                parameter_mode: item.parameter_mode,
            })
            .collect(),
        borrow_contracts: source
            .borrow_contracts
            .iter()
            .map(|item| ResourceBorrowContract {
                callee: item.callee.clone(),
                params: item.params.clone(),
                return_origin: item.return_origin.clone(),
            })
            .collect(),
        specializations: source
            .specializations
            .iter()
            .map(|item| ResourceSpecialization {
                function: item.function.clone(),
                type_args: item.type_args.clone(),
            })
            .collect(),
        monomorphized_instances: source.monomorphized_instances.clone(),
    }
}
