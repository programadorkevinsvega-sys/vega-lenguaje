use super::{keyword, LexError, Lexer, Token, TokenKind};

impl Lexer {
    // ---------- utilidades ----------

    pub(super) fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    pub(super) fn peek_at(&self, n: usize) -> Option<char> {
        self.chars.get(self.pos + n).copied()
    }

    pub(super) fn advance(&mut self) -> Option<char> {
        let c = self.chars.get(self.pos).copied()?;
        self.pos += 1;
        if c == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(c)
    }

    pub(super) fn err<T>(&self, msg: &str) -> Result<T, LexError> {
        Err(LexError {
            msg: msg.to_string(),
            line: self.line,
            col: self.col,
        })
    }

    pub(super) fn push(&mut self, kind: TokenKind, line: usize, col: usize) {
        self.tokens.push(Token { kind, line, col });
    }

    // ---------- tokens ----------

    pub(super) fn lex_token(&mut self, c: char) -> Result<(), LexError> {
        use TokenKind as K;
        let (line, col) = (self.line, self.col);
        match c {
            ' ' | '\t' | '\r' => {
                self.advance();
            }
            '#' => {
                while let Some(c) = self.peek() {
                    if c == '\n' {
                        break;
                    }
                    self.advance();
                }
            }
            '\n' => {
                self.advance();
                if self.depth == 0 {
                    let needs = matches!(self.tokens.last(), Some(t) if t.kind != K::Newline);
                    if needs {
                        self.push(K::Newline, line, col);
                    }
                    self.at_line_start = true;
                }
            }
            '"' => self.string(line, col)?,
            '0'..='9' => self.number(line, col)?,
            '(' => self.open(K::LParen, line, col),
            '[' => self.open(K::LBracket, line, col),
            '{' => self.open(K::LBrace, line, col),
            ')' => self.close(K::RParen, line, col)?,
            ']' => self.close(K::RBracket, line, col)?,
            '}' => self.close(K::RBrace, line, col)?,
            ',' => self.single(K::Comma, line, col),
            ':' => self.single(K::Colon, line, col),
            '.' => self.single(K::Dot, line, col),
            '?' => self.single(K::Question, line, col),
            '@' => self.single(K::At, line, col),
            '|' => self.single(K::Pipe, line, col),
            '+' => self.single(K::Plus, line, col),
            '*' => self.single(K::Star, line, col),
            '/' => self.single(K::Slash, line, col),
            '%' => self.single(K::Percent, line, col),
            '-' => self.pair('>', K::Arrow, K::Minus, line, col),
            '=' => self.pair('=', K::EqEq, K::Eq, line, col),
            '<' => self.pair('=', K::Le, K::Lt, line, col),
            '>' => self.pair('=', K::Ge, K::Gt, line, col),
            '!' => {
                self.advance();
                if self.peek() == Some('=') {
                    self.advance();
                    self.push(K::NotEq, line, col);
                } else {
                    return self.err("'!' solo es válido como '!='; usa 'not'");
                }
            }
            c if c.is_alphabetic() || c == '_' => self.ident(line, col),
            other => return self.err(&format!("carácter inesperado '{}'", other)),
        }
        Ok(())
    }

    fn single(&mut self, kind: TokenKind, line: usize, col: usize) {
        self.advance();
        self.push(kind, line, col);
    }

    fn open(&mut self, kind: TokenKind, line: usize, col: usize) {
        self.depth += 1;
        self.single(kind, line, col);
    }

    fn close(&mut self, kind: TokenKind, line: usize, col: usize) -> Result<(), LexError> {
        if self.depth == 0 {
            return self.err("cierre sin apertura");
        }
        self.depth -= 1;
        self.single(kind, line, col);
        Ok(())
    }

    fn pair(&mut self, second: char, two: TokenKind, one: TokenKind, line: usize, col: usize) {
        self.advance();
        if self.peek() == Some(second) {
            self.advance();
            self.push(two, line, col);
        } else {
            self.push(one, line, col);
        }
    }

    fn ident(&mut self, line: usize, col: usize) {
        let mut s = String::new();
        while let Some(c) = self.peek() {
            if c.is_alphanumeric() || c == '_' {
                s.push(c);
                self.advance();
            } else {
                break;
            }
        }
        let kind = match keyword(&s) {
            Some(k) => k,
            None => TokenKind::Ident(s),
        };
        self.push(kind, line, col);
    }

    fn number(&mut self, line: usize, col: usize) -> Result<(), LexError> {
        let mut text = String::new();
        let mut is_float = false;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                text.push(c);
                self.advance();
            } else if c == '_' {
                self.advance();
            } else if c == '.' && !is_float && self.peek_at(1).is_some_and(|d| d.is_ascii_digit()) {
                is_float = true;
                text.push(c);
                self.advance();
            } else {
                break;
            }
        }
        if is_float {
            match text.parse::<f64>() {
                Ok(v) => self.push(TokenKind::Float(v), line, col),
                Err(_) => return self.err("número flotante inválido"),
            }
        } else {
            match text.parse::<i64>() {
                Ok(v) => self.push(TokenKind::Int(v), line, col),
                Err(_) => return self.err("entero fuera de rango"),
            }
        }
        Ok(())
    }

    fn string(&mut self, line: usize, col: usize) -> Result<(), LexError> {
        self.advance(); // comilla inicial
        let mut s = String::new();
        loop {
            match self.advance() {
                None | Some('\n') => {
                    return Err(LexError {
                        msg: "string sin cerrar".to_string(),
                        line,
                        col,
                    })
                }
                Some('"') => break,
                Some('\\') => match self.advance() {
                    Some('n') => s.push('\n'),
                    Some('t') => s.push('\t'),
                    Some('r') => s.push('\r'),
                    Some('0') => s.push('\0'),
                    Some('"') => s.push('"'),
                    Some('\\') => s.push('\\'),
                    _ => return self.err("secuencia de escape desconocida"),
                },
                Some(c) => s.push(c),
            }
        }
        self.push(TokenKind::Str(s), line, col);
        Ok(())
    }
}
