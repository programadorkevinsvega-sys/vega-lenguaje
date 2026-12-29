use super::*;

#[test]
fn asm_rejects_unimplemented_to_string_before_emitting_code() {
    let module = lower_verified_source("fn main():\n    print(to_string(1.5))\n")
        .expect("frontend verificado");
    let backend = crate::verified_backend::VerifiedBackendModule::lower_and_verify(module)
        .expect("bundle verificado");
    let error = generate_from_verified_backend(&backend)
        .expect_err("to_string Bool carece de lowering ASM");
    assert!(
        error.iter().any(|message| {
            message.contains("to_string solo tiene lowering verificado para Int y Bool")
        }),
        "{error:#?}"
    );
}
