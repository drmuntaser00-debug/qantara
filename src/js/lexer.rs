//! Hand-written lexer for the JavaScript subset (no external crates, v0.25.0).
//!
//! Produces tokens with 1-based line and column so diagnostics can point at
//! the exact place in the source. Template literals carry their `${...}`
//! expressions as nested token lists, tokenized with the same rules.

#[derive(Clone, Debug, PartialEq)]
pub enum TplPiece {
    Text(String),
    Tokens(Vec<Token>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Ident(String),
    Num(f64),
    Str(String),
    Template(Vec<TplPiece>),
    True,
    False,
    Null,
    Undefined,
    KwLet,
    KwConst,
    KwVar,
    KwFunction,
    KwReturn,
    KwIf,
    KwElse,
    KwWhile,
    KwFor,
    KwOf,
    KwIn,
    KwBreak,
    KwContinue,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    StarStar,
    PlusPlus,
    MinusMinus,
    Eq,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,
    EqEq,
    NotEq,
    EqEqEq,
    NotEqEq,
    Lt,
    Le,
    Gt,
    Ge,
    AndAnd,
    OrOr,
    Bang,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Semi,
    Comma,
    Dot,
    Ellipsis,
    Colon,
    Question,
    Arrow,
    Eof,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: Tok,
    pub line: usize,
    pub col: usize,
}

pub fn tokenize(source: &str) -> Result<Vec<Token>, String> {
    let mut lx = Lexer {
        chars: source.chars().collect(),
        pos: 0,
        line: 1,
        col: 1,
    };
    lx.lex_all()
}

struct Lexer {
    chars: Vec<char>,
    pos: usize,
    line: usize,
    col: usize,
}

impl Lexer {
    fn eof(&self) -> bool {
        self.pos >= self.chars.len()
    }

    fn peek(&self) -> char {
        if self.pos < self.chars.len() {
            self.chars[self.pos]
        } else {
            '\0'
        }
    }

    fn peek_at(&self, off: usize) -> char {
        if self.pos + off < self.chars.len() {
            self.chars[self.pos + off]
        } else {
            '\0'
        }
    }

    fn bump(&mut self) -> char {
        let c = if self.pos < self.chars.len() {
            self.chars[self.pos]
        } else {
            '\0'
        };
        if c == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        self.pos += 1;
        c
    }

    fn fail<T>(&self, line: usize, col: usize, msg: &str) -> Result<T, String> {
        Err(format!("line {}:{}: {}", line, col, msg))
    }

    fn skip_ws(&mut self) -> Result<(), String> {
        loop {
            if self.eof() {
                return Ok(());
            }
            let c = self.peek();
            if c == ' ' || c == '\t' || c == '\r' || c == '\n' {
                self.bump();
            } else if c == '/' && self.peek_at(1) == '/' {
                while !self.eof() && self.peek() != '\n' {
                    self.bump();
                }
            } else if c == '/' && self.peek_at(1) == '*' {
                let (l, cl) = (self.line, self.col);
                self.bump();
                self.bump();
                loop {
                    if self.eof() {
                        return self.fail(l, cl, "unterminated block comment");
                    }
                    if self.peek() == '*' && self.peek_at(1) == '/' {
                        self.bump();
                        self.bump();
                        break;
                    }
                    self.bump();
                }
            } else {
                return Ok(());
            }
        }
    }

    fn lex_all(&mut self) -> Result<Vec<Token>, String> {
        let mut out = Vec::new();
        loop {
            self.skip_ws()?;
            if self.eof() {
                break;
            }
            out.push(self.next_token()?);
        }
        out.push(Token {
            kind: Tok::Eof,
            line: self.line,
            col: self.col,
        });
        Ok(out)
    }

    fn lex_ident(&mut self) -> String {
        let mut s = String::new();
        while !self.eof() {
            let ch = self.peek();
            if ch.is_alphanumeric() || ch == '_' || ch == '$' {
                s.push(ch);
                self.bump();
            } else {
                break;
            }
        }
        s
    }

    fn lex_number(&mut self) -> String {
        let mut s = String::new();
        while !self.eof() && (self.peek().is_ascii_digit() || self.peek() == '_') {
            let ch = self.peek();
            if ch != '_' {
                s.push(ch);
            }
            self.bump();
        }
        if self.peek() == '.' && self.peek_at(1) != '.' {
            s.push('.');
            self.bump();
            while !self.eof() && self.peek().is_ascii_digit() {
                s.push(self.bump());
            }
        }
        if self.peek() == 'e' || self.peek() == 'E' {
            let next = self.peek_at(1);
            let exp_ok = next.is_ascii_digit()
                || ((next == '+' || next == '-') && self.peek_at(2).is_ascii_digit());
            if exp_ok {
                s.push(self.bump());
                if self.peek() == '+' || self.peek() == '-' {
                    s.push(self.bump());
                }
                while !self.eof() && self.peek().is_ascii_digit() {
                    s.push(self.bump());
                }
            }
        }
        s
    }

    fn lex_string(&mut self, quote: char) -> Result<String, String> {
        let (line, col) = (self.line, self.col);
        self.bump();
        let mut s = String::new();
        loop {
            if self.eof() {
                return self.fail(line, col, "unterminated string literal");
            }
            let c = self.bump();
            if c == quote {
                break;
            }
            if c == '\\' {
                if self.eof() {
                    return self.fail(line, col, "unterminated string literal");
                }
                let e = self.bump();
                match e {
                    'n' => s.push('\n'),
                    't' => s.push('\t'),
                    'r' => s.push('\r'),
                    '0' => s.push('\0'),
                    '\\' => s.push('\\'),
                    '\'' => s.push('\''),
                    '"' => s.push('"'),
                    '`' => s.push('`'),
                    '$' => s.push('$'),
                    '\n' => {}
                    other => s.push(other),
                }
            } else if c == '\n' {
                return self.fail(line, col, "unterminated string literal");
            } else {
                s.push(c);
            }
        }
        Ok(s)
    }

    fn lex_template(&mut self) -> Result<Vec<TplPiece>, String> {
        let (tline, tcol) = (self.line, self.col);
        let mut parts: Vec<TplPiece> = Vec::new();
        let mut text = String::new();
        loop {
            if self.eof() {
                return self.fail(tline, tcol, "unterminated template literal");
            }
            let c = self.peek();
            if c == '`' {
                self.bump();
                break;
            }
            if c == '\\' {
                self.bump();
                if self.eof() {
                    return self.fail(tline, tcol, "unterminated template literal");
                }
                let e = self.bump();
                match e {
                    'n' => text.push('\n'),
                    't' => text.push('\t'),
                    'r' => text.push('\r'),
                    '`' => text.push('`'),
                    '$' => text.push('$'),
                    '\\' => text.push('\\'),
                    other => text.push(other),
                }
                continue;
            }
            if c == '$' && self.peek_at(1) == '{' {
                self.bump();
                self.bump();
                if !text.is_empty() {
                    parts.push(TplPiece::Text(std::mem::take(&mut text)));
                }
                let mut toks: Vec<Token> = Vec::new();
                let mut depth: usize = 0;
                loop {
                    self.skip_ws()?;
                    if self.eof() {
                        return self.fail(tline, tcol, "unterminated template literal");
                    }
                    if self.peek() == '}' && depth == 0 {
                        self.bump();
                        break;
                    }
                    let t = self.next_token()?;
                    match t.kind {
                        Tok::LBrace => depth += 1,
                        Tok::RBrace => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                    toks.push(t);
                }
                let (eline, ecol) = match toks.last() {
                    Some(t) => (t.line, t.col),
                    None => (self.line, self.col),
                };
                toks.push(Token {
                    kind: Tok::Eof,
                    line: eline,
                    col: ecol,
                });
                parts.push(TplPiece::Tokens(toks));
                continue;
            }
            text.push(self.bump());
        }
        if !text.is_empty() {
            parts.push(TplPiece::Text(text));
        }
        Ok(parts)
    }

    fn next_token(&mut self) -> Result<Token, String> {
        let (line, col) = (self.line, self.col);
        let c = self.peek();

        if c.is_alphabetic() || c == '_' || c == '$' {
            let s = self.lex_ident();
            let kind = match s.as_str() {
                "true" => Tok::True,
                "false" => Tok::False,
                "null" => Tok::Null,
                "undefined" => Tok::Undefined,
                "let" => Tok::KwLet,
                "const" => Tok::KwConst,
                "var" => Tok::KwVar,
                "function" => Tok::KwFunction,
                "return" => Tok::KwReturn,
                "if" => Tok::KwIf,
                "else" => Tok::KwElse,
                "while" => Tok::KwWhile,
                "for" => Tok::KwFor,
                "of" => Tok::KwOf,
                "in" => Tok::KwIn,
                "break" => Tok::KwBreak,
                "continue" => Tok::KwContinue,
                _ => Tok::Ident(s),
            };
            return Ok(Token { kind, line, col });
        }

        if c.is_ascii_digit() || (c == '.' && self.peek_at(1).is_ascii_digit()) {
            let s = self.lex_number();
            return match s.parse::<f64>() {
                Ok(n) => Ok(Token {
                    kind: Tok::Num(n),
                    line,
                    col,
                }),
                Err(_) => self.fail(line, col, "bad number literal"),
            };
        }

        if c == '"' || c == '\'' {
            let s = self.lex_string(c)?;
            return Ok(Token {
                kind: Tok::Str(s),
                line,
                col,
            });
        }

        if c == '`' {
            self.bump();
            let parts = self.lex_template()?;
            return Ok(Token {
                kind: Tok::Template(parts),
                line,
                col,
            });
        }

        self.bump();
        let kind = match c {
            '+' => {
                if self.peek() == '+' {
                    self.bump();
                    Tok::PlusPlus
                } else if self.peek() == '=' {
                    self.bump();
                    Tok::PlusEq
                } else {
                    Tok::Plus
                }
            }
            '-' => {
                if self.peek() == '-' {
                    self.bump();
                    Tok::MinusMinus
                } else if self.peek() == '=' {
                    self.bump();
                    Tok::MinusEq
                } else {
                    Tok::Minus
                }
            }
            '*' => {
                if self.peek() == '*' {
                    self.bump();
                    Tok::StarStar
                } else if self.peek() == '=' {
                    self.bump();
                    Tok::StarEq
                } else {
                    Tok::Star
                }
            }
            '/' => {
                if self.peek() == '=' {
                    self.bump();
                    Tok::SlashEq
                } else {
                    Tok::Slash
                }
            }
            '%' => {
                if self.peek() == '=' {
                    self.bump();
                    Tok::PercentEq
                } else {
                    Tok::Percent
                }
            }
            '=' => {
                if self.peek() == '=' {
                    self.bump();
                    if self.peek() == '=' {
                        self.bump();
                        Tok::EqEqEq
                    } else {
                        Tok::EqEq
                    }
                } else if self.peek() == '>' {
                    self.bump();
                    Tok::Arrow
                } else {
                    Tok::Eq
                }
            }
            '!' => {
                if self.peek() == '=' {
                    self.bump();
                    if self.peek() == '=' {
                        self.bump();
                        Tok::NotEqEq
                    } else {
                        Tok::NotEq
                    }
                } else {
                    Tok::Bang
                }
            }
            '<' => {
                if self.peek() == '=' {
                    self.bump();
                    Tok::Le
                } else {
                    Tok::Lt
                }
            }
            '>' => {
                if self.peek() == '=' {
                    self.bump();
                    Tok::Ge
                } else {
                    Tok::Gt
                }
            }
            '&' => {
                if self.peek() == '&' {
                    self.bump();
                    Tok::AndAnd
                } else {
                    return self.fail(
                        line,
                        col,
                        "unexpected character '&' (bitwise operators are not supported)",
                    );
                }
            }
            '|' => {
                if self.peek() == '|' {
                    self.bump();
                    Tok::OrOr
                } else {
                    return self.fail(
                        line,
                        col,
                        "unexpected character '|' (bitwise operators are not supported)",
                    );
                }
            }
            '(' => Tok::LParen,
            ')' => Tok::RParen,
            '{' => Tok::LBrace,
            '}' => Tok::RBrace,
            '[' => Tok::LBracket,
            ']' => Tok::RBracket,
            ';' => Tok::Semi,
            ',' => Tok::Comma,
            '.' => {
                if self.peek() == '.' && self.peek_at(1) == '.' {
                    self.bump();
                    self.bump();
                    Tok::Ellipsis
                } else {
                    Tok::Dot
                }
            }
            ':' => Tok::Colon,
            '?' => Tok::Question,
            other => {
                return self.fail(line, col, &format!("unexpected character '{}'", other));
            }
        };
        Ok(Token { kind, line, col })
    }
}
