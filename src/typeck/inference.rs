use super::*;

impl Tc {
    pub(super) fn infer_args(&mut self, args: &[Arg]) {
        for a in args {
            self.infer(&a.value);
        }
    }

    pub(super) fn infer(&mut self, e: &Expr) -> Type {
        let inferred = self.infer_inner(e);
        let key = e as *const Expr as usize;
        self.facts.expression_types.insert(key, inferred.clone());
        self.facts
            .expression_kinds
            .insert(key, self.classify(&inferred));
        inferred
    }

    pub(super) fn infer_inner(&mut self, e: &Expr) -> Type {
        match e {
            Expr::Lit(l) => match l {
                Literal::Int(_) => con0("Int"),
                Literal::Float(_) => con0("Float"),
                Literal::Str(_) => con0("String"),
                Literal::Bool(_) => con0("Bool"),
            },
            Expr::Name(n) => self.name_type(n),
            Expr::Unary { op, expr } => {
                let t = self.infer(expr);
                match op {
                    UnOp::Not => {
                        self.expect(&t, &con0("Bool"), "operando de `not`");
                        con0("Bool")
                    }
                    UnOp::Neg => {
                        self.require_numeric(&t, "negación");
                        t
                    }
                }
            }
            Expr::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs),
            Expr::Call { callee, args } => self.call(callee, args),
            Expr::Field { obj, name } => self.field(obj, name),
            Expr::Index { obj, index } => {
                let ot = self.infer(obj);
                let it = self.infer(index);
                match self.resolve(&ot) {
                    Type::Con(n, a) if n == "List" && a.len() == 1 => {
                        self.expect(&it, &con0("Int"), "índice de lista");
                        a[0].clone()
                    }
                    Type::Con(n, a) if n == "Map" && a.len() == 2 => {
                        self.expect(&it, &a[0], "clave del mapa");
                        a[1].clone()
                    }
                    Type::Dyn | Type::Var(_) | Type::Never => Type::Dyn,
                    other => {
                        let s = self.show(&other);
                        self.err(format!("no se puede indexar un valor de tipo `{}`", s));
                        Type::Dyn
                    }
                }
            }
            Expr::Try(inner) => self.try_expr(inner),
            Expr::Await(inner) => {
                let t = self.infer(inner);
                match self.resolve(&t) {
                    Type::Con(n, a) if n == "Future" && a.len() == 1 => a[0].clone(),
                    Type::Dyn | Type::Var(_) | Type::Never => Type::Dyn,
                    other => {
                        let s = self.show(&other);
                        self.err(format!(
                            "`await` solo se aplica a llamadas de funciones `async`, pero el valor es `{}`",
                            s
                        ));
                        other
                    }
                }
            }
            Expr::Lambda { params, body } => {
                self.push();
                let mut pts = Vec::new();
                for p in params {
                    let v = self.fresh();
                    self.declare(p, v.clone());
                    pts.push(v);
                }
                let bt = self.infer(body);
                self.pop();
                Type::Fn(pts, Box::new(bt))
            }
            Expr::List(items) => {
                let elem = self.fresh();
                for it in items {
                    let t = self.infer(it);
                    self.expect(&t, &elem, "elemento de la lista");
                }
                con("List", vec![elem])
            }
            Expr::Map(pairs) => {
                let k = self.fresh();
                let v = self.fresh();
                for (ke, ve) in pairs {
                    let kt = self.infer(ke);
                    self.expect(&kt, &k, "clave del mapa");
                    let vt = self.infer(ve);
                    self.expect(&vt, &v, "valor del mapa");
                }
                con("Map", vec![k, v])
            }
        }
    }

    pub(super) fn require_numeric(&mut self, t: &Type, what: &str) {
        match self.resolve(t) {
            Type::Con(n, a) if a.is_empty() && (n == "Int" || n == "Float") => {}
            Type::Var(_) | Type::Dyn | Type::Never => {}
            other => {
                let s = self.show(&other);
                self.err(format!("{}: se esperaba un número, pero es `{}`", what, s));
            }
        }
    }

    pub(super) fn binary(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr) -> Type {
        let lt = self.infer(lhs);
        let rt = self.infer(rhs);
        match op {
            BinOp::And | BinOp::Or => {
                self.expect(&lt, &con0("Bool"), "operando izquierdo de `and`/`or`");
                self.expect(&rt, &con0("Bool"), "operando derecho de `and`/`or`");
                con0("Bool")
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                self.expect(&rt, &lt, "comparación");
                con0("Bool")
            }
            BinOp::Add => {
                let l = self.resolve(&lt);
                if matches!(&l, Type::Con(n, a) if a.is_empty() && (n == "String" || n == "str")) {
                    self.expect(&rt, &lt, "suma de textos");
                    return con0("String");
                }
                self.expect(&rt, &lt, "suma");
                self.require_numeric(&lt, "suma");
                lt
            }
            _ => {
                self.expect(&rt, &lt, "operación aritmética");
                self.require_numeric(&lt, "operación aritmética");
                lt
            }
        }
    }
}
