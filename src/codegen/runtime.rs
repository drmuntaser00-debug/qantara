pub(crate) const HELPERS: &str = r##"
fn __qf(x: f64) -> String {
    if x.is_nan() { return "nan".to_string(); }
    if x.is_infinite() { return if x > 0.0 { "inf".to_string() } else { "-inf".to_string() }; }
    let s = format!("{}", x);
    if s.contains('.') || s.contains('e') || s.contains('E') { s } else { format!("{}.0", s) }
}

fn __qb(b: bool) -> &'static str { if b { "True" } else { "False" } }

#[derive(Clone)]
struct QError { kind: String, msg: String }
fn __qraise(kind: &str, msg: String) -> ! {
    if std::env::var_os("QANTARA_PANIC_TRACE").is_some() {
        eprintln!("QERROR {}: {}", kind, msg);
    }
    std::panic::panic_any(QError { kind: kind.to_string(), msg })
}
fn __qerror_of(p: &std::boxed::Box<dyn std::any::Any + Send>) -> QError {
    if let Some(e) = p.downcast_ref::<QError>() { return e.clone(); }
    if let Some(s) = p.downcast_ref::<String>() {
        return QError { kind: "Exception".to_string(), msg: s.clone() };
    }
    if let Some(s) = p.downcast_ref::<&str>() {
        return QError { kind: "Exception".to_string(), msg: s.to_string() };
    }
    QError { kind: "Exception".to_string(), msg: "unknown error".to_string() }
}
fn __qmatch(err: &QError, kind: &str) -> bool { kind == "Exception" || err.kind == kind }

fn __qidx(len: usize, i: i64) -> usize {
    let r = if i < 0 { len as i64 + i } else { i };
    if r < 0 || r as usize >= len {
        if std::env::var_os("QANTARA_PANIC_TRACE").is_some() {
            eprintln!("QERROR IndexError: index out of range");
        }
        std::panic::panic_any(QError { kind: "IndexError".to_string(), msg: "index out of range".to_string() });
    }
    r as usize
}

fn __qinsert_idx(len: usize, i: i64) -> usize {
    if i < 0 {
        let r = len as i64 + i;
        if r < 0 { 0 } else { r as usize }
    } else if i as usize > len {
        len
    } else {
        i as usize
    }
}

fn __qadd(a: i64, b: i64) -> i64 {
    match a.checked_add(b) {
        Some(v) => v,
        None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()),
    }
}

fn __qsub(a: i64, b: i64) -> i64 {
    match a.checked_sub(b) {
        Some(v) => v,
        None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()),
    }
}

fn __qmul(a: i64, b: i64) -> i64 {
    match a.checked_mul(b) {
        Some(v) => v,
        None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()),
    }
}

fn __qneg(a: i64) -> i64 {
    match a.checked_neg() {
        Some(v) => v,
        None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()),
    }
}

fn __qabs(a: i64) -> i64 {
    match a.checked_abs() {
        Some(v) => v,
        None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()),
    }
}

fn __qdiv(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        __qraise("ZeroDivisionError", "float division by zero".to_string());
    }
    a / b
}

fn __qfloordiv(a: i64, b: i64) -> i64 {
    if b == 0 {
        __qraise("ZeroDivisionError", "integer division or modulo by zero".to_string());
    }
    let q = match a.checked_div(b) {
        Some(v) => v,
        None => __qraise("OverflowError", "integer division overflow".to_string()),
    };
    let r = a.checked_rem(b).unwrap_or(0);
    if r != 0 && ((r < 0) != (b < 0)) {
        match q.checked_sub(1) {
            Some(v) => v,
            None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()),
        }
    } else {
        q
    }
}

fn __qmod(a: i64, b: i64) -> i64 {
    if b == 0 {
        __qraise("ZeroDivisionError", "integer division or modulo by zero".to_string());
    }
    let r = a.checked_rem(b).unwrap_or(0);
    if r != 0 && ((r < 0) != (b < 0)) {
        match r.checked_add(b) {
            Some(v) => v,
            None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()),
        }
    } else {
        r
    }
}

fn __qmodf(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        __qraise("ZeroDivisionError", "float modulo".to_string());
    }
    let r = a % b;
    if r != 0.0 && ((r < 0.0) != (b < 0.0)) { r + b } else { r }
}

fn __qpow(a: i64, b: i64) -> i64 {
    if b < 0 {
        __qraise("ValueError", "negative exponent for integer power".to_string());
    }
    if b > u32::MAX as i64 {
        __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string());
    }
    match a.checked_pow(b as u32) {
        Some(v) => v,
        None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()),
    }
}

fn __qslice(len: usize, start: Option<i64>, stop: Option<i64>, step: Option<i64>) -> Vec<usize> {
    let step = step.unwrap_or(1);
    if step == 0 { panic!("slice step cannot be zero"); }
    let len_i = len as i64;
    let mut out: Vec<usize> = Vec::new();
    if step > 0 {
        let mut st = start.unwrap_or(0);
        if st < 0 { st += len_i; }
        if st < 0 { st = 0; }
        let mut sp = stop.unwrap_or(len_i);
        if sp < 0 { sp += len_i; }
        if sp > len_i { sp = len_i; }
        if sp < 0 { sp = 0; }
        let mut i = st;
        while i < sp {
            if i >= 0 && i < len_i { out.push(i as usize); }
            i += step;
        }
    } else {
        let mut st = start.unwrap_or(len_i - 1);
        if st < 0 { st += len_i; }
        if st >= len_i { st = len_i - 1; }
        let mut sp = match stop {
            Some(x) => {
                let mut v = x;
                if v < 0 { v += len_i; }
                v
            }
            None => -len_i - 1,
        };
        if sp >= len_i { sp = len_i - 1; }
        let mut i = st;
        while i > sp {
            if i >= 0 && i < len_i { out.push(i as usize); }
            i += step;
        }
    }
    out
}

fn __qround_even(x: f64, n: i64) -> f64 {
    let scale = 10f64.powi(n as i32);
    let v = x * scale;
    let f = v.floor();
    let frac = v - f;
    let r = if (frac - 0.5).abs() < 1e-9 {
        if (f as i64) % 2 == 0 { f } else { f + 1.0 }
    } else {
        v.round()
    };
    r / scale
}
fn __qchr(n: i64) -> String {
    let c = char::from_u32(n as u32).unwrap_or_else(|| panic!("chr() arg not in range"));
    c.to_string()
}
fn __qord(s: &str) -> i64 {
    let mut it = s.chars();
    let c = it.next().unwrap_or_else(|| panic!("ord() expected a character"));
    if it.next().is_some() { panic!("ord() expected a character, but string of length > 1 found"); }
    c as i64
}
fn __qstr_repeat(s: &str, n: i64) -> String {
    if n <= 0 { String::new() } else { s.repeat(n as usize) }
}

fn __qlist_repeat<T: Clone>(v: &[T], n: i64) -> Vec<T> {
    if n <= 0 { return Vec::new(); }
    let mut out = Vec::new();
    for _ in 0..n {
        out.extend(v.iter().cloned());
    }
    out
}

fn __qrepr_str(s: &str) -> String {
    let mut out = String::from("'");
    for c in s.chars() {
        match c {
            '\'' => out.push_str("\\'"),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out.push('\'');
    out
}

trait QRepr { fn qrepr(&self) -> String; }
impl<T: QRepr + ?Sized> QRepr for &mut T { fn qrepr(&self) -> String { (**self).qrepr() } }
impl QRepr for i64 { fn qrepr(&self) -> String { format!("{}", self) } }
impl QRepr for f64 { fn qrepr(&self) -> String { __qf(*self) } }
impl QRepr for bool { fn qrepr(&self) -> String { __qb(*self).to_string() } }
impl QRepr for String { fn qrepr(&self) -> String { __qrepr_str(self) } }
impl QRepr for () { fn qrepr(&self) -> String { "()".to_string() } }
impl<T> QRepr for Rc<RefCell<T>> { fn qrepr(&self) -> String { "<object>".to_string() } }
impl<T: QRepr> QRepr for Vec<T> {
    fn qrepr(&self) -> String {
        let parts: Vec<String> = self.iter().map(|x| x.qrepr()).collect();
        format!("[{}]", parts.join(", "))
    }
}
impl<T: QRepr> QRepr for VecDeque<T> {
    fn qrepr(&self) -> String {
        let parts: Vec<String> = self.iter().map(|x| x.qrepr()).collect();
        format!("deque([{}])", parts.join(", "))
    }
}
impl<T: QRepr + Ord> QRepr for BTreeSet<T> {
    fn qrepr(&self) -> String {
        if self.is_empty() { return "set()".to_string(); }
        let parts: Vec<String> = self.iter().map(|x| x.qrepr()).collect();
        format!("{{{}}}", parts.join(", "))
    }
}
impl<A: QRepr> QRepr for (A,) {
    fn qrepr(&self) -> String { format!("({},)", self.0.qrepr()) }
}
impl<A: QRepr, B: QRepr> QRepr for (A, B) {
    fn qrepr(&self) -> String { format!("({}, {})", self.0.qrepr(), self.1.qrepr()) }
}
impl<A: QRepr, B: QRepr, C: QRepr> QRepr for (A, B, C) {
    fn qrepr(&self) -> String { format!("({}, {}, {})", self.0.qrepr(), self.1.qrepr(), self.2.qrepr()) }
}
impl<A: QRepr, B: QRepr, C: QRepr, D: QRepr> QRepr for (A, B, C, D) {
    fn qrepr(&self) -> String { format!("({}, {}, {}, {})", self.0.qrepr(), self.1.qrepr(), self.2.qrepr(), self.3.qrepr()) }
}
fn __qrepr<T: QRepr + ?Sized>(v: &T) -> String { v.qrepr() }
impl<K: QRepr + Ord + std::hash::Hash + Eq, V: QRepr> QRepr for HashMap<K, V> {
    fn qrepr(&self) -> String {
        let mut ks: Vec<&K> = self.keys().collect();
        ks.sort();
        let parts: Vec<String> = ks.iter().map(|k| format!("{}: {}", k.qrepr(), self.get(*k).unwrap().qrepr())).collect();
        format!("{{{}}}", parts.join(", "))
    }
}


trait QTruth { fn qtruthy(&self) -> bool; }
impl<T: QTruth + ?Sized> QTruth for &mut T { fn qtruthy(&self) -> bool { (**self).qtruthy() } }
impl QTruth for bool { fn qtruthy(&self) -> bool { *self } }
impl QTruth for i64 { fn qtruthy(&self) -> bool { *self != 0 } }
impl QTruth for f64 { fn qtruthy(&self) -> bool { *self != 0.0 } }
impl QTruth for String { fn qtruthy(&self) -> bool { !self.is_empty() } }
impl<T> QTruth for Vec<T> { fn qtruthy(&self) -> bool { !self.is_empty() } }
impl<T> QTruth for Rc<RefCell<T>> { fn qtruthy(&self) -> bool { true } }
impl<T> QTruth for VecDeque<T> { fn qtruthy(&self) -> bool { !self.is_empty() } }
impl<K, V> QTruth for HashMap<K, V> { fn qtruthy(&self) -> bool { !self.is_empty() } }
impl<T: Ord> QTruth for BTreeSet<T> { fn qtruthy(&self) -> bool { !self.is_empty() } }
fn __qtruthy<T: QTruth + ?Sized>(v: &T) -> bool { v.qtruthy() }

trait QIsNone { fn qis_none(&self) -> bool; }
impl QIsNone for i64 { fn qis_none(&self) -> bool { false } }
impl QIsNone for f64 { fn qis_none(&self) -> bool { false } }
impl QIsNone for bool { fn qis_none(&self) -> bool { false } }
impl QIsNone for String { fn qis_none(&self) -> bool { false } }
impl<T> QIsNone for Vec<T> { fn qis_none(&self) -> bool { false } }
impl<T> QIsNone for VecDeque<T> { fn qis_none(&self) -> bool { false } }
impl<K, V> QIsNone for HashMap<K, V> { fn qis_none(&self) -> bool { false } }
impl<T: Ord> QIsNone for BTreeSet<T> { fn qis_none(&self) -> bool { false } }
impl<T> QIsNone for Rc<RefCell<T>> { fn qis_none(&self) -> bool { false } }
impl QIsNone for QDate { fn qis_none(&self) -> bool { false } }
impl QIsNone for QDateTime { fn qis_none(&self) -> bool { false } }
impl QIsNone for QTimeDelta { fn qis_none(&self) -> bool { false } }
fn __qis_none<T: QIsNone + ?Sized>(v: &T) -> bool { v.qis_none() }

// ---------------- JSON ----------------
#[derive(Clone, Debug, PartialEq)]
enum QJson { Null, Bool(bool), Int(i64), Float(f64), Str(String), List(Vec<QJson>), Dict(Vec<(String, QJson)>) }

trait QToJson { fn qtojson(&self) -> QJson; }
impl QToJson for i64 { fn qtojson(&self) -> QJson { QJson::Int(*self) } }
impl QToJson for f64 { fn qtojson(&self) -> QJson { QJson::Float(*self) } }
impl QToJson for bool { fn qtojson(&self) -> QJson { QJson::Bool(*self) } }
impl QToJson for String { fn qtojson(&self) -> QJson { QJson::Str(self.clone()) } }
impl QToJson for QJson { fn qtojson(&self) -> QJson { self.clone() } }
impl<T: QToJson> QToJson for Vec<T> {
    fn qtojson(&self) -> QJson { QJson::List(self.iter().map(|x| x.qtojson()).collect()) }
}
impl<T: QToJson + Ord> QToJson for BTreeSet<T> {
    fn qtojson(&self) -> QJson { QJson::List(self.iter().map(|x| x.qtojson()).collect()) }
}
impl<T: QToJson> QToJson for HashMap<String, T> {
    fn qtojson(&self) -> QJson {
        let mut keys: Vec<String> = self.keys().cloned().collect();
        keys.sort();
        let pairs: Vec<(String, QJson)> = keys.into_iter().map(|k| {
            let v = self.get(&k).unwrap().qtojson();
            (k, v)
        }).collect();
        QJson::Dict(pairs)
    }
}
impl<T: QToJson> QToJson for HashMap<i64, T> {
    fn qtojson(&self) -> QJson {
        let mut keys: Vec<i64> = self.keys().cloned().collect();
        keys.sort();
        let pairs: Vec<(String, QJson)> = keys.into_iter().map(|k| {
            let v = self.get(&k).unwrap().qtojson();
            (format!("{}", k), v)
        }).collect();
        QJson::Dict(pairs)
    }
}
impl<A: QToJson, B: QToJson> QToJson for (A, B) {
    fn qtojson(&self) -> QJson { QJson::List(vec![self.0.qtojson(), self.1.qtojson()]) }
}

fn __qjson_escape(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if (c as u32) < 0x7f => out.push(c),
            c => {
                let cp = c as u32;
                if cp <= 0xffff {
                    out.push_str(&format!("\\u{:04x}", cp));
                } else {
                    let v = cp - 0x10000;
                    let hi = 0xd800 + (v >> 10);
                    let lo = 0xdc00 + (v & 0x3ff);
                    out.push_str(&format!("\\u{:04x}\\u{:04x}", hi, lo));
                }
            }
        }
    }
    out.push('"');
    out
}

fn __qjson_ser(v: &QJson) -> String {
    match v {
        QJson::Null => "null".to_string(),
        QJson::Bool(b) => if *b { "true".to_string() } else { "false".to_string() },
        QJson::Int(i) => format!("{}", i),
        QJson::Float(f) => __qf(*f),
        QJson::Str(s) => __qjson_escape(s),
        QJson::List(items) => {
            let parts: Vec<String> = items.iter().map(__qjson_ser).collect();
            format!("[{}]", parts.join(", "))
        }
        QJson::Dict(pairs) => {
            let parts: Vec<String> = pairs.iter().map(|(k, v)| format!("{}: {}", __qjson_escape(k), __qjson_ser(v))).collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

fn __qjson_dumps<T: QToJson>(v: &T) -> String { __qjson_ser(&v.qtojson()) }
fn __qjson_ser_indent(v: &QJson, level: usize, ind: usize) -> String {
    let pad = " ".repeat(level * ind);
    let pad2 = " ".repeat((level + 1) * ind);
    match v {
        QJson::List(items) => {
            if items.is_empty() { return "[]".to_string(); }
            let parts: Vec<String> = items.iter().map(|x| format!("{}{}", pad2, __qjson_ser_indent(x, level + 1, ind))).collect();
            format!("[\n{}\n{}]", parts.join(",\n"), pad)
        }
        QJson::Dict(pairs) => {
            if pairs.is_empty() { return "{}".to_string(); }
            let parts: Vec<String> = pairs.iter().map(|(k, val)| format!("{}{}: {}", pad2, __qjson_escape(k), __qjson_ser_indent(val, level + 1, ind))).collect();
            format!("{{\n{}\n{}}}", parts.join(",\n"), pad)
        }
        other => __qjson_ser(other),
    }
}
fn __qjson_dumps_indent<T: QToJson>(v: &T, ind: usize) -> String {
    __qjson_ser_indent(&v.qtojson(), 0, ind)
}


struct QJsonParser { chars: Vec<char>, pos: usize }
impl QJsonParser {
    fn new(s: &str) ->Self { QJsonParser { chars: s.chars().collect(), pos: 0 } }
    fn skip_ws(&mut self) {
        while self.pos < self.chars.len() && self.chars[self.pos].is_whitespace() { self.pos += 1; }
    }
    fn peek(&self) -> Option<char> { self.chars.get(self.pos).cloned() }
    fn parse_value(&mut self) -> QJson {
        self.skip_ws();
        match self.peek() {
            Some('{') => self.parse_object(),
            Some('[') => self.parse_array(),
            Some('"') => QJson::Str(self.parse_string()),
            Some('t') => { self.expect_word("true"); QJson::Bool(true) }
            Some('f') => { self.expect_word("false"); QJson::Bool(false) }
            Some('n') => { self.expect_word("null"); QJson::Null }
            Some(c) if c == '-' || c.is_ascii_digit() => self.parse_number(),
            _ => panic!("json: invalid input"),
        }
    }
    fn expect_word(&mut self, w: &str) {
        for ch in w.chars() {
            if self.peek() != Some(ch) { panic!("json: invalid literal"); }
            self.pos += 1;
        }
    }
    fn parse_array(&mut self) -> QJson {
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(']') { self.pos += 1; return QJson::List(items); }
        loop {
            items.push(self.parse_value());
            self.skip_ws();
            match self.peek() {
                Some(',') => { self.pos += 1; }
                Some(']') => { self.pos += 1; break; }
                _ => panic!("json: invalid array"),
            }
        }
        QJson::List(items)
    }
    fn parse_object(&mut self) -> QJson {
        self.pos += 1;
        let mut pairs = Vec::new();
        self.skip_ws();
        if self.peek() == Some('}') { self.pos += 1; return QJson::Dict(pairs); }
        loop {
            self.skip_ws();
            if self.peek() != Some('"') { panic!("json: object key must be a string"); }
            let key = self.parse_string();
            self.skip_ws();
            if self.peek() != Some(':') { panic!("json: expected ':'"); }
            self.pos += 1;
            let val = self.parse_value();
            pairs.push((key, val));
            self.skip_ws();
            match self.peek() {
                Some(',') => { self.pos += 1; }
                Some('}') => { self.pos += 1; break; }
                _ => panic!("json: invalid object"),
            }
        }
        QJson::Dict(pairs)
    }
    fn parse_string(&mut self) -> String {
        self.pos += 1;
        let mut out = String::new();
        loop {
            let ch = match self.peek() { Some(c) => c, None => panic!("json: unterminated string") };
            self.pos += 1;
            if ch == '"' { break; }
            if ch == '\\' {
                let e = match self.peek() { Some(c) => c, None => panic!("json: bad escape") };
                self.pos += 1;
                match e {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{08}'),
                    'f' => out.push('\u{0c}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let hi = self.read_hex4();
                        if (0xD800..=0xDBFF).contains(&hi) {
                            if self.peek() == Some('\\') {
                                self.pos += 1;
                                if self.peek() == Some('u') { self.pos += 1; }
                                let lo = self.read_hex4();
                                let cp = 0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00);
                                out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                            } else {
                                out.push('\u{fffd}');
                            }
                        } else {
                            out.push(char::from_u32(hi).unwrap_or('\u{fffd}'));
                        }
                    }
                    _ => panic!("json: bad escape"),
                }
            } else {
                out.push(ch);
            }
        }
        out
    }
    fn read_hex4(&mut self) -> u32 {
        let mut v: u32 = 0;
        for _ in 0..4 {
            let c = match self.peek() { Some(c) => c, None => panic!("json: bad unicode escape") };
            self.pos += 1;
            let d = c.to_digit(16).unwrap_or_else(|| panic!("json: bad unicode escape"));
            v = v * 16 + d;
        }
        v
    }
    fn parse_number(&mut self) -> QJson {
        let start = self.pos;
        if self.peek() == Some('-') { self.pos += 1; }
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() { self.pos += 1; } else { break; }
        }
        let mut is_float = false;
        if self.peek() == Some('.') {
            is_float = true;
            self.pos += 1;
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() { self.pos += 1; } else { break; }
            }
        }
        if matches!(self.peek(), Some('e') | Some('E')) {
            is_float = true;
            self.pos += 1;
            if matches!(self.peek(), Some('+') | Some('-')) { self.pos += 1; }
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() { self.pos += 1; } else { break; }
            }
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        if is_float {
            QJson::Float(text.parse::<f64>().unwrap_or_else(|_| panic!("json: bad number")))
        } else {
            QJson::Int(text.parse::<i64>().unwrap_or_else(|_| panic!("json: bad number")))
        }
    }
}

fn __qjson_parse(s: &str) -> QJson {
    let mut p = QJsonParser::new(s);
    let v = p.parse_value();
    p.skip_ws();
    if p.pos < p.chars.len() { panic!("json: trailing data"); }
    v
}

impl QJson {
    fn __get(&self, key: &str) -> QJson {
        match self {
            QJson::Dict(pairs) => {
                for (k, v) in pairs { if k == key { return v.clone(); } }
                QJson::Null
            }
            QJson::Null => QJson::Null,
            _ => panic!("json: not an object"),
        }
    }
    fn __geti(&self, i: i64) -> QJson {
        match self {
            QJson::List(items) => items[__qidx(items.len(), i)].clone(),
            _ => panic!("json: not a list"),
        }
    }
    fn __set(&mut self, key: &str, val: QJson) {
        match self {
            QJson::Dict(pairs) => {
                for (k, v) in pairs.iter_mut() {
                    if k == key { *v = val; return; }
                }
                pairs.push((key.to_string(), val));
            }
            _ => panic!("json: not an object"),
        }
    }
    fn __contains(&self, key: &str) -> bool {
        match self {
            QJson::Dict(pairs) => pairs.iter().any(|(k, _)| k == key),
            _ => false,
        }
    }
    fn __keys(&self) -> Vec<String> {
        match self {
            QJson::Dict(pairs) => pairs.iter().map(|(k, _)| k.clone()).collect(),
            _ => panic!("json: not an object"),
        }
    }
    fn __truthy(&self) -> bool {
        match self {
            QJson::Null => false,
            QJson::Bool(b) => *b,
            QJson::Int(i) => *i != 0,
            QJson::Float(f) => *f != 0.0,
            QJson::Str(s) => !s.is_empty(),
            QJson::List(v) => !v.is_empty(),
            QJson::Dict(p) => !p.is_empty(),
        }
    }
    fn __as_i64(&self) -> i64 {
        match self {
            QJson::Int(i) => *i,
            QJson::Float(f) => *f as i64,
            QJson::Bool(b) => if *b { 1 } else { 0 },
            QJson::Str(s) => s.trim().parse::<i64>().unwrap_or_else(|_| panic!("invalid literal for int()")),
            QJson::Null => 0,
            _ => panic!("json: not a number"),
        }
    }
    fn __as_f64(&self) -> f64 {
        match self {
            QJson::Int(i) => *i as f64,
            QJson::Float(f) => *f,
            QJson::Bool(b) => if *b { 1.0 } else { 0.0 },
            QJson::Str(s) => s.trim().parse::<f64>().unwrap_or_else(|_| panic!("could not convert string to float")),
            QJson::Null => 0.0,
            _ => panic!("json: not a number"),
        }
    }
    fn __as_str(&self) -> String {
        match self {
            QJson::Str(s) => s.clone(),
            QJson::Int(i) => format!("{}", i),
            QJson::Float(f) => __qf(*f),
            QJson::Bool(b) => __qb(*b).to_string(),
            QJson::Null => "None".to_string(),
            _ => panic!("json: not a string"),
        }
    }
    fn __repr(&self) -> String {
        match self {
            QJson::Null => "None".to_string(),
            QJson::Bool(b) => __qb(*b).to_string(),
            QJson::Int(i) => format!("{}", i),
            QJson::Float(f) => __qf(*f),
            QJson::Str(s) => __qrepr_str(s),
            QJson::List(items) => {
                let parts: Vec<String> = items.iter().map(|x| x.__repr()).collect();
                format!("[{}]", parts.join(", "))
            }
            QJson::Dict(pairs) => {
                let parts: Vec<String> = pairs.iter().map(|(k, v)| format!("{}: {}", __qrepr_str(k), v.__repr())).collect();
                format!("{{{}}}", parts.join(", "))
            }
        }
    }
    fn __py(&self) -> String {
        match self {
            QJson::Str(s) => s.clone(),
            _ => self.__repr(),
        }
    }
}

fn __qjson_len(v: &QJson) -> i64 {
    match v {
        QJson::List(items) => items.len() as i64,
        QJson::Dict(pairs) => pairs.len() as i64,
        QJson::Str(s) => s.chars().count() as i64,
        _ => panic!("json value has no length"),
    }
}

fn __qjson_eq<T: QToJson>(j: &QJson, v: &T) -> bool { j == &v.qtojson() }
fn __qjson_py(v: &QJson) -> String { v.__py() }

impl QTruth for QJson { fn qtruthy(&self) -> bool { self.__truthy() } }
impl QIsNone for QJson { fn qis_none(&self) -> bool { matches!(self, QJson::Null) } }
impl QRepr for QJson { fn qrepr(&self) -> String { self.__py() } }

// ---------------- random (deterministic) ----------------
struct QRandom { state: u64 }
impl QRandom {
    fn new(seed: u64) -> QRandom { QRandom { state: if seed == 0 { 1 } else { seed } } }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }
    fn float(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) / ((1u64 << 53) as f64)
    }
    fn randint(&mut self, a: i64, b: i64) -> i64 {
        if b < a { panic!("empty range for randint"); }
        let span = (b - a + 1) as u64;
        a + (self.next_u64() % span) as i64
    }
}
thread_local! {
    static __QRNG: RefCell<QRandom> = RefCell::new(QRandom::new(0x9E3779B97F4A7C15));
}
fn __qrand_float() -> f64 { __QRNG.with(|r| r.borrow_mut().float()) }
fn __qrand_int(a: i64, b: i64) -> i64 { __QRNG.with(|r| r.borrow_mut().randint(a, b)) }
fn __qrand_range(a: i64, b: i64, step: i64) -> i64 {
    if step == 0 { panic!("range() arg 3 must not be zero"); }
    if (step > 0 && a >= b) || (step < 0 && a <= b) { panic!("empty range for randrange"); }
    let n = if step > 0 { (b - a - 1) / step + 1 } else { (a - b - 1) / (-step) + 1 };
    __qrand_int(0, n - 1) * step + a
}
fn __qrand_seed(s: i64) {
    __QRNG.with(|r| {
        let mut g = r.borrow_mut();
        let st = (s as u64).wrapping_add(0x9E3779B97F4A7C15);
        g.state = if st == 0 { 1 } else { st };
    });
}

// ---------------- datetime ----------------
fn __qdays_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
fn __qcivil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct QDate { days: i64 }
impl QDate {
    fn from_ymd(y: i64, m: i64, d: i64) -> QDate {
        if m < 1 || m > 12 || d < 1 || d > 31 { panic!("invalid date"); }
        let days = __qdays_from_civil(y, m, d);
        let (yy, mm, dd) = __qcivil_from_days(days);
        if yy != y || mm != m || dd != d { panic!("invalid date"); }
        QDate { days }
    }
    fn today() -> QDate {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        QDate { days: secs.div_euclid(86400) }
    }
    fn year(&self) -> i64 { __qcivil_from_days(self.days).0 }
    fn month(&self) -> i64 { __qcivil_from_days(self.days).1 }
    fn day(&self) -> i64 { __qcivil_from_days(self.days).2 }
    fn weekday(&self) -> i64 { (self.days + 3).rem_euclid(7) }
    fn isoformat(&self) -> String {
        let (y, m, d) = __qcivil_from_days(self.days);
        format!("{:04}-{:02}-{:02}", y, m, d)
    }
}
impl QDate {
    fn strftime(&self, fmt: &str) -> String {
        QDateTime { secs: self.days * 86400 }.strftime(fmt)
    }
}
impl QRepr for QDate { fn qrepr(&self) -> String { self.isoformat() } }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct QTimeDelta { total_seconds: i64 }
impl QTimeDelta {
    fn new_days(d: i64) -> QTimeDelta { QTimeDelta { total_seconds: d * 86400 } }
    fn from_seconds(s: i64) -> QTimeDelta { QTimeDelta { total_seconds: s } }
    fn total_seconds(&self) -> i64 { self.total_seconds }
    fn days(&self) -> i64 { self.total_seconds.div_euclid(86400) }
    fn seconds(&self) -> i64 { self.total_seconds.rem_euclid(86400) }
}
impl QRepr for QTimeDelta {
    fn qrepr(&self) -> String {
        let d = self.days();
        let s = self.seconds();
        let h = s / 3600;
        let m = (s % 3600) / 60;
        let sec = s % 60;
        if d == 0 {
            format!("{}:{:02}:{:02}", h, m, sec)
        } else {
            format!("{} day{}, {}:{:02}:{:02}", d, if d == 1 || d == -1 { "" } else { "s" }, h, m, sec)
        }
    }
}
impl QTruth for QTimeDelta { fn qtruthy(&self) -> bool { self.total_seconds != 0 } }
fn __qdate_add(d: QDate, td: QTimeDelta) -> QDate { QDate { days: d.days + td.total_seconds().div_euclid(86400) } }
fn __qdate_sub_td(d: QDate, td: QTimeDelta) -> QDate { QDate { days: d.days - td.total_seconds().div_euclid(86400) } }
fn __qdate_diff(a: QDate, b: QDate) -> QTimeDelta { QTimeDelta::from_seconds((a.days - b.days) * 86400) }
fn __qtd_add(a: QTimeDelta, b: QTimeDelta) -> QTimeDelta { QTimeDelta::from_seconds(a.total_seconds() + b.total_seconds()) }
fn __qtd_sub(a: QTimeDelta, b: QTimeDelta) -> QTimeDelta { QTimeDelta::from_seconds(a.total_seconds() - b.total_seconds()) }
fn __qtd_mul(a: QTimeDelta, n: i64) -> QTimeDelta { QTimeDelta::from_seconds(a.total_seconds() * n) }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct QDateTime { secs: i64 }
impl QDateTime {
    fn from_ymd_hms(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> QDateTime {
        let date = QDate::from_ymd(y, mo, d);
        if h < 0 || h > 23 || mi < 0 || mi > 59 || s < 0 || s > 59 { panic!("invalid time"); }
        QDateTime { secs: date.days * 86400 + h * 3600 + mi * 60 + s }
    }
    fn now() -> QDateTime {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        QDateTime { secs }
    }
    fn date(&self) -> QDate { QDate { days: self.secs.div_euclid(86400) } }
    fn day_secs(&self) -> i64 { self.secs.rem_euclid(86400) }
    fn year(&self) -> i64 { self.date().year() }
    fn month(&self) -> i64 { self.date().month() }
    fn day(&self) -> i64 { self.date().day() }
    fn hour(&self) -> i64 { self.day_secs() / 3600 }
    fn minute(&self) -> i64 { (self.day_secs() % 3600) / 60 }
    fn second(&self) -> i64 { self.day_secs() % 60 }
    fn strftime(&self, fmt: &str) -> String {
        let mut out = String::new();
        let chars: Vec<char> = fmt.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '%' && i + 1 < chars.len() {
                match chars[i + 1] {
                    'Y' => out.push_str(&format!("{:04}", self.year())),
                    'm' => out.push_str(&format!("{:02}", self.month())),
                    'd' => out.push_str(&format!("{:02}", self.day())),
                    'H' => out.push_str(&format!("{:02}", self.hour())),
                    'M' => out.push_str(&format!("{:02}", self.minute())),
                    'S' => out.push_str(&format!("{:02}", self.second())),
                    'A' => out.push_str(__qweekday_name(self.date().weekday())),
                    'B' => out.push_str(__qmonth_name(self.month())),
                    'j' => {
                        let y = self.year();
                        let start = __qdays_from_civil(y, 1, 1);
                        out.push_str(&format!("{:03}", self.date().days - start + 1));
                    }
                    '%' => out.push('%'),
                    other => { out.push('%'); out.push(other); }
                }
                i += 2;
            } else {
                out.push(chars[i]);
                i += 1;
            }
        }
        out
    }
}
impl QRepr for QDateTime {
    fn qrepr(&self) -> String {
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", self.year(), self.month(), self.day(), self.hour(), self.minute(), self.second())
    }
}
fn __qdt_add(dt: QDateTime, td: QTimeDelta) -> QDateTime { QDateTime { secs: dt.secs + td.total_seconds() } }
fn __qdt_sub_td(dt: QDateTime, td: QTimeDelta) -> QDateTime { QDateTime { secs: dt.secs - td.total_seconds() } }
fn __qdt_diff(a: QDateTime, b: QDateTime) -> QTimeDelta { QTimeDelta::from_seconds(a.secs - b.secs) }

// ---------------- files ----------------
struct QFile { path: String, mode: char, content: String, pos: usize }
impl QFile {
    fn open(path: &str, mode: &str) -> QFile {
        let m = mode.chars().next().unwrap_or('r');
        match m {
            'r' => {
                let content = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read file {}: {}", path, e));
                QFile { path: path.to_string(), mode: 'r', content, pos: 0 }
            }
            'w' => {
                std::fs::write(path, "").unwrap_or_else(|e| panic!("cannot write file {}: {}", path, e));
                QFile { path: path.to_string(), mode: 'w', content: String::new(), pos: 0 }
            }
            'a' => {
                let _ = std::fs::OpenOptions::new().create(true).append(true).open(path);
                QFile { path: path.to_string(), mode: 'a', content: String::new(), pos: 0 }
            }
            _ => panic!("unsupported file mode '{}'", mode),
        }
    }
    fn read(&mut self) -> String {
        if self.pos >= self.content.len() { return String::new(); }
        let s = self.content[self.pos..].to_string();
        self.pos = self.content.len();
        s
    }
    fn readline(&mut self) -> String {
        if self.pos >= self.content.len() { return String::new(); }
        let rest = &self.content[self.pos..];
        match rest.find('\n') {
            Some(i) => {
                let line = rest[..=i].to_string();
                self.pos += i + 1;
                line
            }
            None => {
                let line = rest.to_string();
                self.pos = self.content.len();
                line
            }
        }
    }
    fn readlines(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        loop {
            let l = self.readline();
            if l.is_empty() { break; }
            out.push(l);
        }
        out
    }
    fn __lines(&self) -> Vec<String> {
        self.content.split_inclusive('\n').map(|s| s.to_string()).collect()
    }
    fn write(&mut self, s: &str) {
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.path).unwrap_or_else(|e| panic!("cannot write file {}: {}", self.path, e));
        f.write_all(s.as_bytes()).unwrap();
    }
    fn close(&mut self) {}
}

// ---------------- os.path ----------------
fn __qpath_join(parts: &[&str]) -> String {
    let mut out = String::new();
    for p in parts {
        if p.is_empty() { continue; }
        if out.is_empty() || p.starts_with('/') {
            out = p.to_string();
        } else {
            out = format!("{}/{}", out.trim_end_matches('/'), p.trim_start_matches('/'));
        }
    }
    out
}
fn __qpath_isfile(p: &str) -> bool { std::path::Path::new(p).is_file() }
fn __qpath_isdir(p: &str) -> bool { std::path::Path::new(p).is_dir() }
fn __qpath_abspath(p: &str) -> String {
    match std::fs::canonicalize(p) {
        Ok(x) => x.to_string_lossy().to_string(),
        Err(_) => std::env::current_dir().map(|d| d.join(p).to_string_lossy().to_string()).unwrap_or_else(|_| p.to_string()),
    }
}
fn __qpath_splitext(p: &str) -> (String, String) {
    let name = std::path::Path::new(p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    match name.rfind('.') {
        Some(i) if i > 0 => {
            let dir_len = p.len() - name.len();
            let cut = dir_len + i;
            (p[..cut].to_string(), p[cut..].to_string())
        }
        _ => (p.to_string(), String::new()),
    }
}
fn __qpath_exists(p: &str) -> bool { std::path::Path::new(p).exists() }
fn __qpath_basename(p: &str) -> String {
    std::path::Path::new(p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}
fn __qpath_dirname(p: &str) -> String {
    match std::path::Path::new(p).parent() {
        Some(x) => if x.as_os_str().is_empty() { String::new() } else { x.to_string_lossy().to_string() },
        None => String::new(),
    }
}

fn __qargv() -> Vec<String> { std::env::args().collect() }
fn __qrange(a: i64, b: i64, step: i64) -> Vec<i64> {
    if step == 0 { panic!("range() step cannot be zero"); }
    let mut out = Vec::new();
    let mut i = a;
    if step > 0 {
        while i < b { out.push(i); i += step; }
    } else {
        while i > b { out.push(i); i += step; }
    }
    out
}

fn __qzfill(s: &str, width: i64) -> String {
    let n = s.chars().count() as i64;
    if n >= width { return s.to_string(); }
    let pad = (width - n) as usize;
    if s.starts_with('-') || s.starts_with('+') {
        format!("{}{}{}", &s[..1], "0".repeat(pad), &s[1..])
    } else {
        format!("{}{}", "0".repeat(pad), s)
    }
}
fn __qcenter(s: &str, width: i64, fill: char) -> String {
    let n = s.chars().count() as i64;
    if n >= width { return s.to_string(); }
    let marg = width - n;
    let left = marg / 2 + (marg & width & 1);
    let right = marg - left;
    format!("{}{}{}", fill.to_string().repeat(left as usize), s, fill.to_string().repeat(right as usize))
}
fn __qljust(s: &str, width: i64, fill: char) -> String {
    let n = s.chars().count() as i64;
    if n >= width { return s.to_string(); }
    format!("{}{}", s, fill.to_string().repeat((width - n) as usize))
}
fn __qrjust(s: &str, width: i64, fill: char) -> String {
    let n = s.chars().count() as i64;
    if n >= width { return s.to_string(); }
    format!("{}{}", fill.to_string().repeat((width - n) as usize), s)
}
fn __qtitle(s: &str) -> String {
    let mut out = String::new();
    let mut start = true;
    for c in s.chars() {
        if c.is_alphabetic() {
            if start { for u in c.to_uppercase() { out.push(u); } } else { for l in c.to_lowercase() { out.push(l); } }
            start = false;
        } else {
            out.push(c);
            start = true;
        }
    }
    out
}
fn __qcapitalize(s: &str) -> String {
    let mut out = String::new();
    let mut first = true;
    for c in s.chars() {
        if first && c.is_alphabetic() {
            for u in c.to_uppercase() { out.push(u); }
            first = false;
        } else {
            for l in c.to_lowercase() { out.push(l); }
        }
    }
    out
}

// ---------------- simple regex engine ----------------
#[derive(Clone)]
enum QReNode {
    Lit(char),
    Any,
    Class(bool, Vec<(char, char)>),
    Start,
    End,
    Seq(Vec<QReNode>),
    Alt(Vec<QReNode>),
    Repeat(std::boxed::Box<QReNode>, usize, Option<usize>),
    Group(usize, std::boxed::Box<QReNode>),
}

struct QReParser { chars: Vec<char>, pos: usize, groups: usize }
impl QReParser {
    fn new(p: &str) -> QReParser { QReParser { chars: p.chars().collect(), pos: 0, groups: 0 } }
    fn peek(&self) -> Option<char> { self.chars.get(self.pos).cloned() }
    fn parse(&mut self) -> QReNode {
        let n = self.parse_alt();
        if self.pos < self.chars.len() { panic!("invalid regex"); }
        n
    }
    fn parse_alt(&mut self) -> QReNode {
        let mut alts = vec![self.parse_seq()];
        while self.peek() == Some('|') {
            self.pos += 1;
            alts.push(self.parse_seq());
        }
        if alts.len() == 1 { alts.remove(0) } else { QReNode::Alt(alts) }
    }
    fn parse_seq(&mut self) -> QReNode {
        let mut items = Vec::new();
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' { break; }
            let atom = self.parse_atom();
            let node = self.parse_quant(atom);
            items.push(node);
        }
        if items.len() == 1 { items.remove(0) } else { QReNode::Seq(items) }
    }
    fn parse_quant(&mut self, atom: QReNode) -> QReNode {
        let mut node = atom;
        loop {
            match self.peek() {
                Some('*') => { self.pos += 1; if self.peek() == Some('?') { self.pos += 1; } node = QReNode::Repeat(std::boxed::Box::new(node), 0, None); }
                Some('+') => { self.pos += 1; if self.peek() == Some('?') { self.pos += 1; } node = QReNode::Repeat(std::boxed::Box::new(node), 1, None); }
                Some('?') => { self.pos += 1; if self.peek() == Some('?') { self.pos += 1; } node = QReNode::Repeat(std::boxed::Box::new(node), 0, Some(1)); }
                _ => break,
            }
        }
        node
    }
    fn parse_atom(&mut self) -> QReNode {
        let c = match self.peek() { Some(c) => c, None => return QReNode::Seq(Vec::new()) };
        self.pos += 1;
        match c {
            '.' => QReNode::Any,
            '^' => QReNode::Start,
            '$' => QReNode::End,
            '(' => {
                let mut cap_idx: Option<usize> = None;
                if self.peek() == Some('?') {
                    self.pos += 1;
                    if self.peek() == Some(':') { self.pos += 1; }
                } else {
                    self.groups += 1;
                    cap_idx = Some(self.groups);
                }
                let inner = self.parse_alt();
                if self.peek() == Some(')') { self.pos += 1; } else { panic!("invalid regex: missing ')'"); }
                match cap_idx {
                    Some(idx) => QReNode::Group(idx, std::boxed::Box::new(inner)),
                    None => inner,
                }
            }
            '[' => self.parse_class(),
            '\\' => {
                let e = match self.peek() { Some(c) => c, None => panic!("invalid regex: trailing backslash") };
                self.pos += 1;
                match e {
                    'd' => QReNode::Class(false, vec![('0', '9')]),
                    'D' => QReNode::Class(true, vec![('0', '9')]),
                    'w' => QReNode::Class(false, vec![('a', 'z'), ('A', 'Z'), ('0', '9'), ('_', '_')]),
                    'W' => QReNode::Class(true, vec![('a', 'z'), ('A', 'Z'), ('0', '9'), ('_', '_')]),
                    's' => QReNode::Class(false, vec![(' ', ' '), ('\t', '\t'), ('\n', '\n'), ('\r', '\r')]),
                    'S' => QReNode::Class(true, vec![(' ', ' '), ('\t', '\t'), ('\n', '\n'), ('\r', '\r')]),
                    other => QReNode::Lit(other),
                }
            }
            other => QReNode::Lit(other),
        }
    }
    fn parse_class(&mut self) -> QReNode {
        let mut neg = false;
        if self.peek() == Some('^') { neg = true; self.pos += 1; }
        let mut ranges = Vec::new();
        let mut first = true;
        loop {
            let c = match self.peek() { Some(c) => c, None => panic!("invalid regex: unterminated class") };
            self.pos += 1;
            if c == ']' && !first { break; }
            first = false;
            let lo = if c == '\\' {
                let e = match self.peek() { Some(c) => c, None => panic!("invalid regex: bad class escape") };
                self.pos += 1;
                match e {
                    'd' => { ranges.push(('0', '9')); continue; }
                    'w' => { ranges.push(('a', 'z')); ranges.push(('A', 'Z')); ranges.push(('0', '9')); ranges.push(('_', '_')); continue; }
                    's' => { ranges.push((' ', ' ')); ranges.push(('\t', '\t')); ranges.push(('\n', '\n')); ranges.push(('\r', '\r')); continue; }
                    other => other,
                }
            } else { c };
            if self.peek() == Some('-') && self.chars.get(self.pos + 1).cloned().map(|x| x != ']').unwrap_or(false) {
                self.pos += 1;
                let hi = match self.peek() { Some(x) => x, None => panic!("invalid regex: bad range") };
                self.pos += 1;
                ranges.push((lo, hi));
            } else {
                ranges.push((lo, lo));
            }
        }
        QReNode::Class(neg, ranges)
    }
}

fn qre_lower(c: char) -> char {
    if c.is_ascii_uppercase() { ((c as u8) + 32) as char } else { c }
}

fn qre_class_match(neg: bool, ranges: &[(char, char)], c: char, ci: bool) -> bool {
    let mut hit = false;
    for (a, b) in ranges {
        if c >= *a && c <= *b { hit = true; break; }
    }
    if !hit && ci {
        let alt = if c.is_ascii_lowercase() {
            c.to_ascii_uppercase()
        } else if c.is_ascii_uppercase() {
            c.to_ascii_lowercase()
        } else {
            c
        };
        if alt != c {
            for (a, b) in ranges {
                if alt >= *a && alt <= *b { hit = true; break; }
            }
        }
    }
    if neg { !hit } else { hit }
}

fn qre_ends(node: &QReNode, cs: &[char], pos: usize, ci: bool) -> Vec<usize> {
    match node {
        QReNode::Lit(c) => if pos < cs.len() && (cs[pos] == *c || (ci && qre_lower(cs[pos]) == qre_lower(*c))) { vec![pos + 1] } else { Vec::new() },
        QReNode::Any => if pos < cs.len() && cs[pos] != '\n' { vec![pos + 1] } else { Vec::new() },
        QReNode::Class(neg, ranges) => if pos < cs.len() && qre_class_match(*neg, ranges, cs[pos], ci) { vec![pos + 1] } else { Vec::new() },
        QReNode::Start => if pos == 0 { vec![pos] } else { Vec::new() },
        QReNode::End => if pos == cs.len() { vec![pos] } else { Vec::new() },
        QReNode::Seq(items) => {
            let mut positions = vec![pos];
            for it in items {
                let mut next = Vec::new();
                for p in positions {
                    for e in qre_ends(it, cs, p, ci) {
                        if !next.contains(&e) { next.push(e); }
                    }
                }
                positions = next;
                if positions.is_empty() { break; }
            }
            positions
        }
        QReNode::Alt(alts) => {
            let mut out = Vec::new();
            for a in alts {
                for e in qre_ends(a, cs, pos, ci) {
                    if !out.contains(&e) { out.push(e); }
                }
            }
            out
        }
        QReNode::Group(_, inner) => qre_ends(inner, cs, pos, ci),
        QReNode::Repeat(inner, min, max) => {
            let mut out: Vec<usize> = Vec::new();
            let mut frontier = vec![pos];
            let mut count = 0usize;
            if *min == 0 { out.push(pos); }
            loop {
                if let Some(mx) = max {
                    if count >= *mx { break; }
                }
                let mut next = Vec::new();
                for p in &frontier {
                    for e in qre_ends(inner, cs, *p, ci) {
                        if !next.contains(&e) { next.push(e); }
                    }
                }
                if next.is_empty() { break; }
                count += 1;
                if count >= *min {
                    for e in &next {
                        if !out.contains(e) { out.push(*e); }
                    }
                }
                if next.iter().any(|e| *e == pos) && count > cs.len() + 1 { break; }
                if count > cs.len() + 1 { break; }
                frontier = next;
            }
            out
        }
    }
}

fn qre_find_at(node: &QReNode, cs: &[char], start: usize) -> Option<(usize, usize)> {
    if start > cs.len() { return None; }
    let ends = qre_ends(node, cs, start, false);
    if ends.is_empty() { return None; }
    let end = *ends.iter().max().unwrap();
    Some((start, end))
}

#[derive(Clone)]
struct QMatch { matched: bool, start: i64, text: String, groups: Vec<String> }

fn qre_build_match(cs: &[char], start: usize, end: usize, caps: &Vec<Option<(usize, usize)>>) -> QMatch {
    let mut groups = Vec::new();
    for c in caps.iter() {
        match c {
            Some((a, b)) => groups.push(cs[*a..*b].iter().collect()),
            None => groups.push(String::new()),
        }
    }
    QMatch { matched: true, start: start as i64, text: cs[start..end].iter().collect(), groups }
}

fn qre_ends_caps(node: &QReNode, cs: &[char], pos: usize, caps: &Vec<Option<(usize, usize)>>, ci: bool) -> Vec<(usize, Vec<Option<(usize, usize)>>)> {
    match node {
        QReNode::Lit(c) => {
            if pos < cs.len() && (cs[pos] == *c || (ci && qre_lower(cs[pos]) == qre_lower(*c))) { vec![(pos + 1, caps.clone())] } else { Vec::new() }
        }
        QReNode::Any => {
            if pos < cs.len() && cs[pos] != '\n' { vec![(pos + 1, caps.clone())] } else { Vec::new() }
        }
        QReNode::Class(neg, ranges) => {
            if pos < cs.len() && qre_class_match(*neg, ranges, cs[pos], ci) { vec![(pos + 1, caps.clone())] } else { Vec::new() }
        }
        QReNode::Start => { if pos == 0 { vec![(pos, caps.clone())] } else { Vec::new() } }
        QReNode::End => { if pos == cs.len() { vec![(pos, caps.clone())] } else { Vec::new() } }
        QReNode::Group(idx, inner) => {
            let mut out = Vec::new();
            for (e, mut c) in qre_ends_caps(inner, cs, pos, caps, ci) {
                if *idx >= 1 && *idx <= c.len() {
                    c[*idx - 1] = Some((pos, e));
                }
                out.push((e, c));
            }
            out
        }
        QReNode::Seq(items) => {
            let mut states: Vec<(usize, Vec<Option<(usize, usize)>>)> = vec![(pos, caps.clone())];
            for it in items {
                let mut next: Vec<(usize, Vec<Option<(usize, usize)>>)> = Vec::new();
                for (p, c) in states {
                    for (e, c2) in qre_ends_caps(it, cs, p, &c, ci) {
                        if !next.iter().any(|(ee, cc)| *ee == e && *cc == c2) {
                            next.push((e, c2));
                        }
                        if next.len() > 20000 { break; }
                    }
                    if next.len() > 20000 { break; }
                }
                states = next;
                if states.is_empty() { break; }
            }
            states
        }
        QReNode::Alt(alts) => {
            let mut out: Vec<(usize, Vec<Option<(usize, usize)>>)> = Vec::new();
            for a in alts {
                for (e, c) in qre_ends_caps(a, cs, pos, caps, ci) {
                    if !out.iter().any(|(ee, cc)| *ee == e && *cc == c) {
                        out.push((e, c));
                    }
                    if out.len() > 20000 { break; }
                }
            }
            out
        }
        QReNode::Repeat(inner, min, max) => {
            let mut out: Vec<(usize, Vec<Option<(usize, usize)>>)> = Vec::new();
            let mut frontier: Vec<(usize, Vec<Option<(usize, usize)>>)> = vec![(pos, caps.clone())];
            let mut count = 0usize;
            if *min == 0 { out.push((pos, caps.clone())); }
            loop {
                if let Some(mx) = max { if count >= *mx { break; } }
                let mut next: Vec<(usize, Vec<Option<(usize, usize)>>)> = Vec::new();
                for (p, c) in &frontier {
                    for (e, c2) in qre_ends_caps(inner, cs, *p, c, ci) {
                        if !next.iter().any(|(ee, cc)| *ee == e && *cc == c2) {
                            next.push((e, c2));
                        }
                        if next.len() > 20000 { break; }
                    }
                    if next.len() > 20000 { break; }
                }
                if next.is_empty() { break; }
                count += 1;
                if count >= *min {
                    for (e, c) in &next {
                        if !out.iter().any(|(ee, cc)| ee == e && cc == c) {
                            out.push((*e, c.clone()));
                        }
                        if out.len() > 20000 { break; }
                    }
                }
                if next.iter().any(|(e, _)| *e == pos) && count > cs.len() + 1 { break; }
                if count > cs.len() + 1 { break; }
                frontier = next;
            }
            out
        }
    }
}

fn qre_find_caps_at(ast: &QReNode, cs: &[char], start: usize, ngroups: usize, ci: bool) -> Option<(usize, Vec<Option<(usize, usize)>>)> {
    if start > cs.len() { return None; }
    let caps: Vec<Option<(usize, usize)>> = vec![None; ngroups];
    let ends = qre_ends_caps(ast, cs, start, &caps, ci);
    if ends.is_empty() { return None; }
    let mut best = 0usize;
    for i in 1..ends.len() {
        if ends[i].0 > ends[best].0 { best = i; }
    }
    Some((ends[best].0, ends[best].1.clone()))
}

fn qre_parse(pat: &str) -> (QReNode, usize) {
    let mut p = QReParser::new(pat);
    let ast = p.parse();
    (ast, p.groups)
}

fn __qre_search_f(pat: &str, text: &str, ci: bool) -> QMatch {
    let (ast, ng) = qre_parse(pat);
    let cs: Vec<char> = text.chars().collect();
    for start in 0..=cs.len() {
        if let Some((e, caps)) = qre_find_caps_at(&ast, &cs, start, ng, ci) {
            return qre_build_match(&cs, start, e, &caps);
        }
    }
    QMatch { matched: false, start: -1, text: String::new(), groups: Vec::new() }
}

fn __qre_search(pat: &str, text: &str) -> QMatch {
    __qre_search_f(pat, text, false)
}

fn __qre_match_start_f(pat: &str, text: &str, ci: bool) -> QMatch {
    let (ast, ng) = qre_parse(pat);
    let cs: Vec<char> = text.chars().collect();
    if let Some((e, caps)) = qre_find_caps_at(&ast, &cs, 0, ng, ci) {
        qre_build_match(&cs, 0, e, &caps)
    } else {
        QMatch { matched: false, start: -1, text: String::new(), groups: Vec::new() }
    }
}

fn __qre_match_start(pat: &str, text: &str) -> QMatch {
    __qre_match_start_f(pat, text, false)
}

fn __qre_fullmatch_f(pat: &str, text: &str, ci: bool) -> QMatch {
    let (ast, ng) = qre_parse(pat);
    let cs: Vec<char> = text.chars().collect();
    if let Some((e, caps)) = qre_find_caps_at(&ast, &cs, 0, ng, ci) {
        if e == cs.len() {
            return qre_build_match(&cs, 0, e, &caps);
        }
    }
    QMatch { matched: false, start: -1, text: String::new(), groups: Vec::new() }
}

fn __qre_escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        } else {
            out.push('\\');
            out.push(c);
        }
    }
    out
}

fn __qre_findall(pat: &str, text: &str) -> Vec<String> {
    let (ast, ng) = qre_parse(pat);
    let cs: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos <= cs.len() {
        let mut found = None;
        for start in pos..=cs.len() {
            if let Some((e, caps)) = qre_find_caps_at(&ast, &cs, start, ng, false) {
                found = Some((start, e, caps));
                break;
            }
        }
        match found {
            Some((s, e, caps)) => {
                let m = qre_build_match(&cs, s, e, &caps);
                if ng == 1 { out.push(m.groupn(1)); } else { out.push(m.text.clone()); }
                if e == s { if s >= cs.len() { break; } pos = s + 1; } else { pos = e; }
            }
            None => break,
        }
    }
    out
}

fn __qre_finditer(pat: &str, text: &str) -> Vec<QMatch> {
    let (ast, ng) = qre_parse(pat);
    let cs: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos <= cs.len() {
        let mut found = None;
        for start in pos..=cs.len() {
            if let Some((e, caps)) = qre_find_caps_at(&ast, &cs, start, ng, false) {
                found = Some((start, e, caps));
                break;
            }
        }
        match found {
            Some((s, e, caps)) => {
                out.push(qre_build_match(&cs, s, e, &caps));
                if e == s { if s >= cs.len() { break; } pos = s + 1; } else { pos = e; }
            }
            None => break,
        }
    }
    out
}

fn qre_expand_repl(repl: &str, m: &QMatch) -> String {
    let chars: Vec<char> = repl.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit() {
            let idx = chars[i + 1].to_digit(10).unwrap_or(0) as i64;
            out.push_str(&m.groupn(idx));
            i += 2;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn __qre_sub(pat: &str, repl: &str, text: &str, count: i64) -> String {
    let ms = __qre_finditer(pat, text);
    let cs: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut last = 0usize;
    let mut done = 0i64;
    for m in ms {
        if count > 0 && done >= count { break; }
        let s = m.start as usize;
        out.extend(cs[last..s].iter().copied());
        out.push_str(&qre_expand_repl(repl, &m));
        let e = s + m.text.chars().count();
        last = e;
        done += 1;
        if count > 0 && done >= count { break; }
    }
    if last <= cs.len() { out.extend(cs[last..].iter().copied()); }
    out
}

fn __qre_split(pat: &str, text: &str, maxsplit: i64) -> Vec<String> {
    let ms = __qre_finditer(pat, text);
    let cs: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut last = 0usize;
    let mut splits = 0i64;
    for m in ms {
        if maxsplit > 0 && splits >= maxsplit { break; }
        let s = m.start as usize;
        out.push(cs[last..s].iter().collect());
        let e = s + m.text.chars().count();
        last = e;
        splits += 1;
    }
    out.push(cs[last..].iter().collect());
    out
}

impl QMatch {
    fn group(&self) -> String {
        if !self.matched { panic!("no match"); }
        self.text.clone()
    }
    fn groupn(&self, i: i64) -> String {
        if !self.matched { panic!("no match"); }
        if i == 0 { return self.text.clone(); }
        if i < 1 || (i as usize) > self.groups.len() {
            __qraise("IndexError", "no such group".to_string());
        }
        self.groups[(i - 1) as usize].clone()
    }
    fn start(&self) -> i64 { self.start }
}
impl QTruth for QMatch { fn qtruthy(&self) -> bool { self.matched } }
impl QIsNone for QMatch { fn qis_none(&self) -> bool { !self.matched } }
impl QRepr for QMatch { fn qrepr(&self) -> String { format!("<re.Match {}-{}>", self.start, self.start + self.text.chars().count() as i64) } }

// ---------------- hashlib / base64 ----------------
#[derive(Clone)]
struct QHash { hex: String }
impl QHash {
    fn hexdigest(&self) -> String { self.hex.clone() }
}
impl QRepr for QHash { fn qrepr(&self) -> String { format!("<hash {}>", self.hex) } }

fn __qhex_bytes(b: &[u8]) -> String {
    let mut s = String::new();
    for x in b { s.push_str(&format!("{:02x}", x)); }
    s
}

fn __qsha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 { msg.push(0); }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[4 * i..4 * i + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    __qhex_bytes(&out)
}

fn __qmd5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const KM: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];
    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 { msg.push(0); }
    msg.extend_from_slice(&bit_len.to_le_bytes());
    for chunk in msg.chunks(64) {
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let tmp = d;
            d = c;
            c = b;
            let x = a.wrapping_add(f).wrapping_add(KM[i]).wrapping_add(m[g]).rotate_left(S[i]);
            b = b.wrapping_add(x);
            a = tmp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    __qhex_bytes(&out)
}

fn __qhash_sha256(s: &str) -> QHash { QHash { hex: __qsha256_hex(s.as_bytes()) } }
fn __qhash_md5(s: &str) -> QHash { QHash { hex: __qmd5_hex(s.as_bytes()) } }

fn __qb64encode(s: &str) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = s.as_bytes();
    let mut out = String::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b0 = bytes[i] as u32;
        let b1 = if i + 1 < bytes.len() { bytes[i + 1] as u32 } else { 0 };
        let b2 = if i + 2 < bytes.len() { bytes[i + 2] as u32 } else { 0 };
        out.push(T[((b0 >> 2) & 63) as usize] as char);
        out.push(T[(((b0 & 3) << 4) | (b1 >> 4)) as usize] as char);
        if i + 1 < bytes.len() { out.push(T[(((b1 & 15) << 2) | (b2 >> 6)) as usize] as char); } else { out.push('='); }
        if i + 2 < bytes.len() { out.push(T[(b2 & 63) as usize] as char); } else { out.push('='); }
        i += 3;
    }
    out
}

fn __qb64decode(s: &str) -> String {
    let mut vals: Vec<u32> = Vec::new();
    for c in s.chars() {
        if c == '=' { continue; }
        let v = match c {
            'A'..='Z' => (c as u32) - ('A' as u32),
            'a'..='z' => (c as u32) - ('a' as u32) + 26,
            '0'..='9' => (c as u32) - ('0' as u32) + 52,
            '+' => 62,
            '/' => 63,
            _ => continue,
        };
        vals.push(v);
    }
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0usize;
    while i + 1 < vals.len() {
        let a = vals[i];
        let b = vals[i + 1];
        out.push(((a << 2) | (b >> 4)) as u8);
        if i + 2 < vals.len() {
            let c = vals[i + 2];
            out.push((((b & 15) << 4) | (c >> 2)) as u8);
            if i + 3 < vals.len() {
                let d = vals[i + 3];
                out.push((((c & 3) << 6) | d) as u8);
            }
        }
        i += 4;
    }
    String::from_utf8_lossy(&out).to_string()
}

// ---------------- math extras / misc ----------------
fn __qgcd(a: i64, b: i64) -> i64 {
    let mut x = a.abs();
    let mut y = b.abs();
    while y != 0 { let t = x % y; x = y; y = t; }
    x
}
fn __qlcm(a: i64, b: i64) -> i64 {
    if a == 0 || b == 0 { return 0; }
    ((a / __qgcd(a, b)) * b).abs()
}
fn __qfactorial(n: i64) -> i64 {
    if n < 0 { __qraise("ValueError", "factorial() not defined for negative values".to_string()); }
    let mut r: i64 = 1;
    let mut i: i64 = 2;
    while i <= n { r = r.wrapping_mul(i); i += 1; }
    r
}
fn __qenviron_get(key: &str, def: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| def.to_string())
}
#[derive(Clone, Copy)]
struct QStderr;
fn __qstderr_write(s: &str) {
    let _ = std::io::stderr().write_all(s.as_bytes());
}

// ---------------- pathlib.Path ----------------
#[derive(Clone)]
struct QPath { p: String }
impl QPath {
    fn new(s: &str) -> QPath {
        let mut t = s.trim_end_matches('/').to_string();
        if t.is_empty() { t = "/".to_string(); }
        QPath { p: t }
    }
    fn __str(&self) -> String { self.p.clone() }
    fn read_text(&self) -> String {
        std::fs::read_to_string(&self.p).unwrap_or_else(|e| panic!("cannot read {}: {}", self.p, e))
    }
    fn write_text(&self, s: &str) -> i64 {
        std::fs::write(&self.p, s).unwrap_or_else(|e| panic!("cannot write {}: {}", self.p, e));
        s.chars().count() as i64
    }
    fn exists(&self) -> bool { std::path::Path::new(&self.p).exists() }
    fn is_file(&self) -> bool { std::path::Path::new(&self.p).is_file() }
    fn is_dir(&self) -> bool { std::path::Path::new(&self.p).is_dir() }
    fn mkdir(&self, parents: bool, exist_ok: bool) {
        let path = std::path::Path::new(&self.p);
        if parents {
            if exist_ok {
                std::fs::create_dir_all(path).unwrap_or_else(|e| panic!("cannot make directory {}: {}", self.p, e));
            } else if !path.exists() {
                std::fs::create_dir_all(path).unwrap_or_else(|e| panic!("cannot make directory {}: {}", self.p, e));
            } else {
                panic!("FileExistsError: {}", self.p);
            }
        } else {
            match std::fs::create_dir(path) {
                Ok(()) => {}
                Err(e) => {
                    if exist_ok && path.is_dir() { } else { panic!("cannot make directory {}: {}", self.p, e); }
                }
            }
        }
    }
    fn unlink(&self) {
        std::fs::remove_file(&self.p).unwrap_or_else(|e| panic!("cannot remove {}: {}", self.p, e));
    }
    fn resolve(&self) -> QPath {
        match std::fs::canonicalize(&self.p) {
            Ok(x) => QPath { p: x.to_string_lossy().to_string() },
            Err(_) => self.clone(),
        }
    }
    fn name(&self) -> String {
        std::path::Path::new(&self.p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
    }
    fn suffix(&self) -> String {
        let n = self.name();
        match n.rfind('.') {
            Some(i) if i > 0 => n[i..].to_string(),
            _ => String::new(),
        }
    }
    fn stem(&self) -> String {
        let n = self.name();
        match n.rfind('.') {
            Some(i) if i > 0 => n[..i].to_string(),
            _ => n,
        }
    }
    fn iterdir(&self) -> Vec<QPath> {
        let mut names: Vec<String> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&self.p) {
            for e in rd.flatten() {
                names.push(e.file_name().to_string_lossy().to_string());
            }
        }
        names.sort();
        names.into_iter().map(|n| {
            if self.p == "/" { QPath::new(&format!("/{}", n)) } else { QPath::new(&format!("{}/{}", self.p, n)) }
        }).collect()
    }
    fn glob(&self, pattern: &str) -> Vec<QPath> {
        let matches = |name: &str| -> bool {
            if let Some(suf) = pattern.strip_prefix('*') {
                name.ends_with(suf)
            } else if let Some(pre) = pattern.strip_suffix('*') {
                name.starts_with(pre)
            } else {
                name == pattern
            }
        };
        let mut out: Vec<QPath> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&self.p) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if matches(&n) {
                    if self.p == "/" { out.push(QPath::new(&format!("/{}", n))); }
                    else { out.push(QPath::new(&format!("{}/{}", self.p, n))); }
                }
            }
        }
        out.sort_by(|a, b| a.name().cmp(&b.name()));
        out
    }
    fn parent(&self) -> QPath {
        match std::path::Path::new(&self.p).parent() {
            Some(x) => {
                let xs = x.to_string_lossy().to_string();
                if xs.is_empty() { QPath::new(".") } else { QPath::new(&xs) }
            }
            None => QPath::new("."),
        }
    }
}
impl QRepr for QPath { fn qrepr(&self) -> String { format!("PosixPath('{}')", self.p) } }
impl QIsNone for QPath { fn qis_none(&self) -> bool { false } }
impl QTruth for QPath { fn qtruthy(&self) -> bool { true } }
fn __qpath_div(p: &QPath, s: &str) -> QPath {
    if s.starts_with('/') { return QPath::new(s); }
    QPath::new(&format!("{}/{}", p.p.trim_end_matches('/'), s.trim_start_matches('/')))
}

// ---------------- csv ----------------
fn __qcsv_read(f: &mut QFile) -> Vec<Vec<String>> {
    let content = f.read();
    let cs: Vec<char> = content.chars().collect();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut any = false;
    let mut i = 0usize;
    while i < cs.len() {
        let c = cs[i];
        if in_quotes {
            if c == '"' {
                if i + 1 < cs.len() && cs[i + 1] == '"' {
                    field.push('"');
                    i += 2;
                    continue;
                }
                in_quotes = false;
                i += 1;
                continue;
            }
            field.push(c);
            i += 1;
            continue;
        }
        match c {
            '"' if field.is_empty() => { in_quotes = true; any = true; i += 1; }
            ',' => { row.push(field.clone()); field.clear(); any = true; i += 1; }
            '\r' => { i += 1; }
            '\n' => {
                if any || !field.is_empty() || !row.is_empty() {
                    row.push(field.clone());
                    rows.push(row.clone());
                    row.clear();
                    field.clear();
                    any = false;
                }
                i += 1;
            }
            other => { field.push(other); any = true; i += 1; }
        }
    }
    if any || !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}
fn __qcsv_field(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}
fn __qcsv_dict_read(f: &mut QFile) -> Vec<HashMap<String, String>> {
    let rows = __qcsv_read(f);
    if rows.is_empty() { return Vec::new(); }
    let header = rows[0].clone();
    let mut out: Vec<HashMap<String, String>> = Vec::new();
    for r in rows.iter().skip(1) {
        let mut m: HashMap<String, String> = HashMap::new();
        for (i, h) in header.iter().enumerate() {
            m.insert(h.clone(), r.get(i).cloned().unwrap_or_default());
        }
        out.push(m);
    }
    out
}
struct QCsvDictWriter { path: String, fields: Vec<String> }
fn __qcsv_dict_writer(f: &QFile, fields: &Vec<String>) -> QCsvDictWriter {
    QCsvDictWriter { path: f.path.clone(), fields: fields.clone() }
}
impl QCsvDictWriter {
    fn __write(&self, row: &Vec<String>) {
        let line: Vec<String> = row.iter().map(|s| __qcsv_field(s)).collect();
        let mut out = line.join(",");
        out.push_str("\r\n");
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.path).unwrap_or_else(|e| panic!("cannot write {}: {}", self.path, e));
        f.write_all(out.as_bytes()).unwrap();
    }
    fn writeheader(&mut self) {
        self.__write(&self.fields.clone());
    }
    fn writerow(&mut self, row: &HashMap<String, String>) {
        let vals: Vec<String> = self.fields.iter().map(|k| row.get(k).cloned().unwrap_or_default()).collect();
        self.__write(&vals);
    }
}
struct QCsvWriter { path: String }
fn __qcsv_writer(f: &QFile) -> QCsvWriter { QCsvWriter { path: f.path.clone() } }
impl QCsvWriter {
    fn writerow(&mut self, row: &Vec<String>) {
        let line: Vec<String> = row.iter().map(|s| __qcsv_field(s)).collect();
        let mut out = line.join(",");
        out.push_str("\r\n");
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.path).unwrap_or_else(|e| panic!("cannot write {}: {}", self.path, e));
        f.write_all(out.as_bytes()).unwrap();
    }
}

// ---------------- time ----------------
fn __qtime_now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

// ---------------- statistics ----------------
fn __qstat_mean(v: &[f64]) -> f64 {
    if v.is_empty() { __qraise("StatisticsError", "mean requires at least one data point".to_string()); }
    v.iter().sum::<f64>() / (v.len() as f64)
}
fn __qstat_median(v: &mut Vec<f64>) -> f64 {
    if v.is_empty() { __qraise("StatisticsError", "median requires at least one data point".to_string()); }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}
fn __qstat_stdev(v: &[f64]) -> f64 {
    if v.len() < 2 { __qraise("StatisticsError", "variance requires at least two data points".to_string()); }
    let m = v.iter().sum::<f64>() / (v.len() as f64);
    let ss: f64 = v.iter().map(|x| (x - m) * (x - m)).sum();
    (ss / ((v.len() - 1) as f64)).sqrt()
}

// ---------------- os ----------------
fn __qgetcwd() -> String {
    std::env::current_dir().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|_| ".".to_string())
}
fn __qlistdir(p: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for e in std::fs::read_dir(p).unwrap_or_else(|e| panic!("cannot list {}: {}", p, e)) {
        if let Ok(en) = e {
            out.push(en.file_name().to_string_lossy().to_string());
        }
    }
    out
}
fn __qmakedirs(p: &str, exist_ok: bool) {
    let path = std::path::Path::new(p);
    if path.exists() {
        if !exist_ok { __qraise("FileExistsError", format!("[Errno 17] File exists: '{}'", p)); }
        return;
    }
    std::fs::create_dir_all(path).unwrap_or_else(|e| panic!("cannot create {}: {}", p, e));
}
fn __qremove(p: &str) {
    if let Err(e) = std::fs::remove_file(p) {
        __qraise("FileNotFoundError", format!("cannot remove {}: {}", p, e));
    }
}

// ---------------- itertools helpers ----------------
fn __qcombinations<T: Clone>(v: &[T], r: usize) -> Vec<Vec<T>> {
    let mut out: Vec<Vec<T>> = Vec::new();
    let n = v.len();
    if r == 0 { out.push(Vec::new()); return out; }
    if r > n { return out; }
    let mut idx: Vec<usize> = (0..r).collect();
    loop {
        out.push(idx.iter().map(|&i| v[i].clone()).collect());
        let mut i = r;
        let mut moved = false;
        while i > 0 {
            i -= 1;
            if idx[i] < n - r + i {
                idx[i] += 1;
                for j in (i + 1)..r { idx[j] = idx[j - 1] + 1; }
                moved = true;
                break;
            }
        }
        if !moved { break; }
    }
    out
}
fn __qislice<T: Clone>(v: Vec<T>, start: i64, stop: i64) -> Vec<T> {
    let len = v.len() as i64;
    let s = if start < 0 { 0 } else if start > len { len } else { start } as usize;
    let e = if stop < 0 { 0 } else if stop > len { len } else { stop } as usize;
    if s >= e { return Vec::new(); }
    v[s..e].to_vec()
}
fn __qaccumulate<T: Clone + std::ops::Add<Output = T>>(v: &[T]) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    if v.is_empty() { return out; }
    let mut acc = v[0].clone();
    out.push(acc.clone());
    for x in v.iter().skip(1) {
        acc = acc + x.clone();
        out.push(acc.clone());
    }
    out
}

// ---------------- argparse ----------------
struct QArgParser;
impl QArgParser { fn new() -> QArgParser { QArgParser } }
#[derive(Clone)]
struct QArgSpec { name: String, kind: String, default: String, flag: bool, positional: bool }
impl QArgSpec {
    fn new(name: &str, kind: &str, default: &str, flag: bool, positional: bool) -> QArgSpec {
        QArgSpec { name: name.to_string(), kind: kind.to_string(), default: default.to_string(), flag, positional }
    }
}
struct QArgs { values: HashMap<String, String> }
impl QArgs {
    fn parse(specs: &[QArgSpec]) -> QArgs {
        let argv: Vec<String> = std::env::args().skip(1).collect();
        let mut values: HashMap<String, String> = HashMap::new();
        for sp in specs { values.insert(sp.name.clone(), sp.default.clone()); }
        let mut pos_idx = 0usize;
        let mut i = 0usize;
        while i < argv.len() {
            let a = argv[i].clone();
            if a.starts_with("--") {
                let body = &a[2..];
                let (key, inline) = match body.find('=') {
                    Some(k) => (&body[..k], Some(body[k + 1..].to_string())),
                    None => (body, None),
                };
                if let Some(sp) = specs.iter().find(|sp| !sp.positional && sp.name == key) {
                    if sp.flag {
                        values.insert(sp.name.clone(), "1".to_string());
                    } else if let Some(v) = inline {
                        values.insert(sp.name.clone(), v);
                    } else if i + 1 < argv.len() {
                        i += 1;
                        values.insert(sp.name.clone(), argv[i].clone());
                    }
                }
            } else {
                let pos: Vec<&QArgSpec> = specs.iter().filter(|sp| sp.positional).collect();
                if pos_idx < pos.len() {
                    values.insert(pos[pos_idx].name.clone(), a.clone());
                    pos_idx += 1;
                }
            }
            i += 1;
        }
        QArgs { values }
    }
    fn get_str(&self, k: &str) -> String { self.values.get(k).cloned().unwrap_or_default() }
    fn get_int(&self, k: &str) -> i64 {
        self.values.get(k).map(|s| s.trim().parse::<i64>().unwrap_or_else(|_| __qraise("ValueError", format!("invalid int value for {}", k)))).unwrap_or(0)
    }
    fn get_float(&self, k: &str) -> f64 {
        self.values.get(k).map(|s| s.trim().parse::<f64>().unwrap_or_else(|_| __qraise("ValueError", format!("invalid float value for {}", k)))).unwrap_or(0.0)
    }
    fn get_bool(&self, k: &str) -> bool {
        self.values.get(k).map(|s| s == "1" || s == "true" || s == "True").unwrap_or(false)
    }
}
// ---------------- v0.20 stdlib helpers ----------------
#[derive(Clone, Copy)]
struct QSlice { start: Option<i64>, stop: Option<i64>, step: Option<i64> }

fn __qint_base(n: i64, base: u32, prefix: &str) -> String {
    let neg = n < 0;
    let mag: u64 = n.unsigned_abs();
    let digits = match base {
        2 => format!("{:b}", mag),
        8 => format!("{:o}", mag),
        _ => format!("{:x}", mag),
    };
    if neg { format!("-{}{}", prefix, digits) } else { format!("{}{}", prefix, digits) }
}

fn __qint_parse_base(s: &str, base: i64) -> i64 {
    if base < 2 || base > 36 {
        __qraise("ValueError", "int() base must be >= 2 and <= 36".to_string());
    }
    let t = s.trim();
    let (neg, body) = if let Some(r) = t.strip_prefix('-') {
        (true, r)
    } else if let Some(r) = t.strip_prefix('+') {
        (false, r)
    } else {
        (false, t)
    };
    let body = body.replace('_', "");
    let lower = body.to_ascii_lowercase();
    let body2 = if base == 16 {
        lower.strip_prefix("0x").unwrap_or(&lower).to_string()
    } else if base == 8 {
        lower.strip_prefix("0o").unwrap_or(&lower).to_string()
    } else if base == 2 {
        lower.strip_prefix("0b").unwrap_or(&lower).to_string()
    } else {
        lower
    };
    match i64::from_str_radix(body2.as_str(), base as u32) {
        Ok(v) => if neg { -v } else { v },
        Err(_) => __qraise("ValueError", "invalid literal for int() with base".to_string()),
    }
}

fn __qpowmod(a: i64, b: i64, m: i64) -> i64 {
    if m == 0 {
        __qraise("ValueError", "pow() 3rd argument cannot be 0".to_string());
    }
    if b < 0 {
        __qraise("ValueError", "pow() with modulus needs a non-negative exponent".to_string());
    }
    let mabs = m.unsigned_abs() as i128;
    let mut result: i128 = 1 % mabs;
    let mut base: i128 = (((a as i128 % mabs) + mabs) % mabs) as i128;
    let mut e = b as u64;
    while e > 0 {
        if e & 1 == 1 {
            result = (result * base) % mabs;
        }
        base = (base * base) % mabs;
        e >>= 1;
    }
    let r = result as i64;
    if m < 0 && r != 0 { r + m } else { r }
}

fn __qcomb(n: i64, k: i64) -> i64 {
    if n < 0 || k < 0 {
        __qraise("ValueError", "comb() arguments must be non-negative".to_string());
    }
    if k > n {
        return 0;
    }
    let kk = std::cmp::min(k, n - k) as u128;
    let mut res: u128 = 1;
    let mut i: u128 = 1;
    while i <= kk {
        res = res * (n as u128 - kk + i) / i;
        i += 1;
    }
    if res > i64::MAX as u128 {
        __qraise("OverflowError", "comb() result too large".to_string());
    }
    res as i64
}

fn __qperm(n: i64, k: i64) -> i64 {
    if n < 0 || k < 0 {
        __qraise("ValueError", "perm() arguments must be non-negative".to_string());
    }
    if k > n {
        return 0;
    }
    let mut res: u128 = 1;
    let mut i: u128 = 0;
    while i < k as u128 {
        res = res
            .checked_mul(n as u128 - i)
            .unwrap_or_else(|| __qraise("OverflowError", "perm() result too large".to_string()));
        i += 1;
    }
    if res > i64::MAX as u128 {
        __qraise("OverflowError", "perm() result too large".to_string());
    }
    res as i64
}

fn __qrsplit(s: &str, sep: Option<String>, maxsplit: i64) -> Vec<String> {
    match sep {
        None => {
            let parts: Vec<&str> = s.split_whitespace().collect();
            if maxsplit < 0 || maxsplit as usize >= parts.len().saturating_sub(1) {
                parts.iter().map(|x| x.to_string()).collect()
            } else {
                let k = parts.len() - maxsplit as usize;
                let mut out: Vec<String> = vec![parts[..k].join(" ")];
                out.extend(parts[k..].iter().map(|x| x.to_string()));
                out
            }
        }
        Some(sp) => {
            let parts: Vec<&str> = if sp.is_empty() { vec![s] } else { s.split(sp.as_str()).collect() };
            if maxsplit < 0 || maxsplit as usize >= parts.len().saturating_sub(1) {
                parts.iter().map(|x| x.to_string()).collect()
            } else {
                let k = parts.len() - maxsplit as usize;
                let mut out: Vec<String> = vec![parts[..k].join(sp.as_str())];
                out.extend(parts[k..].iter().map(|x| x.to_string()));
                out
            }
        }
    }
}

fn __qpartition(s: &str, sep: &str, from_right: bool) -> (String, String, String) {
    let pos = if from_right { s.rfind(sep) } else { s.find(sep) };
    match pos {
        Some(i) => (s[..i].to_string(), sep.to_string(), s[i + sep.len()..].to_string()),
        None => {
            if from_right {
                (String::new(), String::new(), s.to_string())
            } else {
                (s.to_string(), String::new(), String::new())
            }
        }
    }
}

fn __qswapcase(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_uppercase() {
            for l in c.to_lowercase() { out.push(l); }
        } else if c.is_lowercase() {
            for u in c.to_uppercase() { out.push(u); }
        } else {
            out.push(c);
        }
    }
    out
}

fn __qexpandtabs(s: &str, tabsize: i64) -> String {
    let ts = if tabsize <= 0 { 1 } else { tabsize as usize };
    let mut out = String::new();
    let mut col = 0usize;
    for c in s.chars() {
        if c == '\t' {
            let n = ts - (col % ts);
            for _ in 0..n { out.push(' '); }
            col += n;
        } else {
            out.push(c);
            if c == '\n' || c == '\r' { col = 0; } else { col += 1; }
        }
    }
    out
}

fn __qisupper(s: &str) -> bool {
    let mut has = false;
    for c in s.chars() {
        if c.is_lowercase() { return false; }
        if c.is_uppercase() { has = true; }
    }
    has
}

fn __qislower(s: &str) -> bool {
    let mut has = false;
    for c in s.chars() {
        if c.is_uppercase() { return false; }
        if c.is_lowercase() { has = true; }
    }
    has
}

fn __qistitle(s: &str) -> bool {
    let mut saw = false;
    let mut prev_cased = false;
    for c in s.chars() {
        if c.is_uppercase() {
            if prev_cased { return false; }
            saw = true;
            prev_cased = true;
        } else if c.is_lowercase() {
            if !prev_cased { return false; }
            saw = true;
            prev_cased = true;
        } else {
            prev_cased = false;
        }
    }
    saw
}

fn __qremoveprefix(s: &str, p: &str) -> String { s.strip_prefix(p).unwrap_or(s).to_string() }
fn __qremovesuffix(s: &str, p: &str) -> String { s.strip_suffix(p).unwrap_or(s).to_string() }

fn __qcapwords(s: &str, sep: Option<String>) -> String {
    match sep {
        None => s
            .split_whitespace()
            .map(|w| __qcapitalize(w))
            .collect::<Vec<String>>()
            .join(" "),
        Some(sp) => s
            .split(sp.as_str())
            .map(|w| __qcapitalize(w))
            .collect::<Vec<String>>()
            .join(sp.as_str()),
    }
}

struct QFmtSpec {
    fill: char,
    align: Option<char>,
    sign: char,
    zero: bool,
    width: Option<usize>,
    comma: bool,
    prec: Option<usize>,
    ty: Option<char>,
}

fn __qfmt_parse(spec: &str) -> QFmtSpec {
    let cs: Vec<char> = spec.chars().collect();
    let mut i = 0usize;
    let mut fill = ' ';
    let mut align: Option<char> = None;
    if cs.len() >= 2 && matches!(cs[1], '<' | '>' | '^') {
        fill = cs[0];
        align = Some(cs[1]);
        i = 2;
    } else if !cs.is_empty() && matches!(cs[0], '<' | '>' | '^') {
        align = Some(cs[0]);
        i = 1;
    }
    let mut sign = '-';
    if i < cs.len() && matches!(cs[i], '+' | '-' | ' ') {
        sign = cs[i];
        i += 1;
    }
    let mut zero = false;
    if i < cs.len() && cs[i] == '0' {
        zero = true;
        i += 1;
    }
    let wstart = i;
    while i < cs.len() && cs[i].is_ascii_digit() {
        i += 1;
    }
    let width = if i > wstart {
        cs[wstart..i].iter().collect::<String>().parse::<usize>().ok()
    } else {
        None
    };
    let mut comma = false;
    if i < cs.len() && cs[i] == ',' {
        comma = true;
        i += 1;
    }
    let mut prec = None;
    if i < cs.len() && cs[i] == '.' {
        i += 1;
        let ps = i;
        while i < cs.len() && cs[i].is_ascii_digit() {
            i += 1;
        }
        if i > ps {
            prec = cs[ps..i].iter().collect::<String>().parse::<usize>().ok();
        }
    }
    let ty = if i < cs.len() { Some(cs[i]) } else { None };
    QFmtSpec { fill, align, sign, zero, width, comma, prec, ty }
}

fn __qgroup_digits(digits: &str) -> String {
    let n = digits.len();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (n - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn __qfmt_pad(body: &str, sign_prefix: &str, spec: &QFmtSpec, numeric: bool) -> String {
    let total_len = sign_prefix.chars().count() + body.chars().count();
    let width = spec.width.unwrap_or(0);
    if total_len >= width {
        return format!("{}{}", sign_prefix, body);
    }
    let pad = width - total_len;
    let align = spec.align.unwrap_or(if numeric { '>' } else { '<' });
    if spec.zero && numeric && spec.align.is_none() {
        return format!("{}{}{}", sign_prefix, "0".repeat(pad), body);
    }
    match align {
        '<' => format!("{}{}{}", sign_prefix, body, spec.fill.to_string().repeat(pad)),
        '^' => {
            let left = pad / 2;
            let right = pad - left;
            format!(
                "{}{}{}{}",
                spec.fill.to_string().repeat(left),
                sign_prefix,
                body,
                spec.fill.to_string().repeat(right)
            )
        }
        _ => format!("{}{}{}", spec.fill.to_string().repeat(pad), sign_prefix, body),
    }
}

fn __qfmt_i(n: i64, spec: &str) -> String {
    let sp = __qfmt_parse(spec);
    let neg = n < 0;
    let mag: u64 = n.unsigned_abs();
    let digits = match sp.ty {
        Some('b') => format!("{:b}", mag),
        Some('o') => format!("{:o}", mag),
        Some('x') => format!("{:x}", mag),
        Some('X') => format!("{:X}", mag),
        _ => format!("{}", mag),
    };
    let body = if sp.comma && (sp.ty.is_none() || sp.ty == Some('d')) {
        __qgroup_digits(&digits)
    } else {
        digits
    };
    let sign_prefix = if neg {
        "-".to_string()
    } else if sp.sign == '+' {
        "+".to_string()
    } else if sp.sign == ' ' {
        " ".to_string()
    } else {
        String::new()
    };
    __qfmt_pad(&body, &sign_prefix, &sp, true)
}

fn __qfmt_f(x: f64, spec: &str) -> String {
    let sp = __qfmt_parse(spec);
    let fixed = if sp.ty.is_none() && sp.prec.is_none() {
        __qf(x)
    } else {
        let prec = sp.prec.unwrap_or(if sp.ty == Some('f') { 6 } else { 6 });
        format!("{:.*}", prec, x)
    };
    let (neg, rest) = if let Some(r) = fixed.strip_prefix('-') {
        (true, r)
    } else {
        (false, fixed.as_str())
    };
    let (int_part, frac_part) = match rest.find('.') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    let int_group = if sp.comma { __qgroup_digits(int_part) } else { int_part.to_string() };
    let body = format!("{}{}", int_group, frac_part);
    let sign_prefix = if neg {
        "-".to_string()
    } else if sp.sign == '+' {
        "+".to_string()
    } else if sp.sign == ' ' {
        " ".to_string()
    } else {
        String::new()
    };
    __qfmt_pad(&body, &sign_prefix, &sp, true)
}

fn __qfmt_s(s: &str, spec: &str) -> String {
    let sp = __qfmt_parse(spec);
    let body: String = match sp.prec {
        Some(p) => s.chars().take(p).collect(),
        None => s.to_string(),
    };
    __qfmt_pad(&body, "", &sp, false)
}

fn __qjson_sort(v: &QJson) -> QJson {
    match v {
        QJson::Dict(pairs) => {
            let mut ps: Vec<(String, QJson)> = pairs
                .iter()
                .map(|(k, x)| (k.clone(), __qjson_sort(x)))
                .collect();
            ps.sort_by(|a, b| a.0.cmp(&b.0));
            QJson::Dict(ps)
        }
        QJson::List(items) => QJson::List(items.iter().map(__qjson_sort).collect()),
        other => other.clone(),
    }
}

fn __qjson_dumps_sorted<T: QToJson>(v: &T) -> String {
    __qjson_ser(&__qjson_sort(&v.qtojson()))
}

fn __qpath_split(p: &str) -> (String, String) {
    let path = std::path::Path::new(p);
    let head = match path.parent() {
        Some(x) if !x.as_os_str().is_empty() => x.to_string_lossy().to_string(),
        _ => {
            if p.starts_with('/') {
                "/".to_string()
            } else {
                String::new()
            }
        }
    };
    let tail = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    (head, tail)
}

fn __qpath_getsize(p: &str) -> i64 {
    match std::fs::metadata(p) {
        Ok(m) => m.len() as i64,
        Err(_) => __qraise("FileNotFoundError", format!("{}", p)),
    }
}

fn __qpath_getmtime(p: &str) -> i64 {
    match std::fs::metadata(p) {
        Ok(m) => match m.modified() {
            Ok(t) => t
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0),
            Err(_) => 0,
        },
        Err(_) => __qraise("FileNotFoundError", format!("{}", p)),
    }
}

fn __qpath_isabs(p: &str) -> bool {
    std::path::Path::new(p).is_absolute()
}

fn __qpath_normpath(p: &str) -> String {
    let abs = p.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in p.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            if let Some(last) = parts.last() {
                if *last != ".." {
                    parts.pop();
                    continue;
                }
            }
            if abs {
                continue;
            }
            parts.push("..");
        } else {
            parts.push(seg);
        }
    }
    let joined = parts.join("/");
    if abs {
        format!("/{}", joined)
    } else if joined.is_empty() {
        ".".to_string()
    } else {
        joined
    }
}

fn __qmkdir(p: &str) {
    std::fs::create_dir(p).unwrap_or_else(|e| __qraise("OSError", format!("{}", e)));
}

fn __qrmdir(p: &str) {
    std::fs::remove_dir(p).unwrap_or_else(|e| __qraise("OSError", format!("{}", e)));
}

fn __qrename(a: &str, b: &str) {
    std::fs::rename(a, b).unwrap_or_else(|e| __qraise("OSError", format!("{}", e)));
}

fn __qcpu_count() -> i64 {
    std::thread::available_parallelism()
        .map(|n| n.get() as i64)
        .unwrap_or(1)
}

fn __qdate_from_iso(s: &str) -> QDate {
    let parts: Vec<&str> = s.trim().split('-').collect();
    if parts.len() != 3 {
        __qraise("ValueError", "invalid isoformat string".to_string());
    }
    let y = parts[0]
        .parse::<i64>()
        .unwrap_or_else(|_| __qraise("ValueError", "invalid isoformat string".to_string()));
    let m = parts[1]
        .parse::<i64>()
        .unwrap_or_else(|_| __qraise("ValueError", "invalid isoformat string".to_string()));
    let d = parts[2]
        .parse::<i64>()
        .unwrap_or_else(|_| __qraise("ValueError", "invalid isoformat string".to_string()));
    QDate::from_ymd(y, m, d)
}

fn __qtd_total_seconds(td: QTimeDelta) -> f64 {
    td.total_seconds() as f64
}

fn __qmonth_name(m: i64) -> &'static str {
    match m {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "",
    }
}

fn __qweekday_name(w: i64) -> &'static str {
    match w {
        0 => "Monday",
        1 => "Tuesday",
        2 => "Wednesday",
        3 => "Thursday",
        4 => "Friday",
        5 => "Saturday",
        _ => "Sunday",
    }
}

"##;
