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

pub(crate) const R_FLASK: &str = r##"
#[derive(Clone)]
struct QFlask { routes: Rc<RefCell<Vec<QFlaskRoute>>> }
#[derive(Clone)]
struct QFlaskRoute { rule: String, methods: Vec<String>, endpoint: String, handler: Rc<dyn Fn() -> String> }
struct QFlaskRequest;
thread_local! {
    static __QFL_ROUTES: RefCell<Vec<(String, String)>> = RefCell::new(Vec::new());
    static __QFL_METHOD: RefCell<String> = RefCell::new(String::new());
    static __QFL_ARGS: RefCell<Vec<(String, String)>> = RefCell::new(Vec::new());
    static __QFL_FORM: RefCell<Vec<(String, String)>> = RefCell::new(Vec::new());
    static __QFL_PATH: RefCell<String> = RefCell::new(String::new());
}
fn __qflask_new() -> QFlask { QFlask { routes: Rc::new(RefCell::new(Vec::new())) } }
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
fn __qflask_flash(_msg: &str) {}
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
fn __qflask_render(tpl: &str, vars: &Vec<(String, String)>) -> String {
    let chars: Vec<char> = tpl.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        if i + 1 < chars.len() && chars[i] == '{' && chars[i + 1] == '{' {
            let mut found: Option<usize> = None;
            let mut k = i + 2;
            while k + 1 < chars.len() {
                if chars[k] == '}' && chars[k + 1] == '}' { found = Some(k); break; }
                if chars[k] == '{' && chars[k + 1] == '{' { break; }
                k += 1;
            }
            if let Some(end) = found {
                let inner: String = chars[i + 2..end].iter().collect();
                let name = inner.trim().to_string();
                if let Some((_, v)) = vars.iter().find(|(k, _)| k == &name) {
                    out.push_str(v);
                }
                i = end + 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}
fn __qflask_render_str(tpl: &str, vars: &Vec<(String, String)>) -> String { __qflask_render(tpl, vars) }
fn __qflask_render_file(name: &str, vars: &Vec<(String, String)>) -> String {
    let mut cands: Vec<String> = vec![name.to_string(), format!("templates/{}", name), format!("app/templates/{}", name)];
    for c in cands.drain(..) {
        if std::path::Path::new(&c).is_file() {
            match std::fs::read_to_string(&c) {
                Ok(t) => return __qflask_render(&t, vars),
                Err(e) => panic!("TemplateNotFound: {}: {}", name, e),
            }
        }
    }
    panic!("TemplateNotFound: {}", name)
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
