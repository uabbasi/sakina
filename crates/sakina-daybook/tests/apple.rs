use sakina_daybook::{Journal, apple::decode};
const NOW: i64 = 1_792_000_000_000;
#[test]
fn questionable_saved_data_is_rejected() {
    let mut good = serde_json::to_value(Journal::fresh()).unwrap();
    for key in ["schemaVersion", "sessions", "weights", "mood", "settings"] {
        let mut invalid = good.clone();
        invalid.as_object_mut().unwrap().remove(key);
        assert!(decode(&serde_json::to_vec(&invalid).unwrap()).is_err());
    }
    good["settings"]["newerFeature"] = true.into();
    assert!(decode(&serde_json::to_vec(&good).unwrap()).is_err());
    let broken = include_bytes!("../../../Daybook/server/testdata/backup-v4.json");
    assert!(decode(broken).is_err());
    let import = Journal::read_backup(broken).unwrap();
    let summary = import.preview(&Journal::fresh(), NOW);
    assert_eq!(summary.skipped, 1);
    assert_eq!(summary.repaired_links, 2);
    assert_eq!(summary.entries.added, 6);
    let applied = import.apply(&Journal::fresh(), NOW);
    let next = import.preview(&applied, NOW);
    assert_eq!(next.entries.added, 0);
    assert_eq!(next.entries.changed, 0);
    assert_eq!(next.entries.removed, 0);
}
#[test]
fn a_re_enabled_fasting_day_keeps_the_journal_readable() {
    let mut saved = serde_json::to_value(Journal::fresh()).unwrap();
    let days = saved["settings"]["fastDays"].as_array_mut().unwrap();
    assert!(days.len() > 1, "the fresh journal fasts on several days");
    days.rotate_left(1);
    let journal = decode(&serde_json::to_vec(&saved).unwrap()).unwrap();
    assert_eq!(
        journal.settings.fast_days,
        Journal::fresh().settings.fast_days
    );
    let days = saved["settings"]["fastDays"].as_array_mut().unwrap();
    days.push(days[0].clone());
    assert!(decode(&serde_json::to_vec(&saved).unwrap()).is_err());
}
