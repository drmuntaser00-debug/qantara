#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Name(String),
    Int(i64),
    Float(f64),
    Str(String),
    FStr(String),
    KwIf,
    KwElif,
    KwElse,
    KwWhile,
    KwFor,
    KwIn,
    KwDef,
    KwReturn,
    KwPass,
    KwBreak,
    KwContinue,
    KwAnd,
    KwOr,
    KwNot,
    KwTrue,
    KwFalse,
    KwNone,
    KwClass,
    KwImport,
    KwFrom,
    KwAs,
    KwTry,
    KwExcept,
    KwWith,
    KwLambda,
    KwGlobal,
    KwNonlocal,
    KwIs,
    KwYield,
    KwRaise,
    KwFinally,
    Plus,
    Minus,
    Star,
    Pow,
    Slash,
    FloorDiv,
    Percent,
    Assign,
    PlusAssign,
    MinusAssign,
    StarAssign,
    PowAssign,
    SlashAssign,
    FloorDivAssign,
    Pipe,
    PipeAssign,
    Ampersand,
    AmpAssign,
    Caret,
    CaretAssign,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Colon,
    Dot,
    At,
    Newline,
    Indent,
    Dedent,
    Eof,
}

/// Turn indentation-based source into a flat token stream.
pub fn tokenize(src: &str) -> Result<Vec<Token>, String> {
    let (toks, _lines) = tokenize_with_lines(src)?;
    Ok(toks)
}

/// Like tokenize, also returning the source line of each token.
pub fn tokenize_with_lines(src: &str) -> Result<(Vec<Token>, Vec<usize>), String> {
    let mut out: Vec<Token> = Vec::new();
    let mut out_lines: Vec<usize> = Vec::new();
    let mut indents: Vec<usize> = vec![0];
    for (i, raw) in src.lines().enumerate() {
        let ln = i + 1;
        if raw.contains('\t') {
            return Err(format!("line {}: tab indentation is not supported, use spaces", ln));
        }
        let line = strip_comment(raw).map_err(|e| format!("line {}: {}", ln, e))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if indent > *indents.last().unwrap() {
            indents.push(indent);
            out.push(Token::Indent);
            out_lines.push(ln);
        } else {
            while indent < *indents.last().unwrap() {
                indents.pop();
                out.push(Token::Dedent);
                out_lines.push(ln);
            }
            if indent != *indents.last().unwrap() {
                return Err(format!("line {}: inconsistent indentation", ln));
            }
        }
        let toks = tokenize_line(trimmed, ln)?;
        for t in toks {
            out.push(t);
            out_lines.push(ln);
        }
        out.push(Token::Newline);
        out_lines.push(ln);
    }
    let last_ln = src.lines().count().max(1);
    while indents.len() > 1 {
        indents.pop();
        out.push(Token::Dedent);
        out_lines.push(last_ln);
    }
    out.push(Token::Eof);
    out_lines.push(last_ln);
    Ok((out, out_lines))
}

/// Tokenize a single expression (used for f-string interpolation parts).
pub fn tokenize_expr(src: &str) -> Result<Vec<Token>, String> {
    let mut toks = tokenize_line(src.trim(), 0)?;
    toks.push(Token::Eof);
    Ok(toks)
}

fn strip_comment(line: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in line.chars() {
        if escaped {
            out.push(c);
            escaped = false;
            continue;
        }
        match quote {
            Some(q) => {
                out.push(c);
                if c == '\\' {
                    escaped = true;
                } else if c == q {
                    quote = None;
                }
            }
            None => {
                if c == '#' {
                    break;
                }
                if c == '\'' || c == '"' {
                    quote = Some(c);
                }
                out.push(c);
            }
        }
    }
    if quote.is_some() {
        return Err("unterminated string".to_string());
    }
    Ok(out)
}

fn read_string(chars: &[char], start: usize, ln: usize) -> Result<(String, usize), String> {
    let q = chars[start];
    let mut i = start + 1;
    let mut s2 = String::new();
    loop {
        if i >= chars.len() {
            return Err(format!("line {}: unterminated string", ln));
        }
        let ch = chars[i];
        if ch == '\\' {
            i += 1;
            if i >= chars.len() {
                return Err(format!("line {}: unterminated string", ln));
            }
            let e = chars[i];
            match e {
                'n' => s2.push('\n'),
                't' => s2.push('\t'),
                'r' => s2.push('\r'),
                '\\' => s2.push('\\'),
                '\'' => s2.push('\''),
                '"' => s2.push('"'),
                other => {
                    s2.push('\\');
                    s2.push(other);
                }
            }
            i += 1;
        } else if ch == q {
            i += 1;
            break;
        } else {
            s2.push(ch);
            i += 1;
        }
    }
    Ok((s2, i))
}

fn tokenize_line(s: &str, ln: usize) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    let mut out = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c == ' ' {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            let mut has_dot = false;
            while i < chars.len() {
                let d = chars[i];
                if d.is_ascii_digit() {
                    i += 1;
                } else if d == '.' && !has_dot && i + 1 < chars.len() && chars[i + 1].is_ascii_digit() {
                    has_dot = true;
                    i += 1;
                } else {
                    break;
                }
            }
            let text: String = chars[start..i].iter().collect();
            if has_dot {
                let v: f64 = text
                    .parse()
                    .map_err(|_| format!("line {}: bad number {}", ln, text))?;
                out.push(Token::Float(v));
            } else {
                let v: i64 = text.parse().map_err(|_| {
                    if text.chars().all(|c| c.is_ascii_digit()) {
                        format!(
                            "line {}: integer literal {} does not fit in i64; big integers are not supported yet",
                            ln, text
                        )
                    } else {
                        format!("line {}: bad number {}", ln, text)
                    }
                })?;
                out.push(Token::Int(v));
            }
            continue;
        }
        if (c == 'f' || c == 'F')
            && i + 1 < chars.len()
            && (chars[i + 1] == '"' || chars[i + 1] == '\'')
        {
            let (s2, ni) = read_string(&chars, i + 1, ln)?;
            out.push(Token::FStr(s2));
            i = ni;
            continue;
        }
        if c == '"' || c == '\'' {
            let (s2, ni) = read_string(&chars, i, ln)?;
            out.push(Token::Str(s2));
            i = ni;
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let t = match word.as_str() {
                "if" => Token::KwIf,
                "elif" => Token::KwElif,
                "else" => Token::KwElse,
                "while" => Token::KwWhile,
                "for" => Token::KwFor,
                "in" => Token::KwIn,
                "def" => Token::KwDef,
                "return" => Token::KwReturn,
                "pass" => Token::KwPass,
                "break" => Token::KwBreak,
                "continue" => Token::KwContinue,
                "and" => Token::KwAnd,
                "or" => Token::KwOr,
                "not" => Token::KwNot,
                "True" => Token::KwTrue,
                "False" => Token::KwFalse,
                "None" => Token::KwNone,
                "class" => Token::KwClass,
                "import" => Token::KwImport,
                "from" => Token::KwFrom,
                "as" => Token::KwAs,
                "try" => Token::KwTry,
                "except" => Token::KwExcept,
                "with" => Token::KwWith,
                "lambda" => Token::KwLambda,
                "global" => Token::KwGlobal,
                "nonlocal" => Token::KwNonlocal,
                "is" => Token::KwIs,
                "yield" => Token::KwYield,
                "raise" => Token::KwRaise,
                "finally" => Token::KwFinally,
                _ => Token::Name(word),
            };
            out.push(t);
            continue;
        }
        if c == '*' && i + 1 < chars.len() && chars[i + 1] == '*' {
            if i + 2 < chars.len() && chars[i + 2] == '=' {
                out.push(Token::PowAssign);
                i += 3;
            } else {
                out.push(Token::Pow);
                i += 2;
            }
            continue;
        }
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            if i + 2 < chars.len() && chars[i + 2] == '=' {
                out.push(Token::FloorDivAssign);
                i += 3;
            } else {
                out.push(Token::FloorDiv);
                i += 2;
            }
            continue;
        }
        if i + 1 < chars.len() {
            let two = (c, chars[i + 1]);
            let t2 = match two {
                ('=', '=') => Some(Token::Eq),
                ('!', '=') => Some(Token::Ne),
                ('<', '=') => Some(Token::Le),
                ('>', '=') => Some(Token::Ge),
                ('+', '=') => Some(Token::PlusAssign),
                ('-', '=') => Some(Token::MinusAssign),
                ('*', '=') => Some(Token::StarAssign),
                ('/', '=') => Some(Token::SlashAssign),
                ('|', '=') => Some(Token::PipeAssign),
                ('&', '=') => Some(Token::AmpAssign),
                ('^', '=') => Some(Token::CaretAssign),
                _ => None,
            };
            if let Some(t) = t2 {
                out.push(t);
                i += 2;
                continue;
            }
        }
        let t = match c {
            '+' => Token::Plus,
            '-' => Token::Minus,
            '*' => Token::Star,
            '/' => Token::Slash,
            '%' => Token::Percent,
            '|' => Token::Pipe,
            '&' => Token::Ampersand,
            '^' => Token::Caret,
            '=' => Token::Assign,
            '<' => Token::Lt,
            '>' => Token::Gt,
            '(' => Token::LParen,
            ')' => Token::RParen,
            '[' => Token::LBracket,
            ']' => Token::RBracket,
            '{' => Token::LBrace,
            '}' => Token::RBrace,
            ',' => Token::Comma,
            ':' => Token::Colon,
            '.' => Token::Dot,
            '@' => Token::At,
            _ => return Err(format!("line {}: unexpected character '{}'", ln, c)),
        };
        out.push(t);
        i += 1;
    }
    Ok(out)
}
