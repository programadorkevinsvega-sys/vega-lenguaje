use super::*;

#[test]
fn relation_rejects_a_missing_low_level_function() {
    let backend = backend_for("fn helper():\n    print(1)\n\nfn main():\n    helper()\n");
    let mut low_level = backend.resource_low_level().clone();
    low_level
        .functions
        .retain(|function| function.name != "helper");

    rejects_low_level_change(&backend, &low_level, "falta función");
}

#[test]
fn relation_rejects_a_changed_return_signature() {
    let backend = backend_for("fn main():\n    print(1)\n");
    let mut low_level = backend.resource_low_level().clone();
    low_level.functions[0].return_type = crate::verified_ir::Type::I64;

    rejects_low_level_change(&backend, &low_level, "tipo de retorno");
}

#[test]
fn relation_rejects_a_lost_parameter() {
    let backend = backend_for(
        "fn identity(value: Int) -> Int:\n    return value\n\nfn main():\n    print(identity(7))\n",
    );
    let mut low_level = backend.resource_low_level().clone();
    low_level
        .functions
        .iter_mut()
        .find(|function| function.name == "identity")
        .expect("función identity")
        .params
        .clear();

    rejects_low_level_change(&backend, &low_level, "firma/parámetros");
}
