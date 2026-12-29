    #[test]
    fn match_no_exhaustivo_sobre_enum() {
        let base = "enum Pago:\n    Efectivo\n    Tarjeta(String)\n\n";
        let mal = tipos(&format!(
            "{}fn f(p: Pago) -> Int:\n    match p:\n        Efectivo -> 1\n",
            base
        ));
        assert!(contiene(&mal, "faltan Tarjeta"), "{:?}", mal);
        let bien = tipos(&format!(
            "{}fn f(p: Pago) -> Int:\n    match p:\n        Efectivo -> 1\n        Tarjeta(n) -> 2\n",
            base
        ));
        assert!(bien.is_empty(), "{:?}", bien);
    }

    #[test]
    fn campos_y_constructores_de_structs() {
        let base = "struct User:\n    id: Int\n\n";
        let e1 = tipos(&format!("{}fn f(u: User):\n    x = u.nombre\n", base));
        assert!(contiene(&e1, "no tiene el campo `nombre`"), "{:?}", e1);
        let e2 = tipos(&format!("{}fn f():\n    u = User(\"a\")\n", base));
        assert!(contiene(&e2, "argumento 1 de `User`"), "{:?}", e2);
        let ok = tipos(&format!(
            "{}fn f():\n    u = User(1)\n    x: Int = u.id\n",
            base
        ));
        assert!(ok.is_empty(), "{:?}", ok);
    }

    #[test]
    fn genericos_se_instancian_por_llamada() {
        let src = "fn primero[T](xs: List[T]) -> T:\n    return xs[0]\n\nfn f():\n    a: Int = primero([1, 2])\n    b: String = primero([1, 2])\n";
        let e = tipos(src);
        assert!(contiene(&e, "declaración de `b`"), "{:?}", e);
        assert!(!contiene(&e, "declaración de `a`"), "{:?}", e);
    }

    #[test]
    fn cotas_de_traits() {
        let src = "trait Describible:\n    fn describir(self) -> String\n\nstruct User:\n    name: String\n\nimpl Describible for User:\n    fn describir(self) -> String:\n        return self.name\n\nstruct Otro:\n    x: Int\n\nfn imprimir[T: Describible](x: T) -> String:\n    return x.describir()\n\nfn f(u: User, o: Otro):\n    imprimir(u)\n    imprimir(o)\n";
        let e = tipos(src);
        assert_eq!(e.len(), 1, "{:?}", e);
        assert!(
            contiene(&e, "`Otro` no implementa el trait `Describible`"),
            "{:?}",
            e
        );
    }

    #[test]
    fn impl_de_trait_incompleto() {
        let src = "trait T2:\n    fn a(self) -> Int\n    fn b(self) -> Int\n\nstruct S:\n    x: Int\n\nimpl T2 for S:\n    fn a(self) -> Int:\n        return 1\n";
        let e = tipos(src);
        assert!(contiene(&e, "falta el método `b`"), "{:?}", e);
    }

    #[test]
    fn condicion_debe_ser_bool() {
        let e = tipos("fn f():\n    if 1:\n        return\n");
        assert!(contiene(&e, "condición del `if`"), "{:?}", e);
    }

    #[test]
    fn option_y_texto() {
        let e = tipos("fn f() -> Option[Int]:\n    return None\n\nfn g(a: String) -> String:\n    return \"hola \" + a\n\nfn h() -> Option[Int]:\n    return Some(1)\n");
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn async_y_await() {
        let base = "async fn g() -> Int:\n    return 1\n\n";
        let bien = tipos(&format!(
            "{}async fn f() -> Int:\n    x = await g()\n    return x\n",
            base
        ));
        assert!(bien.is_empty(), "{:?}", bien);
        let mal = tipos(&format!(
            "{}async fn f() -> Int:\n    x: Int = g()\n    return x\n",
            base
        ));
        assert!(contiene(&mal, "declaración de `x`"), "{:?}", mal);
    }
