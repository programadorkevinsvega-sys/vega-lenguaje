//! Backend x86-64 System V/Linux. Emite GNU assembler AT&T directamente
//! desde la IR tipada; nunca genera ni analiza código C.
use std::collections::HashMap;

use crate::ast::{BinOp, UnOp};
use crate::ir::{self, Expression, ExpressionKind, Function, Module, ScalarType, Statement};

const ARG_REGS: [&str; 6] = ["%rdi", "%rsi", "%rdx", "%rcx", "%r8", "%r9"];

pub fn generate(program: &crate::ast::Program) -> Result<String, Vec<String>> {
    let module = ir::lower(program)?;
    generate_ir(&module)
}

fn generate_ir(module: &Module) -> Result<String, Vec<String>> {
    let mut symbols = HashMap::new();
    let mut used_symbols = HashMap::new();
    for function in &module.functions {
        let asm_symbol = symbol(&function.name);
        if symbols.insert(function.name.clone(), asm_symbol.clone()).is_some()
            || used_symbols.insert(asm_symbol.clone(), function.name.clone()).is_some()
        {
            return Err(vec![format!("backend ASM: colisión de símbolo para '{}'", function.name)]);
        }
    }
    if !symbols.contains_key("main") {
        return Err(vec!["backend ASM: falta fn main()".into()]);
    }

    let mut output = String::from(
        ".section .rodata\n.Lvega_fmt_int:\n    .string \"%ld\\n\"\n.Lvega_fmt_bool:\n    .string \"%d\\n\"\n.text\n"
    );
    for (index, function) in module.functions.iter().enumerate() {
        let name = &symbols[&function.name];
        let mut emitter = Emitter::new(function, index, &symbols);
        emitter.emit().map_err(|error| vec![error])?;
        output.push_str(&format!("\n.globl {name}\n.type {name}, @function\n{name}:\n"));
        output.push_str(&emitter.out);
        output.push_str(&format!(
            "{}:\n    leave\n    ret\n.size {name}, .-{name}\n",
            emitter.return_label
        ));
    }
    output.push_str("\n.section .note.GNU-stack,\"\",@progbits\n");
    Ok(output)
}

fn symbol(name: &str) -> String {
    if name == "main" {
        return "main".into();
    }
    let suffix = name
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() || ch == '_' { ch } else { '_' })
        .collect::<String>();
    format!("vega_{suffix}")
}

fn offset(slot: usize) -> isize {
    -8 * (slot as isize + 1)
}

struct Emitter<'a> {
    function: &'a Function,
    function_index: usize,
    symbols: &'a HashMap<String, String>,
    out: String,
    labels: usize,
    stack_depth: usize,
    loops: Vec<(String, String)>,
    return_label: String,
}

impl<'a> Emitter<'a> {
    fn new(
        function: &'a Function,
        function_index: usize,
        symbols: &'a HashMap<String, String>,
    ) -> Self {
        Self {
            function,
            function_index,
            symbols,
            out: String::new(),
            labels: 0,
            stack_depth: 0,
            loops: Vec::new(),
            return_label: format!(".Lvega_{function_index}_return"),
        }
    }

    fn line(&mut self, value: &str) {
        self.out.push_str(value);
        self.out.push('\n');
    }

    fn label(&mut self, kind: &str) -> String {
        let label = format!(".Lvega_{}_{}_{}", self.function_index, kind, self.labels);
        self.labels += 1;
        label
    }

    fn emit(&mut self) -> Result<(), String> {
        self.line("    pushq %rbp");
        self.line("    movq %rsp, %rbp");
        let frame_bytes = self.function.locals.len().saturating_mul(8).div_ceil(16) * 16;
        if frame_bytes != 0 {
            self.line(&format!(concat!("    subq $", "{}, %rsp"), frame_bytes));
        }

        for (index, _) in self.function.params.iter().enumerate() {
            let register = ARG_REGS
                .get(index)
                .ok_or_else(|| "backend ASM: más de seis parámetros".to_string())?;
            self.line(&format!("    movq {register}, {}(%rbp)", offset(index)));
        }
        for statement in &self.function.body {
            self.emit_statement(statement)?;
        }
        if self.stack_depth != 0 {
            return Err(format!(
                "backend ASM: pila desequilibrada en '{}'",
                self.function.name
            ));
        }
        if self.function.return_type == ScalarType::Unit {
            self.line("    xorl %eax, %eax");
        }
        Ok(())
    }

    fn emit_statement(&mut self, statement: &Statement) -> Result<(), String> {
        match statement {
            Statement::Declare { slot, value } | Statement::Assign { slot, value } => {
                self.emit_expression(value)?;
                self.line(&format!("    movq %rax, {}(%rbp)", offset(*slot)));
            }
            Statement::Evaluate(expression) => self.emit_expression(expression)?,
            Statement::Return(value) => {
                if let Some(expression) = value {
                    self.emit_expression(expression)?;
                } else {
                    self.line("    xorl %eax, %eax");
                }
                self.line(&format!("    jmp {}", self.return_label));
            }
            Statement::If { branches, else_body } => {
                let end = self.label("if_end");
                for (condition, body) in branches {
                    let next = self.label("if_next");
                    self.emit_expression(condition)?;
                    self.line("    testq %rax, %rax");
                    self.line(&format!("    je {next}"));
                    for item in body {
                        self.emit_statement(item)?;
                    }
                    self.line(&format!("    jmp {end}"));
                    self.line(&format!("{next}:"));
                }
                if let Some(body) = else_body {
                    for item in body {
                        self.emit_statement(item)?;
                    }
                }
                self.line(&format!("{end}:"));
            }
            Statement::While { condition, body } => {
                let start = self.label("while_start");
                let end = self.label("while_end");
                self.line(&format!("{start}:"));
                self.emit_expression(condition)?;
                self.line("    testq %rax, %rax");
                self.line(&format!("    je {end}"));
                self.loops.push((start.clone(), end.clone()));
                for item in body {
                    self.emit_statement(item)?;
                }
                self.loops.pop();
                self.line(&format!("    jmp {start}"));
                self.line(&format!("{end}:"));
            }
            Statement::Break => {
                let end = self
                    .loops
                    .last()
                    .ok_or_else(|| "backend ASM: break sin bucle".to_string())?
                    .1
                    .clone();
                self.line(&format!("    jmp {end}"));
            }
            Statement::Continue => {
                let start = self
                    .loops
                    .last()
                    .ok_or_else(|| "backend ASM: continue sin bucle".to_string())?
                    .0
                    .clone();
                self.line(&format!("    jmp {start}"));
            }
        }
        Ok(())
    }

    fn emit_expression(&mut self, expression: &Expression) -> Result<(), String> {
        match &expression.kind {
            ExpressionKind::Int(value) => {
                self.line(&format!(concat!("    movabsq $", "{}, %rax"), value));
            }
            ExpressionKind::Bool(value) => {
                self.line(&format!(
                    concat!("    movq $", "{}, %rax"),
                    i32::from(*value)
                ));
            }
            ExpressionKind::Local(slot) => {
                self.line(&format!("    movq {}(%rbp), %rax", offset(*slot)));
            }
            ExpressionKind::Unary { op, value } => {
                self.emit_expression(value)?;
                match op {
                    UnOp::Neg => self.line("    negq %rax"),
                    UnOp::Not => {
                        self.line("    testq %rax, %rax");
                        self.line("    sete %al");
                        self.line("    movzbq %al, %rax");
                    }
                }
            }
            ExpressionKind::Binary { op, left, right } => {
                self.emit_binary(*op, left, right)?;
            }
            ExpressionKind::Call { name, args } => {
                let symbol = self
                    .symbols
                    .get(name)
                    .ok_or_else(|| format!("backend ASM: símbolo ausente para '{name}'"))?
                    .clone();
                self.emit_arguments(args)?;
                self.call(&symbol);
            }
            ExpressionKind::Print(value) => {
                self.emit_expression(value)?;
                self.line("    movq %rax, %rsi");
                let format_label = match value.ty {
                    ScalarType::Int => ".Lvega_fmt_int",
                    ScalarType::Bool => ".Lvega_fmt_bool",
                    ScalarType::Unit => {
                        return Err("backend ASM: print(Unit) inválido".into());
                    }
                };
                self.line(&format!("    leaq {format_label}(%rip), %rdi"));
                self.line("    xorl %eax, %eax");
                self.call("printf@PLT");
                self.line("    xorl %eax, %eax");
            }
        }
        Ok(())
    }

    fn emit_binary(
        &mut self,
        op: BinOp,
        left: &Expression,
        right: &Expression,
    ) -> Result<(), String> {
        if matches!(op, BinOp::And | BinOp::Or) {
            return self.emit_short_circuit(op, left, right);
        }
        self.emit_expression(left)?;
        self.line("    pushq %rax");
        self.stack_depth += 8;
        self.emit_expression(right)?;
        self.line("    movq %rax, %rcx");
        self.line("    popq %rax");
        self.stack_depth -= 8;

        match op {
            BinOp::Add => self.line("    addq %rcx, %rax"),
            BinOp::Sub => self.line("    subq %rcx, %rax"),
            BinOp::Mul => self.line("    imulq %rcx, %rax"),
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                self.line("    cmpq %rcx, %rax");
                let set_instruction = match op {
                    BinOp::Eq => "sete",
                    BinOp::Ne => "setne",
                    BinOp::Lt => "setl",
                    BinOp::Le => "setle",
                    BinOp::Gt => "setg",
                    BinOp::Ge => "setge",
                    _ => unreachable!(),
                };
                self.line(&format!("    {set_instruction} %al"));
                self.line("    movzbq %al, %rax");
            }
            _ => return Err("backend ASM: operación no válida en la IR escalar".into()),
        }
        Ok(())
    }

    fn emit_short_circuit(
        &mut self,
        op: BinOp,
        left: &Expression,
        right: &Expression,
    ) -> Result<(), String> {
        let short = self.label("logic_short");
        let end = self.label("logic_end");
        self.emit_expression(left)?;
        self.line("    testq %rax, %rax");
        if op == BinOp::And {
            self.line(&format!("    je {short}"));
            self.emit_expression(right)?;
            self.line("    testq %rax, %rax");
            self.line("    setne %al");
            self.line("    movzbq %al, %rax");
            self.line(&format!("    jmp {end}"));
            self.line(&format!("{short}:"));
            self.line("    xorl %eax, %eax");
        } else {
            self.line(&format!("    jne {short}"));
            self.emit_expression(right)?;
            self.line("    testq %rax, %rax");
            self.line("    setne %al");
            self.line("    movzbq %al, %rax");
            self.line(&format!("    jmp {end}"));
            self.line(&format!("{short}:"));
            self.line("    movq $1, %rax");
        }
        self.line(&format!("{end}:"));
        Ok(())
    }

    fn emit_arguments(&mut self, args: &[Expression]) -> Result<(), String> {
        if args.len() > ARG_REGS.len() {
            return Err("backend ASM: máximo seis argumentos por llamada en esta etapa".into());
        }
        for arg in args {
            self.emit_expression(arg)?;
            self.line("    pushq %rax");
            self.stack_depth += 8;
        }
        for index in (0..args.len()).rev() {
            self.line(&format!("    popq {}", ARG_REGS[index]));
            self.stack_depth -= 8;
        }
        Ok(())
    }

    fn call(&mut self, symbol: &str) {
        let pad = !self.stack_depth.is_multiple_of(16);
        if pad {
            self.line("    subq $8, %rsp");
        }
        self.line(&format!("    call {symbol}"));
        if pad {
            self.line("    addq $8, %rsp");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer::Lexer, parser::Parser};

    #[test]
    fn emite_asm_nativo_desde_ir() {
        let source = "fn add(a: Int, b: Int) -> Int:\n    return a + b\n\nfn main() -> Int:\n    print(add(19, 23))\n    return 0\n";
        let program = Parser::new(Lexer::new(source).tokenize().unwrap())
            .parse_program()
            .unwrap();
        let assembly = generate(&program).unwrap();
        assert!(assembly.contains(".globl main"));
        assert!(assembly.contains("addq %rcx, %rax"));
        assert!(assembly.contains("call vega_add"));
        assert!(assembly.contains("call printf@PLT"));
        assert!(assembly.contains(".note.GNU-stack"));
    }

    #[test]
    fn rechaza_strings_sin_tratarles_como_escalars() {
        let source = "fn main():\n    print(\"hola\")\n";
        let program = Parser::new(Lexer::new(source).tokenize().unwrap())
            .parse_program()
            .unwrap();
        assert!(generate(&program)
            .unwrap_err()
            .iter()
            .any(|error| error.contains("String")));
    }
}
