use super::*;
use rune::{Env, Runtime};
use tempfile::tempdir;

fn account(letter: &str, revision: u64, plan: bool) -> Snapshot {
    let id = letter.repeat(64);
    Snapshot {
        pending: None,
        profiles: vec![Profile {
            label: format!("demo@example.org · {}", &id[..8]),
            id: id.clone(),
            signed_in: true,
            can_use_plan: plan,
        }],
        selected: Some(id),
        revision,
    }
}

fn scene(s: State) -> Runtime<State> {
    let mut rt = Runtime::new(s, super::super::view, (1120., 820.), Env::new(true, 1.));
    rt.frame(0.);
    rt
}

fn tap(rt: &mut Runtime<State>, key: &str) {
    rt.invalidate();
    rt.frame(0.25);
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
    assert!((0.0..820.).contains(&y), "{key} is offscreen");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.invalidate();
    rt.frame(0.02);
}

#[test]
fn connecting_preserves_local_policy_and_requires_new_consent_for_each_model_and_account() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    s.navigate(Page::Ask);
    s.chatgpt.view = Some(account("a", 1, true));
    select_plan(&mut s).unwrap();
    assert_eq!(s.data.ai.route, Route::Local);
    assert!(access(&s, Route::Local).is_none());
    s.chatgpt.welcome = true;
    assert!(access(&s, Route::Smart).is_none());
    let mut rt = scene(s);
    assert!(rt.find("input").is_none());
    tap(&mut rt, "chatgpt-usage");
    assert_eq!(rt.take_url_requests(), [USAGE]);
    tap(&mut rt, "chatgpt-done");
    assert!(rt.state.data.smart_recipient.is_none());
    tap(&mut rt, "smart");
    let a = access(&rt.state, Route::Smart).unwrap();
    let displayed = assistant::routing::recipient(&a);
    assert!(displayed.contains("demo@example.org"));
    assert!(!displayed.contains(&"a".repeat(64)));
    assert_eq!(rt.state.data.smart_recipient, Some(a.binding()));
    rt.state.input = TextEdit::new("Why do seasons change?");
    rt.invalidate();
    rt.frame(0.02);
    assert!(rt.find("smart-cloud").is_some());
    rt.state.input = TextEdit::new("Review my salary");
    rt.invalidate();
    rt.frame(0.02);
    assert!(rt.find("smart-cloud").is_none());
    rt.state.input = TextEdit::default();
    rt.state.chatgpt.models = vec![ai::PlanModel {
        slug: "test-model".into(),
        display_name: "Test model".into(),
    }];
    tap(&mut rt, "chatgpt-more");
    tap(&mut rt, "chatgpt-model-1");
    let s = &mut rt.state;
    assert!(s.data.smart_recipient.is_none());
    assert_ne!(access(s, Route::Smart).unwrap().binding(), a.binding());
    assistant::route(s, Route::Smart).unwrap();
    assert!(s.data.smart_recipient.is_some());
    s.chatgpt.view = Some(account("b", 2, true));
    assert!(access(s, Route::Smart).is_none());
    select_plan(s).unwrap();
    assert!(s.data.smart_recipient.is_none());
    assert!(s.data.chatgpt.as_ref().unwrap().model.is_none());
    assert!(s.history.read("ai-history.json").unwrap().is_none());
    let saved = std::fs::read_to_string(dir.path().join("workspace.json")).unwrap();
    assert!(!saved.contains("demo@example") && !saved.contains("token"));
    let reopened = State::open(dir.path()).unwrap();
    assert!(reopened.data.chatgpt.is_some());
    assert!(access(&reopened, Route::Smart).is_none());
}

#[test]
fn identity_only_or_disconnected_never_falls_through_to_a_configured_key() {
    if std::env::var_os("SAKINA_TEST_PLAN_BILLING").is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact","ui::chatgpt::tests::identity_only_or_disconnected_never_falls_through_to_a_configured_key"])
            .env("SAKINA_TEST_PLAN_BILLING","1")
            .env("SAKINA_OPENAI_API_KEY","sk-synthetic-offline-key")
            .env("SAKINA_OPENAI_MODEL","synthetic-model")
            .output().unwrap();
        let out = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success() && out.contains("1 passed"), "{out}");
        return;
    }
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    s.navigate(Page::Ask);
    assistant::route(&mut s, Route::Smart).unwrap();
    assert!(s.data.smart_recipient.is_some());
    s.chatgpt.view = Some(account("b", 1, false));
    select_plan(&mut s).unwrap();
    assert!(s.data.smart_recipient.is_none());
    assistant::route(&mut s, Route::Smart).unwrap();
    assert!(s.data.smart_recipient.is_none());
    s.chatgpt.view = None;
    assistant::route(&mut s, Route::Smart).unwrap();
    assert!(s.data.smart_recipient.is_none());
    let mut rt = scene(s);
    tap(&mut rt, "chatgpt-more");
    tap(&mut rt, "chatgpt-api");
    assert!(rt.state.data.chatgpt.is_none());
    assert!(rt.state.data.smart_recipient.is_none());
    assistant::route(&mut rt.state, Route::Smart).unwrap();
    assert!(rt.state.data.smart_recipient.is_some());
}

#[cfg(not(target_os = "macos"))]
#[test]
fn desktop_sign_in_opens_one_redacted_browser_request_and_cancel_stops_the_listener() {
    let dir = tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    s.navigate(Page::Ask);
    let mut rt = scene(s);
    tap(&mut rt, "chatgpt-connect");
    let mut tx = Tx::default();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !poll(&mut rt.state, &mut tx) {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    let requests = tx.take_cold(|cold| &mut cold.open_urls);
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert!(request.redact_logs && request.opened.is_some());
    assert!(
        request
            .url
            .starts_with("https://auth.openai.com/api/accounts/authorize?")
    );
    assert!(
        request.url.contains("chatgpt.tokens.use.direct")
            && request.url.contains("code_challenge_method=S256")
    );
    assert!(!format!("{request:?}").contains("code_challenge"));
    tap(&mut rt, "chatgpt-cancel");
    while rt.state.chatgpt.work.is_some() {
        poll(&mut rt.state, &mut tx);
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(rt.state.data.chatgpt.is_none());
    assert!(rt.state.chatgpt.selected().is_none());
    assert!(rt.state.chatgpt.status.contains("canceled"));
}
