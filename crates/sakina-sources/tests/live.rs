use sakina_sources::*;

#[test]
fn unsupported_or_unsafe_feeds_never_reach_transport() {
    for input in [
        "http://trello.com/calendar/secret",
        "https://example.org/secret",
        "https://person:secret@trello.com/calendar/a",
        "https://school.example.org/feeds/calendars/user_secret.ics?auth=something",
    ] {
        let err = fetch_calendar(input, "UTC").unwrap_err();
        assert!(!err.contains("secret"));
    }
    assert!(fetch_news("https://example.org").is_err());
}

#[test]
fn remote_links_are_sanitized_and_explicit() {
    assert_eq!(
        feed_host("https://school.example.org/feeds/calendars/user_secret.ics").unwrap(),
        "school.example.org"
    );
    assert_eq!(
        feed_host("https://trello.com/b/AA11bb22/board?invitation=private").unwrap(),
        "trello.com"
    );
    assert_eq!(
        feed_host("webcal://trello.com/calendar/secret").unwrap(),
        "trello.com"
    );
    assert!(feed_host("https://example.org/secret.ics").is_err());
}

#[test]
#[ignore = "Explicit request to the public Hacker News RSS feed"]
fn public_headlines_smoke_test() {
    let rows = fetch_news("hacker-news").unwrap();
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|h| h.url.starts_with("https://")));
}
