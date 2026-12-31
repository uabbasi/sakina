use sakina_daybook::*;

const IMPORT_MS: i64 = 1_790_000_000_000;
fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/../../Daybook/server/testdata/daylio/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

#[test]
fn android_reference_parity() {
    for name in ["export", "variants", "scale-order"] {
        let expected: Journal =
            serde_json::from_slice(&fixture(&format!("{name}.mood.json"))).unwrap();
        let read = read_daylio_csv(&fixture(&format!("{name}.csv")), IMPORT_MS, &[]).unwrap();
        if name == "variants" {
            assert_eq!(
                (
                    read.rows,
                    read.unreadable,
                    read.weekday_mismatch,
                    read.scale_parts_skipped,
                    read.case_merged
                ),
                (6, 3, 1, 3, 1)
            );
        }
        let m = read.history;
        assert_eq!(m.moods, expected.mood.moods);
        assert_eq!(m.groups, expected.mood.groups);
        assert_eq!(m.activities, expected.mood.activities);
        assert_eq!(m.scales, expected.mood.scales);
        assert_eq!(m.entries.len(), expected.mood.entries.len());
        for (e, want) in m.entries.iter().zip(&expected.mood.entries) {
            assert_eq!(e, want)
        }
    }
}
#[test]
fn invalid_formats_and_values_fail_closed() {
    for name in [
        "older-2018",
        "not-daylio",
        "pipe-in-name",
        "bad-scale-name",
        "bad-step-label",
        "unknown-mood",
    ] {
        assert!(
            read_daylio_csv(&fixture(&format!("{name}.csv")), IMPORT_MS, &[]).is_err(),
            "{name}"
        );
    }
    assert_eq!(
        read_daylio_csv(&fixture("older-8col.csv"), IMPORT_MS, &[])
            .unwrap()
            .history
            .entries
            .len(),
        2
    );
    assert!(read_daylio_csv(&[0xc3, 0x28], IMPORT_MS, &[]).is_err());
}
#[test]
fn refresh_does_not_overwrite_a_local_edit_or_accept_incomplete_history() {
    let first = b"full_date,time,mood\n2025-03-01,09:00,good\n2025-03-02,09:00,rad";
    let changed = b"full_date,time,mood\n2025-03-01,09:00,bad\n2025-03-02,09:00,bad";
    let partial = b"full_date,time,mood\n2025-03-02,09:00,rad";
    let fresh = Journal::fresh();
    let mut book = fresh
        .read_daylio(first, None, IMPORT_MS, 0)
        .unwrap()
        .apply(&fresh, IMPORT_MS);
    assert!(book.read_daylio(partial, None, IMPORT_MS, 0).is_err());
    let preview = book.read_daylio(changed, None, IMPORT_MS + 100, 0).unwrap();
    let mut e = book.mood.entries[0].clone();
    e.note_title = "Local edit".into();
    book.save_entry(e.clone(), IMPORT_MS + 10, 0).unwrap();
    let updated = preview.apply(&book, IMPORT_MS + 200);
    assert!(
        updated
            .mood
            .entries
            .iter()
            .any(|r| r.uid == e.uid && r.note_title == "Local edit" && r.mood_uid == "mood-4")
    );
    assert!(
        updated
            .mood
            .entries
            .iter()
            .any(|r| r.date == "2025-03-02" && r.mood_uid == "mood-2")
    );
}
#[test]
fn compressed_companion_restores_custom_definitions_and_favorites() {
    use base64::Engine;
    let data=base64::engine::general_purpose::STANDARD.decode("UEsDBBQAAAAIAAAAIQD4E7bUMwEAAOgBAAANAAAAYmFja3VwLmRheWxpb21QT2+CMBT/StRmW3rwgDCkzcCIAUpvlIpUKZqgaPn0a4FkW7JDD32/v+8dNTkLGjt8BWK+QpdK43cc3D+wikEFk4Fn6FHkoMXn6wlf4oZvHfnluZLnaGAB6iqFQBWgG/OMzieIHp4n3CUNAwsWRnInN/yoycL57LFHfnm+2pKaLJXKOnMs5hS5GC2Ww16W+d7o3XHKVMGdHYyHR/xym42mq+XfTA+rqRkkg6Cu5b8Wr46vgv5np/ZCoelm/35kcc3opi1oUouwfU7ePv47V0Ev8tR6atuhgMTOW5PZiHkfGI0pjMfiGfmueZv5Bippjmn2EKHpR/+9wRvLA233jM6ujicNGHiXXKeZXDymTnvLv3KYTfzdzL3xLnPmzu50h8phjVBIl6af5ZlswCgQ9X69/gZQSwECFAMUAAAACAAAACEA+BO21DMBAADoAQAADQAAAAAAAAAAAAAAgAEAAAAAYmFja3VwLmRheWxpb1BLBQYAAAAAAQABADsAAABeAQAAAAA=").unwrap();
    let csv = b"full_date,time,mood,activities\n2025-03-04,09:00,Calm,Chess";
    let j = Journal::fresh();
    let result = j
        .read_daylio(csv, Some(&data), IMPORT_MS, 0)
        .unwrap()
        .apply(&j, IMPORT_MS);
    let e = &result.mood.entries[0];
    assert!(e.favorite);
    assert_eq!(
        result
            .mood
            .moods
            .iter()
            .find(|m| m.uid == e.mood_uid)
            .unwrap()
            .level,
        4
    );
    assert_eq!(result.mood.goals[0].times, 2);
    let a = result
        .mood
        .activities
        .iter()
        .find(|a| a.uid == e.activity_uids[0])
        .unwrap();
    assert_eq!(
        result
            .mood
            .groups
            .iter()
            .find(|g| g.uid == a.group_uid)
            .unwrap()
            .name,
        "Leisure"
    );
    assert!(j.read_daylio(csv, Some(b"bad zip"), IMPORT_MS, 0).is_err());
}
#[test]
fn an_entry_removed_by_one_export_can_return_in_a_later_one() {
    let two = b"full_date,time,mood\n2025-03-01,09:00,good\n2025-03-01,20:00,rad";
    let one = b"full_date,time,mood\n2025-03-01,09:00,good";
    let fresh = Journal::fresh();
    let mut book = fresh
        .read_daylio(two, None, IMPORT_MS, 0)
        .unwrap()
        .apply(&fresh, IMPORT_MS);
    assert_eq!(book.mood.entries.len(), 2);
    for (csv, rows, at) in [(&one[..], 1, 100), (&two[..], 2, 200)] {
        let refresh = book.read_daylio(csv, None, IMPORT_MS + at, 0).unwrap();
        book = refresh.apply(&book, IMPORT_MS + at);
        assert_eq!(book.mood.entries.len(), rows);
    }
}
