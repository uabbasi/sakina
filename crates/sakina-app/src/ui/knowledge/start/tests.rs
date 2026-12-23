use super::*;
use rune::{Env, Key, KeyEvent, Runtime};
use tempfile::tempdir;

fn tap(rt: &mut Runtime<State>, key: &str) {
    rt.frame(0.15);
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("missing {key} ({})", rt.state.notice));
    assert!((0.0..820.).contains(&y), "{key} offscreen at {y}");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
}

#[test]
fn first_thought_to_linked_day_without_an_account_or_study() {
    for width in [393., 1120.] {
        let app = tempdir().unwrap();
        let folder = tempdir().unwrap();
        let mut s = State::open(app.path()).unwrap();
        onboarding::first_run(&mut s);
        s.input = TextEdit::new("Sunny");
        let mut rt = Runtime::new(s, crate::ui::view, (width, 820.), Env::new(true, 1.));
        rt.frame(0.);
        tap(&mut rt, "welcome-moment");
        tap(&mut rt, "moment-input");
        rt.key(KeyEvent::from(Key::Text("Walk to the library".into())));
        rt.frame(0.02);
        tap(&mut rt, "moment-save");
        tap(&mut rt, "welcome-build");
        tap(&mut rt, "start-pick-0");
        assert!(rt.find("start-folder").is_some());
        // Supply the same directory a user would hand back through the native picker.
        open(&mut rt.state, folder.path().to_owned()).unwrap();
        rt.invalidate();
        tap(&mut rt, "start-preview");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
        tap(&mut rt, "start-save");
        let day = rt.state.day();
        let path = format!("Days/{day}.md");
        let md = fs::read_to_string(folder.path().join(&path)).unwrap();
        assert!(md.contains("Walk to the library") && md.contains("[[Me]]"));
        assert!(
            !fs::read_to_string(folder.path().join("Me.md"))
                .unwrap()
                .contains("Sunny")
        );
        tap(&mut rt, "start-read");
        assert_eq!(rt.state.page, Page::Knowledge);
        assert_eq!(rt.state.knowledge.current().unwrap().path, path);
        assert!(rt.state.knowledge.pane == Pane::Note);
        assert!(rt.take_url_requests().is_empty());
        let mut again = State::open(app.path()).unwrap();
        onboarding::first_run(&mut again);
        assert_ne!(again.page, Page::Welcome);
        assert_eq!(again.onboarding.name(), "Sunny");
        assert!(!app.path().join("study.json").exists());
        assert!(again.knowledge.folder.is_none());
    }
}

fn prepared() -> (TempDir, TempDir, State, String) {
    let app = tempdir().unwrap();
    let folder = tempdir().unwrap();
    let mut s = State::open(app.path()).unwrap();
    s.navigate(Page::Today);
    s.write_note(&format!("Journal {} - Focus", s.day()), "Take a walk")
        .unwrap();
    assert!(available(&s));
    onboarding::build(&mut s).unwrap();
    let row = candidates(&s, false).pop().unwrap();
    toggle(&mut s, &row).unwrap();
    assert!(preview(&mut s).is_err());
    assert!(open(&mut s, app.path().to_owned()).is_err());
    open(&mut s, folder.path().to_owned()).unwrap();
    preview(&mut s).unwrap();
    let digest = s
        .knowledge
        .starter
        .preview
        .as_ref()
        .unwrap()
        .1
        .digest
        .clone();
    (app, folder, s, digest)
}

#[test]
fn another_editor_changes_the_graph_and_a_fresh_preview_recovers() {
    let (_app, folder, mut s, digest) = prepared();
    let me = folder.path().join("Me.md");
    fs::write(&me, "# Morgan\n").unwrap();
    assert!(save(&mut s, &digest).is_err());
    assert!(s.knowledge.starter.preview.is_none());
    assert_eq!(s.knowledge.current().unwrap().name, "Morgan");
    preview(&mut s).unwrap();
    let fresh = s
        .knowledge
        .starter
        .preview
        .as_ref()
        .unwrap()
        .1
        .digest
        .clone();
    assert_ne!(fresh, digest);
    save(&mut s, &fresh).unwrap();
    assert_eq!(fs::read_to_string(me).unwrap(), "# Morgan\n");
    assert!(day_note(&s).is_some());
    assert!(save(&mut s, &fresh).is_err());
}

#[test]
fn changed_focus_revoked_feature_or_abandoned_setup_cannot_write() {
    for case in 0..4 {
        let (app, folder, mut s, digest) = prepared();
        match case {
            0 => fs::write(
                s.vault().join(format!("Journal {} - Focus.md", s.day())),
                "# Edited\n\nNew plan\n",
            )
            .unwrap(),
            1 => State::open(app.path())
                .unwrap()
                .set_plugin("notes", false)
                .unwrap(),
            2 => s.navigate(Page::Today),
            _ => {
                assert!(save(&mut s, "another-preview").is_err());
            }
        }
        assert!(save(&mut s, &digest).is_err());
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }
}

#[test]
fn timed_entries_belong_to_their_start_date_and_save_no_provider_ids() {
    let app = tempdir().unwrap();
    let folder = tempdir().unwrap();
    let s = State::open(app.path()).unwrap();
    let mut rows = vec![];
    let mut event = sakina_planner::Event {
        id: "private-id".into(),
        title: "Reading club".into(),
        source: "Private calendar".into(),
        start: s.now - 2 * 86_400_000,
        end: Some(s.now),
        busy: true,
        all_day: false,
    };
    calendar(&mut rows, &s, &[event.clone()], CalendarSource::Apple);
    assert!(rows.is_empty());
    event.all_day = true;
    calendar(&mut rows, &s, &[event.clone()], CalendarSource::Apple);
    event.all_day = false;
    event.start = s.now;
    event.title = "Walk".into();
    calendar(&mut rows, &s, &[event], CalendarSource::Google);
    assert_eq!(rows.len(), 2);
    let change = Change::Start {
        date: s.day(),
        items: rows.into_iter().map(|r| r.item).collect(),
    };
    let plan = Graph::open(folder.path())
        .unwrap()
        .preview(&change)
        .unwrap();
    assert!(
        plan.summary.contains("All day")
            && plan.summary.contains("Apple")
            && plan.summary.contains("Google")
    );
    assert!(!plan.summary.contains("private-id") && !plan.summary.contains("Private calendar"));
}

#[test]
fn opening_the_graph_cannot_discard_a_check_in_draft() {
    let app = tempdir().unwrap();
    let mut s = State::open(app.path()).unwrap();
    s.navigate(Page::Today);
    s.write_note(&format!("Journal {} - Focus", s.day()), "Take a walk")
        .unwrap();
    let mut rt = Runtime::new(s, crate::ui::view, (1120., 820.), Env::new(true, 1.));
    rt.frame(0.);
    assert!(rt.find("today-graph").is_some());
    tap(&mut rt, "moment-check");
    tap(&mut rt, "moment-input");
    rt.key(KeyEvent::from(Key::Text("Went round the park".into())));
    rt.frame(0.02);
    assert!(rt.find("today-graph").is_none());
    assert!(onboarding::build(&mut rt.state).is_err());
    assert_eq!(rt.state.page, Page::Today);
    tap(&mut rt, "moment-save");
    assert!(
        rt.state
            .fresh_notes()
            .unwrap()
            .iter()
            .any(|n| n.body.contains("Went round the park"))
    );
    assert!(rt.find("today-graph").is_some());
}
