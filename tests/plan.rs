use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_qantara")
}

fn plan_of(goal: &str) -> qantara::plan::planner::Plan {
    qantara::plan::planner::plan_goal(goal).expect("goal should plan")
}

fn chosen_ids(goal: &str) -> Vec<String> {
    plan_of(goal).chosen.iter().map(|c| c.id.clone()).collect()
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
        "qantara_plan_{}_{}",
        name,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn todo_cli_goal_selects_todo_cli_app_store_readme() {
    let ids = chosen_ids("todo cli app");
    assert_eq!(
        ids,
        vec!["cli_app", "file_store", "todo_cli", "readme"],
        "unexpected capabilities: {:?}",
        ids
    );
    let plan = plan_of("todo cli app");
    assert_eq!(plan.mode, "binary");
    assert_eq!(plan.crate_name, "todo_app");
    let store_pos = plan.order.iter().position(|x| x == "file_store").unwrap();
    let todo_pos = plan.order.iter().position(|x| x == "todo_cli").unwrap();
    assert!(store_pos < todo_pos, "order: {:?}", plan.order);
}

#[test]
fn rest_api_goal_selects_rest_http_auth_store() {
    let ids = chosen_ids("rest api with auth and sqlite-ish storage");
    assert_eq!(
        ids,
        vec!["file_store", "http_server", "auth", "rest_api"],
        "unexpected capabilities: {:?}",
        ids
    );
    let plan = plan_of("rest api with auth and sqlite-ish storage");
    assert_eq!(plan.mode, "binary");
    let http_pos = plan.order.iter().position(|x| x == "http_server").unwrap();
    let api_pos = plan.order.iter().position(|x| x == "rest_api").unwrap();
    assert!(http_pos < api_pos, "order: {:?}", plan.order);
    let api = plan.chosen.iter().find(|c| c.id == "rest_api").unwrap();
    assert!(api.reason.contains("keyword"), "reason: {}", api.reason);
    let http = plan.chosen.iter().find(|c| c.id == "http_server").unwrap();
    assert!(http.reason.contains("required by rest_api"), "reason: {}", http.reason);
}

#[test]
fn calculator_goal_selects_only_calculator() {
    let ids = chosen_ids("calculator");
    assert_eq!(ids, vec!["calculator"]);
    let plan = plan_of("calculator");
    assert_eq!(plan.mode, "binary");
}

#[test]
fn arabic_todo_goal_selects_todo_cli() {
    let ids = chosen_ids("تطبيق قائمة مهام بسيط");
    assert!(ids.iter().any(|x| x == "todo_cli"), "got: {:?}", ids);
    assert!(ids.iter().any(|x| x == "file_store"), "got: {:?}", ids);
    assert!(ids.iter().any(|x| x == "readme"), "got: {:?}", ids);
    let plan = plan_of("تطبيق قائمة مهام بسيط");
    assert_eq!(plan.mode, "binary");
}

#[test]
fn empty_or_unknown_goal_is_refused_with_supported_list() {
    let err = qantara::plan::planner::plan_goal("").unwrap_err();
    assert!(err.contains("supported capabilities"), "got: {}", err);
    for id in [
        "cli_app",
        "file_store",
        "http_server",
        "auth",
        "rest_api",
        "crud",
        "todo_cli",
        "calculator",
        "unit_tests",
        "readme",
    ] {
        assert!(err.contains(id), "missing {} in refusal: {}", id, err);
    }
    let err2 = qantara::plan::planner::plan_goal("quantum blockchain").unwrap_err();
    assert!(err2.contains("supported capabilities"), "got: {}", err2);
    let out = Command::new(bin())
        .args(["plan", "xyzzy frobnicate"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("supported capabilities"), "got: {}", stderr);
}

#[test]
fn conflicting_goals_keep_first_and_record_exclusion() {
    let plan = plan_of("todo calculator");
    let ids: Vec<String> = plan.chosen.iter().map(|c| c.id.clone()).collect();
    assert!(ids.iter().any(|x| x == "todo_cli"), "got: {:?}", ids);
    assert!(!ids.iter().any(|x| x == "calculator"), "got: {:?}", ids);
    let excluded = plan
        .excluded
        .iter()
        .find(|e| e.id == "calculator")
        .unwrap_or_else(|| panic!("calculator should be excluded: {:?}", plan.excluded));
    assert!(
        excluded.reason.contains("conflicts with todo_cli"),
        "reason: {}",
        excluded.reason
    );
    assert!(!plan.conflicts.is_empty());
}

#[test]
fn planning_and_generation_are_deterministic() {
    let goal = "todo cli app with unit tests";
    let p1 = plan_of(goal);
    let p2 = plan_of(goal);
    assert_eq!(p1.to_json(), p2.to_json());
    let files1 = qantara::plan::templates::generate_files(&p1);
    let files2 = qantara::plan::templates::generate_files(&p2);
    assert_eq!(files1.len(), files2.len());
    assert!(!files1.is_empty());
    for (a, b) in files1.iter().zip(files2.iter()) {
        assert_eq!(a.path, b.path);
        assert_eq!(a.content, b.content, "file {} differs", a.path);
    }
    let dir1 = temp_dir("det1");
    let dir2 = temp_dir("det2");
    let w1 = qantara::plan::planner::generate_project(&p1, &dir1).unwrap();
    let w2 = qantara::plan::planner::generate_project(&p2, &dir2).unwrap();
    assert_eq!(w1, w2);
    for rel in &w1 {
        let a = fs::read(dir1.join(rel)).unwrap();
        let b = fs::read(dir2.join(rel)).unwrap();
        assert_eq!(a, b, "written file {} differs", rel);
    }
    let _ = fs::remove_dir_all(&dir1);
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn plan_json_matches_decisions() {
    let out = Command::new(bin())
        .args(["plan", "rest api with auth and sqlite-ish storage", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("\"mode\": \"binary\""), "{}", text);
    for id in ["file_store", "http_server", "auth", "rest_api"] {
        assert!(text.contains(&format!("\"id\": \"{}\"", id)), "missing {} in {}", id, text);
    }
    assert!(text.contains("\"reason\": \"required by rest_api\""), "{}", text);
    assert!(text.contains("\"matched_keywords\""), "{}", text);
    assert!(text.contains("\"excluded\": ["), "{}", text);
    assert!(text.contains("\"conflicts\": []"), "{}", text);
    let dir = temp_dir("planjson");
    let res = Command::new(bin())
        .args(["new", "todo cli app", "--out"])
        .arg(&dir)
        .arg("--no-verify")
        .output()
        .unwrap();
    assert!(
        res.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&res.stderr)
    );
    let plan_json = fs::read_to_string(dir.join("plan.json")).unwrap();
    for id in ["cli_app", "file_store", "todo_cli", "readme"] {
        assert!(plan_json.contains(&format!("\"id\": \"{}\"", id)), "{}", plan_json);
    }
    assert!(plan_json.contains("\"goal\": \"todo cli app\""), "{}", plan_json);
    assert!(plan_json.contains("\"crate_name\": \"todo_app\""), "{}", plan_json);
    let main_rs = fs::read_to_string(dir.join("src/main.rs")).unwrap();
    assert!(main_rs.contains("todo::run"), "{}", main_rs);
    let cargo = fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("edition = \"2021\""), "{}", cargo);
    assert!(!cargo.contains("[dependencies]"), "{}", cargo);
    let _ = fs::remove_dir_all(&dir);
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
fn generated_projects_build_and_tests_pass() {
    let cases = [
        ("todo", "todo cli app with unit tests", "todo_cli"),
        (
            "rest",
            "rest api with auth and sqlite-ish storage with unit tests",
            "rest_api",
        ),
        ("calc", "calculator with unit tests", "calculator"),
        ("http", "http server with storage and unit tests", "http_server"),
        ("crud", "crud repository with unit tests", "crud"),
    ];
    for (name, goal, expected) in cases {
        let dir = temp_dir(name);
        let res = Command::new(bin())
            .args(["new", goal, "--out"])
            .arg(&dir)
            .arg("--no-verify")
            .output()
            .unwrap();
        assert!(
            res.status.success(),
            "qantara new failed for `{}`:\n{}",
            goal,
            String::from_utf8_lossy(&res.stderr)
        );
        let plan_json = fs::read_to_string(dir.join("plan.json")).unwrap();
        assert!(
            plan_json.contains(&format!("\"id\": \"{}\"", expected)),
            "missing {} in plan.json for `{}`",
            expected,
            goal
        );
        assert!(
            plan_json.contains("\"id\": \"unit_tests\""),
            "missing unit_tests for `{}`",
            goal
        );
        assert!(dir.join("tests/generated.rs").is_file());
        assert!(dir.join("src/lib.rs").is_file());
        build_and_test(&dir);
        let _ = fs::remove_dir_all(&dir);
    }
}
