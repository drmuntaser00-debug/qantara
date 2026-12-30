//! Rust source templates for the generated project modules (std-only).

pub const CLI_RS: &str = r##"use std::env;

pub fn args() -> Vec<String> {
    env::args().skip(1).collect()
}

pub fn has_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

pub fn flag_value(args: &[String], name: &str) -> Option<String> {
    let prefix = format!("{} = ", name).replace(" = ", "=");
    let mut i = 0usize;
    while i < args.len() {
        if args[i] == name && i + 1 < args.len() {
            return Some(args[i + 1].clone());
        }
        if let Some(rest) = args[i].strip_prefix(&prefix) {
            return Some(rest.to_string());
        }
        i += 1;
    }
    None
}

pub fn print_help(program: &str, commands: &[(&str, &str)]) {
    println!("{}", program);
    println!();
    println!("USAGE:");
    println!("    {} [command] [options]", program);
    println!();
    println!("COMMANDS:");
    for &(name, about) in commands {
        if name.is_empty() {
            println!("    {}", about);
        } else {
            println!("    {:<14} {}", name, about);
        }
    }
    println!();
    println!("OPTIONS:");
    println!("    -h, --help     show this help");
    println!("    -V, --version  show the version");
}
"##;

pub const STORE_RS: &str = r##"use std::fs;
use std::path::{Path, PathBuf};

pub struct Store {
    path: PathBuf,
    entries: Vec<(String, String)>,
    next_id: u64,
}

pub fn escape(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

pub fn unescape(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

impl Store {
    pub fn open(path: &str) -> Store {
        let mut store = Store {
            path: PathBuf::from(path),
            entries: Vec::new(),
            next_id: 1,
        };
        store.load();
        store
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&mut self) {
        self.entries.clear();
        self.next_id = 1;
        if let Ok(text) = fs::read_to_string(&self.path) {
            for line in text.lines() {
                if line.is_empty() {
                    continue;
                }
                if let Some(idx) = line.find('\t') {
                    let id = line[..idx].to_string();
                    let value = unescape(&line[idx + 1..]);
                    if let Ok(n) = id.parse::<u64>() {
                        if n >= self.next_id {
                            self.next_id = n + 1;
                        }
                    }
                    self.entries.push((id, value));
                }
            }
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let mut out = String::new();
        for (id, value) in &self.entries {
            out.push_str(id);
            out.push('\t');
            out.push_str(&escape(value));
            out.push('\n');
        }
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        fs::write(&self.path, out)
    }

    fn fresh_id(&mut self) -> String {
        let id = self.next_id.to_string();
        self.next_id += 1;
        id
    }

    pub fn insert(&mut self, value: &str) -> String {
        let id = self.fresh_id();
        self.entries.push((id.clone(), value.to_string()));
        let _ = self.save();
        id
    }

    pub fn set(&mut self, value: &str) -> String {
        self.insert(value)
    }

    pub fn get(&self, id: &str) -> Option<String> {
        self.entries
            .iter()
            .find(|(k, _)| k == id)
            .map(|(_, v)| v.clone())
    }

    pub fn update(&mut self, id: &str, value: &str) -> bool {
        if let Some(entry) = self.entries.iter_mut().find(|(k, _)| k == id) {
            entry.1 = value.to_string();
            let _ = self.save();
            true
        } else {
            false
        }
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|(k, _)| k != id);
        if self.entries.len() != before {
            let _ = self.save();
            true
        } else {
            false
        }
    }

    pub fn list(&self) -> Vec<(String, String)> {
        self.entries.clone()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        let _ = self.save();
    }
}
"##;

pub const AUTH_RS: &str = r##"use std::collections::HashMap;

/// Salted iterated FNV-1a hash (std-only, deterministic; not a cryptographic KDF).
pub fn hash_password(password: &str, salt: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    let seed = format!("{}:{}", salt, password);
    for _ in 0..1024 {
        for b in seed.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", h)
}

pub fn verify_password(password: &str, salt: &str, expected: &str) -> bool {
    let got = hash_password(password, salt);
    let a = got.as_bytes();
    let b = expected.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

pub struct Auth {
    users: HashMap<String, (String, String)>,
    sessions: HashMap<String, String>,
    counter: u64,
}

impl Auth {
    pub fn new() -> Auth {
        Auth {
            users: HashMap::new(),
            sessions: HashMap::new(),
            counter: 0,
        }
    }

    pub fn register(&mut self, user: &str, password: &str) -> bool {
        if user.is_empty() || password.is_empty() || self.users.contains_key(user) {
            return false;
        }
        self.counter += 1;
        let salt = format!("s{}:{}", self.counter, user);
        let hash = hash_password(password, &salt);
        self.users.insert(user.to_string(), (salt, hash));
        true
    }

    pub fn login(&mut self, user: &str, password: &str) -> Option<String> {
        let (salt, hash) = match self.users.get(user) {
            Some(v) => v.clone(),
            None => return None,
        };
        if !verify_password(password, &salt, &hash) {
            return None;
        }
        self.counter += 1;
        let token = hash_password(user, &format!("token{}", self.counter));
        self.sessions.insert(token.clone(), user.to_string());
        Some(token)
    }

    pub fn check(&self, token: &str) -> Option<String> {
        self.sessions.get(token).cloned()
    }

    pub fn logout(&mut self, token: &str) -> bool {
        self.sessions.remove(token).is_some()
    }

    pub fn user_count(&self) -> usize {
        self.users.len()
    }

    pub fn session_count(&self) -> usize {
        self.sessions.len()
    }
}

impl Default for Auth {
    fn default() -> Self {
        Auth::new()
    }
}
"##;

pub const REPO_RS: &str = r##"use crate::store::Store;

pub struct Repository {
    store: Store,
}

impl Repository {
    pub fn new(path: &str) -> Repository {
        Repository {
            store: Store::open(path),
        }
    }

    pub fn all(&self) -> Vec<(String, String)> {
        self.store.list()
    }

    pub fn get(&self, id: &str) -> Option<String> {
        self.store.get(id)
    }

    pub fn create(&mut self, value: &str) -> String {
        self.store.insert(value)
    }

    pub fn update(&mut self, id: &str, value: &str) -> bool {
        self.store.update(id, value)
    }

    pub fn delete(&mut self, id: &str) -> bool {
        self.store.remove(id)
    }

    pub fn count(&self) -> usize {
        self.store.len()
    }

    pub fn clear(&mut self) {
        self.store.clear();
    }
}
"##;

pub const TODO_RS: &str = r##"use crate::store::Store;

pub const HELP: &str = "todo commands:\n  add <text>     add a task\n  list           list tasks\n  done <id>      mark a task as done\n  remove <id>    delete a task\n  clear          delete all tasks\n  help           show this help";

pub fn add_task(store: &mut Store, text: &str) -> String {
    store.insert(text)
}

pub fn list_tasks(store: &Store) -> Vec<(String, String)> {
    store.list()
}

pub fn done_task(store: &mut Store, id: &str) -> bool {
    match store.get(id) {
        Some(value) => {
            if value.starts_with("[x] ") {
                true
            } else {
                store.update(id, &format!("[x] {}", value))
            }
        }
        None => false,
    }
}

pub fn remove_task(store: &mut Store, id: &str) -> bool {
    store.remove(id)
}

pub fn run(args: &[String]) -> i32 {
    let mut store = Store::open("todo.txt");
    if args.is_empty() || args[0] == "help" || args[0] == "--help" || args[0] == "-h" {
        println!("{}", HELP);
        return 0;
    }
    match args[0].as_str() {
        "add" => {
            let text = args[1..].join(" ");
            if text.trim().is_empty() {
                eprintln!("error: add needs a task text");
                return 1;
            }
            let id = add_task(&mut store, text.trim());
            println!("added #{}: {}", id, text.trim());
            0
        }
        "list" | "ls" => {
            let items = list_tasks(&store);
            if items.is_empty() {
                println!("no tasks");
                return 0;
            }
            for (id, value) in items {
                println!("#{} {}", id, value);
            }
            0
        }
        "done" => match args.get(1) {
            Some(id) => {
                if done_task(&mut store, id) {
                    println!("done #{}", id);
                    0
                } else {
                    eprintln!("error: no task #{}", id);
                    1
                }
            }
            None => {
                eprintln!("error: done needs a task id");
                1
            }
        },
        "remove" | "rm" | "delete" => match args.get(1) {
            Some(id) => {
                if remove_task(&mut store, id) {
                    println!("removed #{}", id);
                    0
                } else {
                    eprintln!("error: no task #{}", id);
                    1
                }
            }
            None => {
                eprintln!("error: remove needs a task id");
                1
            }
        },
        "clear" => {
            store.clear();
            println!("cleared");
            0
        }
        other => {
            eprintln!("unknown command '{}'", other);
            println!("{}", HELP);
            1
        }
    }
}
"##;

pub const CALCULATOR_RS: &str = r##"use std::io::Write;

#[derive(Clone, Debug)]
enum Tok {
    Num(f64),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
}

fn tokenize(src: &str) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        match c {
            '+' => {
                out.push(Tok::Plus);
                i += 1;
            }
            '-' => {
                out.push(Tok::Minus);
                i += 1;
            }
            '*' => {
                out.push(Tok::Star);
                i += 1;
            }
            '/' => {
                out.push(Tok::Slash);
                i += 1;
            }
            '%' => {
                out.push(Tok::Percent);
                i += 1;
            }
            '^' => {
                out.push(Tok::Caret);
                i += 1;
            }
            '(' => {
                out.push(Tok::LParen);
                i += 1;
            }
            ')' => {
                out.push(Tok::RParen);
                i += 1;
            }
            c if c.is_ascii_digit() || c == '.' => {
                let mut j = i;
                let mut seen_dot = false;
                while j < chars.len() && (chars[j].is_ascii_digit() || (chars[j] == '.' && !seen_dot)) {
                    if chars[j] == '.' {
                        seen_dot = true;
                    }
                    j += 1;
                }
                let s: String = chars[i..j].iter().copied().collect();
                match s.parse::<f64>() {
                    Ok(v) => out.push(Tok::Num(v)),
                    Err(_) => return Err(format!("bad number '{}'", s)),
                }
                i = j;
            }
            other => return Err(format!("unexpected character '{}'", other)),
        }
    }
    Ok(out)
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn parse_expr(&mut self) -> Result<f64, String> {
        let mut value = self.parse_term()?;
        loop {
            match self.peek() {
                Some(Tok::Plus) => {
                    self.pos += 1;
                    value += self.parse_term()?;
                }
                Some(Tok::Minus) => {
                    self.pos += 1;
                    value -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Ok(value)
    }

    fn parse_term(&mut self) -> Result<f64, String> {
        let mut value = self.parse_power()?;
        loop {
            match self.peek() {
                Some(Tok::Star) => {
                    self.pos += 1;
                    value *= self.parse_power()?;
                }
                Some(Tok::Slash) => {
                    self.pos += 1;
                    let rhs = self.parse_power()?;
                    if rhs == 0.0 {
                        return Err("division by zero".to_string());
                    }
                    value /= rhs;
                }
                Some(Tok::Percent) => {
                    self.pos += 1;
                    let rhs = self.parse_power()?;
                    if rhs == 0.0 {
                        return Err("division by zero".to_string());
                    }
                    value %= rhs;
                }
                _ => break,
            }
        }
        Ok(value)
    }

    fn parse_power(&mut self) -> Result<f64, String> {
        let base = self.parse_unary()?;
        if let Some(Tok::Caret) = self.peek() {
            self.pos += 1;
            let exp = self.parse_power()?;
            Ok(base.powf(exp))
        } else {
            Ok(base)
        }
    }

    fn parse_unary(&mut self) -> Result<f64, String> {
        match self.peek() {
            Some(Tok::Minus) => {
                self.pos += 1;
                Ok(-self.parse_unary()?)
            }
            Some(Tok::Plus) => {
                self.pos += 1;
                self.parse_unary()
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<f64, String> {
        match self.next() {
            Some(Tok::Num(v)) => Ok(v),
            Some(Tok::LParen) => {
                let value = self.parse_expr()?;
                match self.next() {
                    Some(Tok::RParen) => Ok(value),
                    _ => Err("expected ')'".to_string()),
                }
            }
            Some(t) => Err(format!("unexpected token {:?}", t)),
            None => Err("unexpected end of expression".to_string()),
        }
    }
}

pub fn eval(input: &str) -> Result<f64, String> {
    let toks = tokenize(input)?;
    if toks.is_empty() {
        return Err("empty expression".to_string());
    }
    let mut parser = Parser { toks, pos: 0 };
    let value = parser.parse_expr()?;
    if parser.pos != parser.toks.len() {
        return Err("unexpected trailing input".to_string());
    }
    Ok(value)
}

pub fn format_number(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{}", value)
    }
}

pub fn run() -> i32 {
    println!("calculator: type an expression (for example 2 + 3 * 4), or 'quit' to exit");
    loop {
        print!("> ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        match std::io::stdin().read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line == "quit" || line == "exit" {
            break;
        }
        match eval(line) {
            Ok(value) => println!("{}", format_number(value)),
            Err(err) => println!("error: {}", err),
        }
    }
    0
}
"##;
