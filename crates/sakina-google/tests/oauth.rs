use sakina_google::{Client, Source};
use url::Url;

#[test]
fn consent_is_narrow_and_endpoints_ignore_input_urls() {
    let client=Client::read(br#"{"installed":{"client_id":"demo.apps.googleusercontent.com","client_secret":"DEMO_SECRET","auth_uri":"https://example.invalid/ignore","token_uri":"https://example.invalid/ignore"}}"#).unwrap();
    assert!(client.begin(&[]).is_err());
    let a = client.begin(&[Source::Tiller]).unwrap();
    let b = client.begin(&[Source::Tiller]).unwrap();
    let auth = Url::parse(a.browser()).unwrap();
    assert_eq!(auth.host_str(), Some("accounts.google.com"));
    assert_eq!(auth.path(), "/o/oauth2/v2/auth");
    let fields = auth
        .query_pairs()
        .collect::<std::collections::HashMap<_, _>>();
    assert_eq!(
        fields["scope"],
        "https://www.googleapis.com/auth/spreadsheets.readonly"
    );
    assert_eq!(fields["code_challenge_method"], "S256");
    assert!(fields["redirect_uri"].starts_with("http://127.0.0.1:"));
    assert!(!a.browser().contains("DEMO_SECRET"));
    assert!(!b.browser().contains(fields["state"].as_ref()));
    assert!(!b.browser().contains(fields["code_challenge"].as_ref()));
}

#[test]
fn malformed_client_is_rejected_without_echoing_input() {
    for bytes in [
        b"{}".as_slice(),
        br#"{"web":{"client_id":"demo.apps.googleusercontent.com"}}"#,
        br#"{"installed":{"client_id":"wrong.org","client_secret":"SENSITIVE"}}"#,
        &vec![0; 65_537],
    ] {
        assert!(!Client::read(bytes).err().unwrap().contains("SENSITIVE"));
    }
}
