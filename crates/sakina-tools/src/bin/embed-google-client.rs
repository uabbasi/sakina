//! Stage only the public Desktop OAuth client. Never include user grants.
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{fs::File, io::Read, path::Path};
fn token(value: &str) -> bool {
    (1..=512).contains(&value.len())
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}
fn stage(source: &Path, destination: &Path) -> Result<()> {
    let mut raw = Vec::new();
    File::open(source)?.take(65537).read_to_end(&mut raw)?;
    ensure!(raw.len() <= 65536, "oversize");
    let input: Value = serde_json::from_slice(&raw)?;
    ensure!(
        input.as_object().is_some_and(|v| v.len() == 1),
        "wrong type"
    );
    let client = &input["installed"];
    let id = client["client_id"].as_str().unwrap_or_default();
    ensure!(
        id.len() <= 512
            && id
                .strip_suffix(".apps.googleusercontent.com")
                .is_some_and(token),
        "bad id"
    );
    let mut fields = json!({"client_id":id});
    if let Some(secret) = client.get("client_secret") {
        ensure!(secret.as_str().is_some_and(token), "bad identifier");
        fields["client_secret"] = secret.clone();
    }
    serde_json::to_writer(File::create_new(destination)?, &json!({"installed":fields}))?;
    Ok(())
}
fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 || stage(Path::new(&args[0]), Path::new(&args[1])).is_err() {
        eprintln!(
            "Cannot stage Google sign-in. Check the Desktop app client JSON and output folder."
        );
        std::process::exit(1)
    }
}
#[test]
fn installed_identifiers_only() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("client.json");
    let dest = tmp.path().join("public.json");
    let valid =
        json!({"client_id":"test-1.apps.googleusercontent.com","client_secret":"example_only"});
    let write = |v: Value| {
        std::fs::write(&src, v.to_string()).unwrap();
        stage(&src, &dest)
    };
    for bad in [
        json!({"web":valid}),
        json!({"installed":null}),
        json!({"installed":valid,"type":"service_account"}),
        json!({"installed":{"client_id":".apps.googleusercontent.com"}}),
        json!({"installed":{"client_id":valid["client_id"],"client_secret":"bad\nvalue"}}),
        json!({"installed":valid,"data":"x".repeat(65536)}),
    ] {
        assert!(write(bad).is_err());
        assert!(!dest.exists());
    }
    let mut input = valid.clone();
    input["refresh_token"] = json!("never");
    write(json!({"installed":input})).unwrap();
    assert_eq!(
        serde_json::from_reader::<_, Value>(File::open(&dest).unwrap()).unwrap(),
        json!({"installed":valid})
    );
    assert!(write(json!({"installed":valid})).is_err());
}
