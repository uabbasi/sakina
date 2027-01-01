use super::*;
mod plan;
pub(crate) use sakina_finance::example;
use sakina_finance::{Balance, Finance, Kind, Money, Rank, Snapshot, Sort, transactions_csv};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum Lens {
    #[default]
    History,
    Map,
    Ledger,
}
#[derive(Default)]
pub(crate) struct View {
    pub(super) budget_input: Option<TextEdit>,
    plan: plan::Draft,
    released: Vec<sakina_finance::Bill>,
    category_input: TextEdit,
    amount_input: TextEdit,
    lens: Lens,
    months: Option<u32>,
    holding: Option<String>,
    rank: Rank,
    sort: Option<Sort>,
    ascending: bool,
    balance_date: Option<String>,
    balance_map: bool,
    balance_account: Option<String>,
    all_months: bool,
    category: Option<String>,
    extra: usize,
    playing: Option<(Instant, usize)>,
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    tiller: bool,
}
const INTERVAL: Duration = Duration::from_millis(160);
impl View {
    pub(crate) fn imported(&mut self, paid: Vec<sakina_finance::Bill>) {
        self.plan.undo = None;
        self.released = paid;
    }
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let Some((due, last)) = s.finance_view.playing else {
        return false;
    };
    if s.page != Page::Finance || s.preview.is_some() || s.blocked {
        s.finance_view.playing = None;
        return false;
    }
    let now = Instant::now();
    if now < due {
        tx.wake_after(due - now);
        return false;
    }
    let next = (s.selected.unwrap_or(0) + 1).min(last);
    s.selected = Some(next);
    s.finance_view.playing = (next < last).then_some((now + INTERVAL, last));
    if next < last {
        tx.wake_after(INTERVAL)
    }
    true
}
fn tabs() -> El {
    row().w_full().scroll_x().gap(6.)
}
fn mark(label: impl AsRef<str>, active: bool) -> String {
    format!("{}{}", if active { "✓ " } else { "" }, label.as_ref())
}
fn inspect(s: &mut State, bucket: &str) {
    if s.drill.len() < 2 {
        s.drill.push(bucket.to_owned());
        s.finance_view.holding = None
    } else {
        s.finance_view.holding = Some(bucket.into())
    }
    s.finance_view.playing = None;
}
fn color(i: usize) -> Color {
    Color::srgb([0x287b71, 0x375a7f, 0x9a6035, 0x725291, 0x7a6732, 0x934e5a][i % 6])
}

struct Tile<'a> {
    name: &'a str,
    value: Money,
    account_id: Option<&'a str>,
}
impl Tile<'_> {
    fn area(&self) -> i128 {
        self.value.abs().cents()
    }
}
fn balance_tiles<'a>(accounts: &[&'a Balance]) -> Vec<Tile<'a>> {
    let mut items = accounts
        .iter()
        .filter(|b| b.balance != Money::ZERO)
        .map(|b| Tile {
            name: &b.account,
            value: b.balance,
            account_id: Some(&b.account_id),
        })
        .collect::<Vec<_>>();
    items.sort_by_key(|item| std::cmp::Reverse(item.area()));
    items
}

// Recursively split close to half the value along the longer side.
// Exact values and accessible controls are repeated below tiny tiles.
fn tiles(buckets: &[Tile<'_>], width: f32, height: f32, offset: usize) -> El {
    let Some(first) = buckets.first() else {
        return el();
    };
    if buckets.len() == 1 {
        let name = first.name.to_owned();
        let account = first.account_id.map(str::to_owned);
        let key = if account.is_some() {
            "account"
        } else {
            "allocation"
        };
        let mut item = controls::pressable(
            col().key(format!("tile-{key}-{offset}")),
            format!("{} · {}", name, first.value),
        )
        .w(width)
        .h(height)
        .center()
        .fill(color(offset))
        .border(1., Color::srgb(0xffffff))
        .on_press(move |s: &mut State, _: &mut Tx| {
            if let Some(id) = &account {
                s.finance_view.balance_account = Some(id.clone());
            } else {
                inspect(s, &name)
            }
        });
        if width > 32. && height > 24. {
            let label = first
                .name
                .chars()
                .take(((width - 8.) / 8.) as usize)
                .collect::<String>();
            item = item.child(capped(|| labelled(label, 12., 600., Color::srgb(0xffffff))));
        }
        return item;
    }
    let total = buckets.iter().map(Tile::area).sum::<i128>();
    let mut split = 1;
    let mut left = first.area();
    for b in &buckets[1..buckets.len() - 1] {
        let next = left + b.area();
        if (total - 2 * left).abs() <= (total - 2 * next).abs() {
            break;
        }
        left = next;
        split += 1;
    }
    let (a, b) = buckets.split_at(split);
    let fraction = left as f32 / total as f32;
    if width >= height {
        let x = width * fraction;
        row()
            .w(width)
            .h(height)
            .child(tiles(a, x, height, offset))
            .child(tiles(b, width - x, height, offset + split))
    } else {
        let y = height * fraction;
        col()
            .w(width)
            .h(height)
            .child(tiles(a, width, y, offset))
            .child(tiles(b, width, height - y, offset + split))
    }
}
fn history(t: Theme, days: &[Snapshot], rank: Rank) -> El {
    let mut c = col().w_full().gap(10.);
    if days.len() < 2 {
        return c.child(t.small("Import another snapshot for this account to compare dates."));
    }
    let max = days
        .iter()
        .map(|r| r.total.cents())
        .max()
        .unwrap_or(1)
        .max(1);
    let labels = days
        .iter()
        .flat_map(|d| d.buckets.iter().map(|b| &b.name))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let count = days.len().min(32);
    let mut strip = row().gap(1.);
    for i in 0..count {
        let index = i * (days.len() - 1) / (count - 1);
        let day = &days[index];
        let width = 248. / count as f32 - 1.;
        let mut bar = controls::pressable(
            col().w(width).h(114.).key(format!("bar-{i}")),
            format!("{} · {}", day.date, day.total),
        )
        .on_press(move |s: &mut State, _: &mut Tx| {
            s.selected = Some(index);
            s.finance_view.lens = Lens::Map;
        });
        bar = bar.child(
            el().w(width)
                .h(114. * (max - day.total.cents()) as f32 / max as f32),
        );
        for b in &day.buckets {
            let k = labels.binary_search(&&b.name).unwrap_or(0);
            bar = bar.child(
                el().w(width)
                    .h(114. * b.value.cents() as f32 / max as f32)
                    .fill(color(k)),
            );
        }
        strip = strip.child(bar);
    }
    c = c.child(strip).child(t.small(format!(
        "{count} of {} snapshots. Select a bar to inspect that date.",
        days.len()
    )));
    for (i, label) in labels.iter().enumerate().take(12) {
        c = c.child(
            row()
                .gap(8.)
                .child(el().w(12.).h(12.).fill(color(i)))
                .child(t.small(*label)),
        );
    }
    c = c.child(t.heading("Largest holding moves"));
    let mut filters = tabs();
    for (field, label) in [
        (Rank::Dollars, "Dollars"),
        (Rank::Percent, "Percent"),
        (Rank::Market, "Market movement"),
    ] {
        filters = filters.child(t.button(
            format!("rank-{field:?}"),
            mark(label, field == rank),
            move |s| {
                s.finance_view.rank = field;
                Ok(())
            },
        ));
    }
    c = c.child(filters).child(t.small(if rank == Rank::Market {
        "Value change less net flows reported on both dates."
    } else {
        "Value changes include deposits and withdrawals. Both dates must report the holding."
    }));
    let changes = days[days.len() - 1].rank(&days[0], rank);
    if changes.is_empty() {
        c = c.child(t.small("No comparable records in this window."))
    }
    for (i, change) in changes.into_iter().take(10).enumerate() {
        let value = match rank {
            Rank::Dollars => change.change.to_string(),
            Rank::Percent => format!(
                "{:.1}%",
                change.change_fraction().unwrap_or_default() * 100.
            ),
            Rank::Market => change.market.unwrap_or_default().to_string(),
        };
        c = c.child(t.button(
            format!("move-{i}"),
            format!("{} · {value}", change.name),
            move |s| {
                s.finance_view.holding = Some(change.symbol.clone());
                Ok(())
            },
        ));
    }
    c
}
fn portfolio(s: &State, t: Theme, f: &Finance) -> El {
    let view = &s.finance_view;
    let accounts = f
        .positions
        .iter()
        .map(|p| &p.account)
        .collect::<BTreeSet<_>>();
    let mut c = t
        .card()
        .key("portfolio")
        .child(t.heading("Portfolio Atlas"));
    let Some(first) = accounts.first() else {
        return c.child(t.small("Import dated holdings to see your allocation."));
    };
    let current = if accounts.contains(&s.account) {
        &s.account
    } else {
        *first
    };
    let mut account_tabs = tabs();
    for (i, a) in accounts.iter().enumerate() {
        let account = (*a).clone();
        account_tabs = account_tabs.child(t.button(
            format!("account-{i}"),
            mark(a, *a == current),
            move |s| {
                s.account = account.clone();
                s.drill.clear();
                s.selected = None;
                s.finance_view.holding = None;
                s.finance_view.playing = None;
                Ok(())
            },
        ));
    }
    let mut windows = tabs();
    for (length, label) in [
        (Some(1), "1M"),
        (Some(3), "3M"),
        (Some(12), "1Y"),
        (None, "All dates"),
    ] {
        windows = windows.child(t.button(
            format!("range-{label}"),
            mark(label, length == view.months),
            move |s| {
                s.finance_view.months = length;
                s.selected = None;
                s.finance_view.playing = None;
                Ok(())
            },
        ));
    }
    let mut lenses = tabs();
    for (lens, label) in [
        (Lens::History, "Over time"),
        (Lens::Map, "Map"),
        (Lens::Ledger, "Ledger"),
    ] {
        lenses = lenses.child(t.button(
            format!("lens-{lens:?}"),
            mark(label, lens == view.lens),
            move |s| {
                s.finance_view.lens = lens;
                s.finance_view.playing = None;
                s.selected = None;
                Ok(())
            },
        ));
    }
    let mut crumbs = tabs().child(t.button("root-bucket", "All holdings", |s| {
        s.drill.clear();
        s.finance_view.holding = None;
        Ok(())
    }));
    for (i, part) in s.drill.iter().enumerate() {
        crumbs = crumbs.child(t.button(format!("crumb-{i}"), part, move |s| {
            s.drill.truncate(i + 1);
            s.finance_view.holding = None;
            Ok(())
        }));
    }
    c = c
        .child(account_tabs)
        .child(windows)
        .child(lenses)
        .child(crumbs);
    let mut days = f.atlas(current, view.months, &s.drill);
    let last = days.len() - 1;
    let index = s.selected.unwrap_or(last).min(last);
    if view.lens == Lens::Ledger {
        days[index].sort(view.sort.unwrap_or(Sort::Value), !view.ascending);
    }
    let snap = &days[index];
    c = c
        .child(t.small(format!(
            "{} through {} · {} snapshots",
            days[0].date,
            days[last].date,
            days.len()
        )))
        .child(labelled(snap.total.to_string(), 28., 600., t.ink))
        .child(t.small(format!("Market value · {}", snap.date)));
    if view.lens == Lens::History {
        c = c.child(history(t, &days, view.rank));
    } else if last > 0 {
        let mut dates = tabs();
        for (i, day) in days.iter().enumerate() {
            dates =
                dates.child(
                    t.button(format!("date-{i}"), mark(&day.date, index == i), move |s| {
                        s.selected = Some(i);
                        s.finance_view.playing = None;
                        Ok(())
                    }),
                );
        }
        c = c.child(dates);
        if view.lens == Lens::Map {
            c = c.child(t.action(
                "play",
                if view.playing.is_some() {
                    "Pause"
                } else {
                    "Play"
                },
                move |s, tx| {
                    if s.finance_view.playing.take().is_none() {
                        if index == last {
                            s.selected = Some(0)
                        }
                        s.finance_view.playing = Some((Instant::now() + INTERVAL, last));
                        tx.wake_after(INTERVAL);
                    }
                    Ok(())
                },
            ));
        }
    }
    if view.lens == Lens::Map {
        let positive = snap
            .buckets
            .iter()
            .filter(|b| b.value > Money::ZERO)
            .map(|b| Tile {
                name: &b.name,
                value: b.value,
                account_id: None,
            })
            .collect::<Vec<_>>();
        if !positive.is_empty() {
            c = c
                .child(t.small("Area shows market value. Select a tile to explore."))
                .child(tiles(&positive, 244., 180., 0))
        }
    }
    if view.lens == Lens::Ledger {
        let mut sorts = tabs();
        for field in [Sort::Value, Sort::Basis, Sort::Holding] {
            sorts = sorts.child(t.button(
                format!("sort-{field:?}"),
                mark(
                    format!("{field:?}"),
                    view.sort.unwrap_or(Sort::Value) == field,
                ),
                move |s| {
                    s.finance_view.sort = Some(field);
                    Ok(())
                },
            ));
        }
        c = c.child(sorts.child(t.button(
            "direction",
            if view.ascending {
                "Ascending"
            } else {
                "Descending"
            },
            |s| {
                s.finance_view.ascending = !s.finance_view.ascending;
                Ok(())
            },
        )));
        for (i, p) in snap.holdings.iter().enumerate() {
            let symbol = p.symbol.clone();
            c = c
                .child(t.button(
                    format!("holding-{i}"),
                    format!("{} · {}", p.name, p.value),
                    move |s| {
                        s.finance_view.holding = Some(symbol.clone());
                        Ok(())
                    },
                ))
                .child(t.small(format!("{} · {}", p.symbol, p.asset_class)));
        }
    } else {
        for (i, b) in snap.buckets.iter().enumerate() {
            let name = b.name.clone();
            c = c.child(t.button(
                format!("bucket-{i}"),
                format!("{} · {}", name, b.value),
                move |s| {
                    inspect(s, &name);
                    Ok(())
                },
            ));
        }
    }
    if let Some(p) = snap
        .holdings
        .iter()
        .find(|p| Some(&p.symbol) == view.holding.as_ref())
    {
        c = c
            .child(t.heading("Holding details"))
            .child(t.body(format!("{} · {}", p.name, p.value)))
            .child(t.small(format!(
                "{} · {} · {} · {}",
                p.account, p.group, p.asset_class, p.date
            )));
        if let Some(shares) = &p.quantity {
            c = c.child(t.body(format!("{shares} shares")))
        }
        if let Some(basis) = p.basis {
            c = c.child(t.body(format!(
                "Basis {basis} · Unrealized gain or loss {}",
                p.value - basis
            )))
        } else {
            c = c.child(t.small("Cost basis unavailable."))
        }
        for lot in f.open_lots(p) {
            c = c.child(t.small(format!(
                "Acquired {} · {} shares · {} basis",
                lot.acquired, lot.quantity, lot.basis
            )));
        }
        if let Some(change) = snap
            .changes_since(&days[0])
            .iter()
            .find(|v| v.symbol == p.symbol)
        {
            c = c.child(t.body(format!("Change since {} · {}", days[0].date, change.change)));
            if let (Some(moved), Some(market)) = (change.moved, change.market) {
                c = c.child(t.body(format!(
                    "Net money moved {moved} · Market movement {market}"
                )))
            } else {
                c = c.child(t.small("Market movement requires cumulative flows on both dates."))
            }
        }
        if s.demo {
            c = c.child(t.heading("Trades on record"));
            if let Some(buy) = f.positions.iter().find(|r| {
                r.symbol == p.symbol
                    && r.date <= p.date
                    && r.net_flows.is_some_and(|v| v > Money::ZERO)
            }) {
                let cost = buy.net_flows.unwrap_or_default();
                c = c.child(t.body(format!("{} · Buy · {cost} at $100 per share", buy.date)))
            } else {
                c = c.child(t.small("No earlier trades in this example."))
            }
        }
    }
    c
}
fn balances(s: &State, t: Theme, f: &Finance) -> El {
    let points = f.net_worth();
    let mut c = t.card().child(t.heading("Net worth"));
    let Some(point) = points
        .iter()
        .find(|v| Some(&v.date) == s.finance_view.balance_date.as_ref())
        .or_else(|| points.last())
    else {
        return c.child(t.small("Import dated balances for a net worth history."));
    };
    c = c
        .child(labelled(point.net.to_string(), 26., 600., t.ink))
        .child(t.small(format!(
            "{} · Assets {} · Liabilities {}",
            point.date, point.assets, point.liabilities
        )))
        .child(t.heading("Balance history"));
    let mut dates = tabs();
    for (i, row) in points.iter().enumerate().rev() {
        let date = row.date.clone();
        dates = dates.child(t.button(
            format!("balance-{i}"),
            mark(
                format!("{} · {}", row.date, row.net),
                row.date == point.date,
            ),
            move |s| {
                s.finance_view.balance_date = Some(date.clone());
                Ok(())
            },
        ));
    }
    c=c.child(dates).child(t.small("Every account contributes its last reported balance through this date. Brokerage holdings appear separately."));
    let accounts = f.accounts(&point.date);
    c = c.child(t.button(
        "account-map",
        if s.finance_view.balance_map {
            "Hide account map"
        } else {
            "Show account map"
        },
        |s| {
            s.finance_view.balance_map = !s.finance_view.balance_map;
            Ok(())
        },
    ));
    if s.finance_view.balance_map {
        let map = balance_tiles(&accounts);
        c=c.child(t.small("Area shows each account’s absolute balance. Select a tile for the signed balance and last report date."));
        if !map.is_empty() {
            c = c.child(tiles(&map, 244., 180., 0));
        }
        if let Some(item) = accounts
            .iter()
            .find(|b| Some(&b.account_id) == s.finance_view.balance_account.as_ref())
        {
            c = c
                .child(t.heading(format!("{} · {}", item.account, item.balance)))
                .child(t.small(format!("Last reported {}", item.date)));
        }
    }
    for item in accounts {
        c = c
            .child(t.body(format!("{} · {}", item.account, item.balance)))
            .child(t.small(format!("{} · {}", item.account_class, item.date)));
    }
    if !s.demo {
        c = c.child(t.action(
            "export-balance-history",
            "Export balance history",
            |s, tx| {
                save_csv(tx, "Sakina balances.csv", book(s).csv(Kind::Balances));
                Ok(())
            },
        ));
    }
    c
}

fn save_csv(tx: &mut Tx, name: &str, contents: String) {
    crate::transfer::save_export(tx, name.into(), contents.into_bytes());
}

fn selected_month<'a>(s: &'a State, f: &'a Finance) -> Option<&'a str> {
    if s.finance_view.all_months {
        return None;
    }
    s.month
        .as_deref()
        .filter(|m| f.transactions.iter().any(|t| t.date.starts_with(m)))
        .or_else(|| f.transactions.iter().filter_map(|t| t.date.get(..7)).max())
}
fn selected<'a>(s: &State, f: &'a Finance) -> Vec<&'a sakina_finance::Transaction> {
    let month = selected_month(s, f);
    let category = s
        .finance_view
        .category
        .as_deref()
        .filter(|key| f.categories(month).iter().any(|b| b.name == *key));
    f.ledger(month, category, s.input.text.trim())
}
fn spending(s: &State, t: Theme, f: &Finance) -> El {
    let mut c = t.card().child(t.heading("Cash flow"));
    if f.transactions.is_empty() {
        return c.child(
            t.small("Import a statement to see monthly income, spending and transactions."),
        );
    }
    let months = f.months();
    let month = selected_month(s, f);
    let mut periods = tabs().child(t.button("all", mark("All", month.is_none()), |s| {
        s.month = None;
        s.finance_view.all_months = true;
        s.finance_view.category = None;
        s.finance_view.extra = 0;
        Ok(())
    }));
    for (i, m) in months.iter().enumerate().rev() {
        let date = m.date.clone();
        periods = periods.child(t.button(
            format!("month-{i}"),
            mark(&date, Some(date.as_str()) == month),
            move |s| {
                s.month = Some(date.clone());
                s.finance_view.all_months = false;
                s.finance_view.category = None;
                s.finance_view.extra = 0;
                Ok(())
            },
        ));
    }
    let (income, spent) = months
        .iter()
        .filter(|m| month.is_none_or(|d| m.date == d))
        .fold((Money::ZERO, Money::ZERO), |(i, e), m| {
            (i + m.income, e + m.expense)
        });
    c = c
        .child(periods)
        .child(t.body(format!("Income {income} · Spending {spent}")))
        .child(t.heading(format!("Net cash flow  {}", income - spent)))
        .child(t.heading("Spending by category"));
    let categories = f.categories(month);
    let scale = categories
        .iter()
        .map(|v| v.value.cents().unsigned_abs())
        .max()
        .unwrap_or(1)
        .max(1);
    for (i, b) in categories.into_iter().enumerate() {
        let fraction =
            (b.value.cents().unsigned_abs() as f64 / scale as f64 * 1000.).round() as usize;
        let active = s.finance_view.category.as_ref() == Some(&b.name);
        c = c.child(t.button(
            format!("cat-{i}"),
            mark(
                format!(
                    "{} · {}",
                    if b.name.is_empty() {
                        "Uncategorized"
                    } else {
                        &b.name
                    },
                    b.value
                ),
                active,
            ),
            move |s| {
                s.finance_view.category = (!active).then(|| b.name.clone());
                s.finance_view.extra = 0;
                Ok(())
            },
        ));
        c = c.child(controls::meter(t, fraction, 1000));
    }
    if s.finance_view.category.is_some() {
        c = c.child(t.button("all-categories", "All categories", |s| {
            s.finance_view.category = None;
            s.finance_view.extra = 0;
            Ok(())
        }));
    }
    let rows = selected(s, f);
    c = c
        .child(t.heading(format!("Transactions · {}", rows.len())))
        .child(
            t.input(s, "Search description, account or category")
                .placeholder("Search transactions", t.quiet),
        );
    let limit = 30 + s.finance_view.extra;
    for item in rows.iter().take(limit) {
        c = c
            .child(t.body(format!("{} · {}", item.description, item.amount)))
            .child(
                t.small(
                    [&item.date, &item.account, &item.category, &item.kind]
                        .into_iter()
                        .filter(|v| !v.is_empty())
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join(" · "),
                ),
            );
    }
    if rows.len() > limit {
        c = c.child(t.button("ledger-more", "Show more transactions", |s| {
            s.finance_view.extra += 50;
            Ok(())
        }));
    }
    if !s.demo && !rows.is_empty() {
        c = c.child(
            t.action("export-ledger", "Export filtered transactions", |s, tx| {
                save_csv(
                    tx,
                    "Sakina transactions.csv",
                    transactions_csv(selected(s, book(s))),
                );
                Ok(())
            }),
        );
    }
    c
}

fn month_summary(s: &State, t: Theme, f: &Finance) -> El {
    let Ok(today) = s.day().parse() else {
        return t.body("Check your device date.");
    };
    let m = f.spending(today);
    let mut head = row().w_full().center_y().flex_wrap().gap(8.).child(
        t.heading(s.display(s.now, "%B %Y"))
            .w(0.)
            .grow(1.)
            .min_w(138.),
    );
    if s.finance_view.budget_input.is_none() && !s.finance_view.plan.reserving {
        head = head.child(
            t.button(
                "budget-edit",
                if m.budget.is_some() {
                    "Edit budget"
                } else {
                    "Set budget"
                },
                move |s| {
                    s.finance_view.budget_input = Some(TextEdit::new(
                        m.budget.map(|b| b.decimal()).unwrap_or_default(),
                    ));
                    Ok(())
                },
            )
            .fill(t.card),
        );
    }
    let mut panel = t.card().key("monthly-spending").child(head);
    if let (Some(left), Some(budget)) = (m.left, m.budget) {
        let reserved = m.reserved;
        let label = if left < Money::ZERO {
            "over plan"
        } else {
            if reserved > Money::ZERO {
                "left after bills"
            } else {
                "left in plan"
            }
        };
        let used = ((m.expense + reserved).cents() as f64 / budget.cents() as f64).clamp(0., 1.);
        panel = panel
            .child(
                t.look
                    .display(format!("{} {label}", left.abs()), 32., t.accent),
            )
            .child(controls::meter(t, (used * 1000.).round() as usize, 1000))
            .child(t.body(format!(
                "{budget} limit − {} recorded{}",
                m.expense,
                if reserved > Money::ZERO {
                    format!(" − {reserved} reserved")
                } else {
                    String::new()
                }
            )))
            .child(t.small(if m.days_left == 1 {
                "Last day of the month".into()
            } else {
                format!("{} days left, including today", m.days_left)
            }));
    } else {
        panel = panel
            .child(
                t.look
                    .display(format!("{} recorded", m.expense), 32., t.ink),
            )
            .child(t.small("Includes only expenses and refunds in this workspace."));
    }
    if (m.budget.is_some() || m.reserved > Money::ZERO) && s.finance_view.budget_input.is_none() {
        panel = panel.child(plan::bills(s, t, &m.month));
    }
    if m.income != Money::ZERO {
        panel = panel.child(t.small(format!(
            "Income {} · Net {}",
            m.income,
            m.income - m.expense
        )));
    }
    if let Some(input) = &s.finance_view.budget_input {
        let mut actions = row()
            .key("budget-actions")
            .w_full()
            .flex_wrap()
            .gap(6.)
            .child(t.primary("save-budget", "Save budget", |s, tx| {
                tx.instant();
                tx.blur();
                let amount = s.finance_view.budget_input.as_ref().unwrap().text.clone();
                if amount == "off" {
                    return Err("Use Remove limit to clear your budget.".into());
                }
                s.update(|d, _| d.finance.set_budget(&amount))?;
                s.finance_view.budget_input = None;
                Ok(())
            }))
            .child(
                t.button("cancel-budget", "Cancel", |s| {
                    s.finance_view.budget_input = None;
                    Ok(())
                })
                .fill(t.card),
            );
        if m.budget.is_some() && m.reserved == Money::ZERO {
            actions = actions.child(
                t.button("clear-budget", "Remove limit", |s| {
                    s.update(|d, _| d.finance.set_budget("off"))?;
                    s.finance_view.budget_input = None;
                    Ok(())
                })
                .fill(t.card),
            );
        }
        panel = panel
            .child(t.body("Monthly spending limit in USD"))
            .child(
                t.field(input, "budget-input", "Monthly budget")
                    .placeholder("Amount", t.quiet)
                    .on_edit(|s: &mut State| s.finance_view.budget_input.as_mut().unwrap()),
            )
            .child(actions);
    }
    panel
}

fn categories(s: &State, t: Theme, f: &Finance) -> El {
    let month = s.display(s.now, "%Y-%m");
    let items = f.categories(Some(&month));
    if items.is_empty() {
        return el();
    }
    let mut panel = t
        .card()
        .key("spending-categories")
        .child(t.heading("Where it went"));
    let scale = items
        .iter()
        .map(|c| c.value.cents().unsigned_abs())
        .max()
        .unwrap_or(1)
        .max(1);
    for (i, item) in items.into_iter().enumerate() {
        let active = s.finance_view.category.as_ref() == Some(&item.name);
        let name = if item.name.is_empty() {
            "Uncategorized"
        } else {
            &item.name
        };
        let line = row()
            .w_full()
            .flex_wrap()
            .center_y()
            .gap(6.)
            .child(t.body(name).grow(1.).w(0.).min_w(96.))
            .child(
                labelled(
                    format!("{}  {}", item.value, if active { "−" } else { "+" }),
                    15.,
                    580.,
                    t.accent,
                )
                .wrap(),
            );
        let size =
            (item.value.cents().unsigned_abs() as f64 / scale as f64 * 1000.).round() as usize;
        let control = controls::pressable(
            col()
                .key(format!("home-cat-{i}"))
                .w_full()
                .min_h(controls::HEIGHT)
                .gap(6.)
                .child(line)
                .child(controls::meter(t, size, 1000)),
            format!(
                "{} transactions for {name}, {}",
                if active { "Hide" } else { "Show" },
                item.value
            ),
        );
        if active {
            let ledger = f.ledger(Some(&month), Some(&item.name), "");
            panel = panel.child(control.on_press(|s: &mut State| s.finance_view.category = None));
            for row in ledger.iter().filter(|r| r.expense() != Money::ZERO).take(5) {
                panel = panel.child(t.small(format!(
                    "{} · {} · {}",
                    row.date, row.description, row.amount
                )));
            }
        } else {
            panel =
                panel.child(control.hover(t.tint).on_press(move |s: &mut State| {
                    s.finance_view.category = Some(item.name.clone())
                }));
        }
    }
    panel
}

fn release_receipt(s: &State, t: Theme, c: El) -> El {
    if s.finance_view.released.is_empty() {
        return c;
    }
    let names = s
        .finance_view
        .released
        .iter()
        .map(|b| b.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    c.child(
        t.card()
            .child(
                t.body(format!("No longer reserved · {names}"))
                    .wrap_anywhere(),
            )
            .child(t.small("Restoring the reservations keeps the recorded expenses."))
            .child(t.button("undo-release", "Restore reservations", |s| {
                let bills = s.finance_view.released.clone();
                s.update(|d, _| {
                    if bills.iter().any(|b| d.finance.bills.contains(b)) {
                        return Err("Review the reservations already in your plan.".into());
                    }
                    d.finance.bills.extend(bills);
                    Ok(())
                })?;
                s.finance_view.released.clear();
                Ok(())
            })),
    )
}

pub(super) fn home(s: &State, t: Theme, show_balances: bool, show_holdings: bool) -> El {
    let f = book(s);
    let mut c = col().w_full().gap(12.);
    if std::ptr::eq(f, &s.data.finance) {
        c = release_receipt(s, t, c);
        let empty = f.monthly_budget.is_none() && f.transactions.is_empty();
        if s.finance_view.budget_input.is_some() {
            return c.child(month_summary(s, t, f));
        }
        if !empty {
            c = c.child(month_summary(s, t, f));
        }
        if !s.finance_view.plan.reserving {
            c = plan::entry(c, s, t);
            if empty {
                c = c.child(
                    row().child(
                        t.button("budget-edit", "Set a monthly limit", |s| {
                            s.finance_view.budget_input = Some(TextEdit::default());
                            Ok(())
                        })
                        .fill(t.bg),
                    ),
                );
            }
            c = c.child(categories(s, t, f));
        }
    } else {
        c = c.child(spending(s, t, f));
    }
    if show_balances {
        c = c.child(balances(s, t, f));
    }
    if show_holdings && !f.positions.is_empty() {
        c = c.child(portfolio(s, t, f));
    }
    c.child(
        row().child(
            t.action("open-finance", "Accounts and statements", |s, tx| {
                nav::select(s, tx, Page::Finance);
                Ok(())
            })
            .fill(t.bg),
        ),
    )
}
pub(super) fn book(s: &State) -> &Finance {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if !s.demo
        && s.finance_view.tiller
        && let Some(workbook) = &s.google.current
    {
        return &workbook.snapshot;
    }
    &s.data.finance
}
pub(super) fn search(s: &State, t: Theme, query: &str) -> Option<El> {
    let f = book(s);
    if !f.transactions.iter().any(|row| {
        [&row.description, &row.category, &row.account]
            .iter()
            .any(|field| field.to_lowercase().contains(query))
    }) {
        return None;
    }
    Some(t.action(
        "find-transactions",
        "View matching transactions",
        |s, tx| {
            let query = s.input.text.clone();
            nav::select(s, tx, Page::Finance);
            if s.page == Page::Finance {
                s.finance_view.all_months = true;
                s.finance_view.category = None;
                s.finance_view.extra = 0;
                s.input = TextEdit::new(query);
                tx.scroll_into_view("input");
            }
            Ok(())
        },
    ))
}

pub(super) fn overview(s: &State, t: Theme) -> El {
    let f = book(s);
    let mut c = col().gap(14.).w_full().child(t.heading(if s.demo {
        "Example finances"
    } else {
        "Finance"
    }));
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if !s.demo
        && let Some(workbook) = &s.google.current
    {
        let mut sources = tabs();
        for (tiller, label) in [(false, "Local CSV"), (true, "Tiller")] {
            sources = sources.child(t.button(
                format!("finance-source-{label}"),
                mark(label, s.finance_view.tiller == tiller),
                move |s| {
                    s.finance_view = View {
                        tiller,
                        ..View::default()
                    };
                    s.month = None;
                    s.input = TextEdit::default();
                    s.drill.clear();
                    s.selected = None;
                    Ok(())
                },
            ));
        }
        c = c.child(sources);
        if s.finance_view.tiller {
            c = c.child(t.small(format!("Selected workbook · {}", workbook.title)))
        }
    }
    if std::ptr::eq(f, &s.data.finance) {
        c = release_receipt(s, t, c);
    }
    c = c.child(spending(s, t, f)).child(balances(s, t, f));
    if !f.positions.is_empty() {
        c = c.child(portfolio(s, t, f));
    }
    if !s.demo {
        if std::ptr::eq(f, &s.data.finance) {
            let mut files=t.card().child(t.heading("Statements")).child(t.small("Choose a CSV file and review the totals. Enter the statement date for undated holdings."))
            .child(t.field(&s.body,"as-of","Statement date").placeholder("YYYY-MM-DD",t.quiet).on_edit(|s:&mut State|&mut s.body));
            for k in [
                Kind::Transactions,
                Kind::Balances,
                Kind::Positions,
                Kind::Lots,
            ] {
                files = files
                    .child(t.body(k.to_string()))
                    .child(t.files(FileKind::Finance(k), &k.to_string()));
            }
            c = c.child(files);
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            c = c.child(google::finance(s, t));
        }
    }
    c
}
#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    #[test]
    fn atlas_imported_views_drill_to_a_holding_and_show_its_snapshot() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.example();
        s.finance_view.months = Some(3);
        let t = Theme::new(false);
        let _ = portfolio(&s, t, book(&s));
        inspect(&mut s, "Growth");
        inspect(&mut s, "US equities");
        s.finance_view.lens = Lens::Map;
        let _ = portfolio(&s, t, book(&s));
        inspect(&mut s, "BROAD");
        s.finance_view.lens = Lens::Ledger;
        let _ = portfolio(&s, t, book(&s));
        assert_eq!(s.finance_view.holding.as_deref(), Some("BROAD"));
        assert_eq!(s.drill, ["Growth", "US equities"]);
    }
    #[test]
    fn transaction_export_respects_category_period_and_search() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.example();
        assert_eq!(selected_month(&s, book(&s)), Some("2026-11"));
        s.finance_view.all_months = true;
        assert_eq!(selected(&s, book(&s)).len(), 18);
        s.finance_view.all_months = false;
        s.month = Some("2026-10".into());
        s.finance_view.category = Some("Groceries".into());
        s.input = TextEdit::new("Market");
        let csv = transactions_csv(selected(&s, book(&s)));
        assert_eq!(csv.lines().count(), 2);
        assert!(csv.contains("2026-10-09") && csv.contains("Groceries"));
        assert!(!csv.contains("Paycheck"));
    }

    #[test]
    fn account_map_preserves_sign_and_duplicate_account_names() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let mut f = example();
        f.balances
            .iter_mut()
            .for_each(|b| b.account = "Same".into());
        let accounts = f.accounts("2026-11-20");
        let map = balance_tiles(&accounts);
        assert_eq!(map.len(), 2);
        assert_eq!(map[0].value.cents(), 18462000);
        assert_eq!(map[1].value.cents(), -153000);
        assert_eq!(map[1].area(), 153000);
        assert_ne!(map[0].account_id, map[1].account_id);
        s.finance_view.balance_map = true;
        s.finance_view.balance_account = map[1].account_id.map(str::to_owned);
        let _ = balances(&s, Theme::new(false), &f);
        assert_eq!(
            s.finance_view.balance_account.as_deref(),
            Some("example-card")
        );
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn tiller_exports_use_only_the_selected_workbook() {
        use sakina_finance::tiller::Workbook;
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let mut f = example();
        f.transactions.truncate(3);
        s.google.current = Some(Workbook {
            id: "private".into(),
            title: "Test".into(),
            snapshot: f,
        });
        assert!(book(&s).balances.is_empty());
        s.finance_view.tiller = true;
        s.input = TextEdit::new("market");
        assert_eq!(transactions_csv(selected(&s, book(&s))).lines().count(), 2);
        assert_eq!(book(&s).csv(Kind::Balances).lines().count(), 7);
        s.google.current = None;
        assert!(book(&s).balances.is_empty());
    }
}
