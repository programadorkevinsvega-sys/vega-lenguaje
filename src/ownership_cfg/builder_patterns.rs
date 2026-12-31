use super::{Builder, FrontendPattern, OwnershipEvent, OwnershipOperation, PlacePath, Projection};

impl<'a> Builder<'a> {
    pub(super) fn lower_pattern_ownership(
        &mut self,
        pattern: &FrontendPattern,
        source: Option<PlacePath>,
    ) {
        match pattern {
            FrontendPattern::Bind(local) => {
                let mut moved_source = None;
                if let Some(place) = source {
                    let copy = self
                        .function
                        .locals
                        .get(local.0 as usize)
                        .is_some_and(|decl| decl.ty.is_copy());
                    if copy {
                        self.emit(OwnershipEvent::Read { place });
                    } else {
                        self.emit(OwnershipEvent::Move {
                            place: place.clone(),
                        });
                        moved_source = Some(place);
                    }
                }
                self.emit(OwnershipEvent::Init {
                    place: PlacePath::root(*local),
                });
                if let Some(source) = moved_source {
                    self.emit_operation(OwnershipOperation::BindPattern {
                        source,
                        local: *local,
                    });
                }
            }
            FrontendPattern::Variant { name, args } => {
                if let Some(place) = source {
                    self.emit(OwnershipEvent::AssumeVariant {
                        place: place.clone(),
                        variant: name.clone(),
                    });
                    for (index, argument) in args.iter().enumerate() {
                        let field = place.project(Projection::VariantField {
                            variant: name.clone(),
                            index: index as u32,
                        });
                        self.lower_pattern_ownership(argument, Some(field));
                    }
                } else {
                    for argument in args {
                        self.lower_pattern_ownership(argument, None);
                    }
                }
            }
            FrontendPattern::Wildcard
            | FrontendPattern::Bool(_)
            | FrontendPattern::I64(_)
            | FrontendPattern::F64Bits(_)
            | FrontendPattern::String(_) => {}
        }
    }
}
