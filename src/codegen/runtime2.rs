// Extra runtime helpers for the v0.21 stdlib additions. They are appended to
// the selected base helpers only when the generated program uses them.

const R_XSTRINGIO: &str = r##"
struct QStringIO { buf: Vec<char>, pos: usize }
impl QStringIO {
    fn new(init: String) -> QStringIO {
        QStringIO { buf: init.chars().collect(), pos: 0 }
    }
    fn write(&mut self, s: &str) -> i64 {
        let cs: Vec<char> = s.chars().collect();
        for c in &cs {
            if self.pos < self.buf.len() { self.buf[self.pos] = *c; }
            else { self.buf.push(*c); }
            self.pos += 1;
        }
        cs.len() as i64
    }
    fn getvalue(&self) -> String { self.buf.iter().collect() }
}
impl QTruth for QStringIO { fn qtruthy(&self) -> bool { true } }
impl QIsNone for QStringIO { fn qis_none(&self) -> bool { false } }
"##;

const R_PATH2: &str = r##"
fn __qpath_parts(p: &QPath) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let raw = p.__str();
    if raw.starts_with('/') { out.push("/".to_string()); }
    for part in raw.split('/') {
        if part.is_empty() { continue; }
        out.push(part.to_string());
    }
    out
}
fn __qpath_rebuild(p: &QPath, newname: &str) -> QPath {
    let parent = p.parent();
    if parent.p == "." && !p.__str().contains('/') {
        QPath::new(newname)
    } else if parent.p == "/" {
        QPath::new(&format!("/{}", newname))
    } else {
        QPath::new(&format!("{}/{}", parent.p, newname))
    }
}
fn __qpath_with_suffix(p: &QPath, suf: &str) -> QPath {
    if !suf.is_empty() && !suf.starts_with('.') {
        __qraise("ValueError", "Invalid suffix".to_string());
    }
    let name = p.name();
    let base = match name.rfind('.') {
        Some(i) if i > 0 => name[..i].to_string(),
        _ => name.clone(),
    };
    let newname = format!("{}{}", base, suf);
    __qpath_rebuild(p, &newname)
}
fn __qpath_with_name(p: &QPath, name: &str) -> QPath {
    if name.is_empty() || name.contains('/') {
        __qraise("ValueError", "Invalid name".to_string());
    }
    __qpath_rebuild(p, name)
}
fn __qpath_relative_to(p: &QPath, other: &str) -> QPath {
    let base = other.trim_end_matches('/');
    if p.p == base { return QPath::new("."); }
    let pre = format!("{}/", base);
    if p.p.starts_with(&pre) {
        QPath::new(&p.p[pre.len()..])
    } else {
        __qraise("ValueError", format!("{} is not in the subpath of {}", p.p, other));
    }
}
#[derive(Clone)]
struct QStat { st_size: i64 }
impl QStat {
    fn st_size(&self) -> i64 { self.st_size }
}
fn __qpath_stat(p: &QPath) -> QStat {
    match std::fs::metadata(&p.p) {
        Ok(m) => QStat { st_size: m.len() as i64 },
        Err(e) => panic!("cannot stat {}: {}", p.p, e),
    }
}
"##;

const R_CSVD: &str = r##"
struct QCsvWriterD { path: String, delim: char }
fn __qcsv_writer_d(f: &QFile, delim: char) -> QCsvWriterD {
    QCsvWriterD { path: f.path.clone(), delim }
}
impl QCsvWriterD {
    fn writerow(&mut self, row: &Vec<String>) {
        let line: Vec<String> = row.iter().map(|s| __qcsv_field_d(s, self.delim)).collect();
        let mut out = line.join(&self.delim.to_string());
        out.push_str("\r\n");
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.path).unwrap_or_else(|e| panic!("cannot write {}: {}", self.path, e));
        f.write_all(out.as_bytes()).unwrap();
    }
}
struct QCsvDictWriterD { path: String, fields: Vec<String>, delim: char }
fn __qcsv_dict_writer_d(f: &QFile, fields: &Vec<String>, delim: char) -> QCsvDictWriterD {
    QCsvDictWriterD { path: f.path.clone(), fields: fields.clone(), delim }
}
impl QCsvDictWriterD {
    fn __write(&self, row: &Vec<String>) {
        let line: Vec<String> = row.iter().map(|s| __qcsv_field_d(s, self.delim)).collect();
        let mut out = line.join(&self.delim.to_string());
        out.push_str("\r\n");
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.path).unwrap_or_else(|e| panic!("cannot write {}: {}", self.path, e));
        f.write_all(out.as_bytes()).unwrap();
    }
    fn writeheader(&mut self) {
        let fields = self.fields.clone();
        self.__write(&fields);
    }
    fn writerow(&mut self, row: &HashMap<String, String>) {
        let vals: Vec<String> = self.fields.iter().map(|k| row.get(k).cloned().unwrap_or_default()).collect();
        self.__write(&vals);
    }
}
fn __qcsv_field_d(s: &str, delim: char) -> String {
    if s.contains(delim) || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}
fn __qcsv_read_d(f: &mut QFile, delim: char) -> Vec<Vec<String>> {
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
            x if x == delim => { row.push(field.clone()); field.clear(); any = true; i += 1; }
            other => { field.push(other); any = true; i += 1; }
        }
    }
    if any || !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}
fn __qcsv_dict_read_d(f: &mut QFile, delim: char) -> Vec<HashMap<String, String>> {
    let rows = __qcsv_read_d(f, delim);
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
"##;

const R_IT3: &str = r##"
fn __qcount(start: i64, step: i64, n: i64) -> Vec<i64> {
    let mut out = Vec::new();
    let mut v = start;
    let mut i = 0i64;
    while i < n { out.push(v); v = v.wrapping_add(step); i += 1; }
    out
}
fn __qcycle<T: Clone>(v: &[T], cap: usize) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    if v.is_empty() { return out; }
    while out.len() < cap {
        for x in v {
            if out.len() >= cap { break; }
            out.push(x.clone());
        }
    }
    out
}
fn __qzip_longest<T: Clone>(a: &[T], b: &[T], fill: T) -> Vec<(T, T)> {
    let n = std::cmp::max(a.len(), b.len());
    let mut out = Vec::new();
    for i in 0..n {
        let x = a.get(i).cloned().unwrap_or_else(|| fill.clone());
        let y = b.get(i).cloned().unwrap_or_else(|| fill.clone());
        out.push((x, y));
    }
    out
}
fn __qperm_rec<T: Clone>(v: &[T], r: usize, used: &mut Vec<bool>, cur: &mut Vec<usize>, out: &mut Vec<Vec<T>>) {
    if cur.len() == r {
        out.push(cur.iter().map(|&i| v[i].clone()).collect());
        return;
    }
    for i in 0..v.len() {
        if used[i] { continue; }
        used[i] = true;
        cur.push(i);
        __qperm_rec(v, r, used, cur, out);
        cur.pop();
        used[i] = false;
    }
}
fn __qpermutations<T: Clone>(v: &[T], r: usize) -> Vec<Vec<T>> {
    let mut out = Vec::new();
    if r == 0 || r > v.len() { return out; }
    let mut used = vec![false; v.len()];
    let mut cur = Vec::new();
    __qperm_rec(v, r, &mut used, &mut cur, &mut out);
    out
}
fn __qcwr_rec<T: Clone>(v: &[T], r: usize, start: usize, cur: &mut Vec<usize>, out: &mut Vec<Vec<T>>) {
    if cur.len() == r {
        out.push(cur.iter().map(|&i| v[i].clone()).collect());
        return;
    }
    for i in start..v.len() {
        cur.push(i);
        __qcwr_rec(v, r, i, cur, out);
        cur.pop();
    }
}
fn __qcwr<T: Clone>(v: &[T], r: usize) -> Vec<Vec<T>> {
    let mut out = Vec::new();
    if r == 0 || v.is_empty() { return out; }
    let mut cur = Vec::new();
    __qcwr_rec(v, r, 0, &mut cur, &mut out);
    out
}
"##;

const R_MISC: &str = r##"
fn __qnlargest<T: Clone + PartialOrd>(v: &[T], n: i64, largest: bool) -> Vec<T> {
    let mut xs = v.to_vec();
    if largest {
        xs.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    } else {
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    }
    if n < 0 { return Vec::new(); }
    let k = n as usize;
    if k < xs.len() { xs.truncate(k); }
    xs
}
fn __qbisect_left<T: PartialOrd>(v: &[T], x: &T, lo: i64, hi: i64) -> i64 {
    let mut l = if lo < 0 { 0usize } else { lo as usize };
    let mut h = if hi < 0 || hi as usize > v.len() { v.len() } else { hi as usize };
    while l < h {
        let m = (l + h) / 2;
        if v[m] < *x { l = m + 1; } else { h = m; }
    }
    l as i64
}
fn __qbisect_right<T: PartialOrd>(v: &[T], x: &T, lo: i64, hi: i64) -> i64 {
    let mut l = if lo < 0 { 0usize } else { lo as usize };
    let mut h = if hi < 0 || hi as usize > v.len() { v.len() } else { hi as usize };
    while l < h {
        let m = (l + h) / 2;
        if *x < v[m] { h = m; } else { l = m + 1; }
    }
    l as i64
}
fn __qtextwrap_wrap(text: &str, width: i64) -> Vec<String> {
    let w = if width <= 0 { 1usize } else { width as usize };
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        if cur.is_empty() {
            cur.push_str(word);
        } else if cur.chars().count() + 1 + word.chars().count() <= w {
            cur.push(' ');
            cur.push_str(word);
        } else {
            lines.push(cur.clone());
            cur = word.to_string();
        }
    }
    if !cur.is_empty() { lines.push(cur); }
    lines
}
fn __qtextwrap_fill(text: &str, width: i64) -> String {
    __qtextwrap_wrap(text, width).join("\n")
}
fn __qtextwrap_dedent(text: &str) -> String {
    let mut margin: Option<Vec<char>> = None;
    for line in text.split('\n') {
        let trimmed = line.trim_start_matches(|c| c == ' ' || c == '\t');
        if trimmed.is_empty() { continue; }
        let chars: Vec<char> = line.chars().collect();
        let ind: Vec<char> = chars[..chars.len() - trimmed.chars().count()].to_vec();
        margin = match margin {
            None => Some(ind),
            Some(m) => {
                let mut k = 0usize;
                while k < m.len() && k < ind.len() && m[k] == ind[k] { k += 1; }
                Some(m[..k].to_vec())
            }
        };
    }
    let margin = margin.unwrap_or_default();
    let mut lines: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let trimmed = line.trim_start_matches(|c| c == ' ' || c == '\t');
        if trimmed.is_empty() {
            lines.push(String::new());
            continue;
        }
        let chars: Vec<char> = line.chars().collect();
        if chars.len() >= margin.len() && chars[..margin.len()] == margin[..] {
            lines.push(chars[margin.len()..].iter().collect());
        } else {
            lines.push(line.to_string());
        }
    }
    lines.join("\n")
}
fn __qmode<T: Eq + std::hash::Hash + Clone>(v: &[T]) -> T {
    if v.is_empty() {
        __qraise("StatisticsError", "no mode for empty data".to_string());
    }
    let mut counts: HashMap<T, i64> = HashMap::new();
    let mut best = v[0].clone();
    let mut bestc = 0i64;
    for x in v {
        let c = counts.entry((*x).clone()).or_insert(0);
        *c += 1;
        if *c > bestc {
            bestc = *c;
            best = (*x).clone();
        }
    }
    best
}
fn __qstat_variance(v: &[f64]) -> f64 {
    if v.len() < 2 {
        __qraise("StatisticsError", "variance requires at least two data points".to_string());
    }
    let m = v.iter().sum::<f64>() / (v.len() as f64);
    let ss: f64 = v.iter().map(|x| (x - m) * (x - m)).sum();
    ss / ((v.len() - 1) as f64)
}
"##;

const R_QVAL: &str = r##"
#[derive(Clone, Debug)]
pub enum QVal {
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
    List(Vec<QVal>),
    Tuple(Vec<QVal>),
    Dict(Vec<(String, QVal)>),
    None,
}
fn qint(v: i64) -> QVal { QVal::Int(v) }
fn qfloat(v: f64) -> QVal { QVal::Float(v) }
fn qstr(v: &str) -> QVal { QVal::Str(v.to_string()) }
fn qbool(v: bool) -> QVal { QVal::Bool(v) }

fn __qval_typename(v: &QVal) -> &'static str {
    match v {
        QVal::Int(_) => "int",
        QVal::Float(_) => "float",
        QVal::Str(_) => "str",
        QVal::Bool(_) => "bool",
        QVal::List(_) => "list",
        QVal::Tuple(_) => "tuple",
        QVal::Dict(_) => "dict",
        QVal::None => "NoneType",
    }
}
fn __qval_fmt_float(x: f64) -> String {
    if x.is_nan() { return "nan".to_string(); }
    if x.is_infinite() { return if x > 0.0 { "inf".to_string() } else { "-inf".to_string() }; }
    let s = format!("{}", x);
    if s.contains('.') || s.contains('e') || s.contains('E') { s } else { format!("{}.0", s) }
}
fn __qval_repr_str(s: &str) -> String {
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
fn __qval_str(v: &QVal) -> String {
    match v {
        QVal::Int(i) => format!("{}", i),
        QVal::Float(f) => __qval_fmt_float(*f),
        QVal::Str(s) => s.clone(),
        QVal::Bool(b) => if *b { "True".to_string() } else { "False".to_string() },
        QVal::List(_) | QVal::Tuple(_) | QVal::Dict(_) => __qval_repr(v),
        QVal::None => "None".to_string(),
    }
}
fn __qval_repr(v: &QVal) -> String {
    match v {
        QVal::Str(s) => __qval_repr_str(s),
        QVal::None => "None".to_string(),
        QVal::Dict(xs) => format!("{{{}}}", xs.iter().map(|(k, x)| format!("{}: {}", __qval_repr_str(k), __qval_repr(x))).collect::<Vec<_>>().join(", ")),
        QVal::List(xs) => format!("[{}]", xs.iter().map(__qval_repr).collect::<Vec<_>>().join(", ")),
        QVal::Tuple(xs) => {
            let parts: Vec<String> = xs.iter().map(__qval_repr).collect();
            if parts.len() == 1 { format!("({},)", parts[0]) } else { format!("({})", parts.join(", ")) }
        }
        _ => __qval_str(v),
    }
}
fn __qval_truthy(v: &QVal) -> bool {
    match v {
        QVal::Int(i) => *i != 0,
        QVal::Float(f) => *f != 0.0,
        QVal::Str(s) => !s.is_empty(),
        QVal::Bool(b) => *b,
        QVal::List(xs) | QVal::Tuple(xs) => !xs.is_empty(),
        QVal::Dict(xs) => !xs.is_empty(),
        QVal::None => false,
    }
}
fn __qval_float_of(v: &QVal) -> Option<f64> {
    match v {
        QVal::Int(i) => Some(*i as f64),
        QVal::Float(f) => Some(*f),
        QVal::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}
fn __qval_int_of(v: &QVal) -> Option<i64> {
    match v {
        QVal::Int(i) => Some(*i),
        QVal::Bool(b) => Some(if *b { 1 } else { 0 }),
        _ => None,
    }
}
fn __qval_is_intlike(v: &QVal) -> bool {
    matches!(v, QVal::Int(_) | QVal::Bool(_))
}
fn __qval_is_numeric(v: &QVal) -> bool {
    matches!(v, QVal::Int(_) | QVal::Float(_) | QVal::Bool(_))
}
fn __qval_type_err(op: &str, a: &QVal, b: &QVal) -> ! {
    __qraise("TypeError", format!("unsupported operand type(s) for {}: '{}' and '{}'", op, __qval_typename(a), __qval_typename(b)))
}
fn __qval_iadd(a: i64, b: i64) -> i64 {
    match a.checked_add(b) { Some(v) => v, None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()) }
}
fn __qval_isub(a: i64, b: i64) -> i64 {
    match a.checked_sub(b) { Some(v) => v, None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()) }
}
fn __qval_imul(a: i64, b: i64) -> i64 {
    match a.checked_mul(b) { Some(v) => v, None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()) }
}
fn __qval_ifloordiv(a: i64, b: i64) -> i64 {
    if b == 0 { __qraise("ZeroDivisionError", "integer division or modulo by zero".to_string()); }
    let q = match a.checked_div(b) { Some(v) => v, None => __qraise("OverflowError", "integer division overflow".to_string()) };
    let r = a.checked_rem(b).unwrap_or(0);
    if r != 0 && ((r < 0) != (b < 0)) {
        match q.checked_sub(1) { Some(v) => v, None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()) }
    } else { q }
}
fn __qval_imod(a: i64, b: i64) -> i64 {
    if b == 0 { __qraise("ZeroDivisionError", "integer division or modulo by zero".to_string()); }
    let r = a.checked_rem(b).unwrap_or(0);
    if r != 0 && ((r < 0) != (b < 0)) {
        match r.checked_add(b) { Some(v) => v, None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()) }
    } else { r }
}
fn __qval_add(a: &QVal, b: &QVal) -> QVal {
    if let (QVal::Str(x), QVal::Str(y)) = (a, b) {
        return QVal::Str(format!("{}{}", x, y));
    }
    if let (QVal::List(x), QVal::List(y)) = (a, b) {
        let mut z = x.clone();
        z.extend(y.iter().cloned());
        return QVal::List(z);
    }
    if let (QVal::Tuple(x), QVal::Tuple(y)) = (a, b) {
        let mut z = x.clone();
        z.extend(y.iter().cloned());
        return QVal::Tuple(z);
    }
    if __qval_is_intlike(a) && __qval_is_intlike(b) {
        return QVal::Int(__qval_iadd(__qval_int_of(a).unwrap(), __qval_int_of(b).unwrap()));
    }
    if __qval_is_numeric(a) && __qval_is_numeric(b) {
        return QVal::Float(__qval_float_of(a).unwrap() + __qval_float_of(b).unwrap());
    }
    __qval_type_err("+", a, b)
}
fn __qval_sub(a: &QVal, b: &QVal) -> QVal {
    if __qval_is_intlike(a) && __qval_is_intlike(b) {
        return QVal::Int(__qval_isub(__qval_int_of(a).unwrap(), __qval_int_of(b).unwrap()));
    }
    if __qval_is_numeric(a) && __qval_is_numeric(b) {
        return QVal::Float(__qval_float_of(a).unwrap() - __qval_float_of(b).unwrap());
    }
    __qval_type_err("-", a, b)
}
fn __qval_mul(a: &QVal, b: &QVal) -> QVal {
    if let (QVal::Str(s), other) = (a, b) {
        if let Some(n) = __qval_int_of(other) {
            return QVal::Str(if n <= 0 { String::new() } else { s.repeat(n as usize) });
        }
    }
    if let (other, QVal::Str(s)) = (a, b) {
        if let Some(n) = __qval_int_of(other) {
            return QVal::Str(if n <= 0 { String::new() } else { s.repeat(n as usize) });
        }
    }
    if __qval_is_intlike(a) && __qval_is_intlike(b) {
        return QVal::Int(__qval_imul(__qval_int_of(a).unwrap(), __qval_int_of(b).unwrap()));
    }
    if __qval_is_numeric(a) && __qval_is_numeric(b) {
        return QVal::Float(__qval_float_of(a).unwrap() * __qval_float_of(b).unwrap());
    }
    __qval_type_err("*", a, b)
}
fn __qval_div(a: &QVal, b: &QVal) -> QVal {
    if __qval_is_numeric(a) && __qval_is_numeric(b) {
        let y = __qval_float_of(b).unwrap();
        if y == 0.0 { __qraise("ZeroDivisionError", "division by zero".to_string()); }
        return QVal::Float(__qval_float_of(a).unwrap() / y);
    }
    __qval_type_err("/", a, b)
}
fn __qval_floordiv(a: &QVal, b: &QVal) -> QVal {
    if __qval_is_intlike(a) && __qval_is_intlike(b) {
        return QVal::Int(__qval_ifloordiv(__qval_int_of(a).unwrap(), __qval_int_of(b).unwrap()));
    }
    if __qval_is_numeric(a) && __qval_is_numeric(b) {
        let y = __qval_float_of(b).unwrap();
        if y == 0.0 { __qraise("ZeroDivisionError", "float floor division by zero".to_string()); }
        return QVal::Float((__qval_float_of(a).unwrap() / y).floor());
    }
    __qval_type_err("//", a, b)
}
fn __qval_mod(a: &QVal, b: &QVal) -> QVal {
    if __qval_is_intlike(a) && __qval_is_intlike(b) {
        return QVal::Int(__qval_imod(__qval_int_of(a).unwrap(), __qval_int_of(b).unwrap()));
    }
    if __qval_is_numeric(a) && __qval_is_numeric(b) {
        let x = __qval_float_of(a).unwrap();
        let y = __qval_float_of(b).unwrap();
        if y == 0.0 { __qraise("ZeroDivisionError", "float modulo".to_string()); }
        let r = x % y;
        return QVal::Float(if r != 0.0 && ((r < 0.0) != (y < 0.0)) { r + y } else { r });
    }
    __qval_type_err("%", a, b)
}
fn __qval_pow(a: &QVal, b: &QVal) -> QVal {
    if __qval_is_intlike(a) && __qval_is_intlike(b) {
        let base = __qval_int_of(a).unwrap();
        let exp = __qval_int_of(b).unwrap();
        if exp < 0 {
            return QVal::Float((base as f64).powf(exp as f64));
        }
        let mut result: i64 = 1;
        let mut bb = base;
        let mut e = exp;
        while e > 0 {
            if e % 2 == 1 {
                result = __qval_imul(result, bb);
            }
            e /= 2;
            if e > 0 {
                bb = __qval_imul(bb, bb);
            }
        }
        return QVal::Int(result);
    }
    if __qval_is_numeric(a) && __qval_is_numeric(b) {
        return QVal::Float(__qval_float_of(a).unwrap().powf(__qval_float_of(b).unwrap()));
    }
    __qval_type_err("**", a, b)
}
fn __qval_neg(v: &QVal) -> QVal {
    match v {
        QVal::Int(i) => match i.checked_neg() {
            Some(x) => QVal::Int(x),
            None => __qraise("OverflowError", "integer overflow: result does not fit in i64".to_string()),
        },
        QVal::Float(f) => QVal::Float(-*f),
        QVal::Bool(b) => QVal::Int(if *b { -1 } else { 0 }),
        _ => __qraise("TypeError", format!("bad operand type for unary -: '{}'", __qval_typename(v))),
    }
}
fn __qval_eq(a: &QVal, b: &QVal) -> bool {
    match (a, b) {
        (QVal::Str(x), QVal::Str(y)) => x == y,
        (QVal::Int(x), QVal::Int(y)) => x == y,
        (QVal::Bool(x), QVal::Bool(y)) => x == y,
        (QVal::Int(x), QVal::Bool(y)) | (QVal::Bool(y), QVal::Int(x)) => *x == if *y { 1 } else { 0 },
        (QVal::Float(x), QVal::Float(y)) => x == y,
        (QVal::Float(x), QVal::Int(y)) | (QVal::Int(y), QVal::Float(x)) => *x == (*y as f64),
        (QVal::Float(x), QVal::Bool(y)) | (QVal::Bool(y), QVal::Float(x)) => *x == if *y { 1.0 } else { 0.0 },
        (QVal::List(x), QVal::List(y)) | (QVal::Tuple(x), QVal::Tuple(y)) => x == y,
        _ => false,
    }
}
fn __qval_seq_cmp(x: &[QVal], y: &[QVal]) -> std::cmp::Ordering {
    let n = x.len().min(y.len());
    for i in 0..n {
        if __qval_eq(&x[i], &y[i]) { continue; }
        if __qval_lt(&x[i], &y[i]) { return std::cmp::Ordering::Less; }
        return std::cmp::Ordering::Greater;
    }
    x.len().cmp(&y.len())
}
fn __qval_lt(a: &QVal, b: &QVal) -> bool {
    match (a, b) {
        (QVal::Str(x), QVal::Str(y)) => x < y,
        (QVal::List(x), QVal::List(y)) | (QVal::Tuple(x), QVal::Tuple(y)) => {
            let c = __qval_seq_cmp(x, y);
            c == std::cmp::Ordering::Less || (c == std::cmp::Ordering::Equal && "<".len() == 2)
        },
        _ => {
            if let (Some(x), Some(y)) = (__qval_float_of(a), __qval_float_of(b)) {
                x < y
            } else {
                __qraise("TypeError", format!("'<' not supported between instances of '{}' and '{}'", __qval_typename(a), __qval_typename(b)))
            }
        }
    }
}
fn __qval_le(a: &QVal, b: &QVal) -> bool {
    match (a, b) {
        (QVal::Str(x), QVal::Str(y)) => x <= y,
        (QVal::List(x), QVal::List(y)) | (QVal::Tuple(x), QVal::Tuple(y)) => {
            let c = __qval_seq_cmp(x, y);
            c == std::cmp::Ordering::Less || (c == std::cmp::Ordering::Equal && "<=".len() == 2)
        },
        _ => {
            if let (Some(x), Some(y)) = (__qval_float_of(a), __qval_float_of(b)) {
                x <= y
            } else {
                __qraise("TypeError", format!("'<=' not supported between instances of '{}' and '{}'", __qval_typename(a), __qval_typename(b)))
            }
        }
    }
}
fn __qval_gt(a: &QVal, b: &QVal) -> bool {
    match (a, b) {
        (QVal::Str(x), QVal::Str(y)) => x > y,
        (QVal::List(x), QVal::List(y)) | (QVal::Tuple(x), QVal::Tuple(y)) => {
            let c = __qval_seq_cmp(x, y);
            c == std::cmp::Ordering::Greater || (c == std::cmp::Ordering::Equal && ">".len() == 2)
        },
        _ => {
            if let (Some(x), Some(y)) = (__qval_float_of(a), __qval_float_of(b)) {
                x > y
            } else {
                __qraise("TypeError", format!("'>' not supported between instances of '{}' and '{}'", __qval_typename(a), __qval_typename(b)))
            }
        }
    }
}
fn __qval_ge(a: &QVal, b: &QVal) -> bool {
    match (a, b) {
        (QVal::Str(x), QVal::Str(y)) => x >= y,
        (QVal::List(x), QVal::List(y)) | (QVal::Tuple(x), QVal::Tuple(y)) => {
            let c = __qval_seq_cmp(x, y);
            c == std::cmp::Ordering::Greater || (c == std::cmp::Ordering::Equal && ">=".len() == 2)
        },
        _ => {
            if let (Some(x), Some(y)) = (__qval_float_of(a), __qval_float_of(b)) {
                x >= y
            } else {
                __qraise("TypeError", format!("'>=' not supported between instances of '{}' and '{}'", __qval_typename(a), __qval_typename(b)))
            }
        }
    }
}
fn __qval_len(v: &QVal) -> i64 {
    match v {
        QVal::Str(s) => s.chars().count() as i64,
        QVal::List(xs) | QVal::Tuple(xs) => xs.len() as i64,
        _ => __qraise("TypeError", format!("object of type '{}' has no len()", __qval_typename(v))),
    }
}
fn __qval_index(v: &QVal, i: i64) -> QVal {
    match v {
        QVal::Str(s) => {
            let cs: Vec<char> = s.chars().collect();
            let r = if i < 0 { cs.len() as i64 + i } else { i };
            if r < 0 || r as usize >= cs.len() {
                __qraise("IndexError", "string index out of range".to_string());
            }
            QVal::Str(cs[r as usize].to_string())
        }
        QVal::List(xs) | QVal::Tuple(xs) => {
            let r = if i < 0 { xs.len() as i64 + i } else { i };
            if r < 0 || r as usize >= xs.len() {
                __qraise("IndexError", "index out of range".to_string());
            }
            xs[r as usize].clone()
        }
        _ => __qraise("TypeError", format!("'{}' object is not subscriptable", __qval_typename(v))),
    }
}
fn __qval_to_int(v: &QVal) -> i64 {
    match v {
        QVal::Int(i) => *i,
        QVal::Bool(b) => if *b { 1 } else { 0 },
        QVal::Float(f) => *f as i64,
        QVal::Str(s) => s.trim().parse::<i64>().unwrap_or_else(|_| __qraise("ValueError", "invalid literal for int()".to_string())),
        _ => __qraise("TypeError", format!("int() argument must be a string or a number, not '{}'", __qval_typename(v))),
    }
}
fn __qval_to_float(v: &QVal) -> f64 {
    match v {
        QVal::Int(i) => *i as f64,
        QVal::Float(f) => *f,
        QVal::Bool(b) => if *b { 1.0 } else { 0.0 },
        QVal::Str(s) => s.trim().parse::<f64>().unwrap_or_else(|_| __qraise("ValueError", "could not convert string to float".to_string())),
        _ => __qraise("TypeError", format!("float() argument must be a string or a number, not '{}'", __qval_typename(v))),
    }
}
impl PartialEq for QVal {
    fn eq(&self, other: &Self) -> bool { __qval_eq(self, other) }
}
impl PartialOrd for QVal {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        if __qval_eq(self, other) { Some(std::cmp::Ordering::Equal) }
        else if __qval_lt(self, other) { Some(std::cmp::Ordering::Less) }
        else if __qval_gt(self, other) { Some(std::cmp::Ordering::Greater) }
        else { None }
    }
    fn lt(&self, other: &Self) -> bool { __qval_lt(self, other) }
    fn le(&self, other: &Self) -> bool { __qval_le(self, other) }
    fn gt(&self, other: &Self) -> bool { __qval_gt(self, other) }
    fn ge(&self, other: &Self) -> bool { __qval_ge(self, other) }
}
impl QRepr for QVal { fn qrepr(&self) -> String { __qval_repr(self) } }
impl QTruth for QVal { fn qtruthy(&self) -> bool { __qval_truthy(self) } }
impl QIsNone for QVal { fn qis_none(&self) -> bool { false } }
"##;

pub(crate) fn extra_requirements(body: &str) -> String {
    let triggers = [
        "__qcount", "__qcycle", "__qzip_longest", "__qpermutations", "__qcwr", "__qnlargest",
        "__qbisect_", "__qtextwrap_", "__qmode", "__qstat_variance", "__qpath_", "__qcsv_",
        "QCsvWriterD", "QCsvDictWriterD", "QStringIO", "QStat", "__qurlopen", "QUrlResp",
        "QBsTag", "__qbs_",
    ];
    let uses_qval = body.contains("QVal")
        || body.contains("__qval_")
        || body.contains("qint(")
        || body.contains("qfloat(")
        || body.contains("qstr(")
        || body.contains("qbool(")
        || body.contains("__qsql_")
        || body.contains("QSql")
        || body.contains("QFlask")
        || body.contains("__qflask_")
        || body.contains("__qtpl_")
        || body.contains("__qfc_");
    let mut out = if triggers.iter().any(|t| body.contains(t)) || uses_qval {
        if uses_qval {
            " QError __qraise QTruth QIsNone QRepr".to_string()
        } else {
            " QError __qraise QTruth QIsNone".to_string()
        }
    } else {
        String::new()
    };
    if body.contains("__qreq_") || body.contains("QResp") || body.contains("QSession") {
        out.push_str(" __qjson_dumps __qjson_parse __qjson_py __qrepr __qraise __qf QToJson __qjson_ser QJson QError QTruth QIsNone QRepr");
    }
    if body.contains("QBsTag") || body.contains("__qbs_") {
        out.push_str(" QError __qraise QTruth QIsNone QRepr");
    }
    out
}

pub(crate) fn select_extra_helpers(body: &str) -> String {
    let mut out = String::new();
    if body.contains("QStringIO") {
        out.push_str(R_XSTRINGIO);
        out.push('\n');
    }
    if body.contains("__qpath_parts")
        || body.contains("__qpath_with_suffix")
        || body.contains("__qpath_with_name")
        || body.contains("__qpath_relative_to")
        || body.contains("__qpath_stat")
    {
        out.push_str(R_PATH2);
        out.push('\n');
    }
    if body.contains("__qcsv_read_d")
        || body.contains("__qcsv_dict_read_d")
        || body.contains("QCsvWriterD")
        || body.contains("QCsvDictWriterD")
        || body.contains("__qcsv_writer_d")
        || body.contains("__qcsv_dict_writer_d")
    {
        out.push_str(R_CSVD);
        out.push('\n');
    }
    if body.contains("__qcount")
        || body.contains("__qcycle")
        || body.contains("__qzip_longest")
        || body.contains("__qpermutations")
        || body.contains("__qcwr")
    {
        out.push_str(R_IT3);
        out.push('\n');
    }
    if body.contains("__qnlargest")
        || body.contains("__qbisect_")
        || body.contains("__qtextwrap_")
        || body.contains("__qmode")
        || body.contains("__qstat_variance")
    {
        out.push_str(R_MISC);
        out.push('\n');
    }
    if body.contains("QVal")
        || body.contains("__qval_")
        || body.contains("qint(")
        || body.contains("qfloat(")
        || body.contains("qstr(")
        || body.contains("qbool(")
        || body.contains("__qsql_")
        || body.contains("__qflask_")
        || body.contains("QFlask")
    {
        out.push_str(R_QVAL);
        out.push('\n');
    }
    if body.contains("__qreq_") || body.contains("QResp") || body.contains("QSession") {
        out.push_str(super::runtime3::R_REQUESTS);
        out.push('\n');
    }
    if body.contains("__qurl_quote") || body.contains("__qurl_parse") || body.contains("QUrlParse") || body.contains("QThread") || body.contains("QEvent") || body.contains("QLock") || body.contains("QCurThread") {
        out.push_str(super::runtime3::R_SHIM_CORE);
        out.push('\n');
    }
    if body.contains("__qurlopen") || body.contains("QUrlResp") {
        out.push_str(super::runtime3::R_SHIM_URLOPEN);
        out.push('\n');
    }
    if body.contains("__qsql_") || body.contains("QSql") {
        out.push_str(super::runtime3::R_SHIM_SQLITE);
        out.push('\n');
    }
    if body.contains("__qdotenv_") || body.contains("__qdotenv_values") {
        out.push_str(super::runtime3::R_DOTENV);
        out.push('\n');
    }
    if body.contains("__qflask_") || body.contains("QFlask") {
        out.push_str(super::runtime3::R_FLASK);
        out.push('\n');
    }
    if body.contains("__qrich_") || body.contains("QRichTable") || body.contains("QConsole") {
        out.push_str(super::runtime3::R_RICH);
        out.push('\n');
    }
    if body.contains("QBsTag") || body.contains("__qbs_") {
        out.push_str(super::runtime3::R_BS4);
        out.push('\n');
    }
    out
}
