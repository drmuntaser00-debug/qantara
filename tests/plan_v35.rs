use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use qantara::plan::params;
use qantara::plan::planner::{generate_project, plan_goal_with_params, Plan};
use qantara::plan::templates::generate_files;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_qantara")
}

fn cargo_cmd() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string())
}

fn cargo_available() -> bool {
    match Command::new(cargo_cmd()).arg("--version").output() {
        Ok(o) => o.status.success(),
        Err(_) => false,
    }
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qantara_plan_v35_{}_{}",
        name,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn file_content<'a>(files: &'a [qantara::plan::templates::GeneratedFile], path: &str) -> &'a str {
    files
        .iter()
        .find(|f| f.path == path)
        .map(|f| f.content.as_str())
        .unwrap_or_else(|| panic!("missing generated file {}", path))
}

fn has_cap(plan: &Plan, id: &str) -> bool {
    plan.chosen.iter().any(|c| c.id == id)
}

fn has_edge(plan: &Plan, component: &str, attaches_to: &str) -> bool {
    plan.composition
        .iter()
        .any(|e| e.component == component && e.attaches_to == attaches_to)
}

#[test]
fn parse_set_params_and_defaults() {
    let p = params::resolve(&pairs(&[
        ("primary", "#FF6347"),
        ("accent", "#1E90FF"),
        ("theme", "dark"),
        ("sidebar", "true"),
        ("sidebar_items", "home,tasks,settings"),
        ("font_size", "14"),
        ("app_name", "متجري"),
        ("currency", "EGP"),
    ]))
    .expect("params should resolve");
    assert_eq!(p.primary, "#FF6347");
    assert_eq!(p.accent, "#1E90FF");
    assert!(p.dark);
    assert_eq!(p.theme_mode(), "dark");
    assert_eq!(p.background, params::DEFAULT_DARK_BG);
    assert_eq!(p.surface, params::DEFAULT_DARK_SURFACE);
    assert_eq!(p.text, params::DEFAULT_DARK_TEXT);
    assert!(p.sidebar);
    assert_eq!(p.sidebar_items, vec!["home", "tasks", "settings"]);
    assert_eq!(p.font_size, 14);
    assert_eq!(p.app_name, "متجري");
    assert_eq!(p.currency, "EGP");
    let defaults = params::resolve(&[]).unwrap();
    assert_eq!(defaults.primary, params::DEFAULT_PRIMARY);
    assert_eq!(defaults.theme_mode(), "light");
    assert_eq!(defaults.font_size, 16);
    assert_eq!(defaults.currency, "USD");
    assert!(!defaults.sidebar);
    let json = defaults.to_json();
    assert!(json.contains("\"default\": true"), "{}", json);
}

#[test]
fn unknown_key_is_refused_with_valid_keys() {
    let err = params::resolve(&pairs(&[("bogus", "1")])).unwrap_err();
    assert!(err.contains("unknown parameter 'bogus'"), "{}", err);
    for key in [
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
    ] {
        assert!(err.contains(key), "missing {} in {}", key, err);
    }
    let out = Command::new(bin())
        .args([
            "plan",
            "todo cli app",
            "--set",
            "bogus=1",
            "--no-verify",
        ])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("valid keys"), "{}", stderr);
    assert!(stderr.contains("sidebar_items"), "{}", stderr);
}

#[test]
fn inline_specs_are_parsed_from_the_goal() {
    let plan = plan_goal_with_params(
        "dashboard primary=#112233 accent=#445566 theme=dark sidebar=true sidebar_items=home,tasks",
        &[],
    )
    .unwrap();
    assert_eq!(plan.params.primary, "#112233");
    assert_eq!(plan.params.accent, "#445566");
    assert!(plan.params.dark);
    assert!(plan.params.sidebar);
    assert_eq!(plan.params.sidebar_items, vec!["home", "tasks"]);
    assert!(has_cap(&plan, "theme"));
    assert!(has_cap(&plan, "web_ui"));
    assert!(has_cap(&plan, "http_server"));
    assert!(has_cap(&plan, "file_store"));
    let http_pos = plan.order.iter().position(|x| x == "http_server").unwrap();
    let web_pos = plan.order.iter().position(|x| x == "web_ui").unwrap();
    assert!(http_pos < web_pos, "order: {:?}", plan.order);
    let theme_pos = plan.order.iter().position(|x| x == "theme").unwrap();
    assert!(theme_pos < web_pos, "theme should come before web_ui: {:?}", plan.order);
    assert!(has_edge(&plan, "theme", "web_ui"));
    assert!(has_edge(&plan, "sidebar", "web_ui"));
    let text = plan.to_json();
    assert!(text.contains("\"params\""), "{}", text);
    assert!(text.contains("#112233"), "{}", text);
    assert!(text.contains("\"composition\""), "{}", text);
}

#[test]
fn arabic_goal_with_inline_specs_and_flags() {
    let flag_pairs = pairs(&[
        ("primary", "#FF6347"),
        ("accent", "#1E90FF"),
        ("sidebar_items", "الرئيسية,المهام,الإعدادات"),
        ("app_name", "متجري"),
    ]);
    let plan = plan_goal_with_params("لوحة تحكم ثيم داكن currency=EGP", &flag_pairs).unwrap();
    assert!(has_cap(&plan, "web_ui"));
    assert!(has_cap(&plan, "theme"));
    assert_eq!(plan.params.sidebar_items.len(), 3);
    assert!(plan.params.sidebar);
    assert_eq!(plan.params.currency, "EGP");
    let files = generate_files(&plan);
    let web = file_content(&files, "src/web.rs");
    assert!(web.contains("#FF6347"), "{}", web);
    assert!(web.contains("#1E90FF"));
    assert!(web.contains("الرئيسية"));
    assert!(web.contains("المهام"));
}

#[test]
fn theme_dark_vs_light_produce_different_theme_rs() {
    let dark = plan_goal_with_params("web ui", &pairs(&[("theme", "dark")])).unwrap();
    let light = plan_goal_with_params("web ui", &pairs(&[("theme", "light")])).unwrap();
    let dark_files = generate_files(&dark);
    let light_files = generate_files(&light);
    let dark_theme = file_content(&dark_files, "src/theme.rs");
    let light_theme = file_content(&light_files, "src/theme.rs");
    assert_ne!(dark_theme, light_theme);
    assert!(dark_theme.contains(params::DEFAULT_DARK_BG), "{}", dark_theme);
    assert!(dark_theme.contains("pub const DARK: bool = true;"));
    assert!(light_theme.contains(params::DEFAULT_LIGHT_BG));
    assert!(light_theme.contains("pub const DARK: bool = false;"));
    assert!(dark_theme.contains("38;2;"));
    assert!(has_cap(&dark, "web_ui"));
    assert!(has_cap(&dark, "theme"));
}

#[test]
fn sidebar_items_and_colors_land_in_generated_web_ui() {
    let plan = plan_goal_with_params(
        "web ui dashboard",
        &pairs(&[
            ("primary", "#FF6347"),
            ("accent", "#1E90FF"),
            ("sidebar", "true"),
            ("sidebar_items", "home,tasks,settings"),
            ("font_size", "14"),
            ("app_name", "shop"),
            ("currency", "EGP"),
        ]),
    )
    .unwrap();
    let files = generate_files(&plan);
    let web = file_content(&files, "src/web.rs");
    assert!(web.contains("#FF6347"), "{}", web);
    assert!(web.contains("#1E90FF"));
    assert!(web.contains("--primary: #FF6347"));
    assert!(web.contains("home"));
    assert!(web.contains("tasks"));
    assert!(web.contains("settings"));
    assert!(web.contains("/page/"));
    assert!(web.contains("/static/app.css"));
    assert!(web.contains("pub const APP_NAME: &str = \"shop\";"));
    assert!(web.contains("pub const SIDEBAR: bool = true;"));
    let theme = file_content(&files, "src/theme.rs");
    assert!(theme.contains("pub const FONT_SIZE: u32 = 14;"));
    assert!(theme.contains("pub const PRIMARY: &str = \"#FF6347\";"));
    assert!(theme.contains("pub const DARK: bool = false;"));
    let main = file_content(&files, "src/main.rs");
    assert!(main.contains("web::handle"), "{}", main);
    assert!(main.contains("theme::banner"), "{}", main);
    let json = plan.to_json();
    assert!(json.contains("\"sidebar_items\": {\"value\": [\"home\", \"tasks\", \"settings\"]"), "{}", json);
    assert!(json.contains("\"currency\": {\"value\": \"EGP\", \"default\": false}"), "{}", json);
}

#[test]
fn composition_rules_sidebar_needs_web_ui() {
    let ok = plan_goal_with_params("cli app", &pairs(&[("sidebar", "true")])).unwrap();
    assert!(has_cap(&ok, "web_ui"));
    assert!(has_cap(&ok, "http_server"));
    assert!(has_cap(&ok, "theme"));
    assert!(has_edge(&ok, "sidebar", "web_ui"));
    let err = plan_goal_with_params("calculator", &pairs(&[("sidebar", "true")])).unwrap_err();
    assert!(err.contains("web_ui"), "{}", err);
    assert!(err.contains("http_server"), "{}", err);
}

#[test]
fn theme_parameters_select_theme_for_cli_apps() {
    let plan = plan_goal_with_params(
        "todo cli app",
        &pairs(&[("primary", "#FF6347"), ("app_name", "مهامي")]),
    )
    .unwrap();
    assert!(has_cap(&plan, "todo_cli"));
    assert!(has_cap(&plan, "cli_app"));
    assert!(has_cap(&plan, "theme"));
    assert!(has_edge(&plan, "theme", "cli_app"));
    let files = generate_files(&plan);
    let main = file_content(&files, "src/main.rs");
    assert!(main.contains("theme::banner"), "{}", main);
    let theme = file_content(&files, "src/theme.rs");
    assert!(theme.contains("#FF6347"));
    assert!(theme.contains("ansi_fg"));
}

#[test]
fn planning_and_generation_with_params_are_deterministic() {
    let spec = &pairs(&[
        ("primary", "#FF6347"),
        ("accent", "#1E90FF"),
        ("theme", "dark"),
        ("sidebar", "true"),
        ("sidebar_items", "home,tasks,settings"),
        ("font_size", "14"),
        ("currency", "EGP"),
    ]);
    let goal = "web ui dashboard";
    let p1 = plan_goal_with_params(goal, spec).unwrap();
    let p2 = plan_goal_with_params(goal, spec).unwrap();
    assert_eq!(p1.to_json(), p2.to_json());
    let f1 = generate_files(&p1);
    let f2 = generate_files(&p2);
    assert_eq!(f1.len(), f2.len());
    for (a, b) in f1.iter().zip(f2.iter()) {
        assert_eq!(a.path, b.path);
        assert_eq!(a.content, b.content, "file {} differs", a.path);
    }
}

#[test]
fn plan_cli_json_contains_params_and_composition() {
    let out: Output = Command::new(bin())
        .args([
            "plan",
            "web ui dashboard",
            "--set",
            "primary=#FF6347",
            "--set",
            "accent=#1E90FF",
            "--set",
            "theme=dark",
            "--set",
            "sidebar=true",
            "--set",
            "sidebar_items=home,tasks,settings",
            "--set",
            "font_size=14",
            "--set",
            "app_name=shop",
            "--set",
            "currency=EGP",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("\"params\""), "{}", text);
    assert!(text.contains("\"composition\""), "{}", text);
    assert!(text.contains("\"primary\": {\"value\": \"#FF6347\", \"default\": false}"), "{}", text);
    assert!(text.contains("\"accent\": {\"value\": \"#1E90FF\", \"default\": false}"), "{}", text);
    assert!(text.contains("\"theme\": {\"value\": \"dark\", \"default\": false}"), "{}", text);
    assert!(text.contains("\"font_size\": {\"value\": 14, \"default\": false}"), "{}", text);
    assert!(text.contains("\"app_name\": {\"value\": \"shop\", \"default\": false}"), "{}", text);
    assert!(text.contains("\"currency\": {\"value\": \"EGP\", \"default\": false}"), "{}", text);
    assert!(text.contains("\"component\": \"theme\", \"attaches_to\": \"web_ui\""), "{}", text);
    assert!(text.contains("\"component\": \"sidebar\", \"attaches_to\": \"web_ui\""), "{}", text);
    assert!(text.contains("\"id\": \"web_ui\""), "{}", text);
    assert!(text.contains("\"id\": \"theme\""), "{}", text);
    let not_set = Command::new(bin())
        .args(["plan", "web ui", "--json"])
        .output()
        .unwrap();
    assert!(not_set.status.success());
    let text2 = String::from_utf8_lossy(&not_set.stdout);
    assert!(text2.contains("\"default\": true"), "{}", text2);
}

fn build_and_test(dir: &Path) {
    if !cargo_available() {
        eprintln!("cargo not available; skipping generated project build");
        return;
    }
    let target = dir.join("target_check");
    let build: Output = Command::new(cargo_cmd())
        .arg("build")
        .arg("--quiet")
        .current_dir(dir)
        .env("CARGO_TARGET_DIR", &target)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "cargo build failed in {}\n{}\n{}",
        dir.display(),
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let test: Output = Command::new(cargo_cmd())
        .arg("test")
        .arg("--quiet")
        .current_dir(dir)
        .env("CARGO_TARGET_DIR", &target)
        .output()
        .unwrap();
    assert!(
        test.status.success(),
        "cargo test failed in {}\n{}\n{}",
        dir.display(),
        String::from_utf8_lossy(&test.stdout),
        String::from_utf8_lossy(&test.stderr)
    );
}

#[test]
fn generated_v35_projects_compile_and_pass_tests() {
    let cases: Vec<(&str, &str, Vec<(&str, &str)>)> = vec![
        (
            "web_dark",
            "web ui dashboard with unit tests",
            vec![
                ("primary", "#FF6347"),
                ("accent", "#1E90FF"),
                ("theme", "dark"),
                ("sidebar", "true"),
                ("sidebar_items", "home,tasks,settings"),
                ("font_size", "14"),
                ("app_name", "shop"),
                ("currency", "EGP"),
            ],
        ),
        (
            "cli_theme",
            "cli app with unit tests",
            vec![("primary", "#FF6347"), ("accent", "#1E90FF")],
        ),
        (
            "todo_theme",
            "todo cli app with unit tests",
            vec![("primary", "#112233")],
        ),
    ];
    for (name, goal, spec) in cases {
        let plan = plan_goal_with_params(goal, &pairs(&spec)).unwrap();
        assert!(has_cap(&plan, "unit_tests"), "goal {} should select unit_tests", goal);
        let dir = temp_dir(name);
        let written = generate_project(&plan, &dir).unwrap();
        assert!(written.iter().any(|p| p == "plan.json"));
        assert!(written.iter().any(|p| p == "src/theme.rs"));
        if has_cap(&plan, "web_ui") {
            assert!(written.iter().any(|p| p == "src/web.rs"));
        }
        build_and_test(&dir);
        let _ = fs::remove_dir_all(&dir);
    }
}
