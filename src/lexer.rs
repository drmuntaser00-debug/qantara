#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Name(String),
    Int(i64),
    BigInt(String),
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
    KwAssert,
    KwFinally,
    KwMatch,
    KwCase,
    Arrow,
    Plus,
    Minus,
    Star,
    Pow,
    Tilde,
    Ellipsis,
    Imag(f64),
    Slash,
    FloorDiv,
    Percent,
    PercentAssign,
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
    let (toks, _spans) = tokenize_with_spans(src)?;
    Ok(toks)
}

fn is_keyword(word: &str) -> Option<Token> {
    Some(match word {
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
        "assert" => Token::KwAssert,
        "finally" => Token::KwFinally,
        _ => return None,
    })
}

fn read_quoted(
    chars: &[char],
    start: usize,
    ln: &mut usize,
    triple: bool,
    start_col: usize,
    line_start: &mut usize,
    raw: bool,
) -> Result<(String, usize), String> {
    let q = chars[start];
    let mut i = start + if triple { 3 } else { 1 };
    let mut s2 = String::new();
    loop {
        if i >= chars.len() {
            return Err(format!("line {}:{}: unterminated string", *ln, start_col));
        }
        let ch = chars[i];
        if triple && ch == q && i + 2 < chars.len() && chars[i + 1] == q && chars[i + 2] == q {
            i += 3;
            break;
        }
        if !triple && ch == q {
            i += 1;
            break;
        }
        if ch == '\n' {
            if !triple {
                return Err(format!("line {}:{}: unterminated string", *ln, start_col));
            }
            s2.push('\n');
            *ln += 1;
            i += 1;
            *line_start = i;
            continue;
        }
        if ch == '\\' {
            if i + 1 >= chars.len() {
                return Err(format!("line {}:{}: unterminated string", *ln, start_col));
            }
            let e = chars[i + 1];
            if raw {
                s2.push('\\');
                s2.push(e);
                if e == '\n' {
                    *ln += 1;
                    *line_start = i + 2;
                }
                i += 2;
                continue;
            }
            match e {
                'n' => s2.push('\n'),
                't' => s2.push('\t'),
                'r' => s2.push('\r'),
                '\\' => s2.push('\\'),
                '\'' => s2.push('\''),
                '"' => s2.push('"'),
                '\n' => {
                    s2.push('\n');
                    if triple {
                        *ln += 1;
                        *line_start = i + 2;
                    }
                }
                other => {
                    s2.push('\\');
                    s2.push(other);
                }
            }
            i += 2;
            continue;
        }
        s2.push(ch);
        i += 1;
    }
    Ok((s2, i))
}

/// Scan a Python f-string (including 3.12+ nested quotes inside {expr}).
/// Literal text escapes are decoded (unless raw); expression text is kept
/// verbatim so the expression tokenizer can decode its own strings.
fn read_fstring(
    chars: &[char],
    start: usize,
    ln: &mut usize,
    triple: bool,
    start_col: usize,
    line_start: &mut usize,
    raw: bool,
) -> Result<(String, usize), String> {
    let q = chars[start];
    let mut i = start + if triple { 3 } else { 1 };
    let mut out = String::new();
    let mut depth: i32 = 0;
    loop {
        if i >= chars.len() {
            return Err(format!("line {}:{}: unterminated f-string", *ln, start_col));
        }
        let ch = chars[i];
        if depth == 0 {
            if triple && ch == q && i + 2 < chars.len() && chars[i + 1] == q && chars[i + 2] == q {
                i += 3;
                break;
            }
            if !triple && ch == q {
                i += 1;
                break;
            }
            if ch == '\n' {
                if !triple {
                    return Err(format!("line {}:{}: unterminated f-string", *ln, start_col));
                }
                out.push('\n');
                *ln += 1;
                i += 1;
                *line_start = i;
                continue;
            }
            if ch == '\\' {
                if i + 1 >= chars.len() {
                    return Err(format!("line {}:{}: unterminated f-string", *ln, start_col));
                }
                let e = chars[i + 1];
                if raw {
                    out.push('\\');
                    out.push(e);
                    if e == '\n' {
                        *ln += 1;
                        *line_start = i + 2;
                    }
                    i += 2;
                    continue;
                }
                match e {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    '\\' => out.push('\\'),
                    '\'' => out.push('\''),
                    '"' => out.push('"'),
                    '\n' => {
                        out.push('\n');
                        if triple {
                            *ln += 1;
                            *line_start = i + 2;
                        }
                    }
                    other => {
                        out.push('\\');
                        out.push(other);
                    }
                }
                i += 2;
                continue;
            }
            if ch == '{' {
                if i + 1 < chars.len() && chars[i + 1] == '{' {
                    out.push('{');
                    out.push('{');
                    i += 2;
                    continue;
                }
                out.push('{');
                depth = 1;
                i += 1;
                continue;
            }
            if ch == '}' {
                if i + 1 < chars.len() && chars[i + 1] == '}' {
                    out.push('}');
                    out.push('}');
                    i += 2;
                    continue;
                }
                out.push('}');
                i += 1;
                continue;
            }
            out.push(ch);
            i += 1;
            continue;
        }
        // Inside a replacement field: handle nested strings.
        if ch == '"' || ch == '\'' {
            let nq = ch;
            let ntriple = i + 2 < chars.len() && chars[i + 1] == nq && chars[i + 2] == nq;
            out.push(ch);
            i += 1;
            if ntriple {
                out.push(nq);
                out.push(nq);
                i += 2;
            }
            loop {
                if i >= chars.len() {
                    return Err(format!("line {}:{}: unterminated string in f-string", *ln, start_col));
                }
                let c = chars[i];
                if ntriple && c == nq && i + 2 < chars.len() && chars[i + 1] == nq && chars[i + 2] == nq {
                    out.push(c);
                    out.push(nq);
                    out.push(nq);
                    i += 3;
                    break;
                }
                if !ntriple && c == nq {
                    out.push(c);
                    i += 1;
                    break;
                }
                if c == '\\' {
                    if i + 1 >= chars.len() {
                        return Err(format!("line {}:{}: unterminated string in f-string", *ln, start_col));
                    }
                    let e = chars[i + 1];
                    out.push('\\');
                    out.push(e);
                    if e == '\n' {
                        *ln += 1;
                        *line_start = i + 2;
                    }
                    i += 2;
                    continue;
                }
                if c == '\n' {
                    if !ntriple {
                        return Err(format!("line {}:{}: unterminated string in f-string", *ln, start_col));
                    }
                    *ln += 1;
                    *line_start = i + 1;
                }
                out.push(c);
                i += 1;
            }
            continue;
        }
        match ch {
            '{' => {
                depth += 1;
                out.push('{');
                i += 1;
            }
            '}' => {
                depth -= 1;
                out.push('}');
                i += 1;
            }
            '\\' => {
                out.push('\\');
                i += 1;
                if i < chars.len() {
                    let e = chars[i];
                    out.push(e);
                    if e == '\n' {
                        *ln += 1;
                        *line_start = i + 1;
                    }
                    i += 1;
                }
            }
            '\n' => {
                if !triple {
                    return Err(format!("line {}:{}: unterminated f-string", *ln, start_col));
                }
                *ln += 1;
                out.push('\n');
                i += 1;
                *line_start = i;
            }
            _ => {
                out.push(ch);
                i += 1;
            }
        }
    }
    Ok((out, i))
}

/// Like tokenize, also returning the source line of each token.
///
/// Handles triple-quoted strings (with multi-line content), backslash line
/// continuation and implicit continuation inside (), [] and {}.
pub fn tokenize_with_lines(src: &str) -> Result<(Vec<Token>, Vec<usize>), String> {
    let (toks, spans) = tokenize_with_spans(src)?;
    let lines = spans.iter().map(|(l, _)| *l).collect();
    Ok((toks, lines))
}

/// Tokenize and return a 1-based (line, column) span for every token.
pub fn tokenize_with_spans(src: &str) -> Result<(Vec<Token>, Vec<(usize, usize)>), String> {
    let chars: Vec<char> = src.chars().collect();
    let mut out: Vec<Token> = Vec::new();
    let mut out_spans: Vec<(usize, usize)> = Vec::new();
    let mut indents: Vec<usize> = vec![0];
    let mut i = 0usize;
    let mut ln = 1usize;
    let mut line_start = 0usize;
    let mut at_line_start = true;
    let mut brackets: Vec<(char, usize, usize)> = Vec::new();

    while i < chars.len() {
        if at_line_start {
            let line_no = ln;
            let mut j = i;
            let mut indent = 0usize;
            while j < chars.len() && (chars[j] == ' ' || chars[j] == '\t' || chars[j] == '\r') {
                if chars[j] == '\t' {
                    return Err(format!(
                        "line {}:{}: tab indentation is not supported, use spaces",
                        ln,
                        j - line_start + 1
                    ));
                }
                if chars[j] == ' ' {
                    indent += 1;
                }
                j += 1;
            }
            if j >= chars.len() {
                i = j;
                break;
            }
            if chars[j] == '\n' {
                i = j + 1;
                ln += 1;
                line_start = i;
                continue;
            }
            if chars[j] == '#' {
                i = j;
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
                if i < chars.len() {
                    i += 1;
                    ln += 1;
                    line_start = i;
                }
                continue;
            }
            let ind_col = j - line_start + 1;
            if indent > *indents.last().unwrap() {
                indents.push(indent);
                out.push(Token::Indent);
                out_spans.push((line_no, ind_col));
            } else {
                while indent < *indents.last().unwrap() {
                    indents.pop();
                    out.push(Token::Dedent);
                    out_spans.push((line_no, ind_col));
                }
                if indent != *indents.last().unwrap() {
                    return Err(format!("line {}:{}: inconsistent indentation", line_no, ind_col));
                }
            }
            i = j;
            at_line_start = false;
            continue;
        }

        let col = i - line_start + 1;
        let c = chars[i];
        if c == '\n' {
            if !brackets.is_empty() {
                i += 1;
                ln += 1;
                line_start = i;
            } else {
                out.push(Token::Newline);
                out_spans.push((ln, col));
                i += 1;
                ln += 1;
                line_start = i;
                at_line_start = true;
            }
            continue;
        }
        if c == '\r' || c == ' ' || c == '\t' {
            i += 1;
            continue;
        }
        if c == '#' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '\\' {
            let mut j = i + 1;
            if j < chars.len() && chars[j] == '\r' {
                j += 1;
            }
            if j < chars.len() && chars[j] == '\n' {
                i = j + 1;
                ln += 1;
                line_start = i;
                continue;
            }
            return Err(format!("line {}:{}: unexpected '\\'", ln, col));
        }
        if c.is_ascii_digit() || (c == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit()) {
            let start = i;
            if c == '0'
                && i + 1 < chars.len()
                && matches!(chars[i + 1], 'x' | 'X' | 'o' | 'O' | 'b' | 'B')
            {
                let kind = chars[i + 1].to_ascii_lowercase();
                let radix = match kind {
                    'x' => 16,
                    'o' => 8,
                    _ => 2,
                };
                i += 2;
                let digit_start = i;
                while i < chars.len() {
                    let d = chars[i];
                    let ok = match kind {
                        'x' => d.is_ascii_hexdigit(),
                        'o' => ('0'..='7').contains(&d),
                        _ => d == '0' || d == '1',
                    };
                    if ok || d == '_' {
                        i += 1;
                    } else {
                        break;
                    }
                }
                let text: String = chars[start..i].iter().collect();
                let digits: String = chars[digit_start..i]
                    .iter()
                    .filter(|c| **c != '_')
                    .collect();
                if digits.is_empty() {
                    return Err(format!("line {}:{}: bad number {}", ln, col, text));
                }
                let v = match i64::from_str_radix(&digits, radix) {
                    Ok(v) => v,
                    Err(_) => {
                        // Prefixed integer literals that overflow i64 wrap modulo 2^64
                        // (Python big integers are outside the supported subset).
                        let mut acc: u64 = 0;
                        for ch in digits.chars() {
                            let d = ch.to_digit(radix as u32).unwrap_or(0) as u64;
                            acc = acc.wrapping_mul(radix as u64).wrapping_add(d);
                        }
                        eprintln!(
                            "warning[E010]: integer literal {} exceeds i64; wrapped modulo 2^64",
                            text
                        );
                        acc as i64
                    }
                };
                out.push(Token::Int(v));
                out_spans.push((ln, col));
                continue;
            }
            let mut has_dot = false;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '_') {
                i += 1;
            }
            if i < chars.len()
                && chars[i] == '.'
                && !has_dot
                && i + 1 < chars.len()
                && chars[i + 1].is_ascii_digit()
            {
                has_dot = true;
                i += 1;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '_') {
                    i += 1;
                }
            }
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                let mut j = i + 1;
                if j < chars.len() && (chars[j] == '+' || chars[j] == '-') {
                    j += 1;
                }
                if j < chars.len() && chars[j].is_ascii_digit() {
                    has_dot = true;
                    i = j;
                    while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '_') {
                        i += 1;
                    }
                }
            }
            let text: String = chars[start..i]
                .iter()
                .filter(|c| **c != '_')
                .collect();
            if i < chars.len() && (chars[i] == 'j' || chars[i] == 'J') {
                i += 1;
                let v: f64 = text
                    .parse()
                    .map_err(|_| format!("line {}:{}: bad number {}", ln, col, text))?;
                out.push(Token::Imag(v));
                out_spans.push((ln, col));
                continue;
            }
            if has_dot {
                let v: f64 = text
                    .parse()
                    .map_err(|_| format!("line {}:{}: bad number {}", ln, col, text))?;
                out.push(Token::Float(v));
            } else {
                match text.parse::<i64>() {
                    Ok(v) => out.push(Token::Int(v)),
                    Err(_) => {
                        if text.chars().all(|c| c.is_ascii_digit()) {
                            out.push(Token::BigInt(text.clone()));
                        } else {
                            return Err(format!("line {}:{}: bad number {}", ln, col, text));
                        }
                    }
                }
            }
            out_spans.push((ln, col));
            continue;
        }
        if c == ';' {
            if brackets.is_empty() {
                let mut j = i + 1;
                while j < chars.len() && (chars[j] == ' ' || chars[j] == '\t' || chars[j] == '\r') {
                    j += 1;
                }
                let next = if j < chars.len() { chars[j] } else { '\0' };
                if next != '\n' && next != '#' && next != '\0' && next != ';' {
                    out.push(Token::Newline);
                    out_spans.push((ln, col));
                }
            }
            i += 1;
            continue;
        }
        if c.is_ascii_alphabetic() {
            let mut plen = 0usize;
            let mut pref = String::new();
            if i + 1 < chars.len() && (chars[i + 1] == '"' || chars[i + 1] == '\'') {
                plen = 1;
                pref.push(c.to_ascii_lowercase());
            } else if i + 2 < chars.len()
                && chars[i + 1].is_ascii_alphabetic()
                && (chars[i + 2] == '"' || chars[i + 2] == '\'')
            {
                let p2: String = [c, chars[i + 1]]
                    .iter()
                    .map(|x| x.to_ascii_lowercase())
                    .collect();
                if matches!(p2.as_str(), "rb" | "br" | "fr" | "rf" | "ru" | "ur") {
                    plen = 2;
                    pref = p2;
                }
            }
            if plen > 0
                && matches!(
                    pref.as_str(),
                    "r" | "b" | "u" | "f" | "rb" | "br" | "fr" | "rf" | "ru" | "ur"
                )
            {
                let qpos = i + plen;
                let q = chars[qpos];
                let triple =
                    qpos + 2 < chars.len() && chars[qpos + 1] == q && chars[qpos + 2] == q;
                let start_ln = ln;
                let raw = pref.contains('r');
                let isf = pref.contains('f');
                let (s2, ni) = if isf {
                    read_fstring(&chars, qpos, &mut ln, triple, col + plen, &mut line_start, raw)?
                } else {
                    read_quoted(&chars, qpos, &mut ln, triple, col + plen, &mut line_start, raw)?
                };
                out.push(if isf { Token::FStr(s2) } else { Token::Str(s2) });
                out_spans.push((start_ln, col));
                i = ni;
                continue;
            }
        }
        if c == '"' || c == '\'' {
            let triple = i + 2 < chars.len() && chars[i + 1] == c && chars[i + 2] == c;
            let start_ln = ln;
            let (s2, ni) = read_quoted(&chars, i, &mut ln, triple, col, &mut line_start, false)?;
            out.push(Token::Str(s2));
            out_spans.push((start_ln, col));
            i = ni;
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let t = is_keyword(&word).unwrap_or(Token::Name(word));
            out.push(t);
            out_spans.push((ln, col));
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
            out_spans.push((ln, col));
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
            out_spans.push((ln, col));
            continue;
        }
        if (c == '>' || c == '<')
            && i + 2 < chars.len()
            && chars[i + 1] == c
            && chars[i + 2] == '='
        {
            let t = if c == '>' { Token::Gt } else { Token::Lt };
            out.push(t.clone());
            out_spans.push((ln, col));
            out.push(t);
            out_spans.push((ln, col + 1));
            out.push(Token::Assign);
            out_spans.push((ln, col + 2));
            i += 3;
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
                ('-', '>') => Some(Token::Arrow),
                ('*', '=') => Some(Token::StarAssign),
                ('/', '=') => Some(Token::SlashAssign),
                ('|', '=') => Some(Token::PipeAssign),
                ('&', '=') => Some(Token::AmpAssign),
                ('^', '=') => Some(Token::CaretAssign),
                ('%', '=') => Some(Token::PercentAssign),
                _ => None,
            };
            if let Some(t) = t2 {
                out.push(t);
                out_spans.push((ln, col));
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
            '~' => Token::Tilde,
            '.' => {
                if i + 2 < chars.len() && chars[i + 1] == '.' && chars[i + 2] == '.' {
                    out.push(Token::Ellipsis);
                    out_spans.push((ln, col));
                    i += 3;
                    continue;
                }
                Token::Dot
            }
            '@' => Token::At,
            _ => return Err(format!("line {}:{}: unexpected character '{}'", ln, col, c)),
        };
        match t {
            Token::LParen | Token::LBracket | Token::LBrace => {
                let ch = match t {
                    Token::LParen => '(',
                    Token::LBracket => '[',
                    _ => '{',
                };
                brackets.push((ch, ln, col));
            }
            Token::RParen | Token::RBracket | Token::RBrace => {
                brackets.pop();
            }
            _ => {}
        }
        out.push(t);
        out_spans.push((ln, col));
        i += 1;
    }

    if let Some((ch, oln, ocol)) = brackets.last() {
        return Err(format!(
            "line {}:{}: unexpected end of input: '{}' is never closed",
            oln, ocol, ch
        ));
    }
    // Python ends the final logical line even when the file has no trailing
    // newline, so emit an implicit Newline before Dedent/Eof.
    if let Some(last) = out.last() {
        if !matches!(last, Token::Newline | Token::Indent | Token::Dedent) {
            out.push(Token::Newline);
            out_spans.push((ln, 1));
        }
    }
    while indents.len() > 1 {
        indents.pop();
        out.push(Token::Dedent);
        out_spans.push((ln, 1));
    }
    out.push(Token::Eof);
    out_spans.push((ln, 1));
    Ok((out, out_spans))
}

/// Tokenize a single expression (used for f-string interpolation parts).
pub fn tokenize_expr(src: &str) -> Result<Vec<Token>, String> {
    let (toks, _lines) = tokenize_with_lines(src.trim())?;
    let mut out: Vec<Token> = toks
        .into_iter()
        .filter(|t| {
            !matches!(
                t,
                Token::Newline | Token::Indent | Token::Dedent | Token::Eof
            )
        })
        .collect();
    out.push(Token::Eof);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn implicit_newline_at_eof_without_trailing_newline() {
        let toks = tokenize("x = 1").unwrap();
        assert_eq!(
            toks,
            vec![
                Token::Name("x".to_string()),
                Token::Assign,
                Token::Int(1),
                Token::Newline,
                Token::Eof
            ]
        );
    }

    #[test]
    fn implicit_newline_comes_before_dedent_at_eof() {
        let toks = tokenize("def f():\n    return 1").unwrap();
        let n = toks.len();
        assert_eq!(toks[n - 1], Token::Eof);
        assert_eq!(toks[n - 2], Token::Dedent);
        assert_eq!(toks[n - 3], Token::Newline);
    }

    #[test]
    fn trailing_newline_not_doubled() {
        let toks = tokenize("x = 1\n").unwrap();
        let count = toks.iter().filter(|t| **t == Token::Newline).count();
        assert_eq!(count, 1);
    }
}
