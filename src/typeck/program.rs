use super::*;

impl Tc {
    pub(super) fn run(&mut self, program: &Program) {
        self.collect_type_names(program);
        self.reject_views_in_aggregates(program);
        self.register_signatures_and_fields(program);
        self.validate_external_parameters(program);
        self.validate_trait_implementations(program);
        self.check_program_bodies(program);
    }
}
