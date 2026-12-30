//! Knowledge base of building blocks ("capabilities") the planner can compose.
//! Every capability is deterministic, std-only Rust that compiles on its own.

#[derive(Clone, Copy, Debug)]
pub struct Capability {
    /// Stable identifier used in plan.json and on the command line.
    pub id: &'static str,
    /// Short human title.
    pub title: &'static str,
    /// One-line description of what it provides.
    pub summary: &'static str,
    /// Keywords (English and Arabic) that select this capability.
    pub keywords: &'static [&'static str],
    /// Other capability ids this one needs.
    pub requires: &'static [&'static str],
    /// Capability ids this one cannot be combined with.
    pub conflicts: &'static [&'static str],
    /// Rust modules this capability adds (module names, without `.rs`).
    pub modules: &'static [&'static str],
    /// Files this capability generates (relative paths).
    pub files: &'static [&'static str],
    /// True when the capability owns a runnable binary entry point.
    pub binary: bool,
}

pub const CAPABILITIES: &[Capability] = &[
    Capability {
        id: "cli_app",
        title: "CLI app helpers",
        summary: "argument parsing from std::env::args with help and version output",
        keywords: &[
            "cli", "command line", "command-line", "terminal", "console", "args",
            "arguments", "سطر الأوامر", "سطر الاوامر", "أوامر", "اوامر", "طرفية",
            "تيرمينال", "كونسول",
        ],
        requires: &[],
        conflicts: &[],
        modules: &["cli"],
        files: &["src/cli.rs"],
        binary: true,
    },
    Capability {
        id: "file_store",
        title: "File store",
        summary: "key-value store persisted to a tab-separated file",
        keywords: &[
            "storage", "store", "file", "files", "database", "db", "sqlite",
            "sqlite-ish", "key value", "key-value", "kv", "jsonl", "json lines",
            "persist", "persistence", "تخزين", "ملف", "ملفات", "قاعدة بيانات",
            "قاعده بيانات", "حفظ",
        ],
        requires: &[],
        conflicts: &[],
        modules: &["store"],
        files: &["src/store.rs"],
        binary: false,
    },
    Capability {
        id: "http_server",
        title: "HTTP server",
        summary: "minimal std::net TcpListener HTTP server with /health and /items CRUD routes",
        keywords: &[
            "http", "http server", "web server", "server", "listen", "tcp", "port",
            "سيرفر", "خادم", "سيرفر ويب", "منفذ",
        ],
        requires: &["file_store"],
        conflicts: &["todo_cli", "calculator"],
        modules: &["server"],
        files: &["src/server.rs"],
        binary: true,
    },
    Capability {
        id: "auth",
        title: "Auth",
        summary: "salted password hashing, in-memory sessions and bearer tokens",
        keywords: &[
            "auth", "authentication", "login", "log in", "sign in", "signin",
            "password", "token", "session", "sessions", "register", "حساب",
            "مصادقة", "تسجيل الدخول", "تسجيل دخول", "كلمة السر", "كلمه السر",
            "باسورد", "دخول",
        ],
        requires: &[],
        conflicts: &[],
        modules: &["auth"],
        files: &["src/auth.rs"],
        binary: false,
    },
    Capability {
        id: "rest_api",
        title: "REST API",
        summary: "JSON encoder/parser and JSON CRUD endpoints on top of http_server",
        keywords: &[
            "rest", "rest api", "api", "restful", "endpoint", "endpoints",
            "json api", "web api", "واجهة برمجية", "واجهه برمجيه", "ريست",
            "اي بي اي",
        ],
        requires: &["http_server"],
        conflicts: &["todo_cli", "calculator"],
        modules: &["json", "api"],
        files: &["src/json.rs", "src/api.rs"],
        binary: true,
    },
    Capability {
        id: "crud",
        title: "CRUD repository",
        summary: "repository pattern (create/read/update/delete) over file_store",
        keywords: &[
            "crud", "repository", "repo", "data layer", "record", "records", "سجلات",
            "مستودع",
        ],
        requires: &["file_store"],
        conflicts: &[],
        modules: &["repo"],
        files: &["src/repo.rs"],
        binary: true,
    },
    Capability {
        id: "todo_cli",
        title: "Todo CLI",
        summary: "todo list app with add/list/done/remove commands stored in file_store",
        keywords: &[
            "todo", "to-do", "task", "tasks", "todo list", "todo app",
            "قائمة مهام", "قائمة المهام", "قايمة مهام", "مهام", "مهمة", "تودو",
            "تطبيق مهام",
        ],
        requires: &["file_store", "readme"],
        conflicts: &["rest_api", "http_server", "calculator"],
        modules: &["todo"],
        files: &["src/todo.rs"],
        binary: true,
    },
    Capability {
        id: "calculator",
        title: "Calculator",
        summary: "expression parser (+ - * / % ^ parentheses) with a REPL",
        keywords: &[
            "calculator", "calc", "math", "expression", "arithmetic", "repl",
            "حاسبة", "حاسبه", "اله حاسبه", "الة حاسبة", "آلة حاسبة", "احسب",
            "حساب رياضي",
        ],
        requires: &[],
        conflicts: &["rest_api", "http_server", "todo_cli"],
        modules: &["calculator"],
        files: &["src/calculator.rs"],
        binary: true,
    },
    Capability {
        id: "unit_tests",
        title: "Unit tests",
        summary: "tests/ integration tests covering the generated modules",
        keywords: &[
            "test", "tests", "unit test", "unit tests", "testing", "pytest",
            "cargo test", "اختبار", "اختبارات", "فحص", "تجربة",
        ],
        requires: &[],
        conflicts: &[],
        modules: &[],
        files: &["tests/generated.rs"],
        binary: false,
    },
    Capability {
        id: "readme",
        title: "README",
        summary: "README.md describing the generated project",
        keywords: &[
            "readme", "docs", "documentation", "document", "guide", "توثيق", "دليل",
            "اقرأني", "اقراني",
        ],
        requires: &[],
        conflicts: &[],
        modules: &[],
        files: &["README.md"],
        binary: false,
    },
    Capability {
        id: "theme",
        title: "Theme tokens",
        summary: "theme.rs with color tokens (primary, accent, background, surface, text, font size, dark/light), ANSI 24-bit helpers for CLI apps and CSS variables for web pages",
        keywords: &[
            "theme", "themes", "color", "colors", "colours", "palette", "dark",
            "light", "dark mode", "light mode", "styling", "style", "css variables",
            "ثيم", "سمه", "سمة", "الوان", "ألوان", "لون", "داكن", "فاتح", "ليلي",
            "ليلى", "نهاري", "نهار",
        ],
        requires: &[],
        conflicts: &[],
        modules: &["theme"],
        files: &["src/theme.rs"],
        binary: false,
    },
    Capability {
        id: "web_ui",
        title: "Web UI",
        summary: "std-only HTML/CSS pages served by http_server: header, optional sidebar with pages, /page/<name> and /static/app.css using theme CSS variables",
        keywords: &[
            "web ui", "webui", "web page", "web pages", "website", "site", "html",
            "css", "dashboard", "web interface", "ui", "واجهه ويب", "واجهة ويب",
            "موقع", "صفحه", "صفحة", "صفحات", "داشبورد", "لوحه تحكم", "لوحة تحكم",
            "ويب",
        ],
        requires: &["http_server", "theme"],
        conflicts: &[],
        modules: &["web"],
        files: &["src/web.rs"],
        binary: false,
    },
];

pub fn capabilities() -> &'static [Capability] {
    CAPABILITIES
}

pub fn find_capability(id: &str) -> Option<&'static Capability> {
    CAPABILITIES.iter().find(|c| c.id == id)
}

pub fn catalogue_index(id: &str) -> usize {
    CAPABILITIES
        .iter()
        .position(|c| c.id == id)
        .unwrap_or(usize::MAX)
}

/// Lowercase, fold Arabic letter variants and collapse whitespace so keyword
/// matching is tolerant of how the goal is written.
pub fn normalize(text: &str) -> String {
    let mut out = String::new();
    let mut last_space = true;
    for ch in text.chars() {
        if ch == 'ـ' || ('\u{064B}'..='\u{065F}').contains(&ch) {
            continue;
        }
        let c = match ch {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' => 'ي',
            'ة' => 'ه',
            'ؤ' => 'و',
            'ئ' => 'ي',
            c if c.is_whitespace() => ' ',
            c => c.to_lowercase().next().unwrap_or(c),
        };
        if c == ' ' {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(c);
            last_space = false;
        }
    }
    out.trim().to_string()
}

/// Match one keyword against normalized goal text. ASCII keywords match on
/// word boundaries (so "cli" does not match "client"); Arabic keywords match
/// as substrings.
pub fn matches_keyword(normalized_text: &str, keyword: &str) -> bool {
    let kw = normalize(keyword);
    if kw.is_empty() {
        return false;
    }
    if !kw.is_ascii() {
        return normalized_text.contains(&kw);
    }
    let haystack = normalized_text.as_bytes();
    let needle = kw.as_bytes();
    if needle.len() > haystack.len() {
        return false;
    }
    let mut i = 0usize;
    while i + needle.len() <= haystack.len() {
        if &haystack[i..i + needle.len()] == needle {
            let before_ok = i == 0 || !is_word_byte(haystack[i - 1]);
            let after = i + needle.len();
            let after_ok = after == haystack.len() || !is_word_byte(haystack[after]);
            if before_ok && after_ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}
