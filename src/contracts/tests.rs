use super::*;

#[test]
fn analiza_firmas_externas_con_tipos_y_mods_exactos() {
    let registry =
        ContractRegistry::parse("fn db.consume(List[String]) -> Result[Unit, Error] ; modes=own")
            .unwrap();
    let contract = registry.function("db.consume").unwrap();
    assert_eq!(contract.params.len(), 1);
    assert_eq!(contract.params[0].name, "List");
    assert_eq!(contract.modes, vec![Mode::Own]);
    assert_eq!(contract.ret.name, "Result");
}

#[test]
fn analiza_metodo_externo_con_receptor_y_origen_de_vista() {
    let registry = ContractRegistry::parse(
        "method http.Request.param(String) -> str ; self=read ; modes=read ; from=self",
    )
    .unwrap();
    let contract = registry.method("http.Request", "param").unwrap();
    assert_eq!(contract.self_mode, Some(Mode::Read));
    assert_eq!(contract.from, Some(ContractOrigin::SelfValue));
}

#[test]
fn rechaza_contratos_ambiguos_o_incompletos() {
    assert!(ContractRegistry::parse("fn db.*(String) -> String ; modes=read").is_err());
    assert!(ContractRegistry::parse("fn db.save(String) -> String").is_err());
    assert!(ContractRegistry::parse("fn db.save(String) -> String ; modes=own,read").is_err());
    assert!(ContractRegistry::parse("method db.Conn.view() -> str ; self=read ; modes=").is_err());
}
