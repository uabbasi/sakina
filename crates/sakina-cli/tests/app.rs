use serde_json::Value;
use std::{
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

fn cli() -> Command {
    let mut cli = Command::new(env!("CARGO_BIN_EXE_sakina"));
    cli.env_remove("SAKINA_VAULT").arg("--json");
    cli
}

fn ok(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["version"], 1);
    assert!(value["command"].is_string());
    assert!(value["revision"].is_string());
    value
}

fn error(out: Output) {
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let value: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert!(value["error"].is_string());
}

fn run(root: &Path, words: &[&str]) -> Output {
    cli()
        .arg("--workspace")
        .arg(root)
        .args(words)
        .output()
        .unwrap()
}

#[test]
fn example_has_all_app_views_and_retains_markdown_notes_command() {
    for cmd in [
        &["settings"][..],
        &["plugins"],
        &["today"],
        &["tasks"],
        &["app-notes"],
        &["ask", "school"],
        &["daybook"],
        &["finance"],
        &["sources"],
        &["knowledge"],
    ] {
        let response = ok(cli().args(["--example"]).args(cmd).output().unwrap());
        assert!(!response["data"].is_null(), "{cmd:?}");
    }
    let out = cli().args(["--example", "notes"]).output().unwrap();
    let notes: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(notes["notes"].is_array());
}

#[test]
fn example_accepts_the_money_commands_without_a_workspace_flag() {
    for cmd in [&["budget", "40"][..], &["expense", "Travel", "4.50"]] {
        ok(cli().args(["--example"]).args(cmd).output().unwrap());
    }
}

#[test]
fn usage_errors_never_select_a_workspace_or_start_a_server() {
    for words in [
        &["tasks"][..],
        &["--vault", "unused", "tasks"],
        &["--workspace", "unused", "--example", "tasks"],
        &["--example", "tasks", "--port", "1"],
        &["--example", "tasks", "--allow", "tasks"],
        &["--example", "tasks", "add", "one\ntwo"],
        &["--example", "settings", "--discard-short"],
        &["--example", "tasks", "--revision", "abc"],
        &["--example", "tasks", "add", "test", "--confirm", "x"],
        &["--example", "serve", "--port", "65536"],
        &["--example", "serve", "--host", "0.0.0.0"],
        &["--example", "serve", "--revision", "old"],
        &["--example", "daybook", "weight", "NaN"],
        &["--example", "daybook", "start", "inf"],
        &["--example", "plugins", "enable"],
        &["--example", "today", "other"],
        &["--example", "people", "--port", "7"],
    ] {
        let out = cli().args(words).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{words:?}");
        error(out);
    }
}

#[test]
fn task_changes_survive_reopening_and_reject_stale_revisions() {
    let root = TempDir::new().unwrap();
    let run = |words: &[&str]| run(root.path(), words);
    let first = ok(run(&["tasks"]));
    let stale = first["revision"].as_str().unwrap();
    let saved = ok(run(&[
        "tasks",
        "add",
        "Check telescope",
        "--revision",
        stale,
    ]));
    let task = saved["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["title"] == "Check telescope")
        .unwrap();
    let id = task["id"].as_str().unwrap();
    assert_eq!(task["done"], false);
    error(run(&["tasks", "done", id, "--revision", stale]));
    error(run(&["--read-only", "tasks", "done", id]));
    assert_eq!(ok(run(&["tasks"]))["data"], saved["data"]);
    ok(run(&["tasks", "done", id]));
    assert!(
        ok(run(&["tasks"]))["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == id && t["done"] == true)
    );
    assert_eq!(ok(run(&["tasks", "reopen", id]))["data"], saved["data"]);
}

#[test]
fn settings_and_notes_are_local_and_never_autoattach_a_vault() {
    let root = TempDir::new().unwrap();
    let vault = TempDir::new().unwrap();
    std::fs::write(vault.path().join("Me.md"), "# Private Sample").unwrap();
    let settings = ok(cli()
        .env("SAKINA_VAULT", vault.path())
        .arg("--workspace")
        .arg(root.path())
        .arg("settings")
        .output()
        .unwrap());
    assert_eq!(settings["data"]["graph"], false);
    let run = |words: &[&str]| run(root.path(), words);
    let saved = ok(run(&[
        "notes",
        "create",
        "Day one",
        "A telescope\nA star chart",
    ]));
    assert!(
        saved["data"][0]["body"]
            .as_str()
            .unwrap()
            .contains("A telescope\nA star chart")
    );
    assert_eq!(ok(run(&["notes"]))["data"], saved["data"]);
    assert!(
        ok(run(&["ask", "telescope"]))["data"]
            .to_string()
            .contains("telescope")
    );
    ok(run(&["plugins", "disable", "finance"]));
    error(run(&["finance"]));
    error(run(&["--read-only", "plugins", "enable", "finance"]));
    ok(run(&["plugins", "enable", "finance"]));
    ok(run(&["finance"]));
}

#[test]
fn daybook_changes_require_confirmation_before_discarding_a_short_fast() {
    let root = TempDir::new().unwrap();
    let day = |words: &[&str]| {
        let mut command = vec!["daybook"];
        command.extend(words);
        run(root.path(), &command)
    };
    let before = ok(day(&[]));
    let mood = before["data"]["moods"][0].as_str().unwrap();
    let activity = before["data"]["activities"][0].as_str().unwrap();
    ok(day(&["entry", mood, "Clear skies", activity]));
    ok(day(&["goal", activity, "weekly", "2", "Watch stars"]));
    ok(day(&["weight", "70.25"]));
    ok(day(&["start", "12.5"]));
    let stopped = day(&["stop"]);
    assert!(String::from_utf8_lossy(&stopped.stderr).contains("--discard-short"));
    error(stopped);
    let active = ok(day(&[]));
    assert_eq!(active["data"]["entries"][0]["note"], "Clear skies");
    assert_eq!(active["data"]["goals"][0]["title"], "Watch stars");
    assert_eq!(active["data"]["weights"][0]["kg"], 70.25);
    assert_eq!(active["data"]["fasts"][0]["target_hours"], 12.5);
    let stopped = ok(day(&["stop", "--discard-short"]));
    assert_eq!(stopped["data"]["fasts"], serde_json::json!([]));
}

#[test]
fn explicit_workspace_graph_keeps_preview_and_confirmation_separate() {
    let root = TempDir::new().unwrap();
    let vault = TempDir::new().unwrap();
    let knowledge = |words: &[&str]| {
        cli()
            .arg("--workspace")
            .arg(root.path())
            .arg("--vault")
            .arg(vault.path())
            .arg("knowledge")
            .args(words)
            .output()
            .unwrap()
    };
    let preview = ok(knowledge(&["init", "--sample"]));
    let digest = preview["data"]["digest"].as_str().unwrap();
    assert!(!preview["data"]["summary"].as_str().unwrap().is_empty());
    error(knowledge(&["init", "--sample", "--confirm", "incorrect"]));
    assert_eq!(std::fs::read_dir(vault.path()).unwrap().count(), 0);
    let saved = ok(knowledge(&["init", "--sample", "--confirm", digest]));
    let id = saved["data"]["notes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["name"] == "Sam Rivera")
        .unwrap()["id"]
        .as_str()
        .unwrap();
    let shown = ok(knowledge(&["show", id]));
    assert_eq!(shown["data"]["note"]["name"], "Sam Rivera");
    error(run(root.path(), &["knowledge"]));
}

#[test]
fn plain_output_shows_workspace_items_and_sanitizes_terminal_text() {
    let root = TempDir::new().unwrap();
    ok(run(root.path(), &["tasks", "add", "Test telescope"]));
    let out = Command::new(env!("CARGO_BIN_EXE_sakina"))
        .arg("--workspace")
        .arg(root.path())
        .arg("tasks")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains("[ ] Test telescope")
    );
    std::fs::write(root.path().join("Notes/Example.md"), "\x1b[2Jhidden").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_sakina"))
        .arg("--workspace")
        .arg(root.path())
        .arg("notes")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(!out.stdout.contains(&27));
    assert!(String::from_utf8(out.stdout).unwrap().contains("hidden"));
    for view in [
        "settings",
        "today",
        "tasks",
        "app-notes",
        "daybook",
        "finance",
        "sources",
        "knowledge",
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_sakina"))
            .args(["--example", view])
            .output()
            .unwrap();
        assert!(out.status.success(), "{view}");
        assert!(!out.stdout.is_empty());
        assert!(!out.stdout.contains(&27));
    }
}
