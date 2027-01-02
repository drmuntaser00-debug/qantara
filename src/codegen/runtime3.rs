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
struct QSqlCursor { conn: Rc<RefCell<QSqlConn>>, rows: Rc<RefCell<Vec<Vec<QVal>>>>, pos: std::cell::Cell<usize> }
impl QSqlCursor {
    fn fetchall(&self) -> Vec<Vec<QVal>> {
        let rows = self.rows.borrow();
        let p = self.pos.get();
        self.pos.set(rows.len());
        rows[p.min(rows.len())..].to_vec()
    }
    fn fetchone(&self) -> Vec<QVal> {
        let rows = self.rows.borrow();
        let p = self.pos.get();
        if p < rows.len() {
            self.pos.set(p + 1);
            rows[p].clone()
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
        QVal::List(_) | QVal::Tuple(_) | QVal::Dict(_) | QVal::None => rusqlite::types::Value::Null,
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
    QSqlCursor { conn: conn.clone(), rows: Rc::new(RefCell::new(rows_out)), pos: std::cell::Cell::new(0) }
}
fn __qsql_cursor(conn: &Rc<RefCell<QSqlConn>>) -> QSqlCursor {
    QSqlCursor { conn: conn.clone(), rows: Rc::new(RefCell::new(Vec::new())), pos: std::cell::Cell::new(0) }
}
fn __qsql_cur_execute(cur: &QSqlCursor, sql: &str, params: &Vec<QVal>) -> QSqlCursor {
    let out = __qsql_execute(&cur.conn, sql, params);
    *cur.rows.borrow_mut() = out.rows.borrow().clone();
    cur.pos.set(0);
    cur.clone()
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

pub(crate) const R_DOTENV: &str = r##"
fn __qdotenv_parse(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let line = line.strip_prefix("export ").map(|s| s.trim()).unwrap_or(line);
        if let Some(i) = line.find('=') {
            let k = line[..i].trim().to_string();
            let mut v = line[i + 1..].trim().to_string();
            if v.len() >= 2 && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\''))) {
                v = v[1..v.len() - 1].to_string();
            }
            if !k.is_empty() { out.push((k, v)); }
        }
    }
    out
}
fn __qdotenv_read(path: &str) -> Option<String> {
    let p = if path.is_empty() { ".env".to_string() } else { path.to_string() };
    std::fs::read_to_string(&p).ok()
}
fn __qdotenv_load(path: &str, override_existing: bool) -> bool {
    let text = match __qdotenv_read(path) { Some(t) => t, None => return false };
    for (k, v) in __qdotenv_parse(&text) {
        let exists = std::env::var(&k).is_ok();
        if !exists || override_existing {
            std::env::set_var(k, v);
        }
    }
    true
}
fn __qdotenv_values(path: &str) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    if let Some(text) = __qdotenv_read(path) {
        for (k, v) in __qdotenv_parse(&text) { out.insert(k, v); }
    }
    out
}
"##;

pub(crate) const R_FLASK: &str = r##"
#[derive(Clone)]
struct QFlask { routes: Rc<RefCell<Vec<QFlaskRoute>>>, config: QFlaskConfig, cli: QFlaskCli }
#[derive(Clone)]
struct QFlaskConfig { data: Rc<RefCell<HashMap<String, QVal>>> }
#[derive(Clone)]
struct QFlaskCli;
#[derive(Clone)]
struct QFlaskRoute { rule: String, methods: Vec<String>, endpoint: String, handler: Rc<dyn Fn() -> String> }
struct QFlaskRequest;
thread_local! {
    static __QFL_ROUTES: RefCell<Vec<(String, String)>> = RefCell::new(Vec::new());
    static __QFL_METHOD: RefCell<String> = RefCell::new(String::new());
    static __QFL_ARGS: RefCell<Vec<(String, String)>> = RefCell::new(Vec::new());
    static __QFL_FORM: RefCell<Vec<(String, String)>> = RefCell::new(Vec::new());
    static __QFL_PATH: RefCell<String> = RefCell::new(String::new());
    static __QFL_CURRENT: RefCell<Option<QFlask>> = RefCell::new(None);
    static __QFL_FLASH: RefCell<Vec<String>> = RefCell::new(Vec::new());
}
fn __qflask_new() -> QFlask {
    let app = QFlask {
        routes: Rc::new(RefCell::new(Vec::new())),
        config: QFlaskConfig { data: Rc::new(RefCell::new(HashMap::new())) },
        cli: QFlaskCli,
    };
    __QFL_CURRENT.with(|c| *c.borrow_mut() = Some(app.clone()));
    app
}
fn __qflask_current() -> QFlask {
    __QFL_CURRENT.with(|c| c.borrow().clone()).unwrap_or_else(|| panic!("RuntimeError: working outside of application context"))
}
fn __qflask_app_context(_app: &QFlask) {}
fn __qflask_cli_add_command(_cli: &QFlaskCli, _name: &str) {}
impl QFlaskConfig {
    fn get_q(&self, key: &str) -> QVal {
        self.data.borrow().get(key).cloned().unwrap_or_else(|| panic!("KeyError: '{}'", key))
    }
}
fn __qfc_get(cfg: &QFlaskConfig, key: &str) -> QVal { cfg.get_q(key) }
fn __qfc_get_or(cfg: &QFlaskConfig, key: &str, default: QVal) -> QVal {
    cfg.data.borrow().get(key).cloned().unwrap_or(default)
}
fn __qfc_set(cfg: &QFlaskConfig, key: &str, v: QVal) {
    cfg.data.borrow_mut().insert(key.to_string(), v);
}
fn __qfc_update(cfg: &QFlaskConfig, v: QVal) {
    match v {
        QVal::Dict(entries) => { for (k, val) in entries { cfg.data.borrow_mut().insert(k, val); } }
        QVal::None => {}
        _ => __qraise("TypeError", "config.update() needs a dict".to_string()),
    }
}
impl QFlask {
    fn add_route<F: Fn() -> String + 'static>(&self, rule: &str, methods: &str, endpoint: &str, f: F) {
        let ms: Vec<String> = if methods.trim().is_empty() {
            vec!["GET".to_string()]
        } else {
            methods.split(',').map(|s| s.trim().to_uppercase()).filter(|s| !s.is_empty()).collect()
        };
        self.routes.borrow_mut().push(QFlaskRoute {
            rule: rule.to_string(),
            methods: ms,
            endpoint: endpoint.to_string(),
            handler: Rc::new(f),
        });
        __QFL_ROUTES.with(|r| r.borrow_mut().push((endpoint.to_string(), rule.to_string())));
    }
    fn run(&self, host: &str, port: i64) {
        let addr = format!("{}:{}", host, port);
        let listener = std::net::TcpListener::bind(&addr)
            .unwrap_or_else(|e| panic!("OSError: cannot bind {}: {}", addr, e));
        for stream in listener.incoming() {
            let mut stream = match stream { Ok(s) => s, Err(_) => continue };
            let mut buf: Vec<u8> = Vec::new();
            let mut tmp = [0u8; 4096];
            let mut head_end: Option<usize> = None;
            loop {
                let n = match std::io::Read::read(&mut stream, &mut tmp) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(_) => break,
                };
                buf.extend_from_slice(&tmp[..n]);
                if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    head_end = Some(p + 4);
                    break;
                }
                if buf.len() > 65536 { break; }
            }
            let head_end = match head_end {
                Some(p) => p,
                None => {
                    let _ = std::io::Write::write_all(&mut stream, b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    continue;
                }
            };
            let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
            let mut lines = head.split("\r\n");
            let reqline = lines.next().unwrap_or("");
            let mut parts = reqline.split(' ');
            let method = parts.next().unwrap_or("GET").to_uppercase();
            let target = parts.next().unwrap_or("/").to_string();
            let mut content_length: usize = 0;
            for l in lines {
                if let Some(ci) = l.find(':') {
                    let k = l[..ci].trim().to_ascii_lowercase();
                    let v = l[ci + 1..].trim();
                    if k == "content-length" {
                        content_length = v.parse().unwrap_or(0);
                    }
                }
            }
            let mut body_bytes = buf[head_end..].to_vec();
            while body_bytes.len() < content_length {
                match std::io::Read::read(&mut stream, &mut tmp) {
                    Ok(0) => break,
                    Ok(n) => body_bytes.extend_from_slice(&tmp[..n]),
                    Err(_) => break,
                }
            }
            let body = if content_length > 0 {
                let take = body_bytes.len().min(content_length);
                String::from_utf8_lossy(&body_bytes[..take]).to_string()
            } else {
                String::new()
            };
            let (path, query) = match target.find('?') {
                Some(i) => (target[..i].to_string(), target[i + 1..].to_string()),
                None => (target.clone(), String::new()),
            };
            let args = __qflask_parse_qs(&query);
            let form = if method == "POST" { __qflask_parse_qs(&body) } else { Vec::new() };
            __QFL_METHOD.with(|m| *m.borrow_mut() = method.clone());
            __QFL_ARGS.with(|a| *a.borrow_mut() = args);
            __QFL_FORM.with(|f| *f.borrow_mut() = form);
            __QFL_PATH.with(|p| *p.borrow_mut() = path.clone());
            let route = {
                let rs = self.routes.borrow();
                rs.iter().find(|r| {
                    r.rule == path
                        && (r.methods.iter().any(|m| m == &method)
                            || (method == "HEAD" && r.methods.iter().any(|m| m == "GET")))
                }).cloned()
            };
            let mut status: i64 = 200;
            let mut ctype = "text/html; charset=utf-8".to_string();
            let mut extra = String::new();
            let mut resp_body = String::new();
            match route {
                Some(r) => {
                    let h = r.handler.clone();
                    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (h)())) {
                        Ok(out) => {
                            if let Some(rest) = out.strip_prefix("\u{1}QFLR\u{1}") {
                                status = 302;
                                extra = format!("Location: {}\r\n", rest);
                            } else {
                                resp_body = out;
                            }
                        }
                        Err(_) => {
                            status = 500;
                            ctype = "text/plain; charset=utf-8".to_string();
                            resp_body = "500 Internal Server Error".to_string();
                        }
                    }
                }
                None => {
                    status = 404;
                    ctype = "text/plain; charset=utf-8".to_string();
                    resp_body = "404 Not Found".to_string();
                }
            }
            let reason = if status == 200 { "OK" } else if status == 302 { "Found" } else if status == 404 { "Not Found" } else { "Internal Server Error" };
            let head_out = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: {}\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n",
                status, reason, ctype, extra, resp_body.len()
            );
            let _ = std::io::Write::write_all(&mut stream, head_out.as_bytes());
            if method != "HEAD" {
                let _ = std::io::Write::write_all(&mut stream, resp_body.as_bytes());
            }
            let _ = std::io::Write::flush(&mut stream);
        }
    }
}
fn __qflask_route<F: Fn() -> String + 'static>(app: &QFlask, rule: &str, methods: &str, endpoint: &str, f: F) {
    app.add_route(rule, methods, endpoint, f);
}
fn __qflask_run(app: &QFlask, host: &str, port: i64) { app.run(host, port); }
fn __qflask_flash(msg: &str) { __QFL_FLASH.with(|f| f.borrow_mut().push(msg.to_string())); }
fn __qflask_get_flashed() -> Vec<String> {
    __QFL_FLASH.with(|f| { let mut b = f.borrow_mut(); let out = b.clone(); b.clear(); out })
}
fn __qflask_redirect(url: &str) -> String { format!("\u{1}QFLR\u{1}{}", url) }
fn __qflask_dec(s: &str) -> String {
    let b: Vec<u8> = s.as_bytes().to_vec();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let h1 = (b[i + 1] as char).to_digit(16);
            let h2 = (b[i + 2] as char).to_digit(16);
            if let (Some(a), Some(c)) = (h1, h2) {
                out.push((a * 16 + c) as u8);
                i += 3;
                continue;
            }
        }
        if b[i] == b'+' { out.push(b' '); } else { out.push(b[i]); }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}
fn __qflask_parse_qs(q: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for part in q.split('&') {
        if part.is_empty() { continue; }
        match part.find('=') {
            Some(i) => out.push((__qflask_dec(&part[..i]), __qflask_dec(&part[i + 1..]))),
            None => out.push((__qflask_dec(part), String::new())),
        }
    }
    out
}
fn __qflask_req_get(which: &str, key: &str, default: &str) -> String {
    let found = if which == "form" {
        __QFL_FORM.with(|f| f.borrow().iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()))
    } else {
        __QFL_ARGS.with(|a| a.borrow().iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()))
    };
    found.unwrap_or_else(|| default.to_string())
}
fn __qflask_req_all(which: &str) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    if which == "form" {
        __QFL_FORM.with(|f| for (k, v) in f.borrow().iter() { out.insert(k.clone(), v.clone()); });
    } else {
        __QFL_ARGS.with(|a| for (k, v) in a.borrow().iter() { out.insert(k.clone(), v.clone()); });
    }
    out
}
fn __qflask_req_method() -> String { __QFL_METHOD.with(|m| m.borrow().clone()) }
fn __qflask_path() -> String { __QFL_PATH.with(|p| p.borrow().clone()) }

// ---- mini Jinja template engine ----
fn __qtpl_read(name: &str) -> String {
    let cands: Vec<String> = vec![name.to_string(), format!("templates/{}", name), format!("app/templates/{}", name)];
    for c in cands.iter() {
        if std::path::Path::new(c).is_file() {
            match std::fs::read_to_string(c) {
                Ok(t) => return t,
                Err(e) => panic!("TemplateNotFound: {}: {}", name, e),
            }
        }
    }
    panic!("TemplateNotFound: {}", name)
}
fn __qtpl_unquote(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2 && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\''))) {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}
fn __qtpl_tag_at(src: &str, pos: usize) -> Option<(usize, usize, bool, String)> {
    let b = src.as_bytes();
    let mut i = pos;
    while i + 1 < b.len() {
        if b[i] == b'{' && (b[i + 1] == b'{' || b[i + 1] == b'%') {
            let is_var = b[i + 1] == b'{';
            let close: &str = if is_var { "}}" } else { "%}" };
            if let Some(rel) = src[i + 2..].find(close) {
                let end = i + 2 + rel;
                let inner = src[i + 2..end].trim().to_string();
                return Some((i, end + 2, is_var, inner));
            }
            return None;
        }
        i += 1;
    }
    None
}
fn __qtpl_tag_word(inner: &str) -> &str {
    inner.split_whitespace().next().unwrap_or("")
}
fn __qtpl_find_matching(src: &str, from: usize, open: &str, close: &str) -> (usize, usize, usize) {
    let mut depth = 0usize;
    let mut pos = from;
    while let Some((ts, te, is_var, inner)) = __qtpl_tag_at(src, pos) {
        if !is_var {
            let w = __qtpl_tag_word(&inner);
            if w == open { depth += 1; }
            else if w == close {
                if depth == 0 { return (from, ts, te); }
                depth -= 1;
            }
        }
        pos = te;
    }
    (from, src.len(), src.len())
}
fn __qtpl_find_if(src: &str, from: usize) -> (Option<(usize, usize)>, usize, usize) {
    let mut stack: Vec<&'static str> = vec!["if"];
    let mut pos = from;
    let mut else_span: Option<(usize, usize)> = None;
    while let Some((ts, te, is_var, inner)) = __qtpl_tag_at(src, pos) {
        if !is_var {
            let w = __qtpl_tag_word(&inner);
            match w {
                "if" => stack.push("if"),
                "for" => stack.push("for"),
                "with" => stack.push("with"),
                "block" => stack.push("block"),
                "endif" => {
                    stack.pop();
                    if stack.is_empty() { return (else_span, ts, te); }
                }
                "endfor" | "endwith" | "endblock" => { stack.pop(); }
                "else" if stack.len() == 1 && else_span.is_none() => { else_span = Some((ts, te)); }
                _ => {}
            }
        }
        pos = te;
    }
    (else_span, src.len(), src.len())
}
fn __qtpl_parse_blocks(src: &str) -> (Option<String>, HashMap<String, String>) {
    let mut extends: Option<String> = None;
    let mut blocks: HashMap<String, String> = HashMap::new();
    let mut pos = 0usize;
    while let Some((_ts, te, is_var, inner)) = __qtpl_tag_at(src, pos) {
        if !is_var {
            let w = __qtpl_tag_word(&inner);
            if w == "extends" {
                let rest = inner["extends".len()..].trim();
                extends = Some(__qtpl_unquote(rest));
            } else if w == "block" {
                let name = inner["block".len()..].trim().split_whitespace().next().unwrap_or("").to_string();
                let (cstart, cend, npos) = __qtpl_find_matching(src, te, "block", "endblock");
                blocks.insert(name, src[cstart..cend].to_string());
                pos = npos;
                continue;
            }
        }
        pos = te;
    }
    (extends, blocks)
}
fn __qtpl_match_bracket(e: &str) -> Option<usize> {
    let b = e.as_bytes();
    let mut depth = 0i32;
    let mut i = b.len();
    while i > 0 {
        i -= 1;
        match b[i] {
            b']' => depth += 1,
            b'[' => {
                depth -= 1;
                if depth == 0 { return Some(i); }
            }
            _ => {}
        }
    }
    None
}
fn __qtpl_index(base: &QVal, idx: &QVal) -> QVal {
    match base {
        QVal::List(xs) | QVal::Tuple(xs) => {
            let i = __qval_int_of(idx).unwrap_or_else(|| __qraise("TypeError", "list indices must be integers".to_string()));
            let n = xs.len() as i64;
            let j = if i < 0 { n + i } else { i };
            if j < 0 || j >= n { __qraise("IndexError", "list index out of range".to_string()); }
            xs[j as usize].clone()
        }
        QVal::Dict(pairs) => {
            let k = __qval_str(idx);
            pairs.iter().find(|(kk, _)| *kk == k).map(|(_, v)| v.clone()).unwrap_or_else(|| __qraise("KeyError", k))
        }
        QVal::Str(s) => {
            let i = __qval_int_of(idx).unwrap_or(0);
            let cs: Vec<char> = s.chars().collect();
            let n = cs.len() as i64;
            let j = if i < 0 { n + i } else { i };
            if j < 0 || j >= n { __qraise("IndexError", "string index out of range".to_string()); }
            QVal::Str(cs[j as usize].to_string())
        }
        _ => __qraise("TypeError", "object is not subscriptable".to_string()),
    }
}
fn __qtpl_attr(base: &QVal, name: &str) -> QVal {
    match base {
        QVal::Dict(pairs) => pairs.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()).unwrap_or_else(|| __qraise("AttributeError", format!("'dict object' has no attribute '{}'", name))),
        _ => __qraise("AttributeError", format!("object has no attribute '{}'", name)),
    }
}
fn __qtpl_eval(expr: &str, vars: &HashMap<String, QVal>) -> QVal {
    let e = expr.trim();
    if e.is_empty() { return QVal::None; }
    if let Some(rest) = e.strip_prefix("not ") {
        return qbool(!__qval_truthy(&__qtpl_eval(rest, vars)));
    }
    if e == "get_flashed_messages()" {
        return QVal::List(__qflask_get_flashed().into_iter().map(QVal::Str).collect());
    }
    if e.len() >= 2 && ((e.starts_with('"') && e.ends_with('"')) || (e.starts_with('\'') && e.ends_with('\''))) {
        return QVal::Str(__qtpl_unquote(e));
    }
    if e == "True" { return qbool(true); }
    if e == "False" { return qbool(false); }
    if e == "None" { return QVal::None; }
    if let Ok(n) = e.parse::<i64>() { return qint(n); }
    if e.ends_with(']') {
        if let Some(lb) = __qtpl_match_bracket(e) {
            let base = __qtpl_eval(&e[..lb], vars);
            let idx = __qtpl_eval(&e[lb + 1..e.len() - 1], vars);
            return __qtpl_index(&base, &idx);
        }
    }
    if let Some(dot) = e.rfind('.') {
        if dot > 0 && !e[dot + 1..].contains('(') {
            let base = __qtpl_eval(&e[..dot], vars);
            let attr = e[dot + 1..].trim();
            return __qtpl_attr(&base, attr);
        }
    }
    if let Some(v) = vars.get(e) { return v.clone(); }
    __qraise("UndefinedError", format!("'{}' is undefined", e))
}
fn __qtpl_render_src(src: &str, vars: HashMap<String, QVal>, blocks: &HashMap<String, String>, depth: usize) -> String {
    let mut out = String::new();
    let mut pos = 0usize;
    while let Some((ts, te, is_var, inner)) = __qtpl_tag_at(src, pos) {
        out.push_str(&src[pos..ts]);
        if is_var {
            let v = __qtpl_eval(&inner, &vars);
            out.push_str(&__qval_str(&v));
            pos = te;
            continue;
        }
        let w = __qtpl_tag_word(&inner);
        match w {
            "extends" | "endif" | "endfor" | "endwith" | "endblock" | "else" => { pos = te; }
            "block" => {
                let name = inner["block".len()..].trim().split_whitespace().next().unwrap_or("").to_string();
                let (cstart, cend, npos) = __qtpl_find_matching(src, te, "block", "endblock");
                let content = if let Some(ov) = blocks.get(&name) { ov.clone() } else { src[cstart..cend].to_string() };
                out.push_str(&__qtpl_render_src(&content, vars.clone(), blocks, depth));
                pos = npos;
            }
            "include" => {
                let rest = inner["include".len()..].trim();
                let name = __qtpl_unquote(rest);
                let isrc = __qtpl_read(&name);
                out.push_str(&__qtpl_render_with(isrc, &vars, &HashMap::new(), depth + 1));
                pos = te;
            }
            "if" => {
                let cond_src = inner["if".len()..].trim().to_string();
                let (else_span, end_start, npos) = __qtpl_find_if(src, te);
                let cond = __qtpl_eval(&cond_src, &vars);
                if __qval_truthy(&cond) {
                    let end = match else_span { Some((es, _)) => es, None => end_start };
                    out.push_str(&__qtpl_render_src(&src[te..end], vars.clone(), blocks, depth));
                } else if let Some((_, et)) = else_span {
                    out.push_str(&__qtpl_render_src(&src[et..end_start], vars.clone(), blocks, depth));
                }
                pos = npos;
            }
            "for" => {
                let rest = inner["for".len()..].trim();
                let mut it = rest.splitn(2, " in ");
                let var = it.next().unwrap_or("").trim().to_string();
                let expr = it.next().unwrap_or("").trim().to_string();
                let (cstart, cend, npos) = __qtpl_find_matching(src, te, "for", "endfor");
                let seq = __qtpl_eval(&expr, &vars);
                let items: Vec<QVal> = match seq {
                    QVal::List(xs) | QVal::Tuple(xs) => xs,
                    QVal::Dict(pairs) => pairs.into_iter().map(|(k, _)| QVal::Str(k)).collect(),
                    QVal::Str(s) => s.chars().map(|c| QVal::Str(c.to_string())).collect(),
                    QVal::None => Vec::new(),
                    other => __qraise("TypeError", format!("'{}' object is not iterable", __qval_typename(&other))),
                };
                for item in items {
                    let mut v2 = vars.clone();
                    v2.insert(var.clone(), item);
                    out.push_str(&__qtpl_render_src(&src[cstart..cend], v2, blocks, depth));
                }
                pos = npos;
            }
            "with" => {
                let rest = inner["with".len()..].trim();
                let mut it = rest.splitn(2, '=');
                let var = it.next().unwrap_or("").trim().to_string();
                let expr = it.next().unwrap_or("").trim().to_string();
                let (cstart, cend, npos) = __qtpl_find_matching(src, te, "with", "endwith");
                let val = __qtpl_eval(&expr, &vars);
                let mut v2 = vars.clone();
                v2.insert(var, val);
                out.push_str(&__qtpl_render_src(&src[cstart..cend], v2, blocks, depth));
                pos = npos;
            }
            _ => { pos = te; }
        }
    }
    out.push_str(&src[pos..]);
    out
}
fn __qtpl_render_with(src: String, vars: &HashMap<String, QVal>, parent_blocks: &HashMap<String, String>, depth: usize) -> String {
    if depth > 12 { panic!("TemplateError: extends/include nesting is too deep"); }
    let (extends, blocks) = __qtpl_parse_blocks(&src);
    let mut merged: HashMap<String, String> = blocks;
    for (k, v) in parent_blocks { merged.insert(k.clone(), v.clone()); }
    if let Some(ext) = extends {
        let parent_src = __qtpl_read(&ext);
        return __qtpl_render_with(parent_src, vars, &merged, depth + 1);
    }
    __qtpl_render_src(&src, vars.clone(), &merged, depth)
}
fn __qflask_vars_map(vars: &Vec<(String, QVal)>) -> HashMap<String, QVal> {
    let mut m: HashMap<String, QVal> = HashMap::new();
    for (k, v) in vars { m.insert(k.clone(), v.clone()); }
    m
}
fn __qflask_render_str(tpl: &str, vars: &Vec<(String, QVal)>) -> String {
    let map = __qflask_vars_map(vars);
    __qtpl_render_with(tpl.to_string(), &map, &HashMap::new(), 0)
}
fn __qflask_render_file(name: &str, vars: &Vec<(String, QVal)>) -> String {
    let map = __qflask_vars_map(vars);
    let src = __qtpl_read(name);
    __qtpl_render_with(src, &map, &HashMap::new(), 0)
}
fn __qflask_url_for(endpoint: &str, values: &Vec<(String, String)>) -> String {
    if endpoint == "static" {
        for (k, v) in values {
            if k == "filename" { return format!("/static/{}", v); }
        }
        return "/static".to_string();
    }
    let rule = __QFL_ROUTES.with(|r| r.borrow().iter().find(|(e, _)| e == endpoint).map(|(_, p)| p.clone()));
    let rule = match rule {
        Some(p) => p,
        None => panic!("BuildError: could not build url for endpoint '{}'", endpoint),
    };
    let mut out = String::new();
    let mut used: Vec<String> = Vec::new();
    let chars: Vec<char> = rule.chars().collect();
    let mut i = 0usize;
    let mut extra_parts: Vec<String> = Vec::new();
    while i < chars.len() {
        if chars[i] == '<' {
            if let Some(close) = chars[i..].iter().position(|c| *c == '>') {
                let inner: String = chars[i + 1..i + close].iter().collect();
                let pname = match inner.find(':') { Some(p) => inner[p + 1..].to_string(), None => inner.clone() };
                if let Some((_, v)) = values.iter().find(|(k, _)| k == &pname) {
                    out.push_str(v);
                    used.push(pname);
                }
                i += close + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    let mut rest: Vec<(String, String)> = values.iter().filter(|(k, _)| !used.contains(k)).cloned().collect();
    rest.sort();
    for (k, v) in rest {
        extra_parts.push(format!("{}={}", k, v));
    }
    if !extra_parts.is_empty() {
        out.push('?');
        out.push_str(&extra_parts.join("&"));
    }
    out
}
"##;

pub(crate) const R_BS4: &str = r##"
#[derive(Clone)]
enum QBsNode {
    Tag(QBsTag),
    Text(String),
}

#[derive(Clone)]
struct QBsTag {
    name: String,
    attrs: Vec<(String, String)>,
    nodes: Vec<QBsNode>,
    text: String,
    string: String,
}

impl QBsTag {
    fn new_empty() -> QBsTag {
        QBsTag { name: String::new(), attrs: Vec::new(), nodes: Vec::new(), text: String::new(), string: String::new() }
    }
}

impl QTruth for QBsTag {
    fn qtruthy(&self) -> bool { !self.name.is_empty() || !self.nodes.is_empty() }
}

impl QIsNone for QBsTag {
    fn qis_none(&self) -> bool { false }
}

impl QRepr for QBsTag {
    fn qrepr(&self) -> String { __qbs_outer_html(self) }
}

fn __qbs_entity(ent: &str) -> Option<String> {
    match ent {
        "amp" => Some("&".to_string()),
        "lt" => Some("<".to_string()),
        "gt" => Some(">".to_string()),
        "quot" => Some("\"".to_string()),
        "apos" | "#39" => Some("'".to_string()),
        "nbsp" => Some("\u{a0}".to_string()),
        "copy" => Some("\u{a9}".to_string()),
        "reg" => Some("\u{ae}".to_string()),
        "trade" => Some("\u{2122}".to_string()),
        "mdash" => Some("\u{2014}".to_string()),
        "ndash" => Some("\u{2013}".to_string()),
        "hellip" => Some("\u{2026}".to_string()),
        "laquo" => Some("\u{ab}".to_string()),
        "raquo" => Some("\u{bb}".to_string()),
        "lsquo" => Some("\u{2018}".to_string()),
        "rsquo" => Some("\u{2019}".to_string()),
        "ldquo" => Some("\u{201c}".to_string()),
        "rdquo" => Some("\u{201d}".to_string()),
        "middot" => Some("\u{b7}".to_string()),
        "bull" => Some("\u{2022}".to_string()),
        "euro" => Some("\u{20ac}".to_string()),
        "pound" => Some("\u{a3}".to_string()),
        "yen" => Some("\u{a5}".to_string()),
        "cent" => Some("\u{a2}".to_string()),
        "deg" => Some("\u{b0}".to_string()),
        "times" => Some("\u{d7}".to_string()),
        "divide" => Some("\u{f7}".to_string()),
        _ => {
            if let Some(hex) = ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X")) {
                if let Ok(cp) = u32::from_str_radix(hex, 16) {
                    if let Some(c) = char::from_u32(cp) { return Some(c.to_string()); }
                }
            } else if let Some(dec) = ent.strip_prefix('#') {
                if let Ok(cp) = dec.parse::<u32>() {
                    if let Some(c) = char::from_u32(cp) { return Some(c.to_string()); }
                }
            }
            None
        }
    }
}

fn __qbs_decode_entities(s: &str) -> String {
    if !s.contains('&') { return s.to_string(); }
    let b = s.as_bytes();
    let mut out = String::new();
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'&' {
            let mut j = i + 1;
            while j < b.len() && j - i <= 12 && b[j] != b';' && b[j] != b'&' && b[j] != b' ' {
                j += 1;
            }
            if j < b.len() && b[j] == b';' {
                let ent = &s[i + 1..j];
                if let Some(dec) = __qbs_entity(ent) {
                    out.push_str(&dec);
                    i = j + 1;
                    continue;
                }
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn __qbs_is_void(name: &str) -> bool {
    matches!(name, "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "param" | "source" | "track" | "wbr")
}

fn __qbs_attr(t: &QBsTag, key: &str) -> Option<String> {
    let lk = key.to_ascii_lowercase();
    for (k, v) in &t.attrs {
        if k.as_str() == lk.as_str() { return Some(v.clone()); }
    }
    None
}

fn __qbs_get(t: &QBsTag, key: &str) -> String {
    __qbs_attr(t, key).unwrap_or_default()
}

fn __qbs_has_attr(t: &QBsTag, key: &str) -> bool {
    __qbs_attr(t, key).is_some()
}

fn __qbs_attrs_map(t: &QBsTag) -> HashMap<String, String> {
    let mut m: HashMap<String, String> = HashMap::new();
    for (k, v) in &t.attrs {
        m.insert(k.clone(), v.clone());
    }
    m
}

fn __qbs_finalize(t: &mut QBsTag) {
    for node in t.nodes.iter_mut() {
        if let QBsNode::Tag(c) = node {
            __qbs_finalize(c);
        }
    }
    let mut out = String::new();
    for node in t.nodes.iter() {
        match node {
            QBsNode::Text(s) => out.push_str(s),
            QBsNode::Tag(c) => out.push_str(&c.text),
        }
    }
    t.text = out;
    let mut elems = 0usize;
    let mut child_idx: Option<usize> = None;
    let mut non_ws_text = false;
    let mut one_text: Option<String> = None;
    let mut text_count = 0usize;
    for (i, node) in t.nodes.iter().enumerate() {
        match node {
            QBsNode::Text(s) => {
                if !s.is_empty() {
                    text_count += 1;
                    if one_text.is_none() { one_text = Some(s.clone()); }
                }
                if !s.trim().is_empty() { non_ws_text = true; }
            }
            QBsNode::Tag(_) => {
                elems += 1;
                if child_idx.is_none() { child_idx = Some(i); }
            }
        }
    }
    if elems == 1 && !non_ws_text {
        if let Some(i) = child_idx {
            let mut s = String::new();
            if let QBsNode::Tag(c) = &t.nodes[i] { s = c.string.clone(); }
            t.string = s;
            return;
        }
    }
    if elems == 0 && text_count == 1 {
        t.string = one_text.unwrap_or_default();
    } else {
        t.string = String::new();
    }
}

fn __qbs_push_node(stack: &mut Vec<QBsTag>, node: QBsNode) {
    if let QBsNode::Text(s) = &node {
        if let Some(top) = stack.last_mut() {
            if let Some(QBsNode::Text(prev)) = top.nodes.last_mut() {
                prev.push_str(s);
                return;
            }
        }
    }
    if let Some(top) = stack.last_mut() {
        top.nodes.push(node);
    }
}

fn __qbs_find_close(s: &str, from: usize, name: &str) -> Option<usize> {
    let b = s.as_bytes();
    let nb = name.as_bytes();
    let mut i = from;
    while i + 2 + nb.len() <= b.len() {
        if b[i] == b'<' && b[i + 1] == b'/' {
            let mut ok = true;
            let mut k = 0usize;
            while k < nb.len() {
                if b[i + 2 + k].to_ascii_lowercase() != nb[k] { ok = false; break; }
                k += 1;
            }
            if ok {
                let after = i + 2 + nb.len();
                if after >= b.len() || b[after] == b'>' || b[after] == b' ' || b[after] == b'\t' || b[after] == b'\r' || b[after] == b'\n' || b[after] == b'/' {
                    return Some(i);
                }
            }
        }
        i += 1;
    }
    None
}

fn __qbs_parse(html: &str, _parser: &str) -> QBsTag {
    let b = html.as_bytes();
    let n = b.len();
    let mut stack: Vec<QBsTag> = Vec::new();
    stack.push(QBsTag { name: "[document]".to_string(), attrs: Vec::new(), nodes: Vec::new(), text: String::new(), string: String::new() });
    let mut i = 0usize;
    while i < n {
        if b[i] == b'<' {
            if html[i..].starts_with("<!--") {
                match html[i + 4..].find("-->") {
                    Some(rel) => { i = i + 4 + rel + 3; }
                    None => { i = n; }
                }
                continue;
            }
            if html[i..].starts_with("<!") || html[i..].starts_with("<?") {
                match html[i + 2..].find('>') {
                    Some(rel) => { i = i + 2 + rel + 1; }
                    None => { i = n; }
                }
                continue;
            }
            if i + 1 < n && b[i + 1] == b'/' {
                let start = i + 2;
                let mut j = start;
                while j < n && b[j] != b'>' { j += 1; }
                let name = html[start..j].trim().to_ascii_lowercase();
                let mut k: Option<usize> = None;
                let mut idx = stack.len();
                while idx > 1 {
                    idx -= 1;
                    if stack[idx].name == name { k = Some(idx); break; }
                }
                if let Some(kk) = k {
                    while stack.len() > kk {
                        let mut t = stack.pop().unwrap();
                        __qbs_finalize(&mut t);
                        __qbs_push_node(&mut stack, QBsNode::Tag(t));
                    }
                }
                i = if j < n { j + 1 } else { n };
                continue;
            }
            let name_start = i + 1;
            let mut j = name_start;
            while j < n {
                let c = b[j];
                if c == b' ' || c == b'\t' || c == b'\r' || c == b'\n' || c == b'>' || c == b'/' { break; }
                j += 1;
            }
            let name = html[name_start..j].to_ascii_lowercase();
            if name.is_empty() {
                __qbs_push_node(&mut stack, QBsNode::Text("<".to_string()));
                i += 1;
                continue;
            }
            let mut attrs: Vec<(String, String)> = Vec::new();
            let mut selfclose = false;
            while j < n {
                while j < n && (b[j] == b' ' || b[j] == b'\t' || b[j] == b'\r' || b[j] == b'\n') { j += 1; }
                if j < n && b[j] == b'>' { j += 1; break; }
                if j + 1 < n && b[j] == b'/' && b[j + 1] == b'>' { selfclose = true; j += 2; break; }
                let astart = j;
                while j < n {
                    let c = b[j];
                    if c == b' ' || c == b'\t' || c == b'\r' || c == b'\n' || c == b'=' || c == b'>' || c == b'/' { break; }
                    j += 1;
                }
                if j == astart {
                    if j < n { j += 1; }
                    continue;
                }
                let aname = html[astart..j].to_ascii_lowercase();
                while j < n && (b[j] == b' ' || b[j] == b'\t' || b[j] == b'\r' || b[j] == b'\n') { j += 1; }
                let mut aval = String::new();
                if j < n && b[j] == b'=' {
                    j += 1;
                    while j < n && (b[j] == b' ' || b[j] == b'\t' || b[j] == b'\r' || b[j] == b'\n') { j += 1; }
                    if j < n && (b[j] == b'"' || b[j] == b'\'') {
                        let q = b[j];
                        j += 1;
                        let vstart = j;
                        while j < n && b[j] != q { j += 1; }
                        aval = __qbs_decode_entities(&html[vstart..j]);
                        if j < n { j += 1; }
                    } else {
                        let vstart = j;
                        while j < n {
                            let c = b[j];
                            if c == b' ' || c == b'\t' || c == b'\r' || c == b'\n' || c == b'>' { break; }
                            j += 1;
                        }
                        aval = __qbs_decode_entities(&html[vstart..j]);
                    }
                }
                if !aname.is_empty() { attrs.push((aname, aval)); }
            }
            if (name == "script" || name == "style") && !selfclose {
                let close = __qbs_find_close(html, j, &name);
                let raw = match close {
                    Some(c) => {
                        let s = html[j..c].to_string();
                        match html[c..].find('>') { Some(rel) => { j = c + rel + 1; } None => { j = n; } }
                        s
                    }
                    None => {
                        let s = html[j..n].to_string();
                        j = n;
                        s
                    }
                };
                let mut t = QBsTag { name: name.clone(), attrs, nodes: Vec::new(), text: String::new(), string: String::new() };
                if !raw.is_empty() { t.nodes.push(QBsNode::Text(raw)); }
                __qbs_finalize(&mut t);
                __qbs_push_node(&mut stack, QBsNode::Tag(t));
            } else if __qbs_is_void(&name) || selfclose {
                let mut t = QBsTag { name: name.clone(), attrs, nodes: Vec::new(), text: String::new(), string: String::new() };
                __qbs_finalize(&mut t);
                __qbs_push_node(&mut stack, QBsNode::Tag(t));
            } else {
                stack.push(QBsTag { name: name.clone(), attrs, nodes: Vec::new(), text: String::new(), string: String::new() });
            }
            i = if j < n { j } else { n };
            continue;
        }
        let mut j = i + 1;
        while j < n && b[j] != b'<' { j += 1; }
        let txt = __qbs_decode_entities(&html[i..j]);
        if !txt.is_empty() {
            __qbs_push_node(&mut stack, QBsNode::Text(txt));
        }
        i = j;
    }
    while stack.len() > 1 {
        let mut t = stack.pop().unwrap();
        __qbs_finalize(&mut t);
        __qbs_push_node(&mut stack, QBsNode::Tag(t));
    }
    let mut root = stack.pop().unwrap();
    __qbs_finalize(&mut root);
    root
}

fn __qbs_match_tag(t: &QBsTag, name: &str, filters: &[(String, Option<String>)]) -> bool {
    if name != "*" && t.name != name { return false; }
    for (k, v) in filters {
        let av = match __qbs_attr(t, k) {
            Some(x) => x,
            None => return false,
        };
        if let Some(want) = v {
            if k == "class" {
                let toks: Vec<&str> = av.split_whitespace().collect();
                let wants: Vec<&str> = want.split_whitespace().collect();
                if !wants.is_empty() && !wants.iter().all(|w| toks.iter().any(|x| x == w)) {
                    return false;
                }
            } else if &av != want {
                return false;
            }
        }
    }
    true
}

fn __qbs_collect_all(t: &QBsTag, name: &str, filters: &[(String, Option<String>)], out: &mut Vec<QBsTag>) {
    for node in &t.nodes {
        if let QBsNode::Tag(c) = node {
            if __qbs_match_tag(c, name, filters) { out.push(c.clone()); }
            __qbs_collect_all(c, name, filters, out);
        }
    }
}

fn __qbs_find_all(root: &QBsTag, name: &str, filters: &[(String, Option<String>)]) -> Vec<QBsTag> {
    let mut out: Vec<QBsTag> = Vec::new();
    __qbs_collect_all(root, name, filters, &mut out);
    out
}

fn __qbs_find_one(root: &QBsTag, name: &str, filters: &[(String, Option<String>)]) -> QBsTag {
    let mut out: Vec<QBsTag> = Vec::new();
    __qbs_collect_all(root, name, filters, &mut out);
    out.into_iter().next().unwrap_or_else(QBsTag::new_empty)
}

fn __qbs_get_text_rec(t: &QBsTag, sep: &str, strip: bool, out: &mut String, first: &mut bool) {
    for node in &t.nodes {
        match node {
            QBsNode::Text(s) => {
                let piece = if strip { s.trim().to_string() } else { s.clone() };
                if piece.is_empty() { continue; }
                if !sep.is_empty() && !*first { out.push_str(sep); }
                out.push_str(&piece);
                *first = false;
            }
            QBsNode::Tag(c) => __qbs_get_text_rec(c, sep, strip, out, first),
        }
    }
}

fn __qbs_get_text(t: &QBsTag, sep: &str, strip: bool) -> String {
    let mut out = String::new();
    let mut first = true;
    __qbs_get_text_rec(t, sep, strip, &mut out, &mut first);
    out
}

struct QBsSimple {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
}

fn __qbs_parse_simple(s: &str) -> QBsSimple {
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    let mut tag = String::new();
    while i < chars.len() && chars[i] != '.' && chars[i] != '#' {
        tag.push(chars[i].to_ascii_lowercase());
        i += 1;
    }
    let mut id: Option<String> = None;
    let mut classes: Vec<String> = Vec::new();
    while i < chars.len() {
        let kind = chars[i];
        i += 1;
        let mut name = String::new();
        while i < chars.len() && chars[i] != '.' && chars[i] != '#' {
            name.push(chars[i]);
            i += 1;
        }
        if kind == '.' {
            classes.push(name);
        } else if kind == '#' {
            id = Some(name);
        }
    }
    QBsSimple {
        tag: if tag.is_empty() || tag == "*" { None } else { Some(tag) },
        id,
        classes,
    }
}

fn __qbs_simple_matches(t: &QBsTag, s: &QBsSimple) -> bool {
    if let Some(tag) = &s.tag {
        if &t.name != tag { return false; }
    }
    if let Some(id) = &s.id {
        match __qbs_attr(t, "id") {
            Some(v) if &v == id => {}
            _ => return false,
        }
    }
    if !s.classes.is_empty() {
        let cls = __qbs_attr(t, "class").unwrap_or_default();
        let toks: Vec<&str> = cls.split_whitespace().collect();
        for c in &s.classes {
            if !toks.iter().any(|x| *x == c.as_str()) { return false; }
        }
    }
    true
}

fn __qbs_selector_matches(path: &[&QBsTag], sel: &[QBsSimple], idx: usize) -> bool {
    if path.is_empty() { return false; }
    let last = path[path.len() - 1];
    if !__qbs_simple_matches(last, &sel[idx]) { return false; }
    if idx == 0 { return true; }
    let mut k = path.len() - 1;
    while k > 0 {
        k -= 1;
        if __qbs_selector_matches(&path[..=k], sel, idx - 1) { return true; }
    }
    false
}

fn __qbs_select_dfs<'a>(t: &'a QBsTag, sel: &[QBsSimple], path: &mut Vec<&'a QBsTag>, out: &mut Vec<QBsTag>) {
    for node in &t.nodes {
        if let QBsNode::Tag(c) = node {
            path.push(c);
            if __qbs_selector_matches(&path[..], sel, sel.len() - 1) {
                out.push(c.clone());
            }
            __qbs_select_dfs(c, sel, path, out);
            path.pop();
        }
    }
}

fn __qbs_select(root: &QBsTag, css: &str) -> Vec<QBsTag> {
    let mut out: Vec<QBsTag> = Vec::new();
    let cleaned = css.replace('>', " ");
    let parts: Vec<&str> = cleaned.split_whitespace().collect();
    if parts.is_empty() { return out; }
    let sel: Vec<QBsSimple> = parts.iter().map(|p| __qbs_parse_simple(*p)).collect();
    let mut path: Vec<&QBsTag> = Vec::new();
    __qbs_select_dfs(root, &sel, &mut path, &mut out);
    out
}

fn __qbs_select_one(root: &QBsTag, css: &str) -> QBsTag {
    __qbs_select(root, css).into_iter().next().unwrap_or_else(QBsTag::new_empty)
}

fn __qbs_escape_text(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn __qbs_outer_html(t: &QBsTag) -> String {
    if t.name.is_empty() { return t.text.clone(); }
    let mut out = String::new();
    out.push('<');
    out.push_str(&t.name);
    for (k, v) in &t.attrs {
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        out.push_str(&v.replace('&', "&amp;").replace('"', "&quot;"));
        out.push('"');
    }
    out.push('>');
    for node in &t.nodes {
        match node {
            QBsNode::Text(s) => out.push_str(&__qbs_escape_text(s)),
            QBsNode::Tag(c) => out.push_str(&__qbs_outer_html(c)),
        }
    }
    out.push_str("</");
    out.push_str(&t.name);
    out.push('>');
    out
}
"##;
