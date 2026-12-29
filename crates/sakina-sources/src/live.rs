//! Explicit, one-shot HTTPS reads. A caller selects a built-in news source
//! or provides a direct calendar URL. Never retain feed secrets, attach user
//! credentials, follow redirects, or include request URLs in errors.
use crate::{
    Assignment, Card, Headline, PUBLISHERS, calendar::LIMIT, canvas_link, https, parse_canvas,
    parse_news, parse_trello, public_board, trello_board_link, trello_calendar_link,
};
use std::time::Duration;
use ureq::Agent;
const READ: &str = "Could not read this feed. Check the link, connection and provider access.";
const BAD: &str = "Use a Canvas calendar feed, a Trello calendar or a public Trello board.";

fn get(url: &str, accept: &str, limit: u64) -> Result<Vec<u8>, String> {
    let agent = Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .new_agent();
    let mut response = agent
        .get(url)
        .header("accept", accept)
        .header("user-agent", "Sakina/1.0")
        .call()
        .map_err(|_| READ)?;
    if response.status() != 200 {
        return Err(READ.into());
    }
    if accept == "application/json"
        && response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            != Some("application/json")
    {
        return Err(READ.into());
    }
    response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|_| READ.into())
}

pub fn fetch_news(id: &str) -> Result<Vec<Headline>, String> {
    let source = PUBLISHERS
        .iter()
        .find(|s| s.id == id)
        .ok_or("Choose a listed news provider.")?;
    if source.id == "brutalist" {
        return crate::news::brutalist(&get(source.url, "text/html", 2_000_000)?);
    }
    let bytes = get(
        source.url,
        "application/rss+xml, application/atom+xml, application/xml, text/xml, */*",
        2_000_000,
    )?;
    parse_news(&bytes)
}

#[derive(Debug)]
pub enum Feed {
    Canvas(Vec<Assignment>),
    Trello(Vec<Card>),
}

pub fn feed_host(link: &str) -> Result<String, String> {
    if let Ok(url) = canvas_link(link)
        && let Some(parsed) = https(&url)
        && let Some(host) = parsed.host_str()
    {
        return Ok(host.to_owned());
    }
    if trello_calendar_link(link).is_ok() || trello_board_link(link).is_ok() {
        return Ok("trello.com".into());
    }
    Err(BAD.into())
}

pub fn fetch_calendar(link: &str, zone: &str) -> Result<Feed, String> {
    if let Ok(url) = canvas_link(link) {
        let bytes = get(&url, "text/calendar", LIMIT as u64)?;
        return parse_canvas(&bytes, zone, &url).map(Feed::Canvas);
    }
    if let Ok(url) = trello_calendar_link(link) {
        let bytes = get(&url, "text/calendar", LIMIT as u64)?;
        return parse_trello(&bytes, zone).map(Feed::Trello);
    }
    if let Ok(board) = trello_board_link(link) {
        return public_board(&board, |url| get(url, "application/json", LIMIT as u64))
            .map(Feed::Trello);
    }
    Err(BAD.into())
}
