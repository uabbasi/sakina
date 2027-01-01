use sakina_model::{Kind, Record, Source};
use sakina_modules::*;
use sakina_storage::Memory;
use std::sync::Arc;
const SAMPLE: &[u8] = include_bytes!("../../../examples/modules/week-in-review.json");
#[test]
fn cannot_expand_access_by_editing_a_manifest() {
    let backend = Arc::new(Memory::default());
    let mut registry = Registry::load(backend.clone()).unwrap();
    let manifest = Manifest::read(SAMPLE).unwrap();
    assert!(registry.install(manifest.clone(), &[]).is_err());
    registry
        .install(manifest.clone(), &[Kind::Task, Kind::CalendarEvent])
        .unwrap();
    let mut changed = manifest.clone();
    changed.cards[0].kind = Kind::Weight;
    assert!(
        registry
            .install(changed, &[Kind::Task, Kind::CalendarEvent])
            .is_err()
    );
    let mut registry = Registry::load(backend).unwrap();
    assert_eq!(
        registry.requested(),
        [Kind::Task, Kind::CalendarEvent].into()
    );
    registry.enable(&manifest.id, false).unwrap();
    assert!(registry.requested().is_empty());
}
#[test]
fn untrusted_definitions_cannot_execute_or_escape() {
    for invalid in [
        r#""api":2"#,
        r#""api":1,"command":"echo""#,
        r#""api":1,"url":"https://example.org""#,
    ] {
        assert!(
            Manifest::read(
                String::from_utf8_lossy(SAMPLE)
                    .replace("\"api\": 1", invalid)
                    .as_bytes()
            )
            .is_err()
        );
    }
    let mut m = Manifest::read(SAMPLE).unwrap();
    for blank in ["\u{200b}", "\u{2060}", "   "] {
        let mut hidden = m.clone();
        hidden.cards[0].label = blank.into();
        assert!(hidden.validate().is_err());
    }
    m.id = "../system".into();
    assert!(m.validate().is_err());
}
#[test]
fn count_only_current_authorized_records_and_refuse_stale_writers() {
    let store = Arc::new(Memory::default());
    let mut a = Registry::load(store.clone()).unwrap();
    let mut b = Registry::load(store).unwrap();
    let m = Manifest::read(SAMPLE).unwrap();
    a.install(m.clone(), &[Kind::Task, Kind::CalendarEvent])
        .unwrap();
    assert!(b.install(m, &[Kind::Task, Kind::CalendarEvent]).is_err());
    assert!(b.requested().is_empty());
    let mut index = Index::default();
    index
        .insert(Record::new(
            "one",
            Kind::Task,
            Source::new("vault", "personal", "x"),
            42,
        ))
        .unwrap();
    index
        .insert(Record::new(
            "two",
            Kind::Note,
            Source::new("vault", "personal", "y"),
            42,
        ))
        .unwrap();
    let results = a.render(&index);
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].count, Some(1));
    assert_eq!(results[1].count, None);
    index.cover(Kind::CalendarEvent);
    assert_eq!(a.render(&index)[1].count, Some(0));
}

#[test]
fn reserved_root_and_children_cannot_be_claimed_by_a_module() {
    let mut m = Manifest::read(SAMPLE).unwrap();
    for id in ["org.sakina", "org.sakina.journal"] {
        m.id = id.into();
        assert!(m.validate().is_err(), "{id}");
    }
    m.id = "org.sakinareader".into();
    assert!(m.validate().is_ok());
}

#[test]
fn published_object_shapes_and_string_kinds_are_required() {
    for bad in [
        r#"[1,"org.example.cards",1,"Pack",[{"label":"Tasks","kind":"task"}]]"#,
        r#"{"api":1,"id":"org.example.cards","version":1,"title":"Pack","cards":[["Tasks","task"]]}"#,
        r#"{"api":1,"id":"org.example.cards","version":1,"title":"Pack","cards":[{"label":"Tasks","kind":{"task":null}}]}"#,
        r#"{"api":1,"id":"org.example.cards","version":1,"title":"Pack","cards":[{"label":"Tasks","kind":"weight","kind":"task"}]}"#,
    ] {
        assert!(Manifest::read(bad.as_bytes()).is_err(), "accepted {bad}");
    }
    for bytes in [
        SAMPLE,
        include_bytes!("../../../examples/modules/course-and-ledger.json"),
    ] {
        let pack = Manifest::read(bytes).unwrap();
        let normalized = serde_json::to_vec(&pack).unwrap();
        assert_eq!(Manifest::read(&normalized).unwrap().reads(), pack.reads());
    }
}

#[test]
fn a_catalog_cannot_load_positional_cards_or_duplicate_installations() {
    use sakina_storage::Storage;
    let good = r#"{"manifest":{"api":1,"id":"org.example.cards","version":1,"title":"Pack","cards":[{"label":"Tasks","kind":"task"}]},"enabled":true,"grants":["task"]}"#;
    let off = good.replace("true", "false");
    let positional = good.replace(r#"{"label":"Tasks","kind":"task"}"#, r#"["Tasks","task"]"#);
    for body in [
        format!(r#""org.example.cards":{positional}"#),
        format!(r#""org.example.cards":{off},"org.example.cards":{good}"#),
    ] {
        let backend = Arc::new(Memory::default());
        let bytes = format!(r#"{{"version":1,"entries":{{{body}}}}}"#).into_bytes();
        backend.replace("modules.json", None, &bytes).unwrap();
        assert!(Registry::load(backend.clone()).is_err(), "accepted {body}");
        assert_eq!(backend.read("modules.json").unwrap(), Some(bytes));
    }
}

#[test]
fn publisher_packages_require_review_and_cannot_change_the_capture_destination() {
    let source=br#"[
        {"api":2,"version":1,"id":"net.hike.log","title":"Field notes","cards":[],"integration":{"kind":"markdown","inbox":"Trail notes"}},
        {"api":1,"version":1,"id":"net.other.calendar","title":"Calendar","cards":[{"kind":"calendar_event","label":"Events"}]}
    ]"#;
    let backend = Arc::new(Memory::default());
    let mut r = Registry::load(backend.clone()).unwrap();
    for m in Manifest::catalog(source).unwrap() {
        let grants = m.reads().into_iter().collect::<Vec<_>>();
        assert!(r.install(m.clone(), &[]).is_err());
        r.install_reviewed(m.clone(), &grants, m.integration.clone())
            .unwrap();
        assert!(
            r.install_reviewed(m.clone(), &grants, m.integration.clone())
                .is_err()
        );
    }
    let mut r = Registry::load(backend.clone()).unwrap();
    let mut m = r.active("markdown").unwrap().clone();
    let mut second = m.clone();
    second.id = "com.hike.log".into();
    assert!(
        r.install_reviewed(second, &[], m.integration.clone())
            .is_err()
    );
    m.version += 1;
    m.integration = Some(Integration::Markdown {
        inbox: "Other".into(),
    });
    assert!(
        r.install_reviewed(m.clone(), &[], m.integration.clone())
            .is_err()
    );
    r.enable(&m.id, false).unwrap();
    assert!(r.active("markdown").is_none());
    assert!(r.requested().contains(&Kind::CalendarEvent));
    r.uninstall(&m.id).unwrap();
    assert_eq!(Registry::load(backend).unwrap().installed().count(), 1);
}

#[test]
fn plugin_cannot_request_google_account_setup() {
    let package = br#"{"api":2,"id":"net.test.google","title":"Google","version":1,"integration":{"kind":"google"},"cards":[]}"#;
    assert!(Manifest::read(package).is_err());
}

#[test]
fn plugin_packages_reject_unsafe_folders_unknown_fields_and_duplicate_ids() {
    let pkg = r#"{"api":2,"version":1,"id":"net.hike.log","title":"Log","cards":[],"integration":{"kind":"markdown","inbox":"Inbox"}}"#;
    for name in [
        ".obsidian",
        "../Notes",
        "a/b",
        "private",
        "trash",
        "",
        "A:bad",
    ] {
        assert!(Manifest::read(pkg.replace("Inbox", name).as_bytes()).is_err());
    }
    assert!(Manifest::catalog(format!("[{pkg},{pkg}]").as_bytes()).is_err());
    for fields in [
        r#""run":"exec""#,
        r#""url":"https://example.org""#,
        r#""inbox":"Other""#,
    ] {
        assert!(
            Manifest::read(
                pkg.replace(
                    r#""inbox":"Inbox""#,
                    &format!(r#""inbox":"Inbox",{fields}"#)
                )
                .as_bytes()
            )
            .is_err()
        );
    }
}
