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
fn welcome_is_optional_and_can_be_revisited_at_both_sizes() {
    for width in [393., 1120.] {
        let dir = tempdir().unwrap();
        let mut rt = start(dir.path(), width);
        assert_eq!(rt.state.page, Page::Welcome);
        assert!(!dir.path().join(KEY).exists());
        tap(&mut rt, "input");
        rt.key(KeyEvent::from(Key::Text("  Sol ".into())));
        rt.frame(0.02);
        tap(&mut rt, "welcome-next");
        assert_eq!(rt.state.onboarding.name(), "Sol");
        assert_eq!(rt.state.onboarding.profile.step, Step::Connect);
        let mut rt = start(dir.path(), width);
        assert_eq!(rt.state.onboarding.profile.step, Step::Connect);
        tap(&mut rt, "welcome-skip");
        assert_eq!(rt.state.page, Page::Ask);
        let mut rt = start(dir.path(), width);
        assert_eq!(rt.state.page, Page::Today);
        tap(&mut rt, "nav-settings");
        tap(&mut rt, "welcome-revisit");
        assert_eq!(rt.state.input.text, "Sol");
        rt.state.input = TextEdit::new("Juno");
        rt.frame(0.02);
        tap(&mut rt, "welcome-skip");
        assert_eq!(State::open(dir.path()).unwrap().onboarding.name(), "Juno");
    }
}

#[test]
fn no_provider_or_name_required_and_sample_is_isolated() {
    let dir = tempdir().unwrap();
    let mut rt = start(dir.path(), 393.);
    tap(&mut rt, "welcome-example");
    assert!(rt.state.demo);
    assert!(!dir.path().join(KEY).exists());
    tap(&mut rt, "personal");
    assert_eq!(rt.state.page, Page::Welcome);
    assert!(!rt.state.demo);
    assert!(rt.state.data.events.is_empty());
    tap(&mut rt, "welcome-skip");
    assert_eq!(rt.state.page, Page::Ask);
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
    assert_eq!(rt.state.page, Page::Settings);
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
    tap(&mut rt, "welcome-ai-pause");
    assert_eq!(rt.state.data.ai.route, sakina_assistant::Route::Paused);
    tap(&mut rt, "welcome-chat");
    assert_eq!(rt.state.page, Page::Ask);
    let reopened = State::open(dir.path()).unwrap();
    assert_eq!(reopened.onboarding.name(), "Ember");
    assert_eq!(reopened.data.ai.route, sakina_assistant::Route::Paused);
}
