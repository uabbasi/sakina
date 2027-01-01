use sakina_service::Service;
use serde_json::{Value, json};
use std::fs;
use tempfile::tempdir;

fn read(s: &Service, method: &str) -> Value {
    s.call(method, json!({}), None).unwrap()
}
fn change(s: &Service, method: &str, p: Value) -> Value {
    let revision = read(s, "settings");
    s.call(method, p, revision["revision"].as_str()).unwrap()
}

#[test]
fn edit_requires_the_visible_note_and_unchanged_revision() {
    let root = tempdir().unwrap();
    let s = Service::open(root.path(), None, false).unwrap();
    let created = change(&s, "notes.create", json!({"body":"Camp #spring"}));
    let rev = created["revision"].as_str();
    for path in ["../workspace.json", "Missing.md", "Sakina Tasks.md"] {
        assert!(
            s.call("notes.edit", json!({"path":path,"body":"new"}), rev)
                .is_err()
        );
    }
    let edit = json!({"path":"Camp.md","body":"Camp #spring\n- [ ] Pack"});
    s.call("notes.edit", edit.clone(), rev).unwrap();
    let path = root.path().join("Notes/Camp.md");
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "Camp #spring\n- [ ] Pack"
    );
    fs::write(&path, "Another device").unwrap();
    assert!(s.call("notes.edit", edit, rev).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "Another device");
}

#[test]
fn read_only_and_scope_are_enforced_before_dispatch() {
    let root = tempdir().unwrap();
    let service = Service::open(root.path(), None, true).unwrap();
    assert!(
        read(&service, "tasks")["data"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    for method in [
        "notes.edit",
        "tasks.add",
        "plugin.set",
        "daybook.start",
        "knowledge.apply",
    ] {
        assert!(
            service
                .call(
                    method,
                    json!({"title":"no"}),
                    read(&service, "settings")["revision"].as_str()
                )
                .is_err()
        );
    }
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    let limited = Service::example(false)
        .unwrap()
        .restrict(&["today", "tasks", "ask"])
        .unwrap();
    for method in [
        "ask",
        "today",
        "finance",
        "sources",
        "knowledge",
        "notes",
        "knowledge.preview",
        "plugin.set",
        "tasks.exec",
    ] {
        assert!(
            limited
                .call(method, json!({"query":"workshop"}), None)
                .is_err(),
            "{method}"
        );
    }
    assert!(
        !read(&limited, "tasks")["data"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(read(&limited, "settings")["data"]["manage_plugins"], false);
}

#[test]
fn independent_clients_cannot_overwrite_each_other_or_bypass_revocation() {
    let root = tempdir().unwrap();
    let open = || Service::open(root.path(), None, false).unwrap();
    let a = open();
    let b = open();
    let first = read(&a, "tasks");
    let rev = first["revision"].as_str();
    assert!(a.call("tasks.add", json!({"title":"shop"}), None).is_err());
    let next = a.call("tasks.add", json!({"title":"shop"}), rev).unwrap();
    assert_ne!(first["revision"], next["revision"]);
    assert!(
        b.call("tasks.add", json!({"title":"outdated"}), rev)
            .is_err()
    );
    assert_eq!(read(&b, "tasks")["data"][0]["title"], "shop");
    change(&a, "plugin.set", json!({"id":"tasks","enabled":false}));
    for method in ["today", "tasks", "tasks.add"] {
        assert!(b.call(method, json!({}), None).is_err());
    }
    change(&b, "plugin.set", json!({"id":"tasks","enabled":true}));
    assert_eq!(read(&open(), "tasks")["data"].as_array().unwrap().len(), 1);
}
#[test]
fn graph_is_separate_from_notes_and_search_even_when_both_are_enabled() {
    let root = tempdir().unwrap();
    let graph = tempdir().unwrap();
    fs::write(
        graph.path().join("Me.md"),
        "# Hidden\n\nConfidential pistachio",
    )
    .unwrap();
    let s = Service::open(root.path(), Some(graph.path()), false).unwrap();
    assert!(
        read(&s, "knowledge")["data"]
            .to_string()
            .contains("pistachio")
    );
    assert!(!read(&s, "notes")["data"].to_string().contains("pistachio"));
    assert!(
        !s.call("ask", json!({"query":"pistachio"}), None)
            .unwrap()
            .to_string()
            .contains("Confidential")
    );
    assert!(Service::open(root.path(), Some(root.path()), false).is_err());
    let old = read(&s, "settings")["revision"].clone();
    fs::write(graph.path().join("Me.md"), "# Revised").unwrap();
    assert_ne!(old, read(&s, "settings")["revision"]);
    assert!(
        Service::open(root.path(), None, false)
            .unwrap()
            .call("knowledge", json!({}), None)
            .is_err()
    );
}
#[test]
fn native_documents_keep_unrelated_settings_and_grants() {
    let root = tempdir().unwrap();
    let s = Service::open(root.path(), None, false).unwrap();
    change(&s, "daybook.weight", json!({"kg":65.5}));
    let path = root.path().join("workspace.json");
    let mut data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    data["private_field"] = json!("do-not-share");
    data["vault"] = json!("/outside");
    fs::write(&path, data.to_string()).unwrap();
    assert!(s.call("notes", json!({}), None).is_err());
    assert!(!read(&s, "daybook").to_string().contains("do-not-share"));
    change(&s, "daybook.weight", json!({"kg":66.1}));
    let data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(data["private_field"], "do-not-share");
    assert_eq!(data["vault"], "/outside");
}

#[test]
fn a_database_is_never_shadowed_by_an_empty_file_workspace() {
    let root = tempdir().unwrap();
    let s = Service::open(root.path(), None, false).unwrap();
    let rev = s.revision().unwrap();
    fs::write(root.path().join("sakina.sqlite3"), b"reserved").unwrap();
    assert!(Service::open(root.path(), None, true).is_err());
    assert!(
        s.call("daybook.weight", json!({"kg":63}), Some(&rev))
            .is_err()
    );
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
}

#[test]
fn unavailable_notes_do_not_prevent_disabling_the_plugin_or_using_daybook() {
    let root = tempdir().unwrap();
    let s = Service::open(root.path(), None, false).unwrap();
    fs::write(root.path().join("Notes"), "unrelated").unwrap();
    assert!(s.call("notes", json!({}), None).is_err());
    change(&s, "plugin.set", json!({"id":"notes","enabled":false}));
    assert!(s.call("ask", json!({"query":"anything"}), None).is_err());
    change(&s, "daybook.weight", json!({"kg":65.5}));
    assert_eq!(
        fs::read_to_string(root.path().join("Notes")).unwrap(),
        "unrelated"
    );
}

#[test]
fn restricted_notifications_track_visible_changes_only() {
    let root = tempdir().unwrap();
    let s = Service::open(root.path(), None, false).unwrap();
    let t = Service::open(root.path(), None, false)
        .unwrap()
        .restrict(&["tasks"])
        .unwrap();
    let initial = t.revision().unwrap();
    change(&s, "daybook.weight", json!({"kg":65.5}));
    change(&s, "notes.create", json!({"title":"Trip","body":"map"}));
    assert_eq!(t.revision().unwrap(), initial);
    change(&s, "tasks.add", json!({"title":"Visit museum"}));
    assert_ne!(t.revision().unwrap(), initial);
}

#[test]
fn home_modes_write_real_records_and_keep_permissions_and_focus_on_reopen() {
    let root = tempdir().unwrap();
    let s = Service::open(root.path(), None, false).unwrap();
    let home = |s: &Service| read(s, "home")["data"].clone();
    assert_eq!(home(&s)["mode"], "Calm");
    let plugins = read(&s, "settings")["data"]["plugins"].clone();
    let stale = read(&s, "home");
    change(&s, "mode.set", json!({"mode":"pace"}));
    assert!(
        s.call(
            "mode.set",
            json!({"mode":"Compass"}),
            stale["revision"].as_str()
        )
        .is_err()
    );
    change(&s, "tasks.add", json!({"title":"Finish slides"}));
    let id = home(&s)["tasks"][0]["id"].clone();
    change(&s, "focus.set", json!({"action":"start","id":id}));
    let timer = home(&s)["focus"].clone();
    assert!(timer["Work"].is_i64());
    change(&s, "mode.set", json!({"mode":"Folio"}));
    assert_eq!(home(&s)["tasks"], json!([]));
    change(
        &s,
        "school.add",
        json!({"title":"Physics lab due 2027-01-22"}),
    );
    assert_eq!(home(&s)["tasks"][0]["deadline"], "2027-01-22");
    change(&s, "mode.set", json!({"mode":"Rhythm"}));
    change(
        &s,
        "daybook.entry",
        json!({"mood":"good","activities":["reading"],"note":"quiet"}),
    );
    assert_eq!(home(&s)["daybook"]["entries"][0]["mood"], "good");
    let rhythm = home(&s);
    // Before 03:00 Daybook can assign the first check-in to yesterday.
    // At the start of Monday that entry belongs to the previous week.
    use chrono::{Datelike, NaiveDate};
    let date = |v: &Value| v.as_str().unwrap().parse::<NaiveDate>().unwrap();
    let recorded = date(&rhythm["daybook"]["entries"][0]["date"]);
    let today = date(&rhythm["day"]);
    assert!(recorded == today || Some(recorded) == today.pred_opt());
    let expected = if recorded.iso_week() == today.iso_week() {
        json!({(recorded.to_string()):"good"})
    } else {
        json!({})
    };
    assert_eq!(rhythm["daybook"]["week"], expected);
    let journal = &rhythm["daybook"];
    let days = journal["days"].as_array().unwrap();
    assert_eq!(days.len(), 7);
    assert_eq!(date(&days[0]).weekday(), chrono::Weekday::Mon);
    assert!(days.contains(&rhythm["day"]));
    let activities = journal["activities"].as_array().unwrap();
    assert!(!activities.is_empty());
    assert_eq!(journal["icons"].as_array().unwrap().len(), activities.len());
    assert!(journal["plan_minutes"].as_u64().unwrap() > 0);
    assert!(rhythm["daybook"].get("weights").is_none());
    change(&s, "mode.set", json!({"mode":"Compass"}));
    let before = read(&s, "home");
    assert!(
        s.call(
            "finance.expense",
            json!({"category":"Travel","amount":"-1"}),
            before["revision"].as_str()
        )
        .is_err()
    );
    change(
        &s,
        "finance.expense",
        json!({"category":"Travel","amount":"4.50"}),
    );
    drop(s);
    let s = Service::open(root.path(), None, false).unwrap();
    assert_eq!(home(&s)["mode"], "Compass");
    assert_eq!(home(&s)["categories"][0]["name"], "Travel");
    change(&s, "finance.budget", json!({"amount":"10"}));
    assert_eq!(home(&s)["finance"]["spending"]["left"], "5.5");
    change(&s, "finance.budget", json!({"amount":"off"}));
    assert!(home(&s)["finance"]["spending"]["left"].is_null());
    assert!(home(&s)["finance"].get("balances").is_none());
    assert_eq!(read(&s, "settings")["data"]["plugins"], plugins);
    assert!(read(&s, "notes")["data"].as_array().unwrap().is_empty());
    change(&s, "mode.set", json!({"mode":"Pace"}));
    let pace = home(&s);
    assert_eq!(pace["focus_task"], id);
    assert_eq!(pace["focus"], timer);
    change(&s, "focus.set", json!({"action":"stop"}));
    assert!(
        home(&s)["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["done"] == false)
    );
}

#[test]
fn history_and_home_respect_scope_and_disabled_pages() {
    let dir = tempdir().unwrap();
    let s = Service::open(dir.path(), None, false).unwrap();
    change(&s, "notes.create", json!({"body":"Before"}));
    let path = json!({"path":"Before.md"});
    change(&s, "notes.edit", json!({"path":"Before.md","body":"After"}));
    assert_eq!(
        s.call("notes.history", path.clone(), None).unwrap()["data"][0]["body"],
        "Before"
    );
    let limited = Service::open(dir.path(), None, false)
        .unwrap()
        .restrict(&["notes", "tasks"])
        .unwrap();
    assert!(limited.call("notes.history", path.clone(), None).is_err());
    assert!(limited.call("home", json!({}), None).is_err());
    change(&s, "plugin.set", json!({"id":"notes","enabled":false}));
    assert!(s.call("notes.history", path, None).is_err());
    let home = read(&s, "home");
    assert!(home["data"]["unavailable"].is_string());
    assert!(home["data"]["daily"].is_null());
}

#[test]
fn service_cannot_enable_native_folder_or_account_integrations() {
    let root = tempdir().unwrap();
    let s = Service::open(root.path(), None, false).unwrap();
    let settings = read(&s, "settings");
    for id in ["google", "obsidian"] {
        assert!(s.call(id, json!({}), None).is_err());
        assert!(
            s.call(
                "plugin.set",
                json!({"id":id, "enabled":true}),
                settings["revision"].as_str()
            )
            .is_err()
        );
    }
    assert!(!root.path().join("features.json").exists());
}

#[test]
fn paused_focus_keeps_task_and_cannot_be_overwritten_by_start() {
    let root = tempdir().unwrap();
    let s = Service::open(root.path(), None, false).unwrap();
    change(&s, "mode.set", json!({"mode":"pace"}));
    change(&s, "tasks.add", json!({"title":"Pond report"}));
    let id = read(&s, "home")["data"]["tasks"][0]["id"].clone();
    change(&s, "focus.set", json!({"action":"start","id":id}));
    change(&s, "focus.set", json!({"action":"pause"}));
    drop(s);
    let s = Service::open(root.path(), None, false).unwrap();
    let paused = read(&s, "home");
    assert_eq!(paused["data"]["focus_task"], id);
    assert!(paused["data"]["focus"].is_null());
    let remaining = paused["data"]["paused_ms"].as_i64().unwrap();
    assert!((1..=1_500_000).contains(&remaining));
    assert!(
        s.call(
            "focus.set",
            json!({"action":"start"}),
            paused["revision"].as_str()
        )
        .is_err()
    );
    change(&s, "mode.set", json!({"mode":"learning"}));
    assert_eq!(read(&s, "home")["data"]["paused_ms"], remaining);
    change(&s, "focus.set", json!({"action":"resume"}));
    let working = read(&s, "home")["data"].clone();
    assert_eq!(working["focus_task"], id);
    assert!(working["paused_ms"].is_null());
    assert!(
        working["focus"]["Work"].as_i64().unwrap() - working["now"].as_i64().unwrap() <= remaining
    );
    change(&s, "focus.set", json!({"action":"pause"}));
    change(&s, "focus.set", json!({"action":"stop"}));
    assert!(read(&s, "home")["data"]["paused_ms"].is_null());
}

#[test]
fn only_an_unrestricted_mac_workspace_can_use_apple_notes() {
    let root = tempdir().unwrap();
    let host = |read_only| {
        Service::open(root.path(), None, read_only)
            .unwrap()
            .with_apple_notes(|_, method, _| Ok(json!(method)))
    };
    let readonly = host(true);
    assert_eq!(read(&readonly, "apple.notes"), "apple.notes");
    for method in ["apple.edit", "apple.open"] {
        assert!(readonly.call(method, json!({}), None).is_err());
    }
    assert_eq!(read(&host(false), "apple.edit"), "apple.edit");
    for service in [
        Service::open(root.path(), None, false).unwrap(),
        host(false).restrict(&["notes"]).unwrap(),
        Service::example(false)
            .unwrap()
            .with_apple_notes(|_, _, _| panic!("sample contacted Notes")),
    ] {
        assert_eq!(read(&service, "settings")["data"]["apple_notes"], false);
        for method in ["apple.notes", "apple.edit", "apple.open"] {
            assert!(service.call(method, json!({}), None).is_err());
        }
    }
}
