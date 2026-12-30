//! v0.35 parameters: `--set key=value` and inline `key=value` specs in a goal.

#[derive(Clone, Debug)]
pub struct Params {
    pub app_name: String,
    pub primary: String,
    pub accent: String,
    pub background: String,
    pub surface: String,
    pub text: String,
    pub dark: bool,
    pub font_size: u32,
    pub sidebar: bool,
    pub sidebar_items: Vec<String>,
    pub currency: String,
    pub explicit: Vec<String>,
}

pub const VALID_KEYS: &[&str] = &[
    "primary",
    "accent",
    "background",
    "surface",
    "text",
    "theme",
    "sidebar",
    "sidebar_items",
    "font_size",
    "app_name",
    "currency",
];

pub const DEFAULT_PRIMARY: &str = "#2563EB";
pub const DEFAULT_ACCENT: &str = "#F59E0B";
pub const DEFAULT_LIGHT_BG: &str = "#FFFFFF";
pub const DEFAULT_LIGHT_SURFACE: &str = "#F4F6F8";
pub const DEFAULT_LIGHT_TEXT: &str = "#1F2328";
pub const DEFAULT_DARK_BG: &str = "#12141A";
pub const DEFAULT_DARK_SURFACE: &str = "#1B2028";
pub const DEFAULT_DARK_TEXT: &str = "#E8EAED";

pub fn valid_keys_line() -> String {
    VALID_KEYS.join(", ")
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            other => out.push(other),
        }
    }
    out
}

fn parse_color(key: &str, value: &str) -> Result<String, String> {
    let v = value.trim();
    let hex = match v.strip_prefix('#') {
        Some(h) => h,
        None => {
            return Err(format!(
                "error: invalid color for {} '{}': expected #RRGGBB (for example #FF6347)",
                key, value
            ))
        }
    };
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!(
            "error: invalid color for {} '{}': expected #RRGGBB (for example #FF6347)",
            key, value
        ));
    }
    if hex.len() == 3 {
        let mut out = String::from("#");
        for c in hex.chars() {
            out.push(c.to_ascii_uppercase());
            out.push(c.to_ascii_uppercase());
        }
        return Ok(out);
    }
    if hex.len() != 6 {
        return Err(format!(
            "error: invalid color for {} '{}': expected #RRGGBB (for example #FF6347)",
            key, value
        ));
    }
    Ok(format!("#{}", hex.to_ascii_uppercase()))
}

fn parse_theme(value: &str) -> Result<bool, String> {
    let v = value.trim().to_lowercase();
    match v.as_str() {
        "dark" | "ليلي" | "ليلى" | "داكن" | "الوضع الليلي" => Ok(true),
        "light" | "نهاري" | "نهار" | "فاتح" | "الوضع النهاري" => Ok(false),
        _ => Err(format!(
            "error: invalid value for theme '{}': use dark or light",
            value
        )),
    }
}

fn parse_bool(key: &str, value: &str) -> Result<bool, String> {
    let v = value.trim().to_lowercase();
    match v.as_str() {
        "true" | "1" | "yes" | "on" | "نعم" => Ok(true),
        "false" | "0" | "no" | "off" | "لا" => Ok(false),
        _ => Err(format!(
            "error: invalid boolean for {} '{}': use true or false",
            key, value
        )),
    }
}

fn parse_items(value: &str) -> Result<Vec<String>, String> {
    let mut items: Vec<String> = Vec::new();
    for part in value.split(',') {
        let item = part.trim();
        if item.is_empty() {
            continue;
        }
        if item.chars().count() > 24 {
            return Err(format!(
                "error: sidebar item '{}' is too long (max 24 characters)",
                item
            ));
        }
        if !items.iter().any(|x| x == item) {
            items.push(item.to_string());
        }
    }
    if items.is_empty() {
        return Err("error: sidebar_items needs at least one item (for example home,tasks,settings)".to_string());
    }
    if items.len() > 10 {
        return Err("error: sidebar_items accepts at most 10 items".to_string());
    }
    Ok(items)
}

impl Params {
    pub fn defaults() -> Params {
        Params {
            app_name: String::new(),
            primary: DEFAULT_PRIMARY.to_string(),
            accent: DEFAULT_ACCENT.to_string(),
            background: DEFAULT_LIGHT_BG.to_string(),
            surface: DEFAULT_LIGHT_SURFACE.to_string(),
            text: DEFAULT_LIGHT_TEXT.to_string(),
            dark: false,
            font_size: 16,
            sidebar: false,
            sidebar_items: Vec::new(),
            currency: "USD".to_string(),
            explicit: Vec::new(),
        }
    }

    fn mark(&mut self, key: &str) {
        if !self.explicit.iter().any(|k| k == key) {
            self.explicit.push(key.to_string());
        }
    }

    pub fn is_explicit(&self, key: &str) -> bool {
        self.explicit.iter().any(|k| k == key)
    }

    pub fn theme_mode(&self) -> &'static str {
        if self.dark {
            "dark"
        } else {
            "light"
        }
    }

    pub fn set_app_name_default(&mut self, crate_name: &str) {
        if !self.is_explicit("app_name") {
            self.app_name = crate_name.to_string();
        }
    }

    pub fn resolved_pairs(&self) -> Vec<(String, String)> {
        vec![
            ("app_name".to_string(), self.app_name.clone()),
            ("primary".to_string(), self.primary.clone()),
            ("accent".to_string(), self.accent.clone()),
            ("background".to_string(), self.background.clone()),
            ("surface".to_string(), self.surface.clone()),
            ("text".to_string(), self.text.clone()),
            ("theme".to_string(), self.theme_mode().to_string()),
            ("font_size".to_string(), self.font_size.to_string()),
            ("sidebar".to_string(), self.sidebar.to_string()),
            ("sidebar_items".to_string(), self.sidebar_items.join(",")),
            ("currency".to_string(), self.currency.clone()),
        ]
    }

    pub fn to_json(&self) -> String {
        let mut s = String::from("{\n");
        let pairs = self.resolved_pairs();
        for (i, (key, value)) in pairs.iter().enumerate() {
            if i > 0 {
                s.push_str(",\n");
            }
            s.push_str(&format!("      \"{}\": ", key));
            let is_default = !self.is_explicit(key);
            if key == "font_size" {
                s.push_str(&format!(
                    "{{\"value\": {}, \"default\": {}}}",
                    self.font_size, is_default
                ));
            } else if key == "sidebar" {
                s.push_str(&format!(
                    "{{\"value\": {}, \"default\": {}}}",
                    if self.sidebar { "true" } else { "false" },
                    is_default
                ));
            } else if key == "sidebar_items" {
                let mut arr = String::from("[");
                for (idx, item) in self.sidebar_items.iter().enumerate() {
                    if idx > 0 {
                        arr.push_str(", ");
                    }
                    arr.push('"');
                    arr.push_str(&json_escape(item));
                    arr.push('"');
                }
                arr.push(']');
                s.push_str(&format!(
                    "{{\"value\": {}, \"default\": {}}}",
                    arr, is_default
                ));
            } else {
                s.push_str(&format!(
                    "{{\"value\": \"{}\", \"default\": {}}}",
                    json_escape(value),
                    is_default
                ));
            }
        }
        s.push_str("\n    }");
        s
    }
}

pub fn resolve(pairs: &[(String, String)]) -> Result<Params, String> {
    let mut p = Params::defaults();
    for (k, v) in pairs {
        let key = k.trim().to_lowercase();
        let val = v.trim();
        match key.as_str() {
            "primary" => {
                p.primary = parse_color("primary", val)?;
                p.mark("primary");
            }
            "accent" => {
                p.accent = parse_color("accent", val)?;
                p.mark("accent");
            }
            "background" => {
                p.background = parse_color("background", val)?;
                p.mark("background");
            }
            "surface" => {
                p.surface = parse_color("surface", val)?;
                p.mark("surface");
            }
            "text" => {
                p.text = parse_color("text", val)?;
                p.mark("text");
            }
            "theme" => {
                let dark = parse_theme(val)?;
                p.dark = dark;
                if !p.is_explicit("background") {
                    p.background = if dark {
                        DEFAULT_DARK_BG.to_string()
                    } else {
                        DEFAULT_LIGHT_BG.to_string()
                    };
                }
                if !p.is_explicit("surface") {
                    p.surface = if dark {
                        DEFAULT_DARK_SURFACE.to_string()
                    } else {
                        DEFAULT_LIGHT_SURFACE.to_string()
                    };
                }
                if !p.is_explicit("text") {
                    p.text = if dark {
                        DEFAULT_DARK_TEXT.to_string()
                    } else {
                        DEFAULT_LIGHT_TEXT.to_string()
                    };
                }
                p.mark("theme");
            }
            "sidebar" => {
                p.sidebar = parse_bool("sidebar", val)?;
                p.mark("sidebar");
            }
            "sidebar_items" => {
                p.sidebar_items = parse_items(val)?;
                p.sidebar = true;
                p.mark("sidebar_items");
                p.mark("sidebar");
            }
            "font_size" => {
                let n: u32 = val.parse().map_err(|_| {
                    format!(
                        "error: invalid font_size '{}': use a whole number between 8 and 48",
                        val
                    )
                })?;
                if !(8..=48).contains(&n) {
                    return Err(format!(
                        "error: font_size must be between 8 and 48 (got {})",
                        n
                    ));
                }
                p.font_size = n;
                p.mark("font_size");
            }
            "app_name" => {
                if val.is_empty()
                    || val.chars().count() > 60
                    || val.chars().any(|c| c.is_control())
                {
                    return Err(format!(
                        "error: invalid app_name '{}': use 1 to 60 printable characters",
                        val
                    ));
                }
                p.app_name = val.to_string();
                p.mark("app_name");
            }
            "currency" => {
                let up = val.to_ascii_uppercase();
                if up.len() < 2
                    || up.len() > 5
                    || !up.chars().all(|c| c.is_ascii_alphanumeric())
                {
                    return Err(format!(
                        "error: invalid currency '{}': use a code like EGP or USD",
                        val
                    ));
                }
                p.currency = up;
                p.mark("currency");
            }
            other => {
                return Err(format!(
                    "error: unknown parameter '{}'\nvalid keys: {}\n",
                    other,
                    valid_keys_line()
                ));
            }
        }
    }
    if p.sidebar && p.sidebar_items.is_empty() {
        p.sidebar_items = vec!["home".to_string(), "settings".to_string()];
    }
    Ok(p)
}

fn is_param_key_shape(k: &str) -> bool {
    if k.is_empty() {
        return false;
    }
    let mut chars = k.chars();
    let first = match chars.next() {
        Some(c) => c,
        None => return false,
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    k.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Split inline `key=value` (and `--set key=value`) specs out of a goal string.
pub fn split_inline(goal: &str) -> (String, Vec<(String, String)>) {
    let mut kept: Vec<String> = Vec::new();
    let mut pairs: Vec<(String, String)> = Vec::new();
    let tokens: Vec<&str> = goal.split_whitespace().collect();
    let mut i = 0usize;
    while i < tokens.len() {
        let tok = tokens[i];
        if tok == "--set" && i + 1 < tokens.len() {
            if let Some((k, v)) = tokens[i + 1].split_once('=') {
                pairs.push((k.to_string(), v.to_string()));
                i += 2;
                continue;
            }
        }
        if let Some(rest) = tok.strip_prefix("--set=") {
            if let Some((k, v)) = rest.split_once('=') {
                pairs.push((k.to_string(), v.to_string()));
                i += 1;
                continue;
            }
        }
        if let Some((k, v)) = tok.split_once('=') {
            if is_param_key_shape(k) {
                pairs.push((k.to_string(), v.to_string()));
                i += 1;
                continue;
            }
        }
        kept.push(tok.to_string());
        i += 1;
    }
    (kept.join(" "), pairs)
}

/// Keys that change the theme tokens (and therefore auto-select `theme`).
pub fn theme_related_key(key: &str) -> bool {
    matches!(
        key,
        "primary" | "accent" | "background" | "surface" | "text" | "theme" | "font_size"
    )
}
