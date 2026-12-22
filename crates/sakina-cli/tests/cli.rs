use serde_json::Value;
use std::{
    ffi::OsStr,
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

fn cli() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sakina"));
    cmd.env_remove("SAKINA_VAULT");
    cmd
}
fn run(root: &Path, args: &[&str]) -> Output {
    cli()
        .arg("--vault")
        .arg(root)
        .arg("--json")
        .args(args)
        .output()
        .unwrap()
}
fn json(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let v: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(v["version"], 1);
    v
}
fn error(output: Output) {
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let v: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert!(v["error"].is_string());
}
fn apply(root: &Path, args: &[&str]) -> Value {
    let preview = json(run(root, args));
    assert_eq!(preview["applied"], false);
    let mut command = args.to_vec();
    command.extend(["--confirm", preview["digest"].as_str().unwrap()]);
    let saved = json(run(root, &command));
    assert_eq!(saved["applied"], true);
    saved
}
fn sample() -> TempDir {
    let dir = TempDir::new().unwrap();
    apply(dir.path(), &["init", "--sample"]);
    dir
}

#[test]
fn argument_errors_never_fall_back_to_a_live_vault() {
    for args in [
        &["people"][..],
        &["--example", "--vault", "unused", "people"],
        &["--example", "link", "Me", "Friend of", "Nora Lee"],
        &["--example", "check", "--confirm", "abc"],
        &["--example", "person"],
        &["--example", "person", "one", "two"],
        &["--vault", "unused", "init", "--sample", "--name", "Owner"],
        &["--vault", "unused", "review", "missing", "edit"],
    ] {
        error(cli().arg("--json").args(args).output().unwrap());
    }
    let out = cli().arg("--help").output().unwrap();
    assert!(out.status.success());
    let help = String::from_utf8(out.stdout).unwrap();
    for token in [
        "--vault",
        "SAKINA_VAULT",
        "--confirm",
        "review",
        "Sam Rivera",
    ] {
        assert!(help.contains(token))
    }
}

#[test]
fn example_is_read_only_and_keeps_suggestions_out_of_profiles() {
    let example = |args: &[&str]| {
        json(
            cli()
                .env("SAKINA_VAULT", OsStr::new("unused"))
                .args(["--example", "--json"])
                .args(args)
                .output()
                .unwrap(),
        )
    };
    let people = example(&["people"]);
    let sam = people["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["name"] == "Sam Rivera")
        .unwrap();
    let profile = example(&["person", sam["id"].as_str().unwrap()]);
    assert_eq!(profile, example(&["person", "Sam Rivera"]));
    assert!(profile.to_string().contains("Harbor School"));
    assert!(profile.to_string().contains("Child of"));
    assert!(!profile.to_string().contains("Teaches"));
    assert!(!profile.to_string().contains("teacher"));
    let school = example(&["show", "Harbor School"]);
    assert_eq!(school["connections"].as_array().unwrap().len(), 2);
    assert!(school["connections"].to_string().contains("Robin Park"));
    assert!(school["connections"].to_string().contains("Sam Rivera"));
    let timeline = example(&["timeline", "Sam Rivera"]);
    assert!(timeline.to_string().contains("Science night"));
    assert!(!timeline.to_string().contains("68.4"));
    assert_eq!(
        example(&["suggestions"])["suggestions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(
        example(&["show", "Sam Rivera"])["note"]["body"]
            .as_str()
            .unwrap()
            .contains("cardboard telescope")
    );
}

#[test]
fn empty_vault_preview_creates_nothing_and_changes_require_their_own_digest() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let draft = json(run(root, &["init", "--name", "Alex"]));
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    error(run(
        root,
        &[
            "init",
            "--name",
            "Else",
            "--confirm",
            draft["digest"].as_str().unwrap(),
        ],
    ));
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    apply(root, &["init", "--name", "Alex"]);
    apply(root, &["add-person", "Nora Lee"]);
    let preview = json(run(root, &["link", "Me", "Friend of", "Nora Lee"]));
    let path = root.join("Me.md");
    let text = fs::read_to_string(&path)
        .unwrap()
        .replacen("# Alex", "# Alex\n\nPreserve this.", 1);
    fs::write(&path, &text).unwrap();
    error(run(
        root,
        &[
            "link",
            "Me",
            "Friend of",
            "Nora Lee",
            "--confirm",
            preview["digest"].as_str().unwrap(),
        ],
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    apply(root, &["link", "Me", "Friend of", "Nora Lee"]);
    let current = fs::read_to_string(&path).unwrap();
    assert!(current.contains("Preserve this."));
    let profile = json(
        cli()
            .env("SAKINA_VAULT", root)
            .args(["--json", "person", "Nora Lee"])
            .output()
            .unwrap(),
    );
    assert!(profile.to_string().contains("Friend of"));
}

#[test]
fn review_supports_four_explicit_decisions() {
    for choice in ["Yes", "No", "Later", "Edit"] {
        let dir = sample();
        let root = dir.path();
        let suggestions = json(run(root, &["suggestions"]));
        let id = suggestions["suggestions"][0]["id"].as_str().unwrap();
        let mut cmd = vec!["review", id, choice];
        if choice == "Edit" {
            cmd.push("Friend of")
        }
        apply(root, &cmd);
        let note = fs::read_to_string(root.join("People/Robin Park.md")).unwrap();
        assert_eq!(note.contains("Teaches [["), choice == "Yes");
        assert_eq!(note.contains("Friend of [["), choice == "Edit");
        for _ in 0..2 {
            let after = json(run(root, &["suggestions"]));
            assert_eq!(
                after["suggestions"].as_array().unwrap().len(),
                usize::from(choice == "Later")
            );
        }
    }
}

#[test]
fn reads_keep_markdown_untouched_and_resolve_collisions_explicitly() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("People")).unwrap();
    let a = "---\r\naliases: [Robin]\r\ncustom: retain\r\n---\r\n# Robin A\r\n";
    let b = "---\naliases: [Robin]\n---\n# Robin B\n";
    fs::write(root.join("People/A.md"), a).unwrap();
    fs::write(root.join("People/B.md"), b).unwrap();
    fs::write(
        root.join("Me.md"),
        "# Alex\n\n## Connections\n\n- Friend of [[Missing]]",
    )
    .unwrap();
    error(run(root, &["person", "Robin"]));
    let profile = json(run(root, &["person", "People/A.md"]));
    assert_eq!(profile["person"]["name"], "Robin A");
    let issues = run(root, &["check"]);
    assert_eq!(issues.status.code(), Some(1));
    assert!(issues.stderr.is_empty());
    let result: Value = serde_json::from_slice(&issues.stdout).unwrap();
    assert_eq!(result["valid"], false);
    assert_eq!(result["issues"][0]["path"], "Me.md");
    let notes = json(run(root, &["notes"]));
    assert_eq!(notes["notes"].as_array().unwrap().len(), 3);
    assert!(!notes.to_string().contains("custom: retain"));
    assert_eq!(fs::read_to_string(root.join("People/A.md")).unwrap(), a);
    assert_eq!(fs::read_to_string(root.join("People/B.md")).unwrap(), b);
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
}

#[test]
fn stale_suggestion_confirmation_is_refused_after_an_external_edit() {
    let dir = sample();
    let root = dir.path();
    let suggestions = json(run(root, &["suggestions"]));
    let id = suggestions["suggestions"][0]["id"].as_str().unwrap();
    let draft = json(run(root, &["review", id, "yes"]));
    assert!(
        draft["summary"].as_str().unwrap().contains("science night")
            || draft["summary"].as_str().unwrap().contains("Science night")
    );
    assert!(
        draft["suggestion"]["references"]
            .to_string()
            .contains("Harbor School")
    );
    let path = root.join("Review/Robin and Sam.md");
    let before = fs::read_to_string(&path).unwrap();
    let changed = before.replace("invitation", "reminder");
    assert_ne!(changed, before);
    fs::write(&path, &changed).unwrap();
    error(run(
        root,
        &[
            "review",
            id,
            "yes",
            "--confirm",
            draft["digest"].as_str().unwrap(),
        ],
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), changed);
    assert!(
        !fs::read_to_string(root.join("People/Robin Park.md"))
            .unwrap()
            .contains("Teaches [[")
    );
}

#[test]
fn user_edits_are_visible_in_a_fresh_process() {
    let dir = sample();
    let root = dir.path();
    let day = root.join("Days/2026-10-08.md");
    let changed = fs::read_to_string(&day)
        .unwrap()
        .replace("68.4 kg", "69.1 kg");
    fs::write(&day, &changed).unwrap();
    let timeline = json(run(root, &["timeline"])).to_string();
    assert!(timeline.contains("69.1 kg") && !timeline.contains("68.4 kg"));
    let fund = json(run(root, &["show", "Travel fund"]));
    assert_eq!(fund["note"]["readings"][1]["value"], "480.00 USD");
    let path = root.join("People/Sam Rivera.md");
    let changed = fs::read_to_string(&path)
        .unwrap()
        .replace("- Goes to [[Harbor School]]", "School undecided.");
    fs::write(&path, &changed).unwrap();
    let profile = json(run(root, &["person", "Sam Rivera"]));
    assert!(!profile.to_string().contains("Harbor School"));
    assert_eq!(fs::read_to_string(&path).unwrap(), changed);
}

#[cfg(unix)]
#[test]
fn a_selected_folder_never_authorizes_reading_linked_files() {
    let dir = TempDir::new().unwrap();
    let other = TempDir::new().unwrap();
    let path = other.path().join("Me.md");
    fs::write(&path, "# Not part of this vault").unwrap();
    std::os::unix::fs::symlink(&path, dir.path().join("Me.md")).unwrap();
    let listings = json(run(dir.path(), &["notes"]));
    assert_eq!(listings["notes"], serde_json::json!([]));
    let res = run(dir.path(), &["show", "../Me.md"]);
    assert!(!String::from_utf8_lossy(&res.stderr).contains("Not part of this vault"));
    error(res);
}

#[test]
fn a_relative_path_cannot_replay_an_init_in_another_directory() {
    let a = TempDir::new().unwrap();
    let b = TempDir::new().unwrap();
    let init = |dir: &TempDir, extra: &[&str]| {
        cli()
            .current_dir(dir.path())
            .args(["--vault", ".", "--json", "init"])
            .args(extra)
            .output()
            .unwrap()
    };
    let preview = json(init(&a, &[]));
    let digest = preview["digest"].as_str().unwrap();
    error(init(&b, &["--confirm", digest]));
    assert_eq!(fs::read_dir(b.path()).unwrap().count(), 0);
    assert_eq!(json(init(&a, &["--confirm", digest]))["applied"], true);
}
