//! Account-free tests of a one-use ChatGPT plan grant.
use sakina_assistant::*;
use std::{cell::Cell, collections::VecDeque, io::Cursor, rc::Rc};

const MODELS: &str = r#"{"models":[{"visibility":"hide","slug":"hidden"},{"visibility":"list","slug":"first"},{"visibility":"list","slug":"second"}]}"#;
const SUCCESS: &str = "data: {\"type\":\"response.output_text.delta\",\"delta\":\"ok\"}\n\ndata: {\"type\":\"response.completed\"}\n\n";

fn access() -> Option<Access> {
    Some(Access {
        route: Route::LocalFirst,
        account: "example".into(),
        revision: 4,
    })
}
fn review() -> Review {
    Review::new(
        access().unwrap(),
        Consent::Reviewed,
        "When?",
        "At noon.",
        "At noon.",
    )
    .unwrap()
}
fn response(status: u16, body: &str) -> Response {
    Response {
        status,
        body: Box::new(Cursor::new(body.as_bytes().to_vec())),
    }
}
#[derive(Default)]
struct Fake {
    catalogs: VecDeque<Response>,
    attempts: VecDeque<Response>,
    preferred: Option<&'static str>,
    renewals: usize,
    posts: Vec<String>,
    revoked: Option<Rc<Cell<bool>>>,
}

impl Transport for Fake {
    fn account(&self) -> &str {
        "example"
    }
    fn preferred_model(&self) -> Option<&str> {
        self.preferred
    }
    fn models(&mut self) -> Result<Response> {
        Ok(self.catalogs.pop_front().expect("unexpected catalog call"))
    }
    fn renew(&mut self) -> Result<bool> {
        self.renewals += 1;
        if let Some(revoked) = &self.revoked {
            revoked.set(true)
        }
        Ok(true)
    }
    fn post(&mut self, body: &str) -> Result<Response> {
        self.posts.push(body.to_owned());
        Ok(self
            .attempts
            .pop_front()
            .expect("unexpected inference call"))
    }
}

#[test]
fn renewal_after_a_rejected_post_rechecks_models_and_records_both_attempts() {
    let mut provider = Fake {
        catalogs: [response(200, MODELS), response(200, MODELS)].into(),
        attempts: [response(401, ""), response(200, SUCCESS)].into(),
        preferred: Some("second"),
        ..Default::default()
    };
    let mut activity = vec![];
    let answer = review()
        .send(&mut provider, access, |a| {
            activity.push(a.clone());
            Ok(())
        })
        .unwrap();
    assert_eq!(answer.model, "second");
    assert_eq!(provider.posts.len(), 2);
    assert_eq!(provider.posts[0], provider.posts[1]);
    assert_eq!(provider.renewals, 1);
    assert!(provider.catalogs.is_empty());
    assert_eq!(activity.len(), 4);
    assert_eq!(activity[1].outcome, Outcome::Failed);
    assert_eq!(activity[3].outcome, Outcome::Completed);
    assert_ne!(activity[0].id, activity[2].id);
    assert!(
        activity
            .iter()
            .all(|item| item.request.as_ref() == provider.posts.first())
    );
}

#[test]
fn refresh_never_replays_to_another_model() {
    let mut provider = Fake {
        catalogs: [
            response(200, MODELS),
            response(200, r#"{"models":[{"visibility":"list","slug":"other"}]}"#),
        ]
        .into(),
        attempts: [response(401, "")].into(),
        ..Default::default()
    };
    assert_eq!(
        review().send(&mut provider, access, |_| Ok(())),
        Err(Error::NoModel)
    );
    assert_eq!(provider.posts.len(), 1);
    assert_eq!(provider.renewals, 1);
}

#[test]
fn revoked_source_before_or_during_renewal_stops_all_retries() {
    for before in [true, false] {
        let revoked = Rc::new(Cell::new(false));
        let mut provider = Fake {
            catalogs: [response(200, MODELS)].into(),
            attempts: [response(401, "")].into(),
            revoked: Some(revoked.clone()),
            ..Default::default()
        };
        let result = review().send_checked(
            &mut provider,
            access,
            || !revoked.get(),
            |item| {
                if item.outcome == Outcome::Failed && before {
                    revoked.set(true)
                }
                Ok(())
            },
        );
        assert_eq!(result, Err(Error::Denied));
        assert_eq!(provider.renewals, usize::from(!before));
        assert_eq!(provider.posts.len(), 1);
    }
}

#[test]
fn catalog_and_post_share_a_single_refresh_budget() {
    let mut provider = Fake {
        catalogs: [response(401, ""), response(200, MODELS)].into(),
        attempts: [response(401, "")].into(),
        ..Default::default()
    };
    assert_eq!(
        review().send(&mut provider, access, |_| Ok(())),
        Err(Error::Unauthorized)
    );
    assert_eq!(provider.renewals, 1);
    assert_eq!(provider.posts.len(), 1);
}

#[test]
fn model_selection_never_silently_falls_back() {
    for preferred in ["hidden", "missing", "SECOND"] {
        let mut provider = Fake {
            catalogs: [response(200, MODELS)].into(),
            preferred: Some(preferred),
            ..Default::default()
        };
        assert_eq!(
            review().send(&mut provider, access, |_| panic!("unexpected audit")),
            Err(Error::NoModel)
        );
        assert_eq!(provider.renewals, 0);
    }
}

#[test]
fn failed_receipt_aborts_recovery() {
    let mut provider = Fake {
        catalogs: [response(200, MODELS)].into(),
        attempts: [response(401, "")].into(),
        ..Default::default()
    };
    assert_eq!(
        review().send(&mut provider, access, |a| if a.outcome == Outcome::Failed {
            Err(Error::Activity)
        } else {
            Ok(())
        }),
        Err(Error::Activity)
    );
    assert_eq!(provider.renewals, 0);
}

#[test]
fn admission_errors_and_failed_stream_events_never_retry_or_expose_provider_text() {
    for (status, code, error) in [
        (
            403,
            "subscription_sharing_user_not_eligible",
            Error::PlanIneligible,
        ),
        (
            403,
            "chatpass_v2_scope_not_authorized",
            Error::PlanIneligible,
        ),
        (
            400,
            "subscription_sharing_unsupported_capability",
            Error::PlanUnsupported,
        ),
        (
            403,
            "subscription_sharing_route_not_supported",
            Error::PlanUnsupported,
        ),
        (
            503,
            "subscription_sharing_usage_unavailable",
            Error::PlanUnavailable,
        ),
        (
            503,
            "subscription_sharing_user_unavailable",
            Error::PlanUnavailable,
        ),
        (
            429,
            "subscription_sharing_usage_limit_exceeded",
            Error::Limit,
        ),
        (
            400,
            "subscription_sharing_invalid_user",
            Error::Unauthorized,
        ),
        (400, "unrecognized", Error::Rejected),
    ] {
        let body = serde_json::json!({"error":{"code":code,"message":"server-text-omitted"}});
        let failed = serde_json::json!({"type":"response.failed","response":body});
        let partial = "data: {\"type\":\"response.output_text.delta\",\"delta\":\"partial\"}\n\n";
        for reply in [
            response(status, &body.to_string()),
            response(200, &format!("{partial}data: {failed}\n\n")),
        ] {
            let mut provider = Fake {
                catalogs: [response(200, MODELS)].into(),
                attempts: [reply].into(),
                ..Default::default()
            };
            let result = review().send(&mut provider, access, |item| {
                assert!(item.response.is_none());
                assert!(
                    !serde_json::to_string(item)
                        .unwrap()
                        .contains("server-text-omitted")
                );
                Ok(())
            });
            assert_eq!(result, Err(error));
            assert!(!error.to_string().contains("server-text-omitted"));
            assert_eq!(provider.renewals, 0);
            assert_eq!(provider.posts.len(), 1);
        }
    }
}

#[test]
fn an_admission_failure_can_lack_an_error_object() {
    for (status, expected) in [
        (403, Error::PlanIneligible),
        (429, Error::Limit),
        (503, Error::PlanUnavailable),
    ] {
        let mut provider = Fake {
            catalogs: [response(status, r#"{"detail":"private text"}"#)].into(),
            ..Default::default()
        };
        assert_eq!(
            review().send(&mut provider, access, |_| panic!("unexpected audit")),
            Err(expected)
        );
        assert_eq!(provider.renewals, 0);
    }
}
