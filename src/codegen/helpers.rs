// Live helper selection for the generated Rust file.
//
// The runtime helpers live as one large string in runtime.rs. Instead of
// embedding all of them in every generated program, this module splits that
// string into top-level items (functions, types, traits, inherent impls and
// trait impls), computes which items call or reference which other items, and
// emits only the dependency closure of the helper names that actually appear
// in the generated program body. Selected item ranges are copied straight
// out of the original runtime text, byte for byte, in their original order,
// so selecting every item reproduces HELPERS exactly.

use std::collections::{HashMap, HashSet};

use super::runtime::HELPERS;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Fn,
    Type,
    Trait,
    Static,
    Inherent,
    TraitImpl,
    Other,
}

struct Item {
    kind: Kind,
    name: String,
    trait_name: String,
    for_type: String,
    own: (usize, usize),
    range: (usize, usize),
}

struct Chunk {
    items: Vec<usize>,
    kind: Kind,
    name: String,
    trait_name: String,
    for_type: String,
    ranges: Vec<(usize, usize)>,
    text: String,
    tokens: HashSet<String>,
    methods: Vec<String>,
}

struct RuntimeMap {
    helpers: &'static str,
    offsets: Vec<usize>,
    line_count: usize,
    chunks: Vec<Chunk>,
    symbols: HashMap<String, Vec<usize>>,
    methods: HashMap<String, Vec<usize>>,
    type_chunks: HashMap<String, usize>,
    deps: Vec<Vec<usize>>,
}

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn tokenize(s: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if is_ident_start(chars[i]) {
            let start = i;
            i += 1;
            while i < chars.len() && is_ident_char(chars[i]) {
                i += 1;
            }
            out.insert(chars[start..i].iter().collect());
        } else {
            i += 1;
        }
    }
    out
}

fn read_ident(chars: &[char], mut i: usize) -> (String, usize) {
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    let start = i;
    if i < chars.len() && is_ident_start(chars[i]) {
        i += 1;
        while i < chars.len() && is_ident_char(chars[i]) {
            i += 1;
        }
    }
    (chars[start..i].iter().collect(), i)
}

fn ident_after(h: &str, word: &str) -> String {
    if let Some(rest) = h.strip_prefix(word) {
        let chars: Vec<char> = rest.chars().collect();
        let (id, _) = read_ident(&chars, 0);
        id
    } else {
        String::new()
    }
}

fn line_depths(lines: &[&str]) -> Vec<usize> {
    let mut out = Vec::with_capacity(lines.len());
    let mut depth: i32 = 0;
    let mut in_block = false;
    for line in lines {
        out.push(if depth < 0 { 0 } else { depth as usize });
        let chars: Vec<char> = line.chars().collect();
        let n = chars.len();
        let mut i = 0;
        while i < n {
            let c = chars[i];
            if in_block {
                if c == '*' && i + 1 < n && chars[i + 1] == '/' {
                    in_block = false;
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if c == '/' && i + 1 < n && chars[i + 1] == '/' {
                break;
            }
            if c == '/' && i + 1 < n && chars[i + 1] == '*' {
                in_block = true;
                i += 2;
                continue;
            }
            if c == '"' {
                i += 1;
                while i < n {
                    if chars[i] == '\\' {
                        i += 2;
                        continue;
                    }
                    if chars[i] == '"' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            if c == 'r' && (i == 0 || !is_ident_char(chars[i - 1])) {
                let mut j = i + 1;
                let mut hashes = 0usize;
                while j < n && chars[j] == '#' {
                    hashes += 1;
                    j += 1;
                }
                if j < n && chars[j] == '"' {
                    let mut close = String::from('"');
                    for _ in 0..hashes {
                        close.push('#');
                    }
                    let rest: String = chars[j + 1..].iter().collect();
                    if let Some(pos) = rest.find(close.as_str()) {
                        i = j + 1 + rest[..pos].chars().count() + close.chars().count();
                    } else {
                        i = n;
                    }
                    continue;
                }
            }
            if c == '\'' {
                if i + 2 < n && chars[i + 2] == '\'' && chars[i + 1] != '\\' {
                    i += 3;
                    continue;
                }
                if i + 1 < n && chars[i + 1] == '\\' {
                    let mut k = i + 2;
                    let lim = (i + 12).min(n);
                    while k < lim && chars[k] != '\'' {
                        k += 1;
                    }
                    if k < n && chars[k] == '\'' {
                        i = k + 1;
                        continue;
                    }
                }
                i += 1;
                continue;
            }
            if c == '{' {
                depth += 1;
            } else if c == '}' {
                depth -= 1;
            }
            i += 1;
        }
    }
    out
}

fn classify(h: &str) -> (Kind, String, String, String) {
    let h = h.strip_prefix("pub ").unwrap_or(h).trim_start();
    if h.starts_with("fn ") {
        return (Kind::Fn, ident_after(h, "fn "), String::new(), String::new());
    }
    if h.starts_with("struct ") {
        return (
            Kind::Type,
            ident_after(h, "struct "),
            String::new(),
            String::new(),
        );
    }
    if h.starts_with("enum ") {
        return (
            Kind::Type,
            ident_after(h, "enum "),
            String::new(),
            String::new(),
        );
    }
    if h.starts_with("union ") {
        return (
            Kind::Type,
            ident_after(h, "union "),
            String::new(),
            String::new(),
        );
    }
    if h.starts_with("trait ") {
        return (
            Kind::Trait,
            ident_after(h, "trait "),
            String::new(),
            String::new(),
        );
    }
    if h.starts_with("impl") {
        let chars: Vec<char> = h.chars().collect();
        let mut i = 4;
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i < chars.len() && chars[i] == '<' {
            let mut depth = 0i32;
            while i < chars.len() {
                if chars[i] == '<' {
                    depth += 1;
                } else if chars[i] == '>' {
                    depth -= 1;
                    if depth == 0 {
                        i += 1;
                        break;
                    }
                }
                i += 1;
            }
        }
        let (first_raw, j) = read_ident(&chars, i);
        let first = first_raw.rsplit("::").next().unwrap_or("").to_string();
        let mut k = j;
        while k < chars.len() && chars[k].is_whitespace() {
            k += 1;
        }
        let rest: String = chars[k..].iter().collect();
        if rest.starts_with("for")
            && rest
                .chars()
                .nth(3)
                .map(|c| c.is_whitespace())
                .unwrap_or(false)
        {
            let after = rest[3..].trim_start();
            let after = after.trim_start_matches('&').trim_start();
            let ac: Vec<char> = after.chars().collect();
            let for_type = if ac.first() == Some(&'(') {
                "tuple".to_string()
            } else {
                let (ft, _) = read_ident(&ac, 0);
                if ft.is_empty() {
                    "unknown".to_string()
                } else {
                    ft
                }
            };
            return (Kind::TraitImpl, String::new(), first, for_type);
        }
        return (Kind::Inherent, first, String::new(), String::new());
    }
    if h.starts_with("thread_local!") {
        if let Some(pos) = h.find("static ") {
            let tail: Vec<char> = h[pos + 7..].chars().collect();
            let (id, _) = read_ident(&tail, 0);
            return (Kind::Static, id, String::new(), String::new());
        }
        return (Kind::Other, String::new(), String::new(), String::new());
    }
    if h.starts_with("static ") {
        return (
            Kind::Static,
            ident_after(h, "static "),
            String::new(),
            String::new(),
        );
    }
    if h.starts_with("const ") {
        return (
            Kind::Static,
            ident_after(h, "const "),
            String::new(),
            String::new(),
        );
    }
    (Kind::Other, String::new(), String::new(), String::new())
}

fn methods_in(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == 'f'
            && i + 1 < chars.len()
            && chars[i + 1] == 'n'
            && (i == 0 || !is_ident_char(chars[i - 1]))
            && (i + 2 >= chars.len() || !is_ident_char(chars[i + 2]))
        {
            let (id, j) = read_ident(&chars, i + 2);
            let mut k = j;
            while k < chars.len() && chars[k].is_whitespace() {
                k += 1;
            }
            if !id.is_empty() && k < chars.len() && chars[k] == '(' {
                out.push(id);
            }
            i = j.max(i + 2);
        } else {
            i += 1;
        }
    }
    out
}

fn line_offset(helpers: &str, offsets: &[usize], line_count: usize, line: usize) -> usize {
    if line < line_count {
        offsets[line]
    } else {
        helpers.len()
    }
}

fn load_map() -> RuntimeMap {
    let helpers = HELPERS;
    let lines: Vec<&str> = helpers.split('\n').collect();
    let line_count = lines.len();
    let mut offsets = Vec::with_capacity(line_count + 1);
    let mut off = 0usize;
    for l in &lines {
        offsets.push(off);
        off += l.len() + 1;
    }
    let depths = line_depths(&lines);

    let mut own_ranges: Vec<(usize, usize)> = Vec::new();
    let mut pending: Option<usize> = None;
    let mut i = 0usize;
    while i < lines.len() {
        if depths[i] == 0 {
            let st = lines[i].trim();
            if st.is_empty() {
                i += 1;
                continue;
            }
            if st.starts_with("//") || st.starts_with("#[") || st.starts_with("#![") {
                if pending.is_none() {
                    pending = Some(i);
                }
                i += 1;
                continue;
            }
            let s = pending.unwrap_or(i);
            pending = None;
            let mut j = i;
            loop {
                let dnext = if j + 1 < depths.len() {
                    depths[j + 1]
                } else {
                    0
                };
                j += 1;
                if dnext == 0 || j >= lines.len() {
                    break;
                }
            }
            own_ranges.push((s, j));
            i = j;
        } else {
            i += 1;
        }
    }

    let mut items: Vec<Item> = Vec::new();
    for (k, &own) in own_ranges.iter().enumerate() {
        let mut head = String::new();
        for l in &lines[own.0..own.1] {
            let t = l.trim();
            if t.is_empty() || t.starts_with("//") || t.starts_with("#[") || t.starts_with("#![") {
                continue;
            }
            if !head.is_empty() {
                head.push(' ');
            }
            head.push_str(t);
            if head.len() > 400 {
                break;
            }
        }
        let (kind, name, trait_name, for_type) = classify(&head);
        let range_start = if k == 0 { 0 } else { own.0 };
        let range_end = if k + 1 < own_ranges.len() {
            own_ranges[k + 1].0
        } else {
            line_count
        };
        items.push(Item {
            kind,
            name,
            trait_name,
            for_type,
            own,
            range: (range_start, range_end),
        });
    }

    let mut chunks: Vec<Chunk> = Vec::new();
    let mut type_chunks: HashMap<String, usize> = HashMap::new();
    // One chunk per fn/type/trait/static, in source order.
    for (k, it) in items.iter().enumerate() {
        if matches!(it.kind, Kind::Fn | Kind::Type | Kind::Trait | Kind::Static) {
            let cidx = chunks.len();
            chunks.push(Chunk {
                items: vec![k],
                kind: it.kind,
                name: it.name.clone(),
                trait_name: String::new(),
                for_type: String::new(),
                ranges: Vec::new(),
                text: String::new(),
                tokens: HashSet::new(),
                methods: Vec::new(),
            });
            if it.kind == Kind::Type {
                type_chunks.insert(it.name.clone(), cidx);
            }
        }
    }
    // Inherent impl blocks join the chunk of their type.
    for (k, it) in items.iter().enumerate() {
        if it.kind != Kind::Inherent {
            continue;
        }
        let cidx = match type_chunks.get(&it.name) {
            Some(&c) => c,
            None => {
                let c = chunks.len();
                chunks.push(Chunk {
                    items: Vec::new(),
                    kind: Kind::Type,
                    name: it.name.clone(),
                    trait_name: String::new(),
                    for_type: String::new(),
                    ranges: Vec::new(),
                    text: String::new(),
                    tokens: HashSet::new(),
                    methods: Vec::new(),
                });
                type_chunks.insert(it.name.clone(), c);
                c
            }
        };
        chunks[cidx].items.push(k);
    }
    // Trait impls stay separate so they are only emitted when needed.
    for (k, it) in items.iter().enumerate() {
        if it.kind != Kind::TraitImpl {
            continue;
        }
        chunks.push(Chunk {
            items: vec![k],
            kind: Kind::TraitImpl,
            name: String::new(),
            trait_name: it.trait_name.clone(),
            for_type: it.for_type.clone(),
            ranges: Vec::new(),
            text: String::new(),
            tokens: HashSet::new(),
            methods: Vec::new(),
        });
    }

    for ch in chunks.iter_mut() {
        ch.items.sort_unstable();
        let mut ranges = Vec::new();
        let mut text = String::new();
        for &k in &ch.items {
            ranges.push(items[k].range);
        }
        ranges.sort_unstable();
        for &r in &ranges {
            let a = line_offset(helpers, &offsets, line_count, r.0);
            let b = line_offset(helpers, &offsets, line_count, r.1);
            text.push_str(&helpers[a..b]);
        }
        ch.tokens = tokenize(&text);
        let mut methods = Vec::new();
        for &k in &ch.items {
            if items[k].kind == Kind::Inherent {
                let a = line_offset(helpers, &offsets, line_count, items[k].own.0);
                let b = line_offset(helpers, &offsets, line_count, items[k].own.1);
                methods.extend(methods_in(&helpers[a..b]));
            }
        }
        methods.sort();
        methods.dedup();
        ch.ranges = ranges;
        ch.text = text;
        ch.methods = methods;
    }

    let mut symbols: HashMap<String, Vec<usize>> = HashMap::new();
    for (ci, ch) in chunks.iter().enumerate() {
        if ch.kind != Kind::TraitImpl && !ch.name.is_empty() {
            symbols.entry(ch.name.clone()).or_default().push(ci);
        }
    }
    let mut methods: HashMap<String, Vec<usize>> = HashMap::new();
    for (ci, ch) in chunks.iter().enumerate() {
        for m in &ch.methods {
            methods.entry(m.clone()).or_default().push(ci);
        }
    }

    // Precompute each chunk's dependencies: referenced top-level symbols and
    // method calls (".name(") whose owner is another chunk.
    let mut deps: Vec<Vec<usize>> = vec![Vec::new(); chunks.len()];
    for (ci, ch) in chunks.iter().enumerate() {
        let mut d: Vec<usize> = Vec::new();
        for t in &ch.tokens {
            if t == &ch.name {
                continue;
            }
            if let Some(cs) = symbols.get(t) {
                for &x in cs {
                    if x != ci && !d.contains(&x) {
                        d.push(x);
                    }
                }
            }
        }
        for (m, cs) in &methods {
            let pat = format!(".{}(", m);
            if ch.text.contains(&pat) {
                for &x in cs {
                    if x != ci && !d.contains(&x) {
                        d.push(x);
                    }
                }
            }
        }
        deps[ci] = d;
    }

    RuntimeMap {
        helpers,
        offsets,
        line_count,
        chunks,
        symbols,
        methods,
        type_chunks,
        deps,
    }
}

pub(crate) fn select_helpers(body: &str) -> String {
    let map = load_map();
    let n = map.chunks.len();
    let mut selected = vec![false; n];
    let body_tokens = tokenize(body);
    for t in &body_tokens {
        if let Some(cs) = map.symbols.get(t) {
            for &c in cs {
                selected[c] = true;
            }
        }
    }
    for (m, cs) in &map.methods {
        if body.contains(&format!(".{}(", m)) {
            for &c in cs {
                selected[c] = true;
            }
        }
    }
    let mut changed = true;
    while changed {
        changed = false;
        for ci in 0..n {
            if !selected[ci] {
                continue;
            }
            for &d in &map.deps[ci] {
                if !selected[d] {
                    selected[d] = true;
                    changed = true;
                }
            }
        }
        let mut traits_sel: HashSet<String> = HashSet::new();
        for ci in 0..n {
            if selected[ci] && map.chunks[ci].kind == Kind::Trait {
                traits_sel.insert(map.chunks[ci].name.clone());
            }
        }
        for ci in 0..n {
            if selected[ci] {
                continue;
            }
            let ch = &map.chunks[ci];
            if ch.kind != Kind::TraitImpl {
                continue;
            }
            if !traits_sel.contains(&ch.trait_name) {
                continue;
            }
            let needed = match map.type_chunks.get(&ch.for_type) {
                Some(&ti) => selected[ti],
                None => true,
            };
            if needed {
                selected[ci] = true;
                changed = true;
            }
        }
    }
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for ci in 0..n {
        if selected[ci] {
            for &r in &map.chunks[ci].ranges {
                ranges.push(r);
            }
        }
    }
    ranges.sort_unstable();
    ranges.dedup();
    let mut out = String::new();
    for (a, b) in ranges {
        let s = line_offset(map.helpers, &map.offsets, map.line_count, a);
        let e = line_offset(map.helpers, &map.offsets, map.line_count, b);
        out.push_str(&map.helpers[s..e]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selecting_every_symbol_reproduces_full_runtime() {
        let map = load_map();
        let mut body = String::new();
        for name in map.symbols.keys() {
            body.push_str(name);
            body.push(' ');
        }
        let out = select_helpers(&body);
        assert_eq!(out, HELPERS);
    }

    #[test]
    fn empty_body_selects_no_helpers() {
        assert_eq!(select_helpers("fn main() {}"), "");
    }

    #[test]
    fn transitive_dependencies_are_included() {
        let out = select_helpers("fn main() { println!(\"{}\", __qrepr(&(1i64))); }");
        assert!(out.contains("fn __qrepr "), "missing __qrepr");
        assert!(
            out.contains("fn __qrepr_str"),
            "missing transitive __qrepr_str"
        );
        assert!(out.contains("fn __qf("), "missing transitive __qf");
        assert!(out.contains("impl QRepr for i64"), "missing QRepr for i64");
        assert!(!out.contains("__qcsv_read"), "unused csv helper leaked");
        assert!(!out.contains("QDate"), "unused date helper leaked");
        assert!(out.len() < 5 * 1024, "helper block too big: {}", out.len());
    }

    #[test]
    fn trait_impls_follow_used_types_only() {
        let date_only = select_helpers("QDate::from_ymd(2026, 1, 1)");
        assert!(date_only.contains("struct QDate"), "missing QDate type");
        assert!(
            !date_only.contains("impl QRepr for QDate"),
            "QRepr impl leaked without QRepr use"
        );
        let printed = select_helpers("QDate::from_ymd(2026, 1, 1); __qrepr(&d)");
        assert!(
            printed.contains("impl QRepr for QDate"),
            "QRepr impl for used type missing"
        );
        assert!(printed.contains("impl QRepr for i64"), "builtin impl missing");
        assert!(!printed.contains("struct QJson"), "unused QJson leaked");
        assert!(!printed.contains("impl QRepr for QJson"), "unused impl leaked");
    }
}
