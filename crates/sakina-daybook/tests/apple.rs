use sakina_daybook::{Journal, apple::Store};
const NOW: i64 = 1_792_000_000_000;
#[test]
fn locked_or_missing_existing_file_stays_unavailable() {
    let mut store = Store::default();
    assert!(store.journal().is_err());
    assert!(store.load(false, None).is_err());
    store.load(true, None).unwrap();
    let mut bytes = vec![];
    store
        .change(
            true,
            NOW,
            "ios",
            |j| j.start_fast(NOW),
            |old, new| {
                assert!(old.is_none());
                bytes.extend_from_slice(new);
                Ok(())
            },
        )
        .unwrap();
    assert!(store.journal().unwrap().active_fast().is_some());
    store.mark_locked();
    assert!(store.journal().is_err());
    assert!(store.load(true, None).is_err());
    store.load(true, Some(&bytes)).unwrap();
    assert!(store.journal().unwrap().active_fast().is_some());
    assert!(
        store
            .change(false, NOW + 1, "ios", |_| Ok(()), |_, _| panic!())
            .is_err()
    );
    assert!(store.journal().is_err());
}
#[test]
fn failed_atomic_save_keeps_old_journal() {
    let mut store = Store::default();
    let original = Journal::fresh().backup(NOW, "macos").unwrap();
    store.load(true, Some(&original)).unwrap();
    let result = store.change(
        true,
        NOW + 100,
        "macos",
        |j| j.start_fast(NOW),
        |old, _| {
            assert_eq!(old, Some(original.as_slice()));
            Err("conflict".into())
        },
    );
    assert!(result.is_err());
    assert!(store.journal().unwrap().active_fast().is_none());
}
#[test]
fn never_fall_back_to_fresh_for_questionable_saved_data() {
    let mut store = Store::default();
    let mut good = serde_json::to_value(Journal::fresh()).unwrap();
    for key in ["schemaVersion", "sessions", "weights", "mood", "settings"] {
        let mut invalid = good.clone();
        invalid.as_object_mut().unwrap().remove(key);
        assert!(
            store
                .load(true, Some(&serde_json::to_vec(&invalid).unwrap()))
                .is_err()
        );
        assert!(store.load(true, None).is_err());
    }
    good["settings"]["newerFeature"] = true.into();
    assert!(
        store
            .load(true, Some(&serde_json::to_vec(&good).unwrap()))
            .is_err()
    );
    let broken = include_bytes!("../../../Daybook/server/testdata/backup-v4.json");
    assert!(store.load(true, Some(broken)).is_err());
    let import = Journal::read_backup(broken).unwrap();
    let summary = import.preview(&Journal::fresh(), NOW, false);
    assert_eq!(summary.skipped, 1);
    assert_eq!(summary.repaired_links, 2);
    assert_eq!(summary.entries.added, 6);
    let applied = import.apply(&Journal::fresh(), NOW, false);
    let next = import.preview(&applied, NOW, false);
    assert_eq!(next.entries.added, 0);
    assert_eq!(next.entries.changed, 0);
    assert_eq!(next.entries.removed, 0);
}
