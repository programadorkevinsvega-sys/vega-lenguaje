pub fn verify(module: &OwnerModule) -> Result<(), Vec<OwnerModelError>> {
    let mut errors = Vec::new();
    let mut names = BTreeSet::new();
    for function in &module.functions {
        if !names.insert(function.name.clone()) {
            errors.push(OwnerModelError {
                function: function.name.clone(),
                block: None,
                message: "función duplicada en OwnerModel".into(),
            });
        }
    }
    if let Err(mut module_errors) = verify_module(&module.functions) {
        errors.append(&mut module_errors);
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}
