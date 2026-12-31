use crate::frontend_model::FrontendTypeLayout;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VerifiedTypeLayouts {
    pub(super) layouts: BTreeMap<String, FrontendTypeLayout>,
}

impl VerifiedTypeLayouts {
    pub(crate) fn get(&self, name: &str) -> Option<&FrontendTypeLayout> {
        self.layouts.get(name)
    }
}
