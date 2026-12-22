//! Import untrusted source bytes into typed, reviewable data. Hosts own
//! permissions, credential storage, network transport and persistence.
#![forbid(unsafe_code)]
mod calendar;
mod canvas;
mod live;
mod news;
pub use live::*;
mod quotes;
mod trello;

pub use calendar::{Event, parse_calendar};
pub use canvas::*;
pub use news::*;
pub use quotes::*;
pub use trello::*;

use url::Url;

fn text(bytes: &[u8], limit: usize) -> Result<&str, String> {
    if bytes.len() > limit || bytes.contains(&0) {
        return Err("File exceeds the size limit or contains NUL bytes.".into());
    }
    let value = std::str::from_utf8(bytes).map_err(|_| "Use UTF-8 text.")?;
    Ok(value.strip_prefix('\u{feff}').unwrap_or(value))
}

// Reject ambiguous authority forms before URL's browser-style normalization.
fn https(raw: &str) -> Option<Url> {
    if raw.len() > 2048 || raw.contains(['\\', '\r', '\n', '\t', ' ']) {
        return None;
    }
    let (scheme, rest) = raw.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if !scheme.eq_ignore_ascii_case("https")
        || authority.is_empty()
        || authority.contains(['@', '%'])
    {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    (url.scheme() == "https"
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}
