use super::*;
use rune::{Env, Key, KeyEvent, Runtime};
use tempfile::tempdir;

fn open(s: State, width: f32) -> Runtime<State> {
    let mut rt = Runtime::new(
        s,
        |s, _| {
            let theme = Theme::new(true);
            if s.page == Page::Welcome {
                welcome(s, theme)
            } else {
                today(s, theme)
            }
        },
        (width, 700.),
        Env::new(true, 1.),
    );
    rt.frame(0.);
    rt
}

fn tap(rt: &mut Runtime<State>, key: &str) {
    rt.frame(0.15);
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
    assert!((0.0..700.).contains(&y), "{key} offscreen");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
}
fn write(rt: &mut Runtime<State>, value: &str) {
    tap(rt, "moment-input");
    rt.key(KeyEvent::from(Key::Text(value.into())));
    rt.frame(0.02);
}

#[test]
fn capture_in_setup_check_in_later_on_today_and_keep_both_markdown_files() {
    for width in [360., 1120.] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Welcome);
        s.input = TextEdit::new("Sunny");
        let mut rt = open(s, width);
        write(&mut rt, "  Walk to the library  ");
        assert!(rt.state.notes.is_empty());
        tap(&mut rt, "moment-save");
        assert_eq!(rt.state.page, Page::Welcome);
        assert_eq!(rt.state.input.text, "Sunny");
        assert_eq!(
            fresh_focus(&rt.state).as_deref(),
            Some("Walk to the library")
        );
        let first = rt.state.notes[0].clone();
        assert!(first.body.ends_with("\n\nWalk to the library\n"));
        assert!(
            sakina_assistant::camel::agent::note_privacy(&first.path, &first.body)
                >= sakina_assistant::camel::Privacy::Sensitive
        );
        let mut rt = open(State::open(root.path()).unwrap(), width);
        tap(&mut rt, "moment-check");
        write(&mut rt, "I took the long way.");
        assert_eq!(rt.state.fresh_notes().unwrap().len(), 1);
        tap(&mut rt, "moment-save");
        assert!(rt.find("moment-save").is_none());
        assert!(rt.find("moment-check").is_none());
        let reopened = State::open(root.path()).unwrap();
        assert_eq!(reopened.notes.len(), 2);
        assert_eq!(
            entry(&reopened.notes, &title(&reopened.day(), true)),
            Some("I took the long way.")
        );
        assert!(reopened.notes.contains(&first));
        assert!(rt.take_url_requests().is_empty());
    }
}

#[test]
fn edited_focus_is_not_sent_to_graph_or_used_by_a_stale_check_in() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    let name = title(&s.day(), false);
    s.write_note(&name, "Read poetry").unwrap();
    let mut rt = open(s, 390.);
    tap(&mut rt, "moment-check");
    write(&mut rt, "Read one page");
    let file = rt.state.vault().join(format!("{name}.md"));
    let replacement = format!("# {name}\n\nRead novels\n\nPrivate paragraph.\n");
    std::fs::write(&file, &replacement).unwrap();
    assert!(fresh_focus(&rt.state).is_none());
    tap(&mut rt, "moment-save");
    assert_eq!(rt.state.notice, CHANGED);
    assert_eq!(rt.state.moment.draft.text, "Read one page");
    assert_eq!(std::fs::read_to_string(file).unwrap(), replacement);
    let reopened = State::open(root.path()).unwrap();
    assert_eq!(reopened.notes.len(), 1);
    assert_eq!(fresh_focus(&reopened).as_deref(), Some("Read novels"));
}

#[test]
fn stale_writes_revocation_and_examples_cannot_create_or_overwrite_a_note() {
    let root = tempdir().unwrap();
    let mut a = State::open(root.path()).unwrap();
    let mut b = State::open(root.path()).unwrap();
    let name = title(&a.day(), false);
    a.moment.draft = TextEdit::new("First thought");
    assert!(save(&mut a, &name, "Stale preview").is_err());
    assert!(save(&mut a, "Journal 1900-01-01 - Focus", "First thought").is_err());
    b.set_plugin("notes", false).unwrap();
    assert!(save(&mut a, &name, "First thought").is_err());
    assert!(a.fresh_notes().unwrap().is_empty());
    b.set_plugin("notes", true).unwrap();
    b.write_note(&name, "Already written").unwrap();
    assert!(save(&mut a, &name, "First thought").is_err());
    assert_eq!(
        entry(&a.fresh_notes().unwrap(), &name),
        Some("Already written")
    );
    a.navigate(Page::Settings);
    assert!(a.moment.draft.text.is_empty());
    a.example();
    assert!(focus(&a).is_none());
    assert!(open(a, 390.).find("moment-start").is_none());
}

#[test]
fn carrying_a_thought_forward_previews_the_line_and_cancel_drops_it() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    let day = chrono::NaiveDate::parse_from_str(&s.day(), "%F")
        .unwrap()
        .pred_opt()
        .unwrap();
    s.write_note(&title(&day.to_string(), false), "Call the library")
        .unwrap();
    let mut rt = open(s, 390.);
    tap(&mut rt, "moment-start");
    tap(&mut rt, "moment-yesterday");
    assert_eq!(rt.state.moment.draft.text, "Call the library");
    assert!(focus(&rt.state).is_none());
    tap(&mut rt, "moment-cancel");
    assert!(rt.state.moment.draft.text.is_empty());
    assert_eq!(rt.state.fresh_notes().unwrap().len(), 1);
}

#[test]
fn prompt_uses_local_time_and_never_copies_a_calendar_title_or_infers_availability() {
    let root = tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.now = chrono::DateTime::parse_from_rfc3339("2026-03-09T13:00:00Z")
        .unwrap()
        .timestamp_millis();
    s.zone = chrono_tz::America::New_York;
    s.data.rhythm.calendar = true;
    let fallback = prompt(&s);
    assert!(fallback.contains("9:00 AM"));
    s.plan.next = Some(sakina_planner::Event {
        id: "demo".into(),
        title: "Private event".into(),
        start: s.now + 15 * 60_000,
        end: None,
        source: "test".into(),
        busy: true,
        all_day: false,
    });
    let next = prompt(&s);
    assert!(next.contains("9:15 AM"));
    assert!(!next.contains("Private") && !next.contains("free"));
    s.data.rhythm.calendar = false;
    assert_eq!(prompt(&s), fallback);
    assert!(line("one\ntwo").is_none());
    assert!(line(&"界".repeat(181)).is_none());
    assert!(line(&"界".repeat(180)).is_some());
}

#[test]
fn returning_from_the_editor_refreshes_the_focus() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    s.navigate(Page::Today);
    let name = title(&s.day(), false);
    s.write_note(&name, "Walk").unwrap();
    let file = s.vault().join(format!("{name}.md"));
    std::fs::write(file, format!("# {name}\n\nCall a friend\n")).unwrap();
    refocus(&mut s);
    assert_eq!(focus(&s).as_deref(), Some("Call a friend"));
}

#[test]
fn empty_plan_opens_task_capture_and_respects_a_focus_draft() {
    for width in [360., 1120.] {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Today);
        let mut rt = Runtime::new(s, view, (width, 1100.), Env::new(true, 1.));
        rt.frame(0.);
        tap(&mut rt, "moment-start");
        rt.key(KeyEvent::from(Key::Text("Keep this".into())));
        rt.frame(0.05);
        tap(&mut rt, "plan-add-task");
        assert_eq!(rt.state.page, Page::Today);
        assert_eq!(rt.state.moment.draft.text, "Keep this");
        tap(&mut rt, "moment-cancel");
        tap(&mut rt, "plan-add-task");
        assert_eq!(rt.state.page, Page::Tasks);
        rt.key(KeyEvent::from(Key::Text("Call".into())));
        rt.frame(0.05);
        assert_eq!(rt.state.input.text, "Call");
    }
}
