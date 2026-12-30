//! Hand-written lexer for the Go subset (v0.28.0). Std only.
//!
//! Performs Go's automatic semicolon insertion at newlines (when the previous
//! token can end a statement and we are not inside parentheses or brackets), so
//! the parser can treat every statement as `;`-terminated.

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Ident(String),
    Int(i64),
    Float(f64),
    Str(String),
    Rune(char),
    Punct(String),
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub line: usize,
    pub col: usize,
}

fn can_end_stmt(t: &Tok) -> bool {
    match t {
        Tok::Ident(_) | Tok::Int(_) | Tok::Float(_) | Tok::Str(_) | Tok::Rune(_) => true,
        Tok::Punct(p) => p == ")" || p == "]" || p == "}" || p == "++" || p == "--",
        Tok::Eof => false,
    }
}

struct Lexer {
    chars: Vec<char>,
    i: usize,
    line: usize,
    col: usize,
}

impl Lexer {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.i).copied()
    }
    fn peek_at(&self, n: usize) -> Option<char> {
        self.chars.get(self.i + n).copied()
    }
    fn bump(&mut self) -> Option<char> {
        let c = self.chars.get(self.i).copied();
        if let Some(ch) = c {
            self.i += 1;
            if ch == '\n' {
                self.line += 1;
                self.col = 1;
            } else {
                self.col += 1;
            }
        }
        c
    }
    fn err(&self, line: usize, col: usize, msg: &str) -> String {
        format!("line {}:{}: {}", line, col, msg)
    }

    fn read_escape(&mut self, line: usize, col: usize) -> Result<char, String> {
        // Self points right after the backslash
        let c = match self.bump() {
            Some(c) => c,
            None => return Err(self.err(line, col, "unterminated escape sequence")),
        };
        let out = match c {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            '\\' => '\\',
            '"' => '"',
            '\'' => '\'',
            'a' => '\u{07}',
            'b' => '\u{08}',
            'f' => '\u{0c}',
            'v' => '\u{0b}',
            '0' => '\0',
            'x' => {
                let mut v: u32 = 0;
                for _ in 0..2 {
                    let h = match self.bump() {
                        Some(h) => h,
                        None => return Err(self.err(line, col, "invalid \\x escape")),
                    };
                    let d = match h.to_digit(16) {
                        Some(d) => d,
                        None => return Err(self.err(line, col, "invalid \\x escape")),
                    };
                    v = v * 16 + d;
                }
                match char::from_u32(v) {
                    Some(ch) => ch,
                    None => return Err(self.err(line, col, "invalid \\x escape")),
                }
            }
            'u' => {
                let mut v: u32 = 0;
                for _ in 0..4 {
                    let h = match self.bump() {
                        Some(h) => h,
                        None => return Err(self.err(line, col, "invalid \\u escape")),
                    };
                    let d = match h.to_digit(16) {
                        Some(d) => d,
                        None => return Err(self.err(line, col, "invalid \\u escape")),
                    };
                    v = v * 16 + d;
                }
                match char::from_u32(v) {
                    Some(ch) => ch,
                    None => return Err(self.err(line, col, "invalid \\u escape")),
                }
            }
            other => {
                return Err(self.err(
                    line,
                    col,
                    &format!("unsupported escape sequence \\{}", other),
                ))
            }
        };
        Ok(out)
    }

    fn read_string(&mut self, line: usize, col: usize) -> Result<String, String> {
        let mut s = String::new();
        loop {
            let c = match self.bump() {
                Some(c) => c,
                None => return Err(self.err(line, col, "unterminated string literal")),
            };
            if c == '"' {
                break;
            }
            if c == '\n' {
                return Err(self.err(line, col, "unterminated string literal"));
            }
            if c == '\\' {
                let ch = self.read_escape(line, self.col.saturating_sub(1))?;
                s.push(ch);
            } else {
                s.push(c);
            }
        }
        Ok(s)
    }

    fn read_raw_string(&mut self, line: usize, col: usize) -> Result<String, String> {
        let mut s = String::new();
        loop {
            let c = match self.bump() {
                Some(c) => c,
                None => return Err(self.err(line, col, "unterminated raw string literal")),
            };
            if c == '`' {
                break;
            }
            if c != '\r' {
                s.push(c);
            }
        }
        Ok(s)
    }

    fn read_rune(&mut self, line: usize, col: usize) -> Result<char, String> {
        let c = match self.bump() {
            Some(c) => c,
            None => return Err(self.err(line, col, "unterminated rune literal")),
        };
        let ch = if c == '\\' {
            self.read_escape(line, self.col.saturating_sub(1))?
        } else if c == '\n' || c == '\'' {
            return Err(self.err(line, col, "invalid rune literal"));
        } else {
            c
        };
        match self.bump() {
            Some('\'') => Ok(ch),
            _ => Err(self.err(line, col, "invalid rune literal")),
        }
    }

    fn read_number(&mut self, line: usize, col: usize) -> Result<Tok, String> {
        let mut text = String::new();
        let first = self.peek().unwrap_or('0');
        if first == '0' {
            text.push(self.bump().unwrap_or('0'));
            match self.peek() {
                Some('x') | Some('X') => {
                    text.push(self.bump().unwrap_or('x'));
                    while let Some(c) = self.peek() {
                        if c.is_ascii_hexdigit() || c == '_' {
                            text.push(self.bump().unwrap_or('0'));
                        } else {
                            break;
                        }
                    }
                    let digits: String = text[2..].chars().filter(|c| *c != '_').collect();
                    return match i64::from_str_radix(&digits, 16) {
                        Ok(v) => Ok(Tok::Int(v)),
                        Err(_) => Err(self.err(line, col, "invalid hexadecimal literal")),
                    };
                }
                Some('b') | Some('B') => {
                    text.push(self.bump().unwrap_or('b'));
                    while let Some(c) = self.peek() {
                        if c == '0' || c == '1' || c == '_' {
                            text.push(self.bump().unwrap_or('0'));
                        } else {
                            break;
                        }
                    }
                    let digits: String = text[2..].chars().filter(|c| *c != '_').collect();
                    return match i64::from_str_radix(&digits, 2) {
                        Ok(v) => Ok(Tok::Int(v)),
                        Err(_) => Err(self.err(line, col, "invalid binary literal")),
                    };
                }
                Some('o') | Some('O') => {
                    text.push(self.bump().unwrap_or('o'));
                    while let Some(c) = self.peek() {
                        if ('0'..='7').contains(&c) || c == '_' {
                            text.push(self.bump().unwrap_or('0'));
                        } else {
                            break;
                        }
                    }
                    let digits: String = text[2..].chars().filter(|c| *c != '_').collect();
                    return match i64::from_str_radix(&digits, 8) {
                        Ok(v) => Ok(Tok::Int(v)),
                        Err(_) => Err(self.err(line, col, "invalid octal literal")),
                    };
                }
                _ => {}
            }
        } else {
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() || c == '_' {
                    text.push(self.bump().unwrap_or('0'));
                } else {
                    break;
                }
            }
        }
        let mut is_float = false;
        if self.peek() == Some('.') {
            is_float = true;
            text.push(self.bump().unwrap_or('.'));
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() || c == '_' {
                    text.push(self.bump().unwrap_or('0'));
                } else {
                    break;
                }
            }
        }
        if self.peek() == Some('e') || self.peek() == Some('E') {
            is_float = true;
            text.push(self.bump().unwrap_or('e'));
            if self.peek() == Some('+') || self.peek() == Some('-') {
                text.push(self.bump().unwrap_or('+'));
            }
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() {
                    text.push(self.bump().unwrap_or('0'));
                } else {
                    break;
                }
            }
        }
        let clean: String = text.chars().filter(|c| *c != '_').collect();
        if is_float {
            match clean.parse::<f64>() {
                Ok(v) => Ok(Tok::Float(v)),
                Err(_) => Err(self.err(line, col, "invalid float literal")),
            }
        } else {
            match clean.parse::<i64>() {
                Ok(v) => Ok(Tok::Int(v)),
                Err(_) => Err(self.err(line, col, "invalid integer literal")),
            }
        }
    }
}

fn is_ident_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}
fn is_ident_continue(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

pub fn tokenize(src: &str) -> Result<Vec<Token>, String> {
    let mut lx = Lexer {
        chars: src.chars().collect(),
        i: 0,
        line: 1,
        col: 1,
    };
    let mut out: Vec<Token> = Vec::new();
    let mut paren_depth: i32 = 0;
    let mut last_can_end = false;

    while lx.i < lx.chars.len() {
        let c = lx.chars[lx.i];
        let line = lx.line;
        let col = lx.col;
        if c == '\n' {
            if paren_depth == 0 && last_can_end {
                let dup = match out.last() {
                    Some(t) => matches!(&t.tok, Tok::Punct(p) if p == ";"),
                    None => false,
                };
                if !dup {
                    out.push(Token {
                        tok: Tok::Punct(";".to_string()),
                        line,
                        col,
                    });
                }
            }
            lx.bump();
            last_can_end = false;
            continue;
        }
        if c == ' ' || c == '\t' || c == '\r' {
            lx.bump();
            continue;
        }
        if c == '/' && lx.peek_at(1) == Some('/') {
            while let Some(ch) = lx.peek() {
                if ch == '\n' {
                    break;
                }
                lx.bump();
            }
            continue;
        }
        if c == '/' && lx.peek_at(1) == Some('*') {
            lx.bump();
            lx.bump();
            let mut closed = false;
            while lx.i < lx.chars.len() {
                if lx.peek() == Some('*') && lx.peek_at(1) == Some('/') {
                    lx.bump();
                    lx.bump();
                    closed = true;
                    break;
                }
                lx.bump();
            }
            if !closed {
                return Err(lx.err(line, col, "unterminated block comment"));
            }
            continue;
        }
        if is_ident_start(c) {
            let mut name = String::new();
            while let Some(ch) = lx.peek() {
                if is_ident_continue(ch) {
                    name.push(ch);
                    lx.bump();
                } else {
                    break;
                }
            }
            let tok = Tok::Ident(name);
            last_can_end = can_end_stmt(&tok);
            out.push(Token { tok, line, col });
            continue;
        }
        if c.is_ascii_digit() {
            let tok = lx.read_number(line, col)?;
            last_can_end = true;
            out.push(Token { tok, line, col });
            continue;
        }
        if c == '"' {
            lx.bump();
            let s = lx.read_string(line, col)?;
            let tok = Tok::Str(s);
            last_can_end = true;
            out.push(Token { tok, line, col });
            continue;
        }
        if c == '`' {
            lx.bump();
            let s = lx.read_raw_string(line, col)?;
            let tok = Tok::Str(s);
            last_can_end = true;
            out.push(Token { tok, line, col });
            continue;
        }
        if c == '\'' {
            lx.bump();
            let ch = lx.read_rune(line, col)?;
            let tok = Tok::Rune(ch);
            last_can_end = true;
            out.push(Token { tok, line, col });
            continue;
        }
        // Punctuation: longest match first.
        let rest: String = lx.chars[lx.i..lx.chars.len().min(lx.i + 3)]
            .iter()
            .collect();
        let mut matched: Option<&str> = None;
        for cand in [
            "...", "<<=", ">>=", "&^=", ":=", "==", "!=", "<=", ">=", "&&", "||", "++", "--", "+=",
            "-=", "*=", "/=", "%=", "<<", ">>", "&^", "<-", "(",
        ] {
            if rest.starts_with(cand) {
                matched = Some(cand);
                break;
            }
        }
        let p = match matched {
            Some(p) => p.to_string(),
            None => {
                if "()[]{}+-*/%<>=!&|^,;:.~".contains(c) {
                    c.to_string()
                } else {
                    return Err(lx.err(line, col, &format!("unexpected character '{}'", c)));
                }
            }
        };
        for _ in 0..p.chars().count() {
            lx.bump();
        }
        if p == "(" || p == "[" {
            paren_depth += 1;
        } else if p == ")" || p == "]" {
            paren_depth -= 1;
            if paren_depth < 0 {
                paren_depth = 0;
            }
        }
        let tok = Tok::Punct(p);
        last_can_end = can_end_stmt(&tok);
        out.push(Token { tok, line, col });
    }
    if last_can_end {
        out.push(Token {
            tok: Tok::Punct(";".to_string()),
            line: lx.line,
            col: lx.col,
        });
    }
    out.push(Token {
        tok: Tok::Eof,
        line: lx.line,
        col: lx.col,
    });
    Ok(out)
}
