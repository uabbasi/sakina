use sakina_assistant::*;
use std::{cell::Cell, io::Cursor};
fn access() -> Access {
    Access {
        route: Route::LocalFirst,
        account: "fixture".into(),
        revision: 7,
    }
}
fn review() -> Review {
    Review::new(
        access(),
        Consent::Reviewed,
        "When?",
        "Café\0 opens at noon. Other detail.",
        "at noon.",
    )
    .unwrap()
}
const MODELS: &str = r#"{"models":[{"slug":"hidden","visibility":"hide"},{"slug":"sk-invalid","visibility":"list"},{"slug":"allowed","visibility":"list"}]}"#;
const DELTA: &str =
    ": pulse\r\n\r\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"Noon.\"}\r\n\r\n";
const END: &str =
    "data: {\"type\":\"response.completed\",\"response\":{\"model\":\"reported-1\"}}\n\n";
struct Fixture {
    catalog: &'static str,
    body: String,
    status: u16,
    sent: Option<String>,
}
impl Default for Fixture {
    fn default() -> Self {
        Self {
            catalog: MODELS,
            body: format!("{DELTA}{END}"),
            status: 200,
            sent: None,
        }
    }
}
impl Transport for Fixture {
    fn account(&self) -> &str {
        "fixture"
    }
    fn models(&mut self) -> Result<Response> {
        Ok(Response {
            status: 200,
            body: Box::new(Cursor::new(self.catalog.as_bytes())),
        })
    }
    fn post(&mut self, body: &str) -> Result<Response> {
        self.sent = Some(body.to_string());
        Ok(Response {
            status: self.status,
            body: Box::new(Cursor::new(self.body.clone().into_bytes())),
        })
    }
}
#[test]
fn privacy_defaults_and_exact_excerpt() {
    for route in [Route::Local, Route::Paused] {
        assert!(
            Review::new(
                Access { route, ..access() },
                Consent::Reviewed,
                "When?",
                "Test",
                "Test"
            )
            .is_err()
        );
    }
    assert!(Review::new(access(), Consent::Preference, "When?", "Test", "Test").is_err());
    assert!(
        Review::new(
            access(),
            Consent::Reviewed,
            "When?",
            "Café\0",
            "Cafe\u{301}\0"
        )
        .is_err()
    );
    assert!(Review::new(access(), Consent::Reviewed, "When?", "Café\0", "Café\0more").is_err());
}
#[test]
fn revocation_before_or_after_catalog_stops_the_post() {
    for valid_checks in [0, 1, 2] {
        let checks = Cell::new(0);
        let mut fixture = Fixture::default();
        let result = review().send(
            &mut fixture,
            || {
                let turn = checks.get();
                checks.set(turn + 1);
                Some(if turn < valid_checks {
                    access()
                } else {
                    Access {
                        revision: 9,
                        ..access()
                    }
                })
            },
            |_| Ok(()),
        );
        assert_eq!(result, Err(Error::Denied));
        assert!(fixture.sent.is_none());
    }
}
#[test]
fn no_post_until_history_is_durable() {
    let mut fixture = Fixture::default();
    assert_eq!(
        review().send(&mut fixture, || Some(access()), |_| Err(Error::Activity)),
        Err(Error::Activity)
    );
    assert!(fixture.sent.is_none());
}
#[test]
fn only_reviewed_input_leaves_and_receipt_matches_payload() {
    let mut fixture = Fixture::default();
    let mut entries = vec![];
    let reply = review()
        .send(
            &mut fixture,
            || Some(access()),
            |e| {
                entries.push(e.clone());
                Ok(())
            },
        )
        .unwrap();
    assert_eq!(
        reply,
        Answer {
            text: "Noon.".into(),
            model: "reported-1".into()
        }
    );
    let wire = fixture.sent.unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&wire).unwrap(),
        serde_json::json!({"store":false,"stream":true,"input":[{"role":"user","content":reviewed_input("When?","at noon.")}],"model":"allowed"})
    );
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].outcome, Outcome::Unconfirmed);
    assert_eq!(entries[1].outcome, Outcome::Completed);
    assert_eq!(entries[1].request.as_ref(), Some(&wire));
    assert_eq!(entries[1].id, entries[0].id);
    assert_eq!(entries[1].response.as_deref(), Some("Noon."));
    let history = serde_json::to_string(&entries).unwrap();
    assert!(!history.contains("fixture") && !history.contains("Other detail"));
}
#[test]
fn partial_invalid_and_oversized_replies_never_become_answers() {
    for (status,body,error) in [
        (200,DELTA.to_owned(),Error::Interrupted),
        (200,END.to_owned(),Error::Empty),
        (401,String::new(),Error::Unauthorized),
        (429,String::new(),Error::Limit),
        (302,String::new(),Error::Rejected),
        (200,"x".repeat(2*1024*1024+1),Error::TooLarge),
        (403,"x".repeat(64*1024+1),Error::TooLarge),
        (200,"data: {\"type\":\"response.failed\",\"response\":{\"error\":{\"code\":\"subscription_sharing_usage_limit_exceeded\"}}}\n\n".into(),Error::Limit)
    ]{
        let mut fixture=Fixture{status,body,..Default::default()};
        let mut receipt=None;
        let result=review().send(&mut fixture,||Some(access()),|e|{receipt=Some(e.clone());Ok(())});
        assert_eq!(result,Err(error));
        let receipt=receipt.unwrap();
        assert_eq!(receipt.outcome,Outcome::Failed);
        assert_eq!(receipt.response,None);
    }
}
#[test]
fn rejects_empty_model_catalog() {
    let mut fixture = Fixture {
        catalog: r#"{"models":[{"slug":"eyJx","visibility":"list"}]}"#,
        ..Default::default()
    };
    assert_eq!(
        review().send(&mut fixture, || Some(access()), |_| Ok(())),
        Err(Error::NoModel)
    );
    assert!(fixture.sent.is_none());
}
#[cfg(feature = "https")]
#[test]
fn reject_keys_and_invalid_headers_before_network() {
    for token in ["", "sk-test", "sample\nheader"] {
        assert!(matches!(
            ChatGpt::new("account", token),
            Err(Error::Unauthorized)
        ))
    }
}
