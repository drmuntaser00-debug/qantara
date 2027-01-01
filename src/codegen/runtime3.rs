// Runtime shims for third-party Python libraries (v0.39.0).
// Selected only when the generated program actually uses them.

pub(crate) const R_REQUESTS: &str = r##"
#[derive(Clone)]
struct QResp { status: i64, text: String, headers: HashMap<String, String> }

struct QSession { headers: HashMap<String, String> }

fn __qreq_session() -> Rc<RefCell<QSession>> {
    Rc::new(RefCell::new(QSession { headers: HashMap::new() }))
}

fn __qreq_map_from_json<T: QToJson>(v: &T) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    if let QJson::Dict(pairs) = v.qtojson() {
        for (k, val) in pairs {
            let sv = match val {
                QJson::Str(s) => s,
                QJson::Null => String::new(),
                QJson::Bool(b) => if b { "true".to_string() } else { "false".to_string() },
                QJson::Int(i) => format!("{}", i),
                QJson::Float(f) => __qf(f),
                other => __qjson_ser(&other),
            };
            out.insert(k, sv);
        }
    }
    out
}

fn __qreq_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        let c = *b;
        if c.is_ascii_alphanumeric() || c == b'-' || c == b'_' || c == b'.' || c == b'~' {
            out.push(c as char);
        } else if c == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{:02X}", c));
        }
    }
    out
}

fn __qreq_add_query(url: &str, params: HashMap<String, String>) -> String {
    if params.is_empty() { return url.to_string(); }
    let mut keys: Vec<String> = params.keys().cloned().collect();
    keys.sort();
    let mut out = url.to_string();
    let mut sep = if out.contains('?') {
        if out.ends_with('?') || out.ends_with('&') { "" } else { "&" }
    } else {
        "?"
    };
    for k in keys {
        let v = params.get(&k).cloned().unwrap_or_default();
        out.push_str(sep);
        out.push_str(&__qreq_encode(&k));
        out.push('=');
        out.push_str(&__qreq_encode(&v));
        sep = "&";
    }
    out
}

fn __qreq_form<T: QToJson>(v: &T) -> String {
    let m = __qreq_map_from_json(v);
    let mut keys: Vec<String> = m.keys().cloned().collect();
    keys.sort();
    let mut parts: Vec<String> = Vec::new();
    for k in keys {
        let v = m.get(&k).cloned().unwrap_or_default();
        parts.push(format!("{}={}", __qreq_encode(&k), __qreq_encode(&v)));
    }
    parts.join("&")
}

fn __qreq_do(method: &str, url: &str, headers: HashMap<String, String>, params: HashMap<String, String>, json: Option<String>, data: Option<String>, timeout: Option<i64>) -> QResp {
    let full = __qreq_add_query(url, params);
    let secs: u64 = match timeout { Some(t) if t > 0 => t as u64, _ => 30u64 };
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(secs))
        .build();
    let mut req = agent.request(method, &full);
    for (k, v) in &headers {
        req = req.set(k, v);
    }
    if json.is_some() {
        req = req.set("Content-Type", "application/json");
    }
    let body: String = match (&json, &data) {
        (Some(j), _) => j.clone(),
        (None, Some(d)) => d.clone(),
        _ => String::new(),
    };
    let resp = match req.send_string(&body) {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => r,
        Err(e) => __qraise("ConnectionError", format!("{}", e)),
    };
    let status = resp.status() as i64;
    let mut hdrs: HashMap<String, String> = HashMap::new();
    for name in resp.headers_names() {
        if let Some(v) = resp.header(&name) {
            hdrs.insert(name.to_ascii_lowercase(), v.to_string());
        }
    }
    let text = resp.into_string().unwrap_or_default();
    QResp { status, text, headers: hdrs }
}

fn __qreq_request(method: &str, url: &str, headers: HashMap<String, String>, params: HashMap<String, String>, json: Option<String>, data: Option<String>, timeout: Option<i64>) -> QResp {
    __qreq_do(method, url, headers, params, json, data, timeout)
}

fn __qreq_session_do(sess: &Rc<RefCell<QSession>>, method: &str, url: &str, headers: HashMap<String, String>, params: HashMap<String, String>, json: Option<String>, data: Option<String>, timeout: Option<i64>) -> QResp {
    let mut merged = sess.borrow().headers.clone();
    for (k, v) in headers {
        merged.insert(k, v);
    }
    __qreq_do(method, url, merged, params, json, data, timeout)
}
"##;

pub(crate) const R_RICH: &str = r##"
#[derive(Clone, Copy)]
struct QConsole;

fn __qrich_console() -> QConsole { QConsole }

fn __qrich_strip_markup(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '[' {
            let mut j = i + 1;
            let mut ok = false;
            while j < chars.len() && chars[j] != ']' && j - i < 32 {
                let c = chars[j];
                if !(c.is_ascii_alphanumeric() || c == '/' || c == ' ' || c == '=' || c == '#' || c == '_' || c == ',' || c == '.') {
                    break;
                }
                j += 1;
            }
            if j < chars.len() && chars[j] == ']' && j > i + 1 {
                let tag: String = chars[i + 1..j].iter().collect();
                let first = tag.chars().next().unwrap_or(' ');
                if first == '/' || first.is_ascii_alphabetic() {
                    ok = true;
                }
            }
            if ok { i = j + 1; continue; }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn __qrich_rule(title: &str) -> String {
    if title.is_empty() {
        "-".repeat(40)
    } else {
        format!("---- {} ----", title)
    }
}

#[derive(Clone)]
struct QRichTable { title: String, columns: Vec<String>, rows: Vec<Vec<String>> }

fn __qrich_table(title: &str) -> Rc<RefCell<QRichTable>> {
    Rc::new(RefCell::new(QRichTable { title: title.to_string(), columns: Vec::new(), rows: Vec::new() }))
}

impl QRichTable {
    fn add_column(&mut self, headers: Vec<String>) {
        for h in headers { self.columns.push(h); }
    }
    fn add_row(&mut self, cells: Vec<String>) {
        self.rows.push(cells);
    }
}

fn __qrich_pad(s: &str, w: usize) -> String {
    let len = s.chars().count();
    let mut out = s.to_string();
    let mut k = len;
    while k < w { out.push(' '); k += 1; }
    out
}

fn __qrich_render_table(t: &QRichTable) -> String {
    let mut ncols = t.columns.len();
    for row in &t.rows {
        if row.len() > ncols { ncols = row.len(); }
    }
    if ncols == 0 { return String::new(); }
    let mut widths: Vec<usize> = vec![0; ncols];
    for (i, h) in t.columns.iter().enumerate() {
        widths[i] = widths[i].max(h.chars().count());
    }
    for row in &t.rows {
        for (i, c) in row.iter().enumerate() {
            widths[i] = widths[i].max(c.chars().count());
        }
    }
    let mut lines: Vec<String> = Vec::new();
    if !t.title.is_empty() { lines.push(t.title.clone()); }
    if !t.columns.is_empty() {
        let mut cells: Vec<String> = Vec::new();
        for i in 0..ncols {
            let s = t.columns.get(i).cloned().unwrap_or_default();
            cells.push(__qrich_pad(&s, widths[i]));
        }
        lines.push(cells.join(" | "));
        let mut seps: Vec<String> = Vec::new();
        for i in 0..ncols { seps.push("-".repeat(widths[i])); }
        lines.push(seps.join("-+-"));
    }
    for row in &t.rows {
        let mut cells: Vec<String> = Vec::new();
        for i in 0..ncols {
            let s = row.get(i).cloned().unwrap_or_default();
            cells.push(__qrich_pad(&s, widths[i]));
        }
        lines.push(cells.join(" | "));
    }
    lines.join("\n")
}

fn __qrich_panel(body: &str, title: &str) -> String {
    let w = body.chars().count() + 2;
    let top = if title.is_empty() {
        format!("+{}+", "-".repeat(w))
    } else {
        format!("+ {} +", title)
    };
    format!("{}\n| {} |\n+{}+", top, body, "-".repeat(w))
}
"##;


pub(crate) const R_SHIM_CORE: &str = r##"
#[derive(Clone)]
struct QUrlParse { scheme: String, netloc: String, path: String, params: String, query: String, fragment: String, hostname: String, port: i64 }
impl QUrlParse {
    fn geturl(&self) -> String {
        let mut s = String::new();
        if !self.scheme.is_empty() { s.push_str(&self.scheme); s.push_str("://"); }
        s.push_str(&self.netloc);
        s.push_str(&self.path);
        if !self.params.is_empty() { s.push(';'); s.push_str(&self.params); }
        if !self.query.is_empty() { s.push('?'); s.push_str(&self.query); }
        if !self.fragment.is_empty() { s.push('#'); s.push_str(&self.fragment); }
        s
    }
}
fn __qurl_quote(s: &str, safe: &str) -> String {
    let mut o = String::new();
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') || safe.as_bytes().contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{:02X}", b));
        }
    }
    o
}
fn __qurl_quote_plus(s: &str) -> String {
    let mut o = String::new();
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            o.push(b as char);
        } else if b == b' ' {
            o.push('+');
        } else {
            o.push_str(&format!("%{:02X}", b));
        }
    }
    o
}
fn __qurl_unquote_impl(s: &str, plus: bool) -> String {
    let bs = s.as_bytes();
    let mut o: Vec<u8> = Vec::new();
    let mut i = 0usize;
    while i < bs.len() {
        if plus && bs[i] == b'+' {
            o.push(b' ');
            i += 1;
        } else if bs[i] == b'%' && i + 2 < bs.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                o.push(v);
                i += 3;
                continue;
            }
            o.push(b'%');
            i += 1;
        } else {
            o.push(bs[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&o).into_owned()
}
fn __qurl_unquote(s: &str) -> String { __qurl_unquote_impl(s, false) }
fn __qurl_unquote_plus(s: &str) -> String { __qurl_unquote_impl(s, true) }
fn __qurl_urlencode(d: &HashMap<String, String>) -> String {
    let mut ks: Vec<&String> = d.keys().collect();
    ks.sort();
    let parts: Vec<String> = ks.iter().map(|k| format!("{}={}", __qurl_quote_plus(k), __qurl_quote_plus(&d[*k]))).collect();
    parts.join("&")
}
fn __qurl_parse(url: &str) -> QUrlParse {
    let mut rest = url;
    let mut scheme = String::new();
    if let Some(p) = rest.find("://") { scheme = rest[..p].to_string(); rest = &rest[p + 3..]; }
    let mut fragment = String::new();
    if let Some(p) = rest.find('#') { fragment = rest[p + 1..].to_string(); rest = &rest[..p]; }
    let mut query = String::new();
    if let Some(p) = rest.find('?') { query = rest[p + 1..].to_string(); rest = &rest[..p]; }
    let mut netloc = String::new();
    let mut path = String::new();
    if let Some(p) = rest.find('/') { netloc = rest[..p].to_string(); path = rest[p..].to_string(); }
    else if !rest.is_empty() && rest.contains('.') && scheme.is_empty() { path = rest.to_string(); }
    else { netloc = rest.to_string(); }
    let mut params = String::new();
    if let Some(p) = path.find(';') { params = path[p + 1..].to_string(); path = path[..p].to_string(); }
    let hostport = if let Some(p) = netloc.find('@') { &netloc[p + 1..] } else { netloc.as_str() };
    let mut hostname = hostport.to_string();
    let mut port: i64 = -1;
    if let Some(p) = hostport.rfind(':') {
        if let Ok(n) = hostport[p + 1..].parse::<i64>() { hostname = hostport[..p].to_string(); port = n; }
    }
    QUrlParse { scheme, netloc, path, params, query, fragment, hostname, port }
}
fn __qurl_parse_qs(q: &str) -> HashMap<String, Vec<String>> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for pair in q.split('&') {
        if pair.is_empty() { continue; }
        let (k, v) = match pair.find('=') { Some(p) => (&pair[..p], &pair[p + 1..]), None => (pair, "") };
        out.entry(__qurl_unquote_plus(k)).or_default().push(__qurl_unquote_plus(v));
    }
    out
}
#[derive(Clone)]
struct QThread { f: Rc<RefCell<Option<Box<dyn FnOnce()>>>>, started: Rc<RefCell<bool>> }
impl QThread {
    fn new(f: Box<dyn FnOnce()>) -> QThread { QThread { f: Rc::new(RefCell::new(Some(f))), started: Rc::new(RefCell::new(false)) } }
    fn start(&self) {
        let taken = self.f.borrow_mut().take();
        if let Some(f) = taken {
            eprintln!("[qantara] threading.Thread: running the target sequentially (threading is a sequential shim)");
            f();
        }
        *self.started.borrow_mut() = false;
    }
    fn join(&self) {}
    fn is_alive(&self) -> bool { false }
}
#[derive(Clone)]
struct QLock;
impl QLock { fn new() -> QLock { QLock } fn acquire(&self) -> bool { true } fn release(&self) {} }
#[derive(Clone)]
struct QEvent { flag: Rc<RefCell<bool>> }
impl QEvent {
    fn new() -> QEvent { QEvent { flag: Rc::new(RefCell::new(false)) } }
    fn set(&self) { *self.flag.borrow_mut() = true; }
    fn clear(&self) { *self.flag.borrow_mut() = false; }
    fn is_set(&self) -> bool { *self.flag.borrow() }
    fn wait(&self) -> bool { true }
}
#[derive(Clone)]
struct QCurThread { name: String }
impl QCurThread { fn new() -> QCurThread { QCurThread { name: "MainThread".to_string() } } }
"##;

pub(crate) const R_SHIM_URLOPEN: &str = r##"
#[derive(Clone)]
struct QUrlResp { status: i64, text: String }
impl QUrlResp {
    fn read(&self) -> String { self.text.clone() }
    fn getcode(&self) -> i64 { self.status }
}
fn __qurlopen(url: &str, timeout: f64) -> QUrlResp {
    let secs = if timeout > 0.0 { timeout } else { 30.0 };
    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs_f64(secs)).build();
    match agent.get(url).call() {
        Ok(r) => {
            let status = r.status() as i64;
            let text = r.into_string().unwrap_or_default();
            QUrlResp { status, text }
        }
        Err(ureq::Error::Status(code, r)) => {
            let status = code as i64;
            let text = r.into_string().unwrap_or_default();
            QUrlResp { status, text }
        }
        Err(e) => __qraise("URLError", format!("{}", e)),
    }
}
"##;

pub(crate) const R_SHIM_SQLITE: &str = r##"
struct QSqlConn { conn: rusqlite::Connection }
#[derive(Clone)]
struct QSqlCursor { conn: Rc<RefCell<QSqlConn>>, rows: Vec<Vec<QVal>>, pos: std::cell::Cell<usize> }
impl QSqlCursor {
    fn fetchall(&self) -> Vec<Vec<QVal>> {
        let p = self.pos.get();
        self.pos.set(self.rows.len());
        self.rows[p.min(self.rows.len())..].to_vec()
    }
    fn fetchone(&self) -> Vec<QVal> {
        let p = self.pos.get();
        if p < self.rows.len() {
            self.pos.set(p + 1);
            self.rows[p].clone()
        } else {
            Vec::new()
        }
    }
}
fn __qsql_connect(path: &str) -> Rc<RefCell<QSqlConn>> {
    let c = rusqlite::Connection::open(path).unwrap_or_else(|e| __qraise("OperationalError", format!("{}", e)));
    Rc::new(RefCell::new(QSqlConn { conn: c }))
}
fn __qsql_execute(conn: &Rc<RefCell<QSqlConn>>, sql: &str, params: &Vec<QVal>) -> QSqlCursor {
    let vals: Vec<rusqlite::types::Value> = params.iter().map(|v| match v {
        QVal::Int(i) => rusqlite::types::Value::Integer(*i),
        QVal::Float(f) => rusqlite::types::Value::Real(*f),
        QVal::Str(s) => rusqlite::types::Value::Text(s.clone()),
        QVal::Bool(b) => rusqlite::types::Value::Integer(if *b { 1 } else { 0 }),
        QVal::List(_) | QVal::Tuple(_) => rusqlite::types::Value::Null,
    }).collect();
    let __qconn_ref = conn.clone();
    let __qconn_borrow = __qconn_ref.borrow();
    let mut stmt = __qconn_borrow.conn.prepare(sql).unwrap_or_else(|e| __qraise("OperationalError", format!("{}", e)));
    let ncols = stmt.column_count();
    let mut rows_out: Vec<Vec<QVal>> = Vec::new();
    if ncols > 0 {
        let mut rows = stmt.query(rusqlite::params_from_iter(vals.iter())).unwrap_or_else(|e| __qraise("OperationalError", format!("{}", e)));
        while let Some(row) = rows.next().unwrap_or_else(|e| __qraise("OperationalError", format!("{}", e))) {
            let mut r: Vec<QVal> = Vec::new();
            for i in 0..ncols {
                let v = match row.get_ref(i).unwrap_or_else(|e| __qraise("OperationalError", format!("{}", e))) {
                    rusqlite::types::ValueRef::Null => qstr(""),
                    rusqlite::types::ValueRef::Integer(n) => qint(n),
                    rusqlite::types::ValueRef::Real(f) => qfloat(f),
                    rusqlite::types::ValueRef::Text(t) => qstr(&String::from_utf8_lossy(t)),
                    rusqlite::types::ValueRef::Blob(_) => qstr(""),
                };
                r.push(v);
            }
            rows_out.push(r);
        }
    } else {
        stmt.execute(rusqlite::params_from_iter(vals.iter())).unwrap_or_else(|e| __qraise("OperationalError", format!("{}", e)));
    }
    QSqlCursor { conn: conn.clone(), rows: rows_out, pos: std::cell::Cell::new(0) }
}
fn __qsql_cursor(conn: &Rc<RefCell<QSqlConn>>) -> QSqlCursor {
    QSqlCursor { conn: conn.clone(), rows: Vec::new(), pos: std::cell::Cell::new(0) }
}
fn __qsql_cur_execute(cur: &QSqlCursor, sql: &str, params: &Vec<QVal>) -> QSqlCursor {
    __qsql_execute(&cur.conn, sql, params)
}
fn __qsql_commit(conn: &Rc<RefCell<QSqlConn>>) {
    let _ = conn.borrow().conn.execute_batch("COMMIT");
}
fn __qsql_rollback(conn: &Rc<RefCell<QSqlConn>>) {
    let _ = conn.borrow().conn.execute_batch("ROLLBACK");
}
fn __qsql_close(conn: &Rc<RefCell<QSqlConn>>) {
    let _ = conn.borrow().conn.execute_batch("COMMIT");
}
"##;
