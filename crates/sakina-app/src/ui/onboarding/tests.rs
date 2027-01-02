use super::*;
use rune::{Env, Key, KeyEvent, Runtime};
use tempfile::tempdir;

fn start(path: &std::path::Path, width: f32) -> Runtime<State> {
    let mut s = State::open(path).unwrap();
    first_run(&mut s);
    let mut rt = Runtime::new(s, super::super::view, (width, 820.), Env::new(true, 1.));
    rt.frame(0.);
    rt
}

fn tap(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
    assert!((0.0..820.).contains(&y), "{key} is offscreen ({x},{y})");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
}

// The shared service is only linked on Mac and Linux.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn web_cli_and_native_resume_the_same_work() {
    use serde_json::json;
    let dir = tempdir().unwrap();
    let service = sakina_service::Service::open(dir.path(), None, false).unwrap();
    let edit = |method, p| {
        service
            .call(method, p, Some(&service.revision().unwrap()))
            .unwrap()
    };
    edit("mode.set", json!({"mode":"learning"}));
    let mut rt = start(dir.path(), 375.);
    assert_eq!(rt.state.page, Page::Home);
    assert_eq!(rt.state.onboarding.look(), Look::Folio);
    tap(&mut rt, "new-assignment");
    tap(&mut rt, "due-1");
    assert!(rt.state.body.text.parse::<chrono::NaiveDate>().is_ok());
    tap(&mut rt, "due-1");
    assert!(rt.state.body.text.is_empty());
    rt.state.school.course = TextEdit::new("Chemistry");
    rt.state.input = TextEdit::new("Chemistry lab");
    rt.state.body = TextEdit::new("2027-02-30");
    tap(&mut rt, "home-add");
    assert!(rt.state.tasks.is_empty());
    assert_eq!(rt.state.input.text, "Chemistry lab");
    rt.state.body = TextEdit::new("2027-02-12");
    tap(&mut rt, "home-add");
    let task = edit("home", json!({}))["data"]["tasks"][0].clone();
    assert_eq!(task["deadline"], "2027-02-12");
    assert_eq!(
        task["title"],
        "School · Chemistry · Chemistry lab due 2027-02-12"
    );
    assert!(rt.find("new-assignment").is_some());
    tap(&mut rt, "due-1");
    assert!(rt.find("toggle-0").is_none());
    tap(&mut rt, "whole-week");
    assert!(rt.find("toggle-0").is_some());
    choose(&mut rt.state, Look::Pace).unwrap();
    assert_eq!(edit("home", json!({}))["data"]["mode"], "Pace");
    edit("focus.set", json!({"action":"start","id":task["id"]}));
    let mut resumed = start(dir.path(), 375.);
    assert_eq!(
        resumed.state.data.focus_task.as_deref(),
        task["id"].as_str()
    );
    tap(&mut resumed, "focus-stop");
    assert!(edit("home", json!({}))["data"]["focus"].is_null());
    edit("mode.set", json!({"mode":"Compass"}));
    edit(
        "finance.expense",
        json!({"category":"Lunch","amount":"12.65"}),
    );
    let mut money = start(dir.path(), 375.);
    tap(&mut money, "budget-edit");
    money.state.finance_view.budget_input = Some(TextEdit::new("15"));
    money.invalidate();
    money.frame(0.15);
    tap(&mut money, "save-budget");
    assert!(
        money.state.data.finance.monthly_budget.is_some(),
        "{} {:?}",
        money.state.notice,
        money.state.page
    );
    assert_eq!(
        edit("home", json!({}))["data"]["finance"]["spending"]["left"],
        "2.35"
    );
    assert_eq!(
        money.state.data.finance.transactions[0].amount.cents(),
        -1265
    );
    assert!(money.state.data.focus.is_none());
}

#[test]
fn each_other_mode_starts_on_its_own_work_and_reopens_there() {
    for (mode, control) in [
        (Look::Pace, "home-add"),
        (Look::Folio, "question"),
        (Look::Rhythm, "mood-1"),
        (Look::Compass, "expense-amount"),
    ] {
        let dir = tempdir().unwrap();
        let mut rt = start(dir.path(), 360.);
        tap(&mut rt, &format!("look-{}", mode.theme_name()));
        for view in [&rt, &start(dir.path(), 360.)] {
            assert_eq!(view.state.page, Page::Home);
            assert_eq!(view.state.onboarding.look(), mode);
            assert_eq!(
                plugins::pages(&view.state)[1].0,
                match mode {
                    Look::Pace | Look::Folio => Page::Tasks,
                    Look::Rhythm => Page::Daybook,
                    Look::Compass => Page::Finance,
                    Look::Still => unreachable!(),
                }
            );
            assert!(view.find(control).is_some(), "{mode:?}");
            assert!(view.find("home-note").is_none());
        }
    }
}

#[test]
fn one_action_opens_the_real_editor_before_optional_setup() {
    for (width, height, top, bottom) in [
        (360., 640., 24., 24.),
        (393., 852., 59., 34.),
        (760., 640., 0., 0.),
        (1120., 780., 0., 0.),
    ] {
        let dir = tempdir().unwrap();
        let mut state = State::open(dir.path()).unwrap();
        first_run(&mut state);
        let mut rt = Runtime::new(
            state,
            super::super::view,
            (width, height),
            Env::new(false, 1.),
        );
        rt.set_safe_area([top, 0., bottom, 0.]);
        rt.frame(0.);
        for key in [
            "welcome-example",
            "welcome-write",
            "first-title",
            "welcome-name",
            "welcome-without-ai",
            "welcome-next",
            "pilot-about",
            "input",
        ] {
            assert!(rt.find(key).is_none(), "unexpected {key}");
        }
        let elements = rt.elements();
        let element = |key: &str| {
            elements
                .iter()
                .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
                .unwrap()
        };
        #[cfg(target_os = "macos")]
        assert!(element("welcome-title").rect[0] >= MAC_TITLE_INSET);
        for key in [
            "welcome-start",
            "look-Pace",
            "look-Folio",
            "look-Rhythm",
            "look-Compass",
        ] {
            let [x, y, w, h] = element(key).rect;
            assert!(
                x >= 0. && x + w <= width && y >= top && y + h <= height - bottom && h >= 44.,
                "{key} at {x},{y} {w}×{h} on {width}×{height}"
            );
        }
        assert_eq!(
            element("look-Folio").label.as_deref(),
            Some("Learning · Practice a question")
        );
        let control = element("welcome-start");
        assert_eq!(
            control.label.as_deref(),
            Some("Notes · Write in today’s note")
        );
        assert_eq!(
            elements
                .iter()
                .filter(|e| e.focusable && !e.exiting)
                .count(),
            7
        );
        let [x, y, w, h] = control.rect;
        assert!(control.focusable && !control.disabled);
        assert!(
            x >= 0. && x + w <= width && y >= top && y + h <= height - bottom && h >= 44.,
            "{:?} on {width} by {height}",
            control.rect
        );
        rt.set_system_text_scale(1.5);
        rt.frame(0.1);
        let home = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("welcome-skip"))
            .unwrap();
        assert!(
            home.rect[0] >= 0. && home.rect[0] + home.rect[2] <= width,
            "{:?}",
            home.rect
        );
        tap(&mut rt, "welcome-start");
        assert!(rt.state.body.focused);
        assert!(rt.find("welcome-example").is_none());
        assert!(rt.find("welcome-options").is_none());
        let mut rt = start(dir.path(), width);
        tap(&mut rt, "welcome-options");
        assert!(rt.find("pilot-about").is_some());
        assert!(rt.find("look-Calm").is_none());
        assert!(rt.find("welcome-without-ai").is_none());
        tap(&mut rt, "welcome-look");
        for look in [Look::Pace, Look::Folio, Look::Still] {
            tap(&mut rt, &format!("look-{}", look.theme_name()));
            assert_eq!(rt.state.onboarding.look(), look);
        }
        assert!(!dir.path().join(KEY).exists());
        tap(&mut rt, "welcome-example");
        assert!(rt.state.demo);
        assert!(rt.take_url_requests().is_empty());
        assert!(!dir.path().join(KEY).exists());
    }
}

#[test]
fn sidebar_preserves_typing_and_pins_settings_below_modes() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 1120.);
    tap(&mut rt, "welcome-start");
    let (toggle, _) = rt.find("toggle-sidebar").unwrap();
    assert!(toggle < rt.find("files").unwrap().0);
    for key in [
        "nav-finance",
        "nav-daybook",
        "nav-tasks",
        "nav-today",
        "nav-knowledge",
        "nav-ask",
    ] {
        assert!(rt.find(key).is_none());
    }
    let footer = rt.find("nav-settings").unwrap().1;
    assert!(footer > rt.find("nav-notes").unwrap().1 + 200.);
    let mut previous = 0.;
    for mode in ["Calm", "Pace", "Folio", "Rhythm", "Compass"] {
        let y = rt.find(&format!("mode-{mode}")).unwrap().1;
        assert!(y > previous && y < footer);
        previous = y;
    }
    rt.key(Key::Text("First".into()).into());
    rt.frame(0.1);
    tap(&mut rt, "toggle-sidebar");
    assert!(rt.find("nav-notes").is_none() && rt.find("files").is_some());
    rt.key(Key::Text(" draft".into()).into());
    rt.frame(0.1);
    tap(&mut rt, "toggle-sidebar");
    assert!(rt.find("nav-notes").is_some());
    tap(&mut rt, "nav-settings");
    assert!(rt.find("settings-panel").is_some());
    tap(&mut rt, "settings-close");
    assert_eq!(rt.state.page, Page::Notes);
    assert_eq!(rt.state.body.text, "First draft");
    tap(&mut rt, "create");
    tap(&mut rt, "mode-Folio");
    assert_eq!(rt.state.page, Page::Home);
    assert!(rt.find("nav-notes").is_none());
    assert!(rt.find("nav-tasks").is_some());
    assert_eq!(
        State::open(dir.path()).unwrap().onboarding.look(),
        Look::Folio
    );
}

#[test]
fn first_note_opens_a_local_draft_and_feeds_tasks() {
    for width in [360., 1120.] {
        let dir = tempdir().unwrap();
        let mut rt = start(dir.path(), width);
        tap(&mut rt, "welcome-start");
        assert_eq!(rt.state.page, Page::Notes);
        assert!(rt.find("notes-write").is_some());
        assert_eq!(rt.state.input.text, format!("Day {}", rt.state.day()));
        assert!(rt.state.body.text.is_empty());
        assert!(rt.state.body.focused);
        assert!(assistant::search_only(&rt.state));
        assert!(rt.state.notes.is_empty());
        rt.key(Key::Text("- [ ] Return the library books".into()).into());
        rt.frame(0.05);
        assert!(rt.find("welcome-options").is_none());
        assert!(take_tour(&mut rt.state).is_err());
        assert!(!dir.path().join(KEY).exists());
        let path = format!("Day {}.md", rt.state.day());
        tap(&mut rt, "create");
        assert_eq!(rt.state.notes.len(), 1, "{}", rt.state.notice);
        assert_eq!(rt.state.notes[0].path, path);
        assert_eq!(rt.state.data.ai.route, Route::Paused);
        rt.update(|s, _| choose(s, Look::Pace).unwrap());
        rt.frame(0.1);
        if rt.find("nav-tasks").is_none() {
            tap(&mut rt, "nav-more");
        }
        tap(&mut rt, "nav-tasks");
        assert!(rt.find("note-check-0").is_some());
        assert!(rt.take_url_requests().is_empty());
        assert!(!dir.path().join("study.json").exists());
        let next = start(dir.path(), width);
        assert_eq!(next.state.page, Page::Home);
        assert_eq!(next.state.data.ai.route, Route::Paused);
    }
}

#[test]
fn skip_starts_on_notes_home_without_making_a_file() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 360.);
    tap(&mut rt, "welcome-skip");
    assert_eq!(rt.state.page, Page::Home);
    assert!(rt.find("jot").is_some() && rt.find("home-note").is_some());
    assert!(rt.find("quick-note").is_none());
    assert!(rt.state.notes.is_empty());
    assert_eq!(start(dir.path(), 360.).state.page, Page::Home);
}

#[test]
fn first_sentence_survives_backgrounding_and_continue_keeps_the_same_file() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 360.);
    tap(&mut rt, "welcome-start");
    let path = rt.state.vault().join(format!("Day {}.md", rt.state.day()));
    notes::recovery::flush(&mut rt.state).unwrap();
    assert!(!path.exists());
    rt.key(Key::Text("Ask Maya about the garden".into()).into());
    rt.frame(0.05);
    notes::recovery::flush(&mut rt.state).unwrap();
    rt.invalidate();
    rt.frame(0.06);
    assert!(rt.find("daily-saved").is_some());
    assert!(rt.state.body.focused);
    rt.key(Key::Text(".".into()).into());
    rt.frame(0.07);
    tap(&mut rt, "cancel-note");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "Ask Maya about the garden."
    );
    let mut rt = start(dir.path(), 360.);
    assert!(rt.find("daily-line").is_some());
    tap(&mut rt, "jot");
    notes::recovery::flush(&mut rt.state).unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "Ask Maya about the garden."
    );
    rt.key(Key::Text("Bring seeds.".into()).into());
    rt.frame(0.05);
    tap(&mut rt, "create");
    assert_eq!(
        std::fs::read_to_string(path).unwrap(),
        "Ask Maya about the garden.\nBring seeds."
    );
    assert_eq!(rt.state.notes.len(), 1);
}

#[test]
fn conflicting_daily_note_keeps_the_draft_private() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 360.);
    tap(&mut rt, "welcome-start");
    let path = rt.state.vault().join(format!("Day {}.md", rt.state.day()));
    rt.key(Key::Text("Mine".into()).into());
    rt.frame(0.05);
    std::fs::write(&path, "Other device").unwrap();
    assert!(notes::recovery::flush(&mut rt.state).is_err());
    assert_eq!(std::fs::read_to_string(path).unwrap(), "Other device");
    assert_eq!(rt.state.body.text, "Mine");
    assert!(State::open(dir.path()).unwrap().library.saved.pending);
}

#[test]
fn writing_from_welcome_preserves_existing_settings_and_pending_work() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    assistant::route(&mut s, Route::LocalFirst).unwrap();
    let mut rt = start(dir.path(), 1120.);
    tap(&mut rt, "welcome-start");
    assert_eq!(rt.state.data.ai.route, Route::LocalFirst);
    rt.state.input = TextEdit::new("Unfinished");
    rt.state.body = TextEdit::new("Before reopening");
    notes::recovery::flush(&mut rt.state).unwrap();
    let mut s = State::open(dir.path()).unwrap();
    first_run(&mut s);
    let mut rt = Runtime::new(s, super::super::view, (1120., 780.), Env::new(true, 1.));
    rt.frame(0.);
    tap(&mut rt, "welcome-start");
    assert_eq!(rt.state.body.text, "Before reopening");
    assert!(rt.state.notebook.editing());
    assert_eq!(rt.state.input.text, "Unfinished");
    assert_eq!(rt.state.data.ai.route, Route::LocalFirst);
}

#[test]
fn empty_canvas_is_optional_and_leaving_text_requires_a_choice() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 1120.);
    tap(&mut rt, "welcome-start");
    tap(&mut rt, "nav-home");
    assert_eq!(rt.state.page, Page::Home);
    assert_eq!(rt.state.data.ai.route, Route::Paused);
    assert!(rt.state.notes.is_empty());
    tap(&mut rt, "home-note");
    rt.key(Key::Text("Keep this".into()).into());
    rt.frame(0.05);
    tap(&mut rt, "cancel-note");
    tap(&mut rt, "keep-writing");
    assert_eq!(rt.state.body.text, "Keep this");
    tap(&mut rt, "create");
    tap(&mut rt, "back");
    tap(&mut rt, "new-note");
    rt.key(Key::Text("Another idea".into()).into());
    rt.frame(0.05);
    tap(&mut rt, "create");
    assert_eq!(rt.state.notes.len(), 2);
    assert!(rt.state.notes.iter().any(|n| n.path == "Another idea.md"));
    assert!(rt.state.notes.iter().any(|n| n.body.contains("Keep this")));
}

#[test]
fn opening_the_tour_cannot_discard_an_unsaved_thought() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 393.);
    tap(&mut rt, "welcome-options");
    tap(&mut rt, "welcome-skip");
    rt.update(|s, _| s.navigate(Page::Today));
    rt.frame(0.1);
    assert!(rt.find("example").is_some());
    tap(&mut rt, "moment-start");
    tap(&mut rt, "moment-input");
    rt.key(KeyEvent::from(Key::Text("Keep this line".into())));
    rt.frame(0.02);
    assert!(rt.find("example").is_none());
    assert!(take_tour(&mut rt.state).is_err());
    assert!(!rt.state.demo && rt.state.moment.has_draft());
    tap(&mut rt, "moment-cancel");
    tap(&mut rt, "example");
    assert!(rt.state.demo);
}

#[test]
fn settings_also_opens_the_tour_without_changing_the_profile() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 360.);
    tap(&mut rt, "welcome-options");
    tap(&mut rt, "welcome-skip");
    let profile = std::fs::read(dir.path().join(KEY)).unwrap();
    if rt.find("nav-more").is_some() {
        tap(&mut rt, "nav-more");
    }
    tap(&mut rt, "nav-settings");
    if rt.find("settings-list").is_some() && rt.find("appearance").is_none() {
        tap(&mut rt, "settings-General");
    }
    tap(&mut rt, "example");
    assert!(rt.state.demo);
    assert_eq!(std::fs::read(dir.path().join(KEY)).unwrap(), profile);
    assert!(rt.take_url_requests().is_empty());
}

#[test]
fn welcome_is_optional_and_can_be_revisited_at_both_sizes() {
    for width in [393., 1120.] {
        let dir = tempdir().unwrap();
        let mut rt = start(dir.path(), width);
        assert_eq!(rt.state.page, Page::Welcome);
        assert!(!dir.path().join(KEY).exists());
        tap(&mut rt, "welcome-options");
        tap(&mut rt, "welcome-name");
        rt.frame(0.02);
        assert!(rt.state.input.focused);
        rt.key(KeyEvent::from(Key::Text("  Sol ".into())));
        rt.frame(0.02);
        assert_eq!(rt.state.input.text, "  Sol ");
        tap(&mut rt, "welcome-next");
        assert_eq!(rt.state.onboarding.name(), "Sol");
        assert_eq!(rt.state.onboarding.profile.step, Step::Connect);
        let mut rt = start(dir.path(), width);
        assert_eq!(rt.state.onboarding.profile.step, Step::Connect);
        tap(&mut rt, "welcome-skip");
        assert_eq!(rt.state.page, Page::Home);
        let mut rt = start(dir.path(), width);
        assert_eq!(rt.state.page, Page::Home);
        if rt.find("nav-more").is_some() {
            tap(&mut rt, "nav-more");
        }
        tap(&mut rt, "nav-settings");
        if rt.find("settings-list").is_some() && rt.find("appearance").is_none() {
            tap(&mut rt, "settings-General");
        }
        tap(&mut rt, "welcome-revisit");
        assert_eq!(rt.state.input.text, "Sol");
        rt.state.input = TextEdit::new("Juno");
        rt.frame(0.02);
        assert!(rt.find("welcome-example").is_some());
        tap(&mut rt, "welcome-skip");
        assert_eq!(State::open(dir.path()).unwrap().onboarding.name(), "Juno");
    }
}

#[test]
fn no_provider_or_name_required_and_sample_is_isolated() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 393.);
    tap(&mut rt, "welcome-options");
    tap(&mut rt, "welcome-example");
    assert!(rt.state.demo);
    assert!(!dir.path().join(KEY).exists());
    tap(&mut rt, "personal");
    assert_eq!(rt.state.page, Page::Welcome);
    assert!(!rt.state.demo);
    assert!(rt.state.data.events.is_empty());
    assert!(rt.find("welcome-example").is_some());
    tap(&mut rt, "welcome-skip");
    assert_eq!(rt.state.page, Page::Home);
    assert_eq!(rt.state.onboarding.name(), "Your assistant");
    assert!(!rt.state.data.apple_calendar);
    assert!(!dir.path().join("workspace.json").exists());
}

#[test]
fn optional_tasks_and_disabled_features_are_respected() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 1120.);
    go(&mut rt.state, Step::Tasks).unwrap();
    let mut rt = start(dir.path(), 1120.);
    tap(&mut rt, "welcome-tasks-toggle");
    assert!(!State::open(dir.path()).unwrap().data.rhythm.tasks);
    rt.state.set_plugin("sources", false).unwrap();
    rt.state.set_plugin("ask", false).unwrap();
    go(&mut rt.state, Step::Connect).unwrap();
    let mut rt = start(dir.path(), 1120.);
    assert!(rt.find("google-options").is_none());
    assert!(rt.find("welcome-apple").is_none());
    tap(&mut rt, "welcome-skip");
    assert_eq!(rt.state.page, Page::Home);
}

#[test]
fn bad_names_and_stale_writes_never_replace_the_profile() {
    let dir = tempdir().unwrap();
    let mut a = start(dir.path(), 393.);
    let mut b = start(dir.path(), 393.);
    for bad in ["multi\nline".to_string(), "a".repeat(33)] {
        a.state.input = TextEdit::new(bad);
        assert!(go(&mut a.state, Step::Connect).is_err());
    }
    a.state.input = TextEdit::new("Sun");
    finish(&mut a.state, Page::Today).unwrap();
    b.state.input = TextEdit::new("Old");
    tap(&mut b, "welcome-options");
    tap(&mut b, "welcome-skip");
    assert_eq!(b.state.page, Page::Welcome);
    tap(&mut b, "welcome-exit");
    assert_eq!(b.state.page, Page::Settings);
    assert_eq!(State::open(dir.path()).unwrap().onboarding.name(), "Sun");
    std::fs::write(dir.path().join(KEY), "{").unwrap();
    let c = start(dir.path(), 393.);
    assert_eq!(c.state.page, Page::Today);
    assert!(c.state.onboarding.damaged);
    assert_eq!(std::fs::read(dir.path().join(KEY)).unwrap(), b"{");
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn google_review_can_bypass_a_damaged_welcome_profile() {
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join(KEY), "{").unwrap();
    let mut rt = start(dir.path(), 1120.);
    tap(&mut rt, "nav-google");
    assert!(rt.find("google-setup").is_some());
    assert_eq!(rt.state.page, Page::Settings);
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn personal_google_setup_is_available_without_a_client_or_network() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 1120.);
    tap(&mut rt, "welcome-options");
    tap(&mut rt, "welcome-next");
    tap(&mut rt, "google-options");
    assert_eq!(rt.state.onboarding.profile.step, Step::Google);
    if !google::configured(&rt.state) {
        assert!(rt.find("google-client").is_some());
        assert!(rt.find("google-sign-in").is_none());
        #[cfg(target_os = "macos")]
        assert!(rt.find("google-mac-calendar").is_some());
        tap(&mut rt, "google-guide");
        tap(&mut rt, "google-console");
        assert_eq!(
            rt.take_url_requests(),
            ["https://console.cloud.google.com/flows/enableapi?apiid=calendar-json.googleapis.com"]
        );
        tap(&mut rt, "google-guide");
    }
    tap(&mut rt, "welcome-back");
    assert_eq!(rt.state.onboarding.profile.step, Step::Connect);
    assert!(!rt.state.google.connected());
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn personal_google_file_requires_review_and_only_requests_selected_services() {
    for width in [393., 1120.] {
        let dir = tempdir().unwrap();
        let mut rt = start(dir.path(), width);
        tap(&mut rt, "welcome-options");
        tap(&mut rt, "welcome-next");
        tap(&mut rt, "google-options");
        let file = dir.path().join("client.json");
        let choose = |rt: &mut Runtime<State>, json: &[u8]| {
            std::fs::write(&file, json).unwrap();
            tap(rt, "google-client");
            rt.resolve_file_dialog_handle(Some(rune::FileHandle::from_path(&file)))
                .unwrap();
            rt.frame(0.02);
            assert!(rt.take_url_requests().is_empty());
        };
        choose(
            &mut rt,
            br#"{"web":{"client_id":"wrong.apps.googleusercontent.com"}}"#,
        );
        assert!(!google::configured(&rt.state));
        assert!(rt.find("google-sign-in").is_none());
        choose(&mut rt, br#"{"installed":{"client_id":"own.apps.googleusercontent.com","client_secret":"private-fixture"}}"#);
        assert!(google::configured(&rt.state));
        assert!(rt.find("select-Gmail").is_none());
        if width > 400. {
            tap(&mut rt, "google-advanced");
            assert!(rt.take_url_requests().is_empty());
            tap(&mut rt, "select-Calendar");
            assert!(rt.find("google-sign-in").is_none());
            tap(&mut rt, "select-Contacts");
            tap(&mut rt, "google-advanced");
        }
        tap(&mut rt, "google-sign-in");
        let links = rt.take_url_requests();
        assert_eq!(links.len(), 1);
        let url = &links[0];
        assert!(url.starts_with("https://accounts.google.com/"));
        assert!(
            url.contains("own.apps.googleusercontent.com") && url.contains("access_type=online")
        );
        assert_eq!(url.contains("calendar.events.owned.readonly"), width < 400.);
        assert_eq!(url.contains("contacts.readonly"), width > 400.);
        assert!(
            !url.contains("private-fixture") && !url.contains("gmail") && !url.contains("drive")
        );
        tap(&mut rt, "cancel-google");
        assert!(!rt.state.google.connected());
    }
}

#[cfg(feature = "sqlite")]
#[test]
fn preferences_follow_the_selected_store() {
    let dir = tempdir().unwrap();
    let mut s = State::open_sqlite(dir.path()).unwrap();
    first_run(&mut s);
    s.input = TextEdit::new("Wren");
    finish(&mut s, Page::Ask).unwrap();
    assert_eq!(
        State::open_sqlite(dir.path()).unwrap().onboarding.name(),
        "Wren"
    );
    assert_eq!(
        State::open(dir.path()).unwrap().onboarding.name(),
        "Your assistant"
    );
}

#[test]
fn model_choice_survives_relaunch_and_never_replaces_the_name() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    first_run(&mut s);
    s.input = TextEdit::new("Ember");
    go(&mut s, Step::Ready).unwrap();
    let mut rt = start(dir.path(), 393.);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    assert!(rt.find("chatgpt-connect").is_some());
    tap(&mut rt, "welcome-ai-pause");
    assert_eq!(rt.state.data.ai.route, sakina_assistant::Route::Paused);
    assert!(rt.find("welcome-chat").is_none());
    tap(&mut rt, "welcome-home");
    assert_eq!(rt.state.page, Page::Home);
    let reopened = State::open(dir.path()).unwrap();
    assert_eq!(reopened.onboarding.name(), "Ember");
    assert_eq!(reopened.data.ai.route, sakina_assistant::Route::Paused);
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn configured_shortcut_requests_calendar_once_in_the_browser() {
    // Give only this test process a synthetic packaged client. Never change
    // the environment of another parallel test or load a developer's client.
    let dir = tempdir().unwrap();
    if std::env::var_os("SAKINA_TEST_CALENDAR_SHORTCUT").is_none() {
        let file = dir.path().join("desktop.json");
        std::fs::write(&file, br#"{"installed":{"client_id":"offline-fixture.apps.googleusercontent.com","client_secret":"fixture-hidden"}}"#).unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "ui::onboarding::tests::configured_shortcut_requests_calendar_once_in_the_browser",
            ])
            .env("SAKINA_GOOGLE_CLIENT_FILE", file)
            .env("SAKINA_TEST_CALENDAR_SHORTCUT", "1")
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&result.stdout);
        assert!(result.status.success() && out.contains("1 passed"), "{out}");
        return;
    }

    let mut rt = start(dir.path(), 1120.);
    tap(&mut rt, "welcome-options");
    tap(&mut rt, "welcome-next");
    assert!(rt.take_url_requests().is_empty());
    tap(&mut rt, "welcome-google");
    let links = rt.take_url_requests();
    assert_eq!(links.len(), 1);
    let url = &links[0];
    assert!(url.starts_with("https://accounts.google.com/"));
    assert!(url.contains("offline-fixture.apps.googleusercontent.com"));
    assert!(url.contains("calendar.events.owned.readonly"));
    assert!(url.contains("code_challenge_method=S256") && url.contains("access_type=online"));
    assert!(!url.contains("fixture-hidden") && !url.contains("gmail") && !url.contains("contacts"));
    assert_eq!(rt.state.onboarding.profile.step, Step::Google);
    if rt.find("cancel-google").is_some() {
        tap(&mut rt, "cancel-google");
    }
    assert!(!rt.state.google.connected());
}

#[test]
fn smart_is_opt_in_and_never_sends_while_typing() {
    // Give only the child process a synthetic key. Exercise the actual Rune
    // setup and routing controls without clicking any model send action.
    if std::env::var_os("SAKINA_TEST_ROUTING").is_none() {
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "ui::onboarding::tests::smart_is_opt_in_and_never_sends_while_typing",
            ])
            .env("SAKINA_TEST_ROUTING", "1")
            .env("SAKINA_OPENAI_API_KEY", "sk-offline-synthetic-key")
            .env("SAKINA_OPENAI_MODEL", "test-model")
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&result.stdout);
        assert!(result.status.success() && out.contains("1 passed"), "{out}");
        return;
    }
    use sakina_assistant::Route;
    for width in [393., 1120.] {
        let dir = tempdir().unwrap();
        let mut rt = start(dir.path(), width);
        assert_eq!(rt.state.data.ai.route, Route::Local);
        go(&mut rt.state, Step::Ready).unwrap();
        let mut rt = start(dir.path(), width);
        tap(&mut rt, "welcome-ai-smart");
        assert_eq!(rt.state.data.ai.route, Route::Smart);
        tap(&mut rt, "welcome-chat");
        assert_eq!(rt.state.page, Page::Ask);
        tap(&mut rt, "input");
        rt.key(KeyEvent::from(Key::Text("Why do seasons change?".into())));
        rt.frame(0.02);
        assert!(rt.find("smart-cloud").is_some());
        for text in [
            "What do you know about me?",
            "Review my salary",
            "My password is hidden",
        ] {
            rt.key(KeyEvent::from(Key::Text(format!(" {text}"))));
            rt.frame(0.02);
            assert!(rt.find("smart-cloud").is_none());
        }
        assert!(rt.find("smart-device").is_none());
        assert!(rt.state.history.read("ai-history.json").unwrap().is_none());
        let reopened = State::open(dir.path()).unwrap();
        assert!(reopened.data.smart_recipient.is_some());
        assert_eq!(reopened.data.ai.route, Route::Smart);
    }
}

#[test]
fn skip_is_distinct_from_finish_and_resuming_does_not_reset_the_step() {
    for skip in [true, false] {
        let app = tempdir().unwrap();
        let mut rt = start(app.path(), 1120.);
        let store = rt.state.storage.as_ref();
        crate::study::Session::load(store)
            .start(store, chrono::Utc::now().timestamp_millis())
            .unwrap();
        rt = start(app.path(), 1120.);
        let report = || {
            let s = State::open(app.path()).unwrap();
            let json = crate::study::Session::load(s.storage.as_ref())
                .report()
                .unwrap();
            serde_json::from_str::<serde_json::Value>(&json).unwrap()
        };
        assert!(rt.find("pilot").is_none());
        tap(&mut rt, "welcome-options");
        assert!(rt.find("pilot-review").is_none());
        tap(&mut rt, "pilot-about");
        assert!(rt.find("pilot-review").is_some());
        if !skip {
            tap(&mut rt, "welcome-next");
            rt = start(app.path(), 1120.);
            assert_eq!(report()["last"], "connect");
        }
        tap(&mut rt, "welcome-skip");
        let stats = report();
        assert_eq!(stats["steps"]["skip"].is_object(), skip);
        assert_eq!(stats["steps"]["setup_complete"].is_object(), !skip);
        assert_eq!(start(app.path(), 1120.).state.page, Page::Home);
    }
}

#[test]
fn a_draft_stays_in_setup_until_saved_or_explicitly_discarded() {
    let app = tempdir().unwrap();
    let mut rt = start(app.path(), 393.);
    tap(&mut rt, "welcome-options");
    tap(&mut rt, "welcome-next");
    tap(&mut rt, "welcome-moment");
    tap(&mut rt, "moment-input");
    rt.key(KeyEvent::from(Key::Text("Keep me".into())));
    rt.frame(0.02);
    for key in ["welcome-skip", "welcome-back", "moment-continue"] {
        assert!(rt.find(key).is_none());
    }
    tap(&mut rt, "moment-cancel");
    assert!(rt.find("moment-continue").is_some());
    assert!(rt.state.fresh_notes().unwrap().is_empty());
}

#[test]
fn preview_each_look_then_explore_a_sample_before_committing_a_preference() {
    for width in [360., 760., 1120.] {
        let dir = tempdir().unwrap();
        let mut rt = start(dir.path(), width);
        assert!(rt.find("welcome-moment").is_none());
        assert_eq!(rt.state.onboarding.look(), Look::Still);
        tap(&mut rt, "welcome-options");
        tap(&mut rt, "welcome-look");
        tap(&mut rt, "look-Pace");
        assert_eq!(rt.state.onboarding.look(), Look::Pace);
        assert!(!dir.path().join(KEY).exists());
        tap(&mut rt, "welcome-example");
        assert_eq!(rt.state.plan.next.as_ref().unwrap().title, "Launch review");
        assert!(rt.state.demo);
        tap(&mut rt, "personal");
        assert_eq!(rt.state.onboarding.look(), Look::Pace);
        assert!(rt.state.tasks.is_empty());
        assert!(rt.find("welcome-example").is_some());
        tap(&mut rt, "welcome-look");
        tap(&mut rt, "look-Folio");
        tap(&mut rt, "welcome-example");
        assert_eq!(rt.state.plan.next.as_ref().unwrap().title, "Biology lab");
        rt.frame(0.25);
        tap(&mut rt, "week-3");
        assert_eq!(rt.state.onboarding.week_day, 3);
        tap(&mut rt, "personal");
        assert_eq!(rt.state.onboarding.week_day, 0);
        assert!(!dir.path().join(KEY).exists());
        assert!(rt.find("welcome-example").is_some());
        tap(&mut rt, "welcome-next");
        let mut rt = start(dir.path(), width);
        assert_eq!(rt.state.onboarding.look(), Look::Folio);
        tap(&mut rt, "welcome-skip");
        assert_eq!(rt.state.page, Page::Home);
        if rt.find("nav-more").is_some() {
            tap(&mut rt, "nav-more");
        }
        tap(&mut rt, "nav-settings");
        if rt.find("settings-list").is_some() && rt.find("appearance").is_none() {
            tap(&mut rt, "settings-General");
        }
        tap(&mut rt, "looks");
        tap(&mut rt, "look-Calm");
        assert_eq!(
            State::open(dir.path()).unwrap().onboarding.look(),
            Look::Still
        );
        assert!(rt.take_url_requests().is_empty());
    }
}

#[test]
fn old_setup_prefs_survive_a_look_change_and_stale_windows_cannot_overwrite_it() {
    let dir = tempdir().unwrap();
    std::fs::write(
        dir.path().join(KEY),
        br#"{"name":"Echo","step":"Connect","complete":true}"#,
    )
    .unwrap();
    let mut a = State::open(dir.path()).unwrap();
    let mut b = State::open(dir.path()).unwrap();
    assert_eq!(a.onboarding.look(), Look::Still);
    a.navigate(Page::Settings);
    b.navigate(Page::Settings);
    choose(&mut a, Look::Folio).unwrap();
    assert!(choose(&mut b, Look::Pace).is_err());
    let reloaded = State::open(dir.path()).unwrap();
    assert_eq!(reloaded.onboarding.name(), "Echo");
    assert!(reloaded.onboarding.profile.complete);
    assert_eq!(reloaded.onboarding.look(), Look::Folio);
}

#[test]
fn return_names_the_assistant_and_advances_once() {
    for width in [360., 1120.] {
        let dir = tempdir().unwrap();
        let mut rt = start(dir.path(), width);
        tap(&mut rt, "welcome-options");
        tap(&mut rt, "welcome-name");
        rt.frame(0.02);
        rt.key(Key::Text("  Río  ".into()).into());
        rt.key(Key::Enter.into());
        rt.frame(0.02);
        assert_eq!(rt.state.onboarding.name(), "Río");
        assert_eq!(rt.state.onboarding.profile.step, Step::Connect);
        assert!(!rt.state.input.focused);
        assert_eq!(start(dir.path(), width).state.onboarding.name(), "Río");
        assert!(rt.take_url_requests().is_empty());
    }
}

#[test]
fn return_keeps_an_invalid_name_editable_and_allows_a_retry() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 393.);
    tap(&mut rt, "welcome-options");
    tap(&mut rt, "welcome-name");
    rt.frame(0.02);
    rt.key(Key::Text("a".repeat(33)).into());
    rt.key(Key::Enter.into());
    rt.frame(0.02);
    assert!(rt.state.notice.contains("32"));
    assert!(rt.state.input.focused);
    assert_eq!(rt.state.input.text.len(), 33);
    assert!(!dir.path().join(KEY).exists());
    rt.key(Key::Backspace.into());
    rt.key(Key::Enter.into());
    rt.frame(0.02);
    assert!(rt.state.notice.is_empty());
    assert_eq!(rt.state.onboarding.name(), "a".repeat(32));
}

#[test]
fn without_ai_starts_home_and_searches_personal_notes_after_relaunch() {
    use sakina_assistant::Route;
    for width in [360., 1120.] {
        let dir = tempdir().unwrap();
        let mut rt = start(dir.path(), width);
        tap(&mut rt, "welcome-options");
        tap(&mut rt, "welcome-look");
        tap(&mut rt, "look-Folio");
        tap(&mut rt, "welcome-name");
        tap(&mut rt, "welcome-without-ai");
        assert_eq!(rt.state.page, Page::Home, "{}", rt.state.notice);
        assert_eq!(rt.state.data.ai.route, Route::Paused);
        assert!(!assistant::models_enabled(&rt.state));
        assert!(rt.take_url_requests().is_empty());
        rt.state
            .write_note("Orchard", "Bring the orchard keys")
            .unwrap();
        let mut rt = start(dir.path(), width);
        assert_eq!(rt.state.page, Page::Home);
        assert_eq!(rt.state.onboarding.look(), Look::Folio);
        assert!(rt.state.onboarding.profile.name.is_empty());
        assert_eq!(rt.state.data.ai.route, Route::Paused);
        assert!(
            !plugins::pages(&rt.state)
                .iter()
                .any(|item| item.0 == Page::Ask)
        );
        // A previously opened Chat page should still honor the pause on return.
        rt.state.navigate(Page::Ask);
        rt.invalidate();
        rt.frame(0.1);
        assert_eq!(rt.state.page, Page::Ask);
        tap(&mut rt, "chat-ai-settings");
        assert!(rt.find("welcome-ai-device").is_some());
        tap(&mut rt, "chat-ai-settings");
        tap(&mut rt, "input");
        rt.key(Key::Text("How are you?".into()).into());
        rt.frame(0.02);
        rt.key(Key::Enter.into());
        rt.frame(0.02);
        assert!(rt.find("local-lookup").is_some());
        assert!(rt.find("refresh-answer").is_none());
        tap(&mut rt, "chat-today");
        assert!(rt.find("local-lookup").is_some());
        tap(&mut rt, "close-answer");
        assert!(rt.state.input.text.is_empty());
        tap(&mut rt, "input");
        rt.key(Key::Text("orchard".into()).into());
        rt.frame(0.02);
        assert!(rt.find("ask-local").is_some());
        rt.key(Key::Enter.into());
        rt.frame(0.02);
        assert!(rt.find("local-lookup").is_some());
        assert!(rt.take_url_requests().is_empty());
        assert_eq!(rt.state.data.ai.route, Route::Paused);
        tap(&mut rt, "nav-search");
        tap(&mut rt, "chat-today");
        assert!(rt.find("local-lookup").is_some(), "{}", rt.state.notice);
        tap(&mut rt, "input");
        rt.key(Key::Text("orchard".into()).into());
        rt.frame(0.02);
        for key in [
            "chatgpt-connect",
            "opt-in",
            "smart",
            "qwen",
            "gemma",
            "review",
            "resume-ai",
        ] {
            assert!(rt.find(key).is_none(), "unexpected {key}");
        }
        assert!(rt.find("local-lookup").is_none());
        if width < 760. {
            tap(&mut rt, "source-0");
        } else {
            rt.key(Key::Enter.into());
            rt.frame(0.02);
        }
        assert_eq!(rt.state.page, Page::Notes);
        assert_eq!(rt.state.selected, Some(0));
        assert!(rt.take_url_requests().is_empty());
        assert!(rt.state.history.read("ai-history.json").unwrap().is_none());
        if rt.find("nav-more").is_some() {
            tap(&mut rt, "nav-more");
        }
        tap(&mut rt, "nav-settings");
        if rt.find("settings-list").is_some() && rt.find("appearance").is_none() {
            tap(&mut rt, "settings-General");
        }
        tap(&mut rt, "resume-ai");
        assert_eq!(start(dir.path(), width).state.data.ai.route, Route::Local);
        assert!(rt.take_url_requests().is_empty());
    }
}

#[test]
fn without_ai_cannot_bypass_a_stale_workspace_revision() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 393.);
    let mut other = State::open(dir.path()).unwrap();
    assistant::route(&mut other, sakina_assistant::Route::LocalFirst).unwrap();
    tap(&mut rt, "welcome-options");
    tap(&mut rt, "welcome-name");
    tap(&mut rt, "welcome-without-ai");
    assert_eq!(rt.state.page, Page::Welcome);
    assert!(!rt.state.notice.is_empty());
    assert!(!dir.path().join(KEY).exists());
    assert_eq!(
        State::open(dir.path()).unwrap().data.ai.route,
        sakina_assistant::Route::LocalFirst
    );
}

#[test]
fn without_ai_survives_revisiting_setup_and_respects_disabled_today() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 1120.);
    rt.state.set_plugin("today", false).unwrap();
    tap(&mut rt, "welcome-options");
    tap(&mut rt, "welcome-name");
    tap(&mut rt, "welcome-without-ai");
    assert_eq!(rt.state.page, Page::Home);
    tap(&mut rt, "nav-settings");
    if rt.find("settings-list").is_some() && rt.find("appearance").is_none() {
        tap(&mut rt, "settings-General");
    }
    tap(&mut rt, "welcome-manage");
    tap(&mut rt, "welcome-skip");
    assert_eq!(rt.state.page, Page::Home);
    assert_eq!(rt.state.data.ai.route, Route::Paused);
    assert!(rt.take_url_requests().is_empty());
}

// The shared service is only linked on Mac and Linux.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn focus_pause_survives_restart_and_completion_has_undo() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 360.);
    tap(&mut rt, "look-Pace");
    rt.state.input = TextEdit::new("Label the photos");
    tap(&mut rt, "start-task");
    let id = rt.state.tasks[0].id.clone();
    assert_eq!(rt.state.data.focus_task.as_ref(), Some(&id));
    tap(&mut rt, "focus-pause");
    let left = rt.state.data.paused_ms.unwrap();
    assert!(left > 0 && rt.state.data.focus.is_none());
    tap(&mut rt, "plan-task-0");
    tap(&mut rt, "next-step");
    rt.key(Key::Text("Start with Friday".into()).into());
    rt.frame(0.05);
    tap(&mut rt, "work-day");
    rt.key(Key::Text("2027-01-04".into()).into());
    rt.frame(0.05);
    tap(&mut rt, "save-step");
    drop(rt);
    let mut rt = start(dir.path(), 360.);
    let file = std::str::from_utf8(rt.state.task_bytes.as_deref().unwrap()).unwrap();
    assert_eq!(
        sakina_planner::work_plans(file).next(),
        Some((id.as_str(), "2027-01-04", "Start with Friday"))
    );
    let home = sakina_service::Service::open(dir.path(), None, false)
        .unwrap()
        .call("home", serde_json::json!({}), None)
        .unwrap();
    assert_eq!(
        home["data"]["tasks"][0]["next_step"],
        "Work on 2027-01-04 · Start with Friday"
    );
    assert_eq!(home["data"]["paused_ms"], left);
    tap(&mut rt, "focus-resume");
    assert_eq!(rt.state.data.focus.unwrap().end() - rt.state.now, left);
    tap(&mut rt, "toggle-0");
    assert!(rt.state.tasks[0].done && rt.state.data.focus.is_none());
    tap(&mut rt, "undo-complete");
    assert!(!rt.state.tasks[0].done);
}

#[test]
fn learning_hides_answer_until_reveal_and_schedules_after_restart() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 360.);
    tap(&mut rt, "look-Folio");
    tap(&mut rt, "question");
    rt.key(Key::Text("Shade in Spanish?".into()).into());
    rt.frame(0.02);
    tap(&mut rt, "answer");
    rt.key(Key::Text("sombra".into()).into());
    rt.frame(0.02);
    tap(&mut rt, "try-question");
    assert_eq!(rt.state.data.questions.len(), 1);
    drop(rt);
    let mut rt = start(dir.path(), 360.);
    assert!(rt.find("answer").is_none() && rt.find("remembered").is_none());
    tap(&mut rt, "show-answer");
    tap(&mut rt, "missed");
    assert!(rt.find("show-answer").is_none());
    tap(&mut rt, "undo-rating");
    tap(&mut rt, "show-answer");
    tap(&mut rt, "missed");
    assert!(rt.find("show-answer").is_none());
    let mut rt = start(dir.path(), 360.);
    assert!(rt.find("show-answer").is_none());
    rt.state.now += 86400000;
    rt.invalidate();
    rt.frame(0.1);
    tap(&mut rt, "show-answer");
    tap(&mut rt, "remembered");
    assert!(rt.find("show-answer").is_none());
}

#[test]
fn health_records_a_walk_without_inventing_a_mood_and_reopens_for_edits() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 360.);
    tap(&mut rt, "look-Rhythm");
    tap(&mut rt, "log-movement");
    tap(&mut rt, "movement-Walk");
    tap(&mut rt, "save-movement");
    assert!(rt.state.data.movements.is_empty());
    tap(&mut rt, "movement-minutes");
    rt.key(Key::Text("20".into()).into());
    rt.frame(0.04);
    tap(&mut rt, "save-movement");
    drop(rt);
    let mut rt = start(dir.path(), 360.);
    assert_eq!(rt.state.data.movements[0].minutes, 20);
    assert_eq!(rt.state.data.movements[0].day, rt.state.day());
    assert!(rt.state.data.journal.mood.entries.is_empty());
    tap(&mut rt, "edit-movement-0");
    tap(&mut rt, "save-movement");
    assert_eq!(rt.state.data.movements.len(), 1);
    tap(&mut rt, "edit-movement-0");
    tap(&mut rt, "remove-movement");
    tap(&mut rt, "keep-movement");
    assert_eq!(rt.state.data.movements.len(), 1);
    tap(&mut rt, "remove-movement");
    tap(&mut rt, "confirm-remove-movement");
    assert!(rt.state.data.movements.is_empty());
    rt.frame(0.35);
    tap(&mut rt, "mood-1");
    assert!(
        !rt.state.mood.is_empty(),
        "mood tap failed, {:?}",
        rt.find("mood-1")
    );
    tap(&mut rt, "save-entry");
    assert_eq!(rt.state.data.journal.mood.entries.len(), 1);
    tap(&mut rt, "edit-last-mood");
    assert_eq!(rt.state.page, Page::Daybook);
}

// The shared service is only linked on Mac and Linux.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn money_records_once_and_payment_replaces_its_reservation() {
    fn enter(rt: &mut Runtime<State>, key: &str, value: &str) {
        tap(rt, key);
        rt.key(Key::Text(value.into()).into());
        rt.frame(0.05);
    }
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 360.);
    tap(&mut rt, "look-Compass");
    assert!(rt.find("monthly-spending").is_none());
    enter(&mut rt, "expense-amount", "12.50");
    tap(&mut rt, "expense-add");
    assert_eq!(rt.state.data.finance.transactions[0].amount.cents(), -1250);
    tap(&mut rt, "undo-expense");
    assert!(rt.state.data.finance.transactions.is_empty());
    enter(&mut rt, "expense-amount", "77.75");
    tap(&mut rt, "expense-add");
    tap(&mut rt, "expense-add");
    assert_eq!(rt.state.data.finance.transactions.len(), 1);
    tap(&mut rt, "budget-edit");
    enter(&mut rt, "budget-input", "120");
    tap(&mut rt, "save-budget");
    tap(&mut rt, "add-bill");
    assert!(
        rt.find("bill-name").is_some(),
        "notice {} budget {:?} form {:?}",
        rt.state.notice,
        rt.state.data.finance.monthly_budget,
        rt.find("add-bill")
    );
    enter(&mut rt, "bill-name", "Internet");
    enter(&mut rt, "bill-amount", "20");
    tap(&mut rt, "reserve");
    drop(rt);
    let mut rt = start(dir.path(), 360.);
    let service = sakina_service::Service::open(dir.path(), None, false).unwrap();
    let home = service.call("home", serde_json::json!({}), None).unwrap();
    assert_eq!(home["data"]["finance"]["spending"]["reserved"], "20");
    assert_eq!(home["data"]["finance"]["spending"]["left"], "22.25");
    let available = |s: &State| {
        let m = s.data.finance.spending(s.day().parse().unwrap());
        m.left.unwrap().cents()
    };
    assert_eq!(available(&rt.state), 2225);
    tap(&mut rt, "pay-0");
    assert_eq!(rt.state.data.finance.transactions.len(), 2);
    assert!(rt.state.data.finance.bills.is_empty());
    assert_eq!(available(&rt.state), 2225);
    tap(&mut rt, "undo-expense");
    assert_eq!(rt.state.data.finance.transactions.len(), 1);
    assert_eq!(rt.state.data.finance.bills.len(), 1);
    assert_eq!(available(&rt.state), 2225);
}

#[test]
fn home_drafts_survive_back_and_do_not_cross_modes() {
    for width in [360., 1120.] {
        let dir = tempdir().unwrap();
        let mut rt = start(dir.path(), width);
        tap(&mut rt, "look-Pace");
        let change = |rt: &mut Runtime<State>, mode: &str| {
            if width > 760. {
                tap(rt, &mode.replace("look-", "mode-"));
            } else {
                tap(rt, "nav-more");
                tap(rt, mode);
            }
            assert_eq!(rt.state.page, Page::Home);
        };
        let write = |rt: &mut Runtime<State>, text: &str| {
            tap(rt, "input");
            rt.key(Key::Text(text.into()).into());
            rt.frame(0.1);
            tap(rt, "nav-search");
            assert_eq!(rt.state.page, Page::Search);
            assert!(rt.state.input.text.is_empty());
            tap(rt, "page-back");
            assert_eq!(rt.state.input.text, text);
        };
        write(&mut rt, "Call Maya");
        change(&mut rt, "look-Folio");
        tap(&mut rt, "new-assignment");
        assert!(rt.state.input.text.is_empty());
        tap(&mut rt, "due-1");
        let date = rt.state.body.text.clone();
        assert!(!date.is_empty());
        write(&mut rt, "Pond report");
        assert_eq!(rt.state.body.text, date);
        change(&mut rt, "look-Pace");
        assert_eq!(rt.state.input.text, "Call Maya");
        assert!(rt.state.body.text.is_empty());
        tap(&mut rt, "home-add");
        change(&mut rt, "look-Folio");
        assert_eq!(rt.state.input.text, "Pond report");
        assert_eq!(rt.state.body.text, date);
        change(&mut rt, "look-Pace");
        assert!(rt.state.input.text.is_empty());
        assert_eq!(rt.state.tasks.len(), 1);
        tap(&mut rt, "nav-search");
        rt.key(Key::Text("maya".into()).into());
        rt.frame(0.05);
        tap(&mut rt, "find-task-0");
        assert!(rt.find("task-detail").is_some());
        tap(&mut rt, "back-to-graph");
        assert_eq!(rt.state.page, Page::Search);
        assert_eq!(rt.state.input.text, "maya");
    }
}

#[test]
fn desktop_history_restores_mode_and_destination_together() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 1120.);
    tap(&mut rt, "look-Pace");
    tap(&mut rt, "nav-tasks");
    tap(&mut rt, "mode-Rhythm");
    assert_eq!(rt.state.page, Page::Home);
    assert!(rt.find("nav-tasks").is_none());
    assert!(rt.find("nav-daybook").is_some());
    tap(&mut rt, "page-back");
    assert_eq!(rt.state.onboarding.look(), Look::Pace);
    assert_eq!(rt.state.page, Page::Tasks);
    tap(&mut rt, "page-forward");
    assert_eq!(rt.state.onboarding.look(), Look::Rhythm);
    assert_eq!(rt.state.page, Page::Home);
    tap(&mut rt, "mode-Compass");
    tap(&mut rt, "nav-finance");
    assert_eq!(rt.state.page, Page::Finance);
    tap(&mut rt, "mode-Compass");
    assert_eq!(rt.state.page, Page::Home);
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn google_sidebar_opens_the_six_service_review_without_starting_sign_in() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 1120.);
    tap(&mut rt, "welcome-start");
    tap(&mut rt, "nav-google");
    assert_eq!(rt.state.page, Page::Settings);
    tap(&mut rt, "google-everyday");
    for service in ["Calendar", "Contacts", "Gmail", "Tasks", "Drive", "Tiller"] {
        assert!(rt.find(&format!("select-{service}")).is_some(), "{service}");
    }
    assert!(rt.take_url_requests().is_empty());
    assert!(!rt.state.google.connected());
    tap(&mut rt, "google-advanced");
    let file = dir.path().join("client.json");
    std::fs::write(
        &file,
        br#"{"installed":{"client_id":"six.apps.googleusercontent.com"}}"#,
    )
    .unwrap();
    tap(&mut rt, "google-client");
    rt.resolve_file_dialog_handle(Some(rune::FileHandle::from_path(&file)))
        .unwrap();
    rt.frame(0.02);
    assert!(rt.take_url_requests().is_empty());
    tap(&mut rt, "google-sign-in");
    let links = rt.take_url_requests();
    assert_eq!(links.len(), 1);
    for scope in [
        "calendar.events.owned.readonly",
        "contacts.readonly",
        "gmail.metadata",
        "tasks.readonly",
        "drive.metadata.readonly",
        "spreadsheets.readonly",
    ] {
        assert!(links[0].contains(scope), "{scope}");
    }
    assert!(!links[0].contains("googlehealth"));
    tap(&mut rt, "cancel-google");
}

#[test]
fn compact_mode_picker_leaves_an_empty_editor_and_reopens_each_home() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 360.);
    tap(&mut rt, "welcome-start");
    for look in [
        Look::Pace,
        Look::Folio,
        Look::Rhythm,
        Look::Compass,
        Look::Still,
    ] {
        tap(&mut rt, "nav-more");
        for choice in Look::ALL {
            assert!(rt.find(&format!("look-{}", choice.theme_name())).is_some());
        }
        tap(&mut rt, &format!("look-{}", look.theme_name()));
        assert_eq!(rt.state.page, Page::Home, "{}", rt.state.notice);
        assert!(!rt.state.more_open);
        assert!(rt.state.notes.is_empty());
        assert_eq!(State::open(dir.path()).unwrap().onboarding.look(), look);
    }
}
