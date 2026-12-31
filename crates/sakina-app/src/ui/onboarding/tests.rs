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
    edit("mode.set", json!({"mode":"Folio"}));
    let mut rt = start(dir.path(), 375.);
    assert_eq!(rt.state.page, Page::Home);
    assert_eq!(rt.state.onboarding.look(), Look::Folio);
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
        (Look::Folio, "assignment-date"),
        (Look::Rhythm, "enable-mood"),
        (Look::Compass, "expense-amount"),
    ] {
        let dir = tempdir().unwrap();
        let mut rt = start(dir.path(), 360.);
        tap(&mut rt, &format!("look-{}", mode.label()));
        tap(&mut rt, "welcome-start");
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
            "welcome-options",
            "welcome-write",
            "first-title",
            "welcome-name",
            "welcome-skip",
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
        assert!(element("welcome-art").rect[3] >= height * 0.35);
        let control = element("welcome-start");
        assert_eq!(control.label.as_deref(), Some("Write a note"));
        assert_eq!(
            elements
                .iter()
                .filter(|e| e.focusable && !e.exiting)
                .count(),
            6
        );
        let [x, y, w, h] = control.rect;
        assert!(control.focusable && !control.disabled);
        assert!(
            x >= 0. && x + w <= width && y >= top && y + h <= height - bottom && h >= 44.,
            "{:?} on {width} by {height}",
            control.rect
        );
        tap(&mut rt, "welcome-start");
        assert!(rt.state.body.focused);
        assert!(rt.find("welcome-example").is_none());
        tap(&mut rt, "welcome-options");
        assert!(rt.find("pilot-about").is_some());
        assert!(rt.find("look-Calm").is_none());
        assert!(rt.find("welcome-without-ai").is_none());
        tap(&mut rt, "welcome-look");
        for look in [Look::Pace, Look::Folio, Look::Still] {
            tap(&mut rt, &format!("look-{}", look.label()));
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
fn sidebar_preserves_typing_and_pins_appearance_and_settings_below_navigation() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 1120.);
    tap(&mut rt, "welcome-start");
    let (toggle, _) = rt.find("toggle-sidebar").unwrap();
    assert!(toggle < rt.find("files").unwrap().0);
    assert!(rt.find("nav-finance").is_some() && rt.find("nav-daybook").is_some());
    let footer = rt.find("nav-settings").unwrap().1;
    assert!(footer > rt.find("nav-tasks").unwrap().1 + 200.);
    assert_eq!(footer, rt.find("nav-theme").unwrap().1);
    rt.key(Key::Text("First".into()).into());
    rt.frame(0.1);
    tap(&mut rt, "toggle-sidebar");
    assert!(rt.find("nav-notes").is_none() && rt.find("files").is_some());
    rt.key(Key::Text(" draft".into()).into());
    rt.frame(0.1);
    tap(&mut rt, "toggle-sidebar");
    assert!(rt.find("nav-notes").is_some());
    tap(&mut rt, "nav-theme");
    assert!(rt.find("settings-panel").is_some());
    tap(&mut rt, "settings-close");
    assert_eq!(rt.state.page, Page::Notes);
    assert_eq!(rt.state.body.text, "First draft");
    tap(&mut rt, "create");
    tap(&mut rt, "nav-theme");
    assert_eq!(rt.state.page, Page::Settings);
    tap(&mut rt, "look-Folio");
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
        assert!(rt.state.input.text.is_empty() && rt.state.body.text.is_empty());
        assert!(rt.state.body.focused);
        assert!(assistant::search_only(&rt.state));
        assert!(rt.state.notes.is_empty());
        rt.key(Key::Text("- [ ] Return the library books".into()).into());
        rt.frame(0.05);
        assert!(rt.find("welcome-options").is_none());
        assert!(take_tour(&mut rt.state).is_err());
        assert!(!dir.path().join(KEY).exists());
        let path = "Return the library books.md";
        tap(&mut rt, "create");
        assert_eq!(rt.state.notes.len(), 1, "{}", rt.state.notice);
        assert_eq!(rt.state.notes[0].path, path);
        assert_eq!(rt.state.data.ai.route, Route::Paused);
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
    tap(&mut rt, "nav-today");
    assert_eq!(rt.state.page, Page::Today);
    assert_eq!(rt.state.data.ai.route, Route::Paused);
    assert!(rt.state.notes.is_empty());
    tap(&mut rt, "today-blank");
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
    tap(&mut rt, "welcome-start");
    tap(&mut rt, "welcome-options");
    tap(&mut rt, "welcome-skip");
    tap(&mut rt, "nav-today");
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
    tap(&mut rt, "welcome-start");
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
        tap(&mut rt, "welcome-start");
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
    tap(&mut rt, "welcome-start");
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
    tap(&mut b, "welcome-start");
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
    let mut rt = start(dir.path(), 393.);
    google_options(&mut rt.state);
    assert_eq!(rt.state.page, Page::Settings);
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn advanced_google_setup_is_available_without_a_client_or_network() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 1120.);
    tap(&mut rt, "welcome-start");
    tap(&mut rt, "welcome-options");
    tap(&mut rt, "welcome-next");
    tap(&mut rt, "google-options");
    assert_eq!(rt.state.onboarding.profile.step, Step::Google);
    if !google::configured(&rt.state) {
        assert!(rt.find("google-client").is_some());
        assert!(rt.find("google-sign-in").is_none());
    }
    tap(&mut rt, "welcome-back");
    assert_eq!(rt.state.onboarding.profile.step, Step::Connect);
    assert!(!rt.state.google.connected());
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
    tap(&mut rt, "welcome-chat");
    assert_eq!(rt.state.page, Page::Ask);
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
    tap(&mut rt, "welcome-start");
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
        tap(&mut rt, "welcome-start");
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
    tap(&mut rt, "welcome-start");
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
        tap(&mut rt, "welcome-start");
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
        tap(&mut rt, "welcome-start");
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
    tap(&mut rt, "welcome-start");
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
        tap(&mut rt, "welcome-start");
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
        if rt.find("nav-ask").is_none() {
            tap(&mut rt, "nav-more");
        }
        tap(&mut rt, "nav-ask");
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
    tap(&mut rt, "welcome-start");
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
    tap(&mut rt, "welcome-start");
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
