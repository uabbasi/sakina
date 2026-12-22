use sakina_coach::{Channel, Route, hermes::*};
use serde_json::json;
use std::{fs, os::unix::fs::symlink, time::Instant};
use tempfile::tempdir;

#[test]
fn connector_install_is_exclusive_and_does_not_replace_custom_files() {
    let dir = tempdir().unwrap();
    let profile = Profile::open(dir.path()).unwrap();
    profile.install().unwrap();
    profile.install().unwrap();
    let file = dir.path().join("plugins/sakina/__init__.py");
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains("sakina_read_brief")
    );
    fs::write(&file, "custom").unwrap();
    assert!(profile.install().is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), "custom");
    let other = tempdir().unwrap();
    symlink(dir.path(), other.path().join("plugins")).unwrap();
    assert!(Profile::open(other.path()).unwrap().install().is_err());
}
#[test]
fn sharing_requires_well_formed_brief_and_rejects_links_or_foreign_files() {
    let root = tempdir().unwrap();
    let profile = Profile::open(root.path()).unwrap();
    let b = Brief::new(
        1234567890000,
        false,
        vec![
            "One task to start: Test".into(),
            "Next up is design".into(),
            "Due today: review".into(),
        ],
    )
    .unwrap();
    assert_eq!(b.starter(), "Next up is design\nDue today: review");
    profile.share(&b).unwrap();
    profile.share(&b).unwrap();
    let path = root.path().join("sakina-brief.json");
    let data: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(data["preparedAt"], "2009-02-13T23:31:30Z");
    assert_eq!(data.as_object().unwrap().len(), 4);
    fs::write(&path, b"{}").unwrap();
    assert!(profile.share(&b).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"{}");
    let other = tempdir().unwrap();
    symlink(&path, other.path().join("sakina-brief.json")).unwrap();
    assert!(Profile::open(other.path()).unwrap().share(&b).is_err());
    assert!(Brief::new(0, true, vec!["too many".into(); 9]).is_err());
    assert!(Brief::new(0, false, vec!["é".repeat(501)]).is_err());
}
#[test]
fn imported_skill_keeps_verbatim_instructions_and_rejects_malformed_metadata() {
    let skill=Skill::parse(b"---\r\nname: meeting-prep\r\ndescription: >-\r\n  One\r\n  two\r\nmetadata:\r\n  name: other\r\n---\r\n# Title\r\n").unwrap();
    assert_eq!(skill.summary, "One two");
    assert_eq!(skill.instructions, "# Title\r\n");
    assert_eq!(Skill::starter().unwrap().name, "sakina-daily-brief");
    for header in [
        "name: abc",
        "name: a--b\ndescription: ok",
        "name: a\ndescription: no\nname: b",
        "name: a\ndescription: false",
        "name: a\ndescription: [list]",
    ] {
        assert!(
            Skill::parse(format!("---\n{header}\n---\nRead").as_bytes()).is_err(),
            "{header}"
        );
    }
}
#[test]
fn meeting_result_requires_verbatim_evidence() {
    let excerpt = "Alex will send the memo. Due tomorrow.";
    let out = meeting_quotes(
        excerpt,
        r#"{"next_step":"send the memo","finding":"Alex will send the memo."}"#,
    )
    .unwrap();
    assert_eq!(out, vec![("Finding", "Alex will send the memo.".into())]);
    for bad in [
        r#"{"question":"invented"}"#,
        r#"{"other":"Due tomorrow."}"#,
        r#"{"decision":" "}"#,
        r#"{"question":"Alex","question":"Due"}"#,
    ] {
        assert!(meeting_quotes(excerpt, bad).is_err());
    }
}
fn telegram(id: i64, who: i64, text: &str) -> serde_json::Value {
    json!({"update_id":id,"message":{"from":{"id":who,"is_bot":false,"username":"demo"},"chat":{"id":who,"type":"private"},"text":text}})
}
#[test]
fn pending_pair_then_only_private_sender_and_one_time_consumption() {
    let mut route = Route::new(Channel::Telegram, "123:fake", "vault-a").unwrap();
    let code = route.code().unwrap().to_string();
    let mut group = telegram(1, 32, &code);
    group["message"]["chat"]["type"] = json!("group");
    let rows = json!({"ok":true,"result":[group, telegram(2,11,&code),telegram(3,32,"secret"),telegram(4,11,"help")]});
    route.accept(&rows, Instant::now()).unwrap();
    route.accept(&rows, Instant::now()).unwrap();
    assert_eq!(route.offset(), Some(5));
    assert_eq!(route.inbox().len(), 1);
    assert_eq!(route.inbox()[0].text, "help");
    let id = route.inbox()[0].id;
    assert!(route.consume("vault-b", id, "reply").is_err());
    assert!(route.consume("vault-a", id, &"💫".repeat(2049)).is_err());
    let ticket = route.consume("vault-a", id, "exact").unwrap();
    assert_eq!(ticket.text(), "exact");
    assert!(route.consume("vault-a", id, "again").is_err());
    assert!(Route::new(Channel::Telegram, "../wrong", "vault").is_err());
}
#[test]
fn whatsapp_only_accepts_valid_batches_and_honors_expiry() {
    let mut route = Route::new(Channel::WhatsApp, "fake", "vault").unwrap();
    let code = route.code().unwrap().to_string();
    let row = |id: &str, from: &str, text: &str| json!({"id":id,"type":"text","from":from,"text":{"body":text}});
    let rows = json!({"object":"whatsapp_agent_platform","entry":[{"changes":[{"field":"messages","value":{"messaging_product":"whatsapp","messages":[row("a","agent:4",&code),row("b","user:4",&code),row("c","user:4","hi")]}}]}],"next_offset":5});
    assert!(
        route
            .accept(&rows, Instant::now() + std::time::Duration::from_secs(610))
            .is_err()
    );
    assert!(route.inbox().is_empty());
    route.accept(&rows, Instant::now()).unwrap();
    assert_eq!(route.inbox()[0].text, "hi");
    assert!(
        route
            .accept(&json!({"object":"fake"}), Instant::now())
            .is_err()
    );
}
