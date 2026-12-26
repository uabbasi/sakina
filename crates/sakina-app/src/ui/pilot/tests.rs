use super::*;
use rune::{Env, Runtime};
use tempfile::tempdir;

fn welcome(path: &std::path::Path) -> State {
    let mut s = State::open(path).unwrap();
    onboarding::first_run(&mut s);
    s
}

fn controls(s: State) -> Runtime<State> {
    let mut rt = Runtime::new(
        s,
        |s, _| invite(s, Theme::new(true)),
        (390., 1500.),
        Env::new(true, 1.),
    );
    rt.frame(0.);
    rt
}

fn tap(rt: &mut Runtime<State>, key: &str) {
    rt.frame(0.15);
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
}

#[test]
fn optional_invitation_records_nothing_until_join_and_can_be_cleared() {
    let dir = tempdir().unwrap();
    let mut rt = controls(welcome(dir.path()));
    tap(&mut rt, "pilot-about");
    tap(&mut rt, "pilot-no");
    rt.state.measure(Event::FirstUse);
    assert!(!rt.state.pilot.data.enabled());
    assert!(!dir.path().join("study.json").exists());
    tap(&mut rt, "pilot-about");
    tap(&mut rt, "pilot-local");
    assert!(rt.state.pilot.data.enabled());
    assert!(rt.state.pilot.sharing.is_none());
    assert!(!poll(&mut rt.state, &mut Tx::default()));
    assert!(rt.state.pilot.sending.is_none());
    tap(&mut rt, "pilot-about");
    tap(&mut rt, "pilot-review");
    assert!(rt.find("pilot-export").is_some());
    tap(&mut rt, "pilot-close");
    assert!(rt.state.pilot.preview.is_none());
    tap(&mut rt, "pilot-about");
    tap(&mut rt, "pilot-stop");
    assert!(!rt.state.pilot.data.enabled());
    assert!(!welcome(dir.path()).pilot.data.enabled());
    assert_eq!(
        std::fs::read(dir.path().join("study.json")).unwrap(),
        b"null"
    );
    assert!(rt.take_url_requests().is_empty());
}

#[test]
fn a_stale_button_cannot_export_a_newer_review_or_another_windows_opt_out() {
    let dir = tempdir().unwrap();
    let mut s = welcome(dir.path());
    consent(&mut s, false).unwrap();
    assert!(consent(&mut s, false).is_err());
    review(&mut s).unwrap();
    let original = latest(&s).unwrap();
    assert_eq!(reviewed(&s, &original).unwrap(), original);
    s.measure(Event::GraphReview);
    review(&mut s).unwrap();
    let newer = latest(&s).unwrap();
    assert_ne!(newer, original);
    assert!(reviewed(&s, &original).is_err());
    assert!(reviewed(&s, &newer).is_ok());
    let mut other = State::open(dir.path()).unwrap();
    other.pilot.data.stop(other.storage.as_ref()).unwrap();
    assert!(latest(&s).is_err());
    assert!(reviewed(&s, &newer).is_err());
    s.measure(Event::FirstUse);
    assert!(!s.pilot.data.enabled());
}

#[test]
fn scripted_examples_blocked_workspaces_and_repeat_visits_cannot_enroll() {
    let dir = tempdir().unwrap();
    let mut s = welcome(dir.path());
    s.scripted = true;
    assert!(consent(&mut s, false).is_err());
    s.scripted = false;
    s.blocked = true;
    assert!(consent(&mut s, false).is_err());
    s.blocked = false;
    s.example();
    assert!(consent(&mut s, false).is_err());
    assert!(review(&mut s).is_err());
    s.measure(Event::Connect);
    let mut s = welcome(dir.path());
    onboarding::finish(&mut s, Page::Settings).unwrap();
    s.navigate(Page::Welcome);
    assert!(consent(&mut s, false).is_err());
    assert!(!dir.path().join("study.json").exists());
}

#[test]
fn reports_leave_out_note_text_assistant_names_and_source_identifiers() {
    let dir = tempdir().unwrap();
    let mut s = welcome(dir.path());
    consent(&mut s, false).unwrap();
    s.input = TextEdit::new("PrivateAssistant");
    s.write_note("PrivateTitle", "private@example.org in PrivateBody")
        .unwrap();
    s.measure(Event::SourceReady);
    onboarding::finish(&mut s, Page::Today).unwrap();
    assert_eq!(s.onboarding.name(), "PrivateAssistant");
    review(&mut s).unwrap();
    let report = latest(&s).unwrap();
    for text in [
        "PrivateAssistant",
        "PrivateTitle",
        "PrivateBody",
        "private@example.org",
        "start_ms",
        "account",
        "google",
        "apple",
    ] {
        assert!(!report.contains(text));
    }
    assert!(report.contains("source_ready") && report.contains("setup_complete"));
    s.navigate(Page::Settings);
    assert!(reviewed(&s, &report).is_err());
}

#[test]
fn destination_is_an_explicit_https_study_endpoint() {
    assert!(endpoint(None).is_none());
    assert!(endpoint(Some("https://example.org:8443/v1/study")).is_some());
    for invalid in [
        "http://example.org/v1/study",
        "https://example.org/other",
        "https://someone@example.org/v1/study",
        "https://user:pw@example.org/v1/study",
        "https://example.org/v1/study#fragment",
        "https://example.org/v1/study?q=secret",
        "https://example.org/a/../v1/study",
        "https://example.org/v1/study\n",
        "https://@example.org/v1/study",
    ] {
        assert!(endpoint(Some(invalid)).is_none());
    }
}

#[test]
fn live_sharing_is_session_only_and_pause_keeps_local_study_enabled() {
    let dir = tempdir().unwrap();
    let mut s = welcome(dir.path());
    consent(&mut s, false).unwrap();
    // Synthetic session grant. No poll while it is active, even on a configured build.
    s.pilot.sharing = s.pilot.data.participant().map(str::to_owned);
    let mut rt = controls(s);
    assert!(State::open(dir.path()).unwrap().pilot.sharing.is_none());
    tap(&mut rt, "pilot-pause");
    assert!(rt.state.pilot.sharing.is_none());
    assert!(rt.state.pilot.data.enabled());
    assert!(!poll(&mut rt.state, &mut Tx::default()));
}

#[test]
fn pause_cancels_queued_delivery_and_a_changed_participant_stops_future_sends() {
    let dir = tempdir().unwrap();
    let mut s = welcome(dir.path());
    consent(&mut s, false).unwrap();
    let active = Arc::new(AtomicBool::new(true));
    let (_sender, result) = mpsc::channel();
    s.pilot.sending = Some(Delivery {
        active: active.clone(),
        result,
    });
    s.pilot.sharing = s.pilot.data.participant().map(str::to_owned);
    let mut rt = controls(s);
    tap(&mut rt, "pilot-pause");
    assert!(!active.load(Ordering::Acquire));
    assert!(rt.state.pilot.sending.is_none());
    rt.state.pilot.sharing = Some("previous-participant".into());
    rt.state.pilot.changed = true;
    assert!(poll(&mut rt.state, &mut Tx::default()));
    assert!(rt.state.pilot.sharing.is_none() && rt.state.pilot.sending.is_none());
}
