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

pub(crate) fn extra_requirements(body: &str) -> String {
    let triggers = [
        "__qcount", "__qcycle", "__qzip_longest", "__qpermutations", "__qcwr", "__qnlargest",
        "__qbisect_", "__qtextwrap_", "__qmode", "__qstat_variance", "__qpath_", "__qcsv_",
        "QCsvWriterD", "QCsvDictWriterD", "QStringIO", "QStat",
    ];
    if triggers.iter().any(|t| body.contains(t)) {
        " QError __qraise QTruth QIsNone".to_string()
    } else {
        String::new()
    }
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
    out
}
