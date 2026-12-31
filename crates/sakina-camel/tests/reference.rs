//! Compare the native grant to the pinned direct-reader SQL with synthetic data.
use sakina_camel::{Permit, Policy, Privacy};

const ACCOUNT: &str = "example-account";
const QUESTION: &str = "What's due?";
const EXCERPT: &str = "Café\0 closes at six.";
const REVISION: u64 = 7;

fn grant() -> Permit {
    Permit::issue(
        Policy::Review,
        Privacy::Personal,
        true,
        REVISION,
        ACCOUNT,
        QUESTION,
        EXCERPT,
    )
    .unwrap()
}

#[test]
fn direct_reader_grant_survives_refresh_but_no_context_change() {
    let permit = grant();
    for _ in 0..2 {
        assert!(permit.allows(Policy::Review, REVISION, ACCOUNT, QUESTION, EXCERPT));
    }
    for (account, question, excerpt) in [
        ("example-account-other", QUESTION, EXCERPT),
        (ACCOUNT, "What's due??", EXCERPT),
        (ACCOUNT, QUESTION, "Café\0 closes at six.!"),
        (ACCOUNT, QUESTION, "Cafe\u{301}\0 closes at six."),
        (ACCOUNT, QUESTION, "Café"),
        (ACCOUNT, EXCERPT, QUESTION),
    ] {
        assert!(!permit.allows(Policy::Review, REVISION, account, question, excerpt));
    }
    for policy in [Policy::Smart, Policy::Device, Policy::Paused] {
        assert!(!permit.allows(policy, REVISION, ACCOUNT, QUESTION, EXCERPT));
    }
    for revision in [REVISION - 1, REVISION + 1] {
        assert!(!permit.allows(Policy::Review, revision, ACCOUNT, QUESTION, EXCERPT));
    }
}

#[test]
fn direct_reader_matches_reference_query() -> rusqlite::Result<()> {
    let db = rusqlite::Connection::open_in_memory()?;
    db.execute_batch("CREATE TABLE relationships (tenant, object_kind, object_id, relation, subject_kind, subject_id, subject_relation)")?;
    let user = |a: &str| format!("https://api.openai.com/v1/responses#{a}");
    for doc in [format!("question:{QUESTION}"), format!("excerpt:{EXCERPT}")] {
        db.execute(
            "INSERT INTO relationships VALUES ('sakina','document',?,'viewer','user',?,NULL)",
            [doc, user(ACCOUNT)],
        )?;
    }
    let mut query = db.prepare(include_str!("direct-viewer.sql"))?;
    let permit = grant();
    for (q, e, a) in [
        (QUESTION, EXCERPT, ACCOUNT),
        ("What's due??", EXCERPT, ACCOUNT),
        (QUESTION, "Café\0 closes at six.!", ACCOUNT),
        (QUESTION, EXCERPT, "example-account-other"),
        (EXCERPT, QUESTION, ACCOUNT),
    ] {
        let mut allowed = true;
        for doc in [format!("question:{q}"), format!("excerpt:{e}")] {
            allowed &= query.exists(["sakina", "document", &doc, &user(a)])?;
        }
        assert_eq!(permit.allows(Policy::Review, REVISION, a, q, e), allowed);
    }
    Ok(())
}
