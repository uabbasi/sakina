//! Exercise the same grant as the Swift reference app. These fixtures use
//! synthetic data and the optional upstream comparison never calls a model.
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
fn compare_direct_reader_decisions_with_upstream_when_available() {
    use std::{path::Path, process::Command};
    let Some(root) = std::env::var_os("CAMEL_REFERENCE_ROOT") else {
        return;
    };
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // The repository's existing harness checks Swift's SQL before producing
    // CaMeL decisions. Rust compares the results without embedding that SQL.
    let swift =
        std::fs::read_to_string(repo.join("Sources/SakinaCore/CamelCloudPermit.swift")).unwrap();
    let (_, query) = swift
        .split_once("static let directViewerQuery = \"\"\"")
        .unwrap();
    let query = query
        .split_once("\"\"\"")
        .unwrap()
        .0
        .trim_end()
        .lines()
        .skip(1)
        .map(|line| line.strip_prefix("        ").unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    let output = Command::new("python3")
        .args(["-I", "-B"])
        .arg(repo.join("Tests/camel-reference.py"))
        .arg(root)
        .arg(query)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).unwrap();
    let mut allowed = 0;
    let permit = grant();
    for row in &rows {
        let result = permit.allows(
            Policy::Review,
            REVISION,
            row["account"].as_str().unwrap(),
            row["question"].as_str().unwrap(),
            row["excerpt"].as_str().unwrap(),
        );
        assert_eq!(result, row["allowed"].as_bool().unwrap());
        allowed += usize::from(result);
    }
    assert_eq!((rows.len(), allowed), (5, 1));
}
