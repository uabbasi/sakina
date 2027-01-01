use super::*;
use chrono::TimeZone;

fn setup() -> (tempfile::TempDir, State) {
    let root = tempfile::tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.zone = chrono_tz::UTC;
    (root, s)
}

#[test]
fn custom_plan_updates_current_fast_without_resetting_the_clock() {
    let (root, mut s) = setup();
    s.update(|d, now| d.journal.start_fast(now - 90_000))
        .unwrap();
    let start = s.data.journal.active_fast().unwrap().start_epoch_millis;
    for bad in ["", "29", "10081", "1.5"] {
        s.daybook.custom = TextEdit::new(bad);
        assert!(choose_custom(&mut s).is_err());
    }
    s.daybook.custom = TextEdit::new("985");
    choose_custom(&mut s).unwrap();
    let j = State::open(root.path()).unwrap().data.journal;
    assert_eq!(j.settings.plan().2, 985);
    assert_eq!(j.active_fast().unwrap().start_epoch_millis, start);
    assert_eq!(j.active_fast().unwrap().target_seconds, 985 * 60);
}

#[test]
fn dates_preserve_original_precision_and_reject_nonexistent_or_ambiguous_wall_times() {
    let (_root, mut s) = setup();
    s.zone = chrono_tz::America::Los_Angeles;
    let at = chrono_tz::UTC
        .with_ymd_and_hms(2025, 11, 2, 8, 30, 34)
        .unwrap()
        .timestamp_millis()
        + 56;
    assert_eq!(instant(&s, "2025-11-02 01:30", Some(at)).unwrap(), at);
    for wall in ["2025-11-02 01:30", "2025-03-09 02:30", "nonsense"] {
        assert!(instant(&s, wall, None).is_err());
    }
}

#[test]
fn notes_decode_entities_lists_and_breaks_without_reparsing_literal_markup() {
    assert_eq!(
        note::plain("<p>Tea &amp; &#x2615;</p><ol><li>A</li><li>B</li></ol><b>&lt;br&gt;</b>"),
        "Tea & ☕\n1. A\n2. B\n<br>"
    );
    assert_eq!(
        note::store("a < b & c > d\nnext"),
        "a &lt; b & c &gt; d<br>next"
    );
    assert_eq!(note::plain("1 < 2 &bogus;\r\n🫖"), "1 < 2 &bogus;\n🫖");
}

#[test]
fn imported_check_in_preserves_original_markup_and_edit_protection() {
    let (root, mut s) = setup();
    let mut e = s.data.journal.new_entry(s.now - 86_400_000, 0).unwrap();
    e.note_html = "<div><strong>Kept</strong><br/>line 2</div>".into();
    e.mood_uid = "mood-2".into();
    e.source = "daylio".into();
    e.imported_epoch_millis = Some(s.now - 1000);
    e.created_epoch_millis = s.now - 1000;
    e.updated_epoch_millis = s.now - 1000;
    s.data.journal.mood.entries.push(e.clone());
    entry::open(&mut s, Some(&e)).unwrap();
    s.daybook.form.entry.mood_uid = "mood-4".into();
    s.daybook.form.entry.favorite = true;
    save(&mut s).unwrap();
    let j = State::open(root.path()).unwrap().data.journal;
    assert_eq!(j.mood.entries.len(), 1);
    let saved = &j.mood.entries[0];
    assert!(saved.protected() && saved.favorite);
    assert_eq!(saved.note_html, e.note_html);
    assert_eq!(saved.uid, e.uid);
    entry::open(&mut s, Some(saved)).unwrap();
    s.daybook.form.note = TextEdit::new("New\n<body>");
    save(&mut s).unwrap();
    assert_eq!(
        s.data.journal.mood.entries[0].note_html,
        "New<br>&lt;body&gt;"
    );
}

#[test]
fn check_in_stages_activities_and_scale_values_until_valid_save() {
    let (_root, mut s) = setup();
    let j = &mut s.data.journal;
    j.mood.scales.push(sakina_daybook::Scale {
        uid: "sleep".into(),
        name: "Sleep".into(),
        r#type: "time".into(),
        ..Default::default()
    });
    s.mood = "mood-4".into();
    entry::open(&mut s, None).unwrap();
    s.daybook.form.search = TextEdit::new("Swimming");
    entry::add(&mut s).unwrap();
    s.daybook
        .form
        .scales
        .insert("sleep".into(), TextEdit::new("1441"));
    assert!(save(&mut s).is_err());
    assert!(
        !s.data
            .journal
            .mood
            .activities
            .iter()
            .any(|a| a.name == "Swimming")
    );
    s.daybook
        .form
        .scales
        .insert("sleep".into(), TextEdit::new("525"));
    save(&mut s).unwrap();
    let h = &s.data.journal.mood;
    let swim = h.activities.iter().find(|a| a.name == "Swimming").unwrap();
    assert_eq!(h.entries[0].activity_uids, std::slice::from_ref(&swim.uid));
    assert_eq!(h.entries[0].scale_values["sleep"], 525);
}

#[test]
fn repeating_goals_archive_and_restart_as_distinct_periods() {
    let (_root, mut s) = setup();
    s.activities = vec![s.data.journal.mood.activities[0].uid.clone()];
    goals::open(&mut s, None).unwrap();
    s.daybook.form.goal.repeat = "weekly".into();
    s.daybook.form.value = TextEdit::new("7");
    assert!(save(&mut s).is_err());
    s.daybook.form.value = TextEdit::new("3");
    s.daybook.form.hidden = true;
    save(&mut s).unwrap();
    let g = s.data.journal.mood.goals[0].clone();
    assert_eq!(g.times, 3);
    assert!(
        s.data
            .journal
            .settings
            .goals_hidden_from_today
            .contains(&g.uid)
    );
    goals::open(&mut s, Some(&g)).unwrap();
    assert!(remove(&mut s).is_err());
    s.daybook.form.confirm = true;
    remove(&mut s).unwrap();
    let archived = s.data.journal.mood.goals[0].clone();
    assert!(archived.archived);
    goals::open(&mut s, Some(&archived)).unwrap();
    save(&mut s).unwrap();
    assert_eq!(s.data.journal.mood.goals.len(), 2);
    assert_ne!(s.data.journal.mood.goals[1].uid, g.uid);
}

#[test]
fn stale_edits_and_unconfirmed_deletions_leave_records_intact() {
    let (_root, mut s) = setup();
    s.update(|d, now| d.journal.save_weight(72.345, now - 90000, now))
        .unwrap();
    let old = s.data.journal.weights[0].clone();
    records::weight(&mut s, Some(&old)).unwrap();
    assert!(remove(&mut s).is_err());
    save(&mut s).unwrap();
    assert_eq!(s.data.journal.weights[0], old);
    records::weight(&mut s, Some(&old)).unwrap();
    s.data.journal.weights[0].weight_kg = 73.;
    s.daybook.form.confirm = true;
    assert!(remove(&mut s).is_err());
    assert!(save(&mut s).is_err());
    assert_eq!(s.data.journal.weights[0].weight_kg, 73.);
}

#[test]
fn a_finished_fast_can_be_logged_edited_and_deleted_without_affecting_another() {
    let (_root, mut s) = setup();
    records::fast(&mut s, None).unwrap();
    save(&mut s).unwrap();
    let first = s.data.journal.sessions[0].clone();
    records::fast(&mut s, None).unwrap();
    assert!(save(&mut s).is_err());
    records::fast(&mut s, Some(&first)).unwrap();
    s.daybook.form.name = TextEdit::new("Updated");
    save(&mut s).unwrap();
    let edited = s.data.journal.sessions[0].clone();
    assert_eq!(edited.plan_name, "Updated");
    assert_eq!(edited.start_epoch_millis, first.start_epoch_millis);
    let stale = s.data.journal.clone();
    records::fast(&mut s, Some(&edited)).unwrap();
    s.daybook.form.confirm = true;
    remove(&mut s).unwrap();
    assert!(s.data.journal.sessions.is_empty());
    assert!(s.data.journal.merged(&stale, s.now).sessions.is_empty());
}

#[test]
fn editing_current_goal_time_preserves_active_identity_and_no_implicit_end() {
    let (_root, mut s) = setup();
    s.update(|d, now| d.journal.start_fast(now - 3_600_000))
        .unwrap();
    let original = s.data.journal.active_fast().unwrap().clone();
    records::fast(&mut s, Some(&original)).unwrap();
    s.daybook.form.end =
        TextEdit::new(s.display(original.start_epoch_millis + 15 * 3_600_000, STAMP));
    save(&mut s).unwrap();
    let edited = s.data.journal.active_fast().unwrap();
    assert_eq!(edited.plan_id, "custom");
    assert_eq!(edited.start_epoch_millis, original.start_epoch_millis);
    assert_eq!(edited.created_epoch_millis, original.created_epoch_millis);
    assert_eq!(s.data.journal.sessions.len(), 1);
}

#[test]
fn cross_window_weight_edit_cannot_replace_a_later_save() {
    let (root, mut first) = setup();
    first
        .update(|d, now| d.journal.save_weight(68., now - 300_000, now))
        .unwrap();
    let original = first.data.journal.weights[0].clone();
    records::weight(&mut first, Some(&original)).unwrap();
    first.daybook.form.value = TextEdit::new("125");
    let mut second = State::open(root.path()).unwrap();
    second
        .update(|d, now| {
            d.journal
                .edit_weight(69., original.recorded_epoch_millis, now, Some(&original))
        })
        .unwrap();
    assert!(save(&mut first).is_err());
    assert_eq!(first.daybook.form.value.text, "125");
    assert_eq!(
        State::open(root.path()).unwrap().data.journal.weights[0].weight_kg,
        69.
    );
}

#[test]
fn today_quick_check_in_stays_compatible_with_the_activity_goal_shortcut() {
    let (_root, mut s) = setup();
    s.activities = vec![s.data.journal.mood.activities[0].uid.clone()];
    save_goal(&mut s).unwrap();
    s.mood = "mood-4".into();
    s.daybook.reflection = TextEdit::new("Quick note");
    save_entry(&mut s).unwrap();
    let h = &s.data.journal.mood;
    assert_eq!(h.entries[0].note_title, "Quick note");
    assert_eq!(h.entries[0].activity_uids[0], h.goals[0].activity_uid);
    assert_eq!(h.goals[0].weekdays, weekdays());
    assert!(s.daybook.reflection.text.is_empty() && s.mood.is_empty() && s.activities.is_empty());
}

#[test]
fn today_only_offers_visible_goals_and_preserves_them_in_daybook() {
    let (_dir, mut s) = setup();
    let theme = Theme::new(false);
    assert!(today_goals(&s, theme).is_none());
    enable(&mut s).unwrap();
    let id = s.data.journal.mood.activities[0].uid.clone();
    s.activities = vec![id.clone()];
    save_goal(&mut s).unwrap();
    assert!(today_goals(&s, theme).is_some());
    s.navigate(Page::Today);
    assert_eq!(s.activities, std::slice::from_ref(&id));
    s.mood = "mood-4".into();
    save_entry(&mut s).unwrap();
    let e = s.data.journal.mood.entries.last().unwrap();
    assert_eq!(e.date, s.day());
    assert!(e.activity_uids.contains(&id));
    s.data
        .journal
        .settings
        .goals_hidden_from_today
        .push(s.data.journal.mood.goals[0].uid.clone());
    assert!(today_goals(&s, theme).is_none());
}

#[test]
fn every_default_activity_uses_its_daybook_symbol() {
    let icons = art::icons();
    assert!(icons.windows(2).all(|pair| pair[0].name < pair[1].name));
    let journal = sakina_daybook::Journal::fresh();
    assert!(!journal.mood.activities.is_empty());
    for activity in journal.mood.activities {
        assert!(
            art::activity_icon(&activity.icon).is_some(),
            "{}",
            activity.name
        );
    }
    assert!(art::activity_icon("custom-unknown").is_none());
}
