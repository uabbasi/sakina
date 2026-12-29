use crate::{https, text};
use regex::Regex;
use roxmltree::{Document, Node, ParsingOptions};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Headline {
    pub title: String,
    pub url: String,
    pub description: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Publisher {
    pub id: &'static str,
    pub name: &'static str,
    pub topic: &'static str,
    pub url: &'static str,
}

/// In topic rotation order, matching SakinaCore.NewsReader.brief.
pub const PUBLISHERS: &[Publisher] = &[
    Publisher {
        id: "bbc-world",
        name: "BBC News",
        topic: "World & Civic Life",
        url: "https://feeds.bbci.co.uk/news/world/rss.xml",
    },
    Publisher {
        id: "ars-technica",
        name: "Ars Technica",
        topic: "Technology",
        url: "https://feeds.arstechnica.com/arstechnica/index/",
    },
    Publisher {
        id: "nasa",
        name: "NASA News",
        topic: "Science & Climate",
        url: "https://www.nasa.gov/news-release/feed/",
    },
    Publisher {
        id: "hechinger",
        name: "The Hechinger Report",
        topic: "School, Work & Money",
        url: "https://hechingerreport.org/feed/",
    },
    Publisher {
        id: "le-monde",
        name: "Le Monde in English",
        topic: "World & Civic Life",
        url: "https://www.lemonde.fr/en/international/rss_full.xml",
    },
    Publisher {
        id: "hacker-news",
        name: "Hacker News",
        topic: "Technology",
        url: "https://news.ycombinator.com/rss",
    },
    Publisher {
        id: "science-daily",
        name: "ScienceDaily",
        topic: "Science & Climate",
        url: "https://www.sciencedaily.com/rss/earth_climate.xml",
    },
    Publisher {
        id: "bls",
        name: "U.S. Bureau of Labor Statistics",
        topic: "School, Work & Money",
        url: "https://www.bls.gov/feed/bls_latest.rss",
    },
    Publisher {
        id: "techmeme",
        name: "Techmeme",
        topic: "Technology",
        url: "https://www.techmeme.com/feed.xml",
    },
    Publisher {
        id: "brutalist",
        name: "Brutalist Report",
        topic: "News & Technology",
        url: "https://brutalist.report/?limit=5",
    },
    Publisher {
        id: "lobsters",
        name: "Lobsters",
        topic: "Computing",
        url: "https://lobste.rs/rss",
    },
    Publisher {
        id: "ai-news",
        name: "Latent Space · AI News",
        topic: "AI",
        url: "https://latent.space/feeds/news.xml",
    },
    Publisher {
        id: "mediagazer",
        name: "Mediagazer",
        topic: "Media",
        url: "https://mediagazer.com/feed.xml",
    },
    Publisher {
        id: "longreads",
        name: "Longreads",
        topic: "Culture",
        url: "https://longreads.com/feed/",
    },
];

/// The public report is a list of sections, not RSS. Take one link per outlet
/// and skip the two aggregators that already have their own feeds.
pub(crate) fn brutalist(bytes: &[u8]) -> Result<Vec<Headline>, String> {
    let page = text(bytes, 2_000_000)?;
    let mut entries = Vec::new();
    for section in page.split("<h3><a href=\"/source/").skip(1) {
        let Some((key, body)) = section.split_once("\"") else {
            continue;
        };
        if matches!(key, "hn" | "techmeme") {
            continue;
        }
        for item in body.split("<li><a href=\"").skip(1) {
            let Some((href, contents)) = item.split_once("\">") else {
                continue;
            };
            let url = html_escape::decode_html_entities(href).into_owned();
            if url.len() > 2000 || https(&url).is_none() {
                continue;
            }
            let Some((raw, tail)) = contents.split_once("</a>") else {
                continue;
            };
            let title = plain(raw, 240);
            if title.is_empty() {
                continue;
            }
            let age = tail
                .trim()
                .strip_prefix('[')
                .and_then(|v| v.split_once(']'))
                .and_then(|(v, _)| {
                    let factor = if v.ends_with('h') { 60 } else { 1 };
                    v.trim_end_matches(['h', 'm'])
                        .parse::<u32>()
                        .ok()?
                        .checked_mul(factor)
                })
                .unwrap_or(u32::MAX);
            entries.push((
                age,
                Headline {
                    title,
                    url,
                    description: String::new(),
                },
            ));
            break;
        }
    }
    entries.sort_by_key(|(age, _)| *age);
    if entries.is_empty() {
        return Err("Brutalist Report has no readable headlines.".into());
    }
    Ok(entries.into_iter().take(8).map(|(_, h)| h).collect())
}

#[test]
fn report_uses_safe_distinct_sections_and_prefers_recent_items() {
    let page = br#"<h3><a href="/source/hn">Hacker News</a></h3>
    <li><a href="https://example.com/hn">Duplicate</a> [1m]
    <h3><a href="/source/tech">Tech</a></h3>
    <li><a href="https://example.com/t">A &amp; B</a> [1h]
    <li><a href="https://example.com/t2">Older</a> [2h]
    <h3><a href="/source/world">World</a></h3>
    <li><a href="javascript:bad">Bad</a>
    <li><a href="https://example.com/w">World</a> [30m]"#;
    let rows = brutalist(page).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].title, "World");
    assert_eq!(rows[1].title, "A & B");
    assert!(brutalist(b"offline").is_err());
}

pub fn brief(feeds: &HashMap<String, Vec<Headline>>) -> Vec<(&'static str, Headline)> {
    let mut titles = HashSet::new();
    let mut urls = HashSet::new();
    let mut out = Vec::new();
    for index in 0..8 {
        for publisher in PUBLISHERS {
            let Some(row) = feeds.get(publisher.id).and_then(|v| v.get(index)) else {
                continue;
            };
            let name = row.title.to_lowercase();
            if titles.contains(&name) || urls.contains(&row.url) {
                continue;
            }
            titles.insert(name);
            urls.insert(&row.url);
            let mut copy = row.clone();
            if matches!(publisher.id, "techmeme" | "hacker-news") {
                copy.description.clear();
            }
            out.push((publisher.id, copy));
            if out.len() == feeds.len().clamp(8, PUBLISHERS.len()) {
                return out;
            }
        }
    }
    out
}

fn content(node: Node<'_, '_>) -> String {
    node.descendants()
        .filter(|n| n.is_text())
        .filter_map(|n| n.text())
        .collect()
}

fn plain(raw: &str, limit: usize) -> String {
    static TAG: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"<(?:/?[A-Za-z]|!DOCTYPE)[^>]*>").unwrap());
    let s = raw.chars().take(4000).collect::<String>();
    let first = html_escape::decode_html_entities(&s);
    let decoded = html_escape::decode_html_entities(&first);
    let clean = TAG
        .replace_all(&decoded, " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if clean.graphemes(true).count() > limit {
        format!(
            "{}…",
            clean.graphemes(true).take(limit - 1).collect::<String>()
        )
    } else {
        clean
    }
}

fn headline(entry: Node<'_, '_>) -> Option<Headline> {
    let mut title = String::new();
    let mut detail = String::new();
    let mut url = String::new();
    for n in entry.children().filter(|n| n.is_element()) {
        match n.tag_name().name() {
            "title" => title = plain(&content(n), 240),
            "summary" | "description" => detail = plain(&content(n), 170),
            "link" if matches!(n.attribute("rel"), None | Some("alternate")) => {
                url = n
                    .attribute("href")
                    .map(String::from)
                    .unwrap_or_else(|| content(n))
                    .trim()
                    .into();
            }
            _ => {}
        }
    }
    if title.is_empty() || url.len() > 2000 {
        return None;
    }
    https(&url)?;
    if detail == title || detail == "Comments" {
        detail.clear();
    }
    Some(Headline {
        title,
        url,
        description: detail,
    })
}

/// Treat feed markup as text only. No HTML rendering, DTD, entity resolver,
/// image prefetch, or implied permission to open any publisher's URL.
pub fn parse_news(bytes: &[u8]) -> Result<Vec<Headline>, String> {
    let xml = text(bytes, 2_000_000)?;
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: 100_000,
        ..Default::default()
    };
    let document = Document::parse_with_options(xml, options)
        .map_err(|_| "Invalid or unsupported feed XML.")?;
    let root = document.root_element();
    let (parent, item) = match root.tag_name().name() {
        "rss" => (
            root.children()
                .find(|n| n.tag_name().name() == "channel")
                .ok_or("Missing RSS channel.")?,
            "item",
        ),
        "feed" => (root, "entry"),
        "RDF" => (root, "item"),
        _ => return Err("Select an RSS or Atom news feed.".into()),
    };
    Ok(parent
        .children()
        .filter(|n| n.tag_name().name() == item)
        .filter_map(headline)
        .take(8)
        .collect())
}
