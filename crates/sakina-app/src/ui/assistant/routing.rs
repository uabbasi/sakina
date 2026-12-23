//! Only a deliberate Ask action on a standalone general message can use
//! preference consent. Reading a source, rendering or typing never sends it.
use super::*;
use ai::Engine;
use ai::camel::{Decision, agent::Plan};
use std::env;

const KEY: &str = "SAKINA_OPENAI_API_KEY";
const MODEL: &str = "SAKINA_OPENAI_MODEL";
const TOKEN: &str = "SAKINA_CHATGPT_PLAN_TOKEN";
const API: &str = "OpenAI API · ";

const PLAN: &str = "ChatGPT plan · ";

pub(super) fn access(s: &State, route: Route) -> Option<Access> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if s.chatgpt.busy() {
        return None;
    }
    if s.data.chatgpt.is_some() {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        return chatgpt::access(s, route);
        #[cfg(any(target_os = "android", target_os = "ios"))]
        return None;
    }
    configured(route, s.data.ai_revision)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn api_configured() -> bool {
    configured(Route::Smart, 0).is_some_and(|a| a.account.starts_with(API))
}

fn configured(route: Route, revision: u64) -> Option<Access> {
    if !route.allows_cloud() {
        return None;
    }
    // An incomplete API configuration must never fall through to another account.
    if env::var_os(KEY).is_some() || env::var_os(MODEL).is_some() {
        let account =
            ai::ChatGpt::api_identity(&env::var(KEY).ok()?, &env::var(MODEL).ok()?).ok()?;
        return Some(Access {
            route,
            account,
            revision,
        });
    }
    let host = current_access(route, revision)?;
    ai::ChatGpt::validate_session(&host.account, &env::var(TOKEN).ok()?).ok()?;
    Some(host)
}

pub(crate) fn recipient(a: &Access) -> String {
    recipient_name(&a.account)
}
pub(crate) fn recipient_name(account: &str) -> String {
    if account.starts_with(PLAN) {
        return account
            .rsplit_once(" · ")
            .map_or("ChatGPT plan", |(name, _)| name)
            .to_owned();
    }
    if account.starts_with(API) {
        let name = account
            .rsplit_once(" · ")
            .map_or("OpenAI API", |(name, _)| name);
        format!("{name} · API usage may cost money.")
    } else {
        format!("ChatGPT · {account}")
    }
}

// A host-supplied session name alone does not identify the credential.
// Smart accepts a verified registration or a specific API key and model.
// Host-supplied bearer sessions remain review-only.
pub(super) fn smart_target(s: &State) -> Option<Access> {
    access(s, Route::Smart).filter(|a| a.account.starts_with(API) || a.account.starts_with(PLAN))
}

pub(super) fn bound(s: &State, target: &Access) -> bool {
    s.data.ai.route == Route::Smart
        && target.route == Route::Smart
        && (target.account.starts_with(API) || target.account.starts_with(PLAN))
        && s.data.ai_revision == target.revision
        && s.data.smart_recipient.as_deref() == Some(target.binding().as_str())
}

pub(super) fn dispatch(
    s: &mut State,
    tx: &mut Tx,
    review: Review,
    evidence: Option<Evidence>,
) -> Outcome {
    let expected = access(s, s.data.ai.route).ok_or_else(|| message(Error::Denied))?;
    if review.recipient() != expected.account {
        return Err(message(Error::Denied));
    }
    let automatic = review.consent() == Consent::Preference;
    let api = expected.account.starts_with(API);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let ticket = chatgpt::Ticket::capture(s);
    let destination = if expected.account.starts_with(PLAN) {
        "Cloud · ChatGPT plan"
    } else if api {
        "Cloud · OpenAI API"
    } else {
        "Cloud · ChatGPT"
    };
    let storage = s.history.clone();
    let target = expected.clone();
    let source = evidence.clone();
    let text = question(s);
    let label = thread::privacy_for(s, source.as_ref());
    submit_external(
        s,
        tx,
        evidence,
        destination,
        move |state| {
            access(state, state.data.ai.route).as_ref() == Some(&target)
                && (!automatic
                    || (bound(state, &target)
                        && matches!(state.assistant.focus, Focus::Message)
                        && state.assistant.prior.is_none()
                        && label == Privacy::Public))
                && question(state) == text
                && context(state).is_ok_and(|e| e == source)
                && thread::privacy_for(state, source.as_ref()) == label
        },
        move |active, validate| {
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if expected.account.starts_with(PLAN) {
                return ticket
                    .ok_or(Error::Denied)?
                    .send(
                        review,
                        || active.load(Ordering::Acquire).then(|| expected.clone()),
                        validate,
                        |item| record(storage.as_ref(), item),
                    )
                    .map(Into::into);
            }
            let secret =
                env::var(if api { KEY } else { TOKEN }).map_err(|_| Error::Unauthorized)?;
            let model;
            let mut provider = if api {
                model = env::var(MODEL).map_err(|_| Error::Unauthorized)?;
                ai::ChatGpt::api(&secret, &model)?
            } else {
                ai::ChatGpt::new(&expected.account, &secret)?
            };
            review
                .send_checked(
                    &mut provider,
                    || {
                        active
                            .load(Ordering::Acquire)
                            .then(|| configured(expected.route, expected.revision))
                            .flatten()
                    },
                    validate,
                    |item| record(storage.as_ref(), item),
                )
                .map(Into::into)
        },
    )
}

fn device(_s: &State) -> Option<Engine> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        let models = _s.root.join("Models");
        if let Some(engine) = [_s.data.ai.engine, Engine::Qwen, Engine::Gemma]
            .into_iter()
            .find(|e| e.installed(&models))
        {
            return Some(engine);
        }
    }
    if cfg!(any(target_os = "macos", target_os = "ios")) {
        Some(Engine::Apple)
    } else if cfg!(target_os = "android") {
        Some(Engine::Nano)
    } else {
        None
    }
}

fn ask_device(_s: &mut State, _tx: &mut Tx, engine: Engine) -> Outcome {
    match engine {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        Engine::Qwen | Engine::Gemma => local(_s, _tx, engine),
        #[cfg(any(target_os = "android", target_os = "macos", target_os = "ios"))]
        Engine::Apple | Engine::Nano => device_answer(_s, _tx),
        #[allow(unreachable_patterns)]
        _ => Err(message(Error::Unavailable)),
    }
}

// Rendering uses the first matching note already in memory. At submission
// resolve and classify the fresh source again before issuing a permit.
pub(super) fn preview(s: &State, selected: Option<Privacy>) -> Privacy {
    match &s.assistant.focus {
        Focus::Pinned(pin) => thread::privacy_for(s, Some(pin)),
        Focus::Search if standalone(s, selected.is_some()) => camel::classify(&s.input.text),
        _ => thread::privacy_for(s, None).max(selected.unwrap_or(Privacy::Public)),
    }
}

fn standalone(s: &State, has_match: bool) -> bool {
    s.assistant.prior.is_none()
        && match &s.assistant.focus {
            Focus::Message => true,
            Focus::Search => !has_match,
            Focus::Pinned(_) => false,
        }
}

fn auto_review(s: &State, target: &Access, visible: &str) -> ai::Result<Review> {
    if !bound(s, target)
        || !matches!(s.assistant.focus, Focus::Message)
        || s.assistant.prior.is_some()
        || s.input.text != visible
    {
        return Err(Error::Denied);
    }
    Review::scoped(
        target.clone(),
        Consent::Preference,
        visible,
        "",
        "",
        Privacy::Public,
    )
}

pub(super) fn controls(s: &State, t: Theme, has_match: bool, label: Privacy) -> El {
    let single = standalone(s, has_match);
    let target = smart_target(s).filter(|a| bound(s, a));
    let engine = device(s);
    let decision = Plan::model(label).decide(
        Route::Smart.policy(),
        engine.is_some(),
        single && target.is_some(),
    );
    let card = t.card();
    let visible = s.input.text.clone();
    match (decision, target, engine) {
        (Decision::Cloud, Some(target), _) => card
            .child(t.small(recipient(&target)))
            .child(t.small("General question. Only this message will be sent."))
            .child(t.action("smart-cloud", "Ask in the cloud", move |s, tx| {
                if !standalone(s, false) || !bound(s, &target) || s.input.text != visible {
                    return Err(message(Error::Denied));
                }
                s.assistant.focus = Focus::Message;
                let review = auto_review(s, &target, &visible).map_err(message)?;
                dispatch(s, tx, review, None)
            })),
        (Decision::Blocked, _, _) => card.child(t.small(message(Error::Restricted))),
        (Decision::Local, _, Some(engine)) => {
            let reason = if label == Privacy::Public {
                "Cloud unavailable for this account."
            } else if single {
                "This question may be private."
            } else {
                "This question includes personal context."
            };
            card.child(t.small(format!("On this device · {reason}")))
                .child(t.action(
                    "smart-device",
                    format!("Ask {}", engine.label()),
                    move |s, tx| {
                        if s.data.ai.route != Route::Smart || s.input.text != visible {
                            return Err(message(Error::Denied));
                        }
                        if single && matches!(s.assistant.focus, Focus::Search) {
                            s.assistant.focus = Focus::Message;
                        }
                        ask_device(s, tx, engine)
                    },
                ))
        }
        _ => {
            card.child(t.small("No device model is ready. You can still search. Nothing was sent."))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    const GENERAL: &str = "Why do seasons change?";

    #[test]
    fn only_the_confirmed_message_and_account_can_use_smart() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Ask);
        let account = ai::ChatGpt::api_identity("sk-fake-key-for-test", "test-model").unwrap();
        let target = Access {
            route: Route::Smart,
            account,
            revision: s.data.ai_revision + 1,
        };
        s.update(|data, _| {
            data.ai.route = Route::Smart;
            data.smart_recipient = Some(target.binding());
            Ok(())
        })
        .unwrap();
        let session = Access {
            account: "test session".into(),
            ..target.clone()
        };
        s.data.smart_recipient = Some(session.binding());
        assert!(!bound(&s, &session));
        s.data.smart_recipient = Some(target.binding());
        let displayed = recipient(&target);
        assert!(displayed.contains("test-model") && displayed.contains("cost"));
        assert!(!displayed.contains("sk-") && displayed.len() < 64);
        let raw = std::fs::read_to_string(root.path().join("workspace.json")).unwrap();
        assert!(!raw.contains("test-model") && !raw.contains("sk-fake"));
        assert!(bound(&State::open(root.path()).unwrap(), &target));

        s.input = TextEdit::new(GENERAL);
        assert!(!standalone(&s, true));
        assert_eq!(preview(&s, None), Privacy::Public);
        assert_eq!(preview(&s, Some(Privacy::Sensitive)), Privacy::Sensitive);
        assert_eq!(preview(&s, Some(Privacy::Restricted)), Privacy::Restricted);
        assert!(auto_review(&s, &target, GENERAL).is_err());
        s.assistant.focus = Focus::Message;
        assert_eq!(auto_review(&s, &target, GENERAL).unwrap().prompt(), GENERAL);
        assert!(auto_review(&s, &target, "Why is the sky blue?").is_err());
        let changed = Access {
            account: ai::ChatGpt::api_identity("sk-changed-test-key", "test-model").unwrap(),
            ..target.clone()
        };
        assert!(auto_review(&s, &changed, GENERAL).is_err());
        s.assistant.prior = Some(thread::Prior {
            text: "Earlier answer".into(),
            privacy: Privacy::Personal,
        });
        assert!(!standalone(&s, false));
        assert!(auto_review(&s, &target, GENERAL).is_err());
        s.assistant.invalidate_approvals();
        assert!(!standalone(&s, false));
        assert_eq!(preview(&s, None), Privacy::Personal);
        s.assistant.prior = None;
        for text in [
            "Where did we meet?",
            "Check my glucose",
            "My password is an example",
        ] {
            s.input = TextEdit::new(text);
            assert!(auto_review(&s, &target, text).is_err());
        }
        route(&mut s, Route::Local).unwrap();
        assert!(!bound(&s, &target));
        assert!(s.data.smart_recipient.is_none());
        assert!(s.data.ai_revision > target.revision);
        assert!(s.history.read(HISTORY).unwrap().is_none());
    }

    #[test]
    fn message_only_review_shows_exactly_what_would_leave() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Ask);
        route(&mut s, Route::LocalFirst).unwrap();
        let access = Access {
            route: Route::LocalFirst,
            account: "example".into(),
            revision: s.data.ai_revision,
        };
        s.assistant.focus = Focus::Message;
        let message = "Reschedule our meeting";
        s.input = TextEdit::new(message);
        s.assistant.draft = Some(Draft {
            access: access.clone(),
            question: question(&s),
            original: String::new(),
            evidence: None,
            privacy: Privacy::Personal,
        });
        assert_eq!(
            approve(&s, Some(access.clone()), message).unwrap().prompt(),
            message
        );
        assert!(approve(&s, Some(access.clone()), "old preview").is_err());
        s.assistant.prior = Some(thread::Prior {
            text: "A summary".into(),
            privacy: Privacy::Sensitive,
        });
        assert_eq!(preview(&s, None), Privacy::Sensitive);
        assert!(approve(&s, Some(access), message).is_err());
    }
}
