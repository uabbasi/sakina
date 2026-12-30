use sakina_daybook::*;

const NOW: i64 = 1_792_000_000_000;
const HR: i64 = 3_600_000;
const V3: &[u8] = include_bytes!("../../../Daybook/server/testdata/backup-v3.json");
const V4: &[u8] = include_bytes!("../../../Daybook/server/testdata/backup-v4.json");

#[test]
fn reads_published_android_backups_and_round_trips() {
    for data in [V3, V4] {
        let preview = Journal::read_backup(data).unwrap();
        if data == V4 {
            assert_eq!((preview.skipped, preview.repaired_links), (1, 2));
            assert_eq!(preview.journal.mood.entries.len(), 6);
            assert!(
                preview
                    .journal
                    .mood
                    .entries
                    .iter()
                    .all(|e| e.mood_uid != "mood-9")
            );
        } else {
            assert_eq!((preview.skipped, preview.repaired_links), (0, 0));
        }
        let original = preview.journal;
        assert_eq!(original.sessions.len(), 2);
        assert_eq!(original.weights[0].weight_kg, 81.6);
        assert_eq!(original.active_fast().unwrap().plan_id, "18_6");
        let json = original.backup(NOW, "linux").unwrap();
        let copy = Journal::read_backup(&json).unwrap().journal;
        assert_eq!(copy.schema_version, 4);
        assert_eq!(copy.device, None);
        assert_eq!(copy.settings, original.settings);
        assert_eq!(copy.sessions, original.sessions);
        assert_eq!(copy.weights, original.weights);
        let mut original_mood = original.mood;
        original_mood.entries.sort_by_key(|e| {
            (
                e.date.clone(),
                e.minute_of_day,
                e.created_epoch_millis,
                e.uid.clone(),
            )
        });
        assert_eq!(copy.mood, original_mood);
        assert_eq!(
            copy.merged(&copy, NOW),
            copy.merged(&copy, NOW).merged(&copy, NOW)
        );
    }
}
#[test]
fn rejects_incompatible_or_unreadable_data() {
    for input in [
        "{}",
        r#"{"schemaVersion":5,"exportedAtEpochMillis":1}"#,
        r#"{"schemaVersion":4,"exportedAtEpochMillis":1,"weights":[{}]}"#,
        r#"{"exportedAtEpochMillis":1,"sessions":"oops"}"#,
    ] {
        assert!(Journal::read_backup(input.as_bytes()).is_err());
    }
}
#[test]
fn timer_survives_restart_and_short_fast_undo() {
    let mut j = Journal::fresh();
    j.start_fast(NOW).unwrap();
    assert!(j.start_fast(NOW + 1).is_err());
    j = Journal::read_backup(&j.backup(NOW, "ios").unwrap())
        .unwrap()
        .journal;
    let active = j.end_fast(NOW + 9 * HR).unwrap();
    assert!(j.sessions.is_empty());
    j.save_fast(active, None, NOW + 9 * HR).unwrap();
    j.end_fast(NOW + 10 * HR).unwrap();
    assert_eq!(j.sessions.len(), 1);
    assert!(j.active_fast().is_none());
    assert!(j.fasts_csv().unwrap().ends_with(",36000\n"));
}
#[test]
fn overnight_and_goal_count_distinct_days() {
    let now = 1_741_050_000_000;
    let mut j = Journal::fresh();
    let mut entry = j.new_entry(now, 0).unwrap();
    assert_eq!(entry.date, "2025-03-03");
    assert_eq!(entry.minute_of_day, 1439);
    entry.mood_uid = "mood-4".into();
    entry.activity_uids.push(j.mood.activities[0].uid.clone());
    j.save_entry(entry.clone(), now, 0).unwrap();
    entry.uid = j.new_entry(now, 0).unwrap().uid;
    j.save_entry(entry.clone(), now, 0).unwrap();
    assert_eq!(j.new_entry(now, 0).unwrap().date, "2025-03-04");
    let goal = Goal {
        uid: "goal1".into(),
        activity_uid: entry.activity_uids[0].clone(),
        start_date: entry.date,
        repeat: "weekly".into(),
        times: 3,
        ..Default::default()
    };
    j.save_goal(goal.clone(), now).unwrap();
    let p = &j.periods(&goal, "2025-03-04").unwrap()[0];
    assert_eq!((p.done, p.needed, p.finished), (1, 3, false));
}

#[test]
fn trend_projection_and_streak_respect_distinct_timestamps() {
    let mut j = Journal::fresh();
    let day = 24 * HR;
    let now = 1_741_050_000_000;
    for i in 0..=2 {
        let ms = now + i * day;
        j.start_fast(ms).unwrap();
        j.end_fast(ms + 16 * HR).unwrap();
        j.save_weight(82. - i as f64, ms, ms).unwrap();
    }
    assert!(j.save_weight(f64::NAN, now, now).is_err());
    j.settings.target_weight_kg = Some(79.);
    let trends = j.trends("2025-03-07", 7, |_| 0).unwrap();
    assert_eq!(trends.reached_target, 3);
    assert_eq!(trends.streak, 3);
    assert_eq!(trends.projected_target_ms, Some(now + day * 3));
    assert_eq!(trends.weight_change_kg, Some(-2.));
    assert_eq!(trends.total_seconds, 3 * 16 * 3600);
}

#[test]
fn trends_include_both_local_boundaries_and_exclude_other_days() {
    let mut j = Journal::fresh();
    // 01:00 UTC on March 4 falls on March 3 at UTC−8.
    let first = 1_741_050_000_000;
    for i in [-1, 0, 6, 7] {
        let ms = first + i * 24 * HR;
        j.start_fast(ms).unwrap();
        j.end_fast(ms + 16 * HR).unwrap();
        j.save_weight(80. + i as f64, ms, ms).unwrap();
        let mut entry = j.new_entry(ms, -480).unwrap();
        entry.mood_uid = "mood-4".into();
        j.save_entry(entry, ms, -480).unwrap();
    }
    let r = j.trends("2025-03-09", 7, |_| -480).unwrap();
    assert_eq!(
        (r.completed, r.logged_days, r.mood_counts["mood-4"]),
        (2, 2, 2)
    );
    assert_eq!((r.latest_kg, r.weight_change_kg), (Some(86.), Some(6.)));
}

#[test]
fn preserves_legacy_short_fasts_and_prefers_shortest_on_overlap() {
    let mut journal = Journal::fresh();
    journal.start_fast(NOW).unwrap();
    let mut copy = journal.clone();
    copy.end_fast(NOW + 12 * HR).unwrap();
    journal.mood.moods[0].name = "great".into();
    journal.mood.moods[0].updated_epoch_millis = 9;
    copy.mood.moods[0].updated_epoch_millis = 8;
    let merged = journal.merged(&copy, NOW + 24 * HR);
    assert_eq!(merged.sessions, copy.sessions);
    assert_eq!(merged.mood.moods[0].name, "great");
    let legacy=Journal::read_backup(br#"{"schemaVersion":3,"exportedAtEpochMillis":1000,"sessions":[{"planId":"16_8","planName":"16:8","targetSeconds":57600,"startEpochMillis":1000,"endEpochMillis":2000}],"weights":[{"weightKg":5,"recordedEpochMillis":1000,"createdEpochMillis":1000}]}"#).unwrap();
    assert_eq!(legacy.skipped, 1);
    assert_eq!(legacy.journal.sessions.len(), 1);
}
