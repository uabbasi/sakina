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
