use super::*;
use sakina_finance::{Balance, Finance};
use sakina_sources::{Assignment, Card, Headline, Quote};
use std::collections::HashMap;

// Keep links, feed subscriptions and internal identifiers out of the API.
// Native source parsers and their network transports are never invoked.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Sources {
    assignments: Vec<Assignment>,
    cards: Vec<Card>,
    news: Vec<Headline>,
    published: HashMap<String, Vec<Headline>>,
    quotes: Vec<Quote>,
    module: Option<Reading>,
    mix_quotes: bool,
}
#[derive(Deserialize)]
struct Reading {
    presets: Vec<Quote>,
}

// An iCalendar UID can contain an address or a private URL. Keep it for
// local planning and hidden-prep matching, including on nested plan events.
pub(super) fn event(e: &planner::Event) -> Value {
    json!({
        "title": e.title, "source": e.source, "start": e.start, "end": e.end,
        "busy": e.busy, "all_day": e.all_day
    })
}

pub(super) fn sources(w: &Workspace) -> Result<Value> {
    let events: Vec<planner::Event> = field(w, "events")?;
    let events: Vec<_> = events.iter().map(event).collect();
    let saved: Sources = field(w, "sources")?;
    let assignments: Vec<_> = saved
        .assignments
        .iter()
        .map(|a| json!({"title":a.title,"course":a.course,"due":a.due,"all_day":a.all_day}))
        .collect();
    let cards: Vec<_> = saved
        .cards
        .iter()
        .map(|c| json!({"title":c.title,"due":c.due,"all_day":c.all_day}))
        .collect();
    let headlines = sakina_sources::brief(&saved.published);
    let news: Vec<_> = saved
        .news
        .iter()
        .chain(headlines.iter().map(|(_, h)| h))
        .map(|h| json!({"title":h.title,"description":h.description}))
        .collect();
    let presets = saved
        .module
        .filter(|_| saved.mix_quotes || saved.quotes.is_empty())
        .map(|m| m.presets)
        .unwrap_or_default();
    let quotes: Vec<_> = presets
        .iter()
        .chain(&saved.quotes)
        .map(|q| json!({"text":q.text,"attribution":q.attribution,"work":q.work}))
        .collect();
    Ok(
        json!({"zone":w.zone.name(),"events":events,"assignments":assignments,"cards":cards,"news":news,"quotes":quotes}),
    )
}

fn balance(b: &Balance) -> Value {
    json!({"account":b.account,"date":b.date,"balance":b.balance,"account_class":b.account_class})
}
pub(super) fn finance(w: &Workspace) -> Result<Value> {
    let book: Finance = field(w, "finance")?;
    let worth = book.net_worth();
    let latest: Vec<_> = worth
        .last()
        .map(|n| book.accounts(&n.date).into_iter().map(balance).collect())
        .unwrap_or_default();
    let balances: Vec<_> = book.balances.iter().map(balance).collect();
    Ok(
        json!({"transactions":book.transactions,"balances":balances,"positions":book.positions,"lots":book.lots,
        "months":book.months(),"categories":book.categories(None),"net_worth":worth,"latest_accounts":latest}),
    )
}
