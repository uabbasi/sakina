use sakina_sources::*;
use std::collections::HashMap;

#[test]
fn rss_keeps_safe_links_and_plain_readable_text() {
    let xml=br#"<rss version="2.0"><channel><item><title>One &amp; two</title><link>https://example.org/story?a=1&amp;b=2</link><description><![CDATA[<!DOCTYPE html><p>A short <strong>description</strong> &amp; context.</p>]]></description></item>
        <item><title>Unsafe</title><link>file:///not-a-story</link></item>
        <item><title>Wrong link</title><link>https://user:password@example.org/</link></item>
        <item><title><![CDATA[Council&amp;rsquo;s vote &#x2014; the result]]></title><link>https://example.org/vote</link></item>
        </channel></rss>"#;
    let items = parse_news(xml).unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].title, "One & two");
    assert_eq!(items[0].description, "A short description & context.");
    assert_eq!(items[0].url, "https://example.org/story?a=1&b=2");
    assert_eq!(items[1].title, "Council’s vote — the result");
}

#[test]
fn atom_uses_alternate_link_and_limits_articles() {
    let xml=format!(r#"<feed xmlns="http://www.w3.org/2005/Atom">{}</feed>"#,r#"<entry><title>Story</title><link rel="self" href="https://example.org/feed"/><link rel="alternate" href="https://example.org/story"/></entry>"#.repeat(15));
    let entries = parse_news(xml.as_bytes()).unwrap();
    assert_eq!(entries.len(), 8);
    assert_eq!(entries[0].url, "https://example.org/story");
}

#[test]
fn rejects_invalid_oversized_and_unsafe_feeds() {
    for xml in [
        "<html>offline</html>",
        "<rss><channel>",
        "<!-- <rss> --><!DOCTYPE rss [<!ENTITY file SYSTEM 'file:///private.txt'>]><rss>&file;</rss>",
    ] {
        assert!(parse_news(xml.as_bytes()).is_err());
    }
    assert!(parse_news(&vec![b' '; 2_000_001]).is_err());
}

#[test]
fn headlines_mixed_by_topic_with_deduplication() {
    let mut feeds = HashMap::new();
    for id in [
        "bbc-world",
        "ars-technica",
        "hacker-news",
        "nasa",
        "techmeme",
    ] {
        let key = if id == "hacker-news" {
            "ars-technica"
        } else {
            id
        };
        let rows = (0..8)
            .map(|i| Headline {
                title: format!("{key} {i}"),
                url: format!("https://example.org/{key}/{i}"),
                description: "Content".into(),
            })
            .collect();
        feeds.insert(id.to_owned(), rows);
    }
    let mix = brief(&feeds);
    assert_eq!(mix.len(), 8);
    assert_eq!(mix[0].0, "bbc-world");
    assert_eq!(mix[1].0, "ars-technica");
    assert_eq!(mix[2].0, "nasa");
    assert_eq!(mix[3].0, "techmeme");
    assert_eq!(mix[3].1.description, "");
}

#[test]
fn quote_modules_validate_identity_text_and_assets() {
    let manifest = include_str!("../../../examples/field-notes.quote-module.json");
    let module = QuoteModule::parse(manifest.as_bytes()).unwrap();
    assert_eq!(module.id, "org.example.field-notes");
    let readings = built_in_quotes().unwrap().presets;
    assert_eq!(readings.len(), 7);
    assert!(
        readings
            .iter()
            .all(|q| q.work.is_some() && q.source.is_some() && q.attribution.is_some())
    );
    let json = r#"{"version":1,"id":"org.example.field","name":"Field","presentation":"readingPage","presets":[{"text":"A line","source":"https://example.org/notes","landscape":"Tideland"}]}"#;
    assert_eq!(parse_quotes(json.as_bytes()).unwrap()[0].text, "A line");
    for (from, to) in [
        ("readingPage", "html"),
        ("org.example.field", "sakina.quotes"),
        ("org.example.field", "org..field"),
        ("A line", " "),
        ("Tideland", "../../file"),
        ("https://example.org/notes", "file:///notes"),
        ("https://example.org/notes", "https:///notes"),
    ] {
        assert!(
            parse_quotes(json.replace(from, to).as_bytes()).is_err(),
            "{to}"
        );
    }
}

#[test]
fn markdown_library_skips_metadata_comments_code_and_duplicates() {
    let md = "---\n> Private\n---\n\n> A line\n> — Attribution\n\n> A line\n> — Attribution\n\n```\n> Code\n```\n\n<!--\n> hidden\n-->\n\n> Another\n> line";
    let quotes = parse_quotes(md.as_bytes()).unwrap();
    assert_eq!(quotes.len(), 2);
    assert_eq!(quotes[0].attribution.as_deref(), Some("Attribution"));
    assert_eq!(quotes[1].text, "Another line");
    let legacy = markdown_quotes(
        "1. “An older line” — Writer\n2. A second line".as_bytes(),
        true,
    )
    .unwrap();
    assert_eq!(legacy[0].text, "An older line");
    assert_eq!(legacy[0].attribution.as_deref(), Some("Writer"));
}
