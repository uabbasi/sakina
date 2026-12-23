//! Exercise the last boundary before a provider is contacted. All transport is in memory.
use sakina_assistant::{camel::Privacy::*, *};
use serde_json::{Value, json};
use std::cell::Cell;

const GENERAL: &str = "Explain gravity.";

fn access(route: Route) -> Access {
    Access {
        route,
        account: "test-account".into(),
        revision: 7,
    }
}

fn smart() -> Review {
    Review::scoped(
        access(Route::Smart),
        Consent::Preference,
        GENERAL,
        "",
        "",
        Public,
    )
    .unwrap()
}

#[derive(Default)]
struct Mock {
    model: Option<&'static str>,
    catalogs: usize,
    posts: Vec<Value>,
}

fn response(body: &'static str) -> Response {
    Response {
        status: 200,
        body: Box::new(body.as_bytes()),
    }
}

impl Transport for Mock {
    fn account(&self) -> &str {
        "test-account"
    }
    fn selected_model(&self) -> Option<&str> {
        self.model
    }
    fn models(&mut self) -> Result<Response> {
        self.catalogs += 1;
        Ok(response(
            r#"{"models":[{"slug":"catalog","visibility":"list"}]}"#,
        ))
    }
    fn post(&mut self, body: &str) -> Result<Response> {
        self.posts.push(serde_json::from_str(body).unwrap());
        Ok(response(concat!(
            "data: {\"type\":\"response.output_text.delta\",\"delta\":\"hello\"}\n\n",
            "data: {\"type\":\"response.completed\"}\n\n"
        )))
    }
}

#[test]
fn only_smart_automatically_sends_standalone_general_questions() {
    for route in [
        Route::Local,
        Route::Paused,
        Route::Subscription,
        Route::LocalFirst,
        Route::Smart,
    ] {
        let scope = |consent, question, text, provenance| {
            Review::scoped(access(route), consent, question, text, text, provenance)
        };
        let auto = scope(Consent::Preference, GENERAL, "", Public);
        assert_eq!(auto.is_ok(), route == Route::Smart);
        for (question, text, provenance) in [
            ("When is my meeting?", "", Public),
            (GENERAL, "", Personal),
            (GENERAL, GENERAL, Public),
        ] {
            assert!(matches!(
                scope(Consent::Preference, question, text, provenance),
                Err(Error::Denied)
            ));
            assert_eq!(
                scope(Consent::Reviewed, question, text, provenance).is_ok(),
                matches!(
                    route,
                    Route::Subscription | Route::LocalFirst | Route::Smart
                )
            );
        }
    }
}

#[test]
fn review_of_a_shorter_excerpt_cannot_lower_source_privacy() {
    let review = |source, provenance| {
        Review::scoped(
            access(Route::Smart),
            Consent::Reviewed,
            "When is my meeting?",
            source,
            "Friday at noon.",
            provenance,
        )
    };
    let note = "Planning notes. Friday at noon.";
    let reviewed = review(note, Personal).unwrap();
    assert!(reviewed.prompt().contains("Friday at noon."));
    assert!(!reviewed.prompt().contains("Planning notes"));
    for (source, provenance) in [
        (note, Sensitive),
        (note, Restricted),
        ("Friday at noon. My medical records.", Personal),
        ("Friday at noon. Password: fixture", Public),
    ] {
        assert!(matches!(review(source, provenance), Err(Error::Denied)));
    }
}

#[test]
fn changed_grants_after_recording_prevent_post() {
    let grant = access(Route::Smart);
    for changed in [
        None,
        Some(Access {
            account: "other".into(),
            ..grant.clone()
        }),
        Some(Access {
            revision: 8,
            ..grant.clone()
        }),
        Some(access(Route::Local)),
    ] {
        let mut transport = Mock::default();
        let recorded = Cell::new(false);
        let result = smart().send(
            &mut transport,
            || {
                if recorded.get() {
                    changed.clone()
                } else {
                    Some(grant.clone())
                }
            },
            |_| {
                recorded.set(true);
                Ok(())
            },
        );
        assert_eq!(result, Err(Error::Denied));
        assert!(recorded.get());
        assert_eq!(transport.catalogs, 1);
        assert!(transport.posts.is_empty());
    }
}

#[test]
fn live_source_check_runs_before_catalog_and_again_after_activity_before_post() {
    for initially_valid in [false, true] {
        let mut transport = Mock::default();
        let valid = Cell::new(initially_valid);
        let mut outcomes = vec![];
        let result = smart().send_checked(
            &mut transport,
            || Some(access(Route::Smart)),
            || valid.get(),
            |entry| {
                outcomes.push(entry.outcome.clone());
                valid.set(false);
                Ok(())
            },
        );
        assert_eq!(result, Err(Error::Denied));
        assert!(transport.posts.is_empty());
        assert_eq!(transport.catalogs, usize::from(initially_valid));
        if initially_valid {
            assert_eq!(outcomes, [Outcome::Unconfirmed, Outcome::Failed]);
        } else {
            assert!(outcomes.is_empty());
        }
    }
}

#[test]
fn restricted_inputs_are_blocked_before_truncation_and_before_local_audit() {
    let secret = format!("{} password: fixture", "x".repeat(1900));
    for engine in [Engine::Qwen, Engine::Gemma, Engine::Apple, Engine::Nano] {
        for (question, note) in [(&*secret, "note"), (GENERAL, &*secret)] {
            assert!(matches!(
                LocalInput::question(engine, question, note),
                Err(Error::Restricted)
            ));
        }
        assert!(matches!(
            LocalInput::extended(engine, Purpose::Summary, &secret, "note"),
            Err(Error::Restricted)
        ));
        for instructions in [true, false] {
            let mut input = LocalInput::question(engine, GENERAL, "note").unwrap();
            if instructions {
                input.instructions = Some(secret.clone());
            } else {
                input.prompt = secret.clone();
            }
            let result = input.run(
                |_| panic!("audited credential"),
                |_| panic!("sent credential"),
            );
            assert_eq!(result, Err(Error::Restricted));
        }
    }
}

#[test]
fn fixed_model_skips_catalog_and_sends_only_the_authorized_body() {
    let mut transport = Mock {
        model: Some("test-model"),
        ..Mock::default()
    };
    let mut audit = vec![];
    let answer = smart()
        .send(
            &mut transport,
            || Some(access(Route::Smart)),
            |entry| {
                assert_eq!(entry.consent, Some(Consent::Preference));
                audit.push(
                    serde_json::from_str::<Value>(entry.request.as_deref().unwrap()).unwrap(),
                );
                Ok(())
            },
        )
        .unwrap();
    assert_eq!(answer.model, "test-model");
    assert_eq!(answer.text, "hello");
    let expected = json!({"model":"test-model", "stream":true, "store":false,
                         "input":[{"role":"user", "content":GENERAL}]});
    assert_eq!(transport.catalogs, 0);
    assert_eq!(transport.posts, std::slice::from_ref(&expected));
    assert_eq!(audit, [expected.clone(), expected]);
}

#[test]
fn invalid_fixed_model_never_falls_back_to_a_catalog_model() {
    for model in ["", "bad model", "sk-fixture", "eyJfixture"] {
        let mut transport = Mock {
            model: Some(model),
            ..Mock::default()
        };
        let result = smart().send(
            &mut transport,
            || Some(access(Route::Smart)),
            |_| panic!("unexpected audit"),
        );
        assert_eq!(result, Err(Error::NoModel));
        assert_eq!(transport.catalogs, 0);
        assert!(transport.posts.is_empty());
    }
}

#[cfg(feature = "https")]
#[test]
fn api_identity_binds_key_and_model_and_is_distinct_from_a_subscription() {
    let key = "sk-test-fixture";
    let model = "test-model";
    let transport = ChatGpt::api(key, model).unwrap();
    let identity = |key, model| ChatGpt::api_identity(key, model).unwrap();
    let account = identity(key, model);
    assert_eq!(transport.account(), account);
    assert_eq!(transport.selected_model(), Some(model));
    assert!(!account.contains(key));
    let binding = |account| {
        Access {
            account,
            ..access(Route::Smart)
        }
        .binding()
    };
    for other in [
        identity("sk-other-fixture", model),
        identity(key, "other-model"),
    ] {
        assert_ne!(account, other);
        assert_ne!(binding(account.clone()), binding(other));
    }
    assert!(matches!(
        ChatGpt::new("account", key),
        Err(Error::Unauthorized)
    ));
    assert!(ChatGpt::api("session-token", model).is_err());
    assert!(ChatGpt::api(key, "bad model").is_err());
}
