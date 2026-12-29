use super::{LexError, Lexer, TokenKind};

impl Lexer {
    // ---------- indentación ----------

    /// Procesa el inicio de una línea lógica. Salta líneas vacías y de solo
    /// comentario. Devuelve false si llegó al fin del archivo.
    pub(super) fn handle_indentation(&mut self) -> Result<bool, LexError> {
        loop {
            let mut width = 0;
            while let Some(c) = self.peek() {
                match c {
                    ' ' => {
                        width += 1;
                        self.advance();
                    }
                    '\t' => return self.err("tabuladores no permitidos; usa espacios"),
                    _ => break,
                }
            }
            match self.peek() {
                None => return Ok(false),
                Some('\n') | Some('\r') => {
                    self.advance();
                }
                Some('#') => {
                    while let Some(c) = self.peek() {
                        if c == '\n' {
                            break;
                        }
                        self.advance();
                    }
                }
                Some(_) => {
                    let (line, col) = (self.line, self.col);
                    let top = *self.indents.last().unwrap();
                    if width > top {
                        self.indents.push(width);
                        self.push(TokenKind::Indent, line, col);
                    } else if width < top {
                        while *self.indents.last().unwrap() > width {
                            self.indents.pop();
                            self.push(TokenKind::Dedent, line, col);
                        }
                        if *self.indents.last().unwrap() != width {
                            return self.err("indentación inconsistente");
                        }
                    }
                    self.at_line_start = false;
                    return Ok(true);
                }
            }
        }
    }
}
