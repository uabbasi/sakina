use super::*;
use sakina_finance::{Finance, Import, Kind};

pub(crate) fn example() -> Finance {
    let mut f = Finance::default();
    for (kind, csv) in [
        (
            Kind::Transactions,
            "Date,Payee,Amount,Category,Account\n2026-11-21,Market,-36.75,Groceries,Cash\n2026-11-12,Studio,805.00,Income,Checking\n2026-11-17,Books,-49.99,Study,Cash",
        ),
        (
            Kind::Positions,
            "Date,Account,Ticker,Name,Value,Group,Class,Cost Basis\n2026-10-31,Example,LAKE,Lake Fund,1200,Stocks,Equity,910\n2026-10-31,Example,BAY,Bay Notes,800,Bonds,Fixed,790\n2026-11-21,Example,LAKE,Lake Fund,1240,Stocks,Equity,910\n2026-11-21,Example,BAY,Bay Notes,810,Bonds,Fixed,790",
        ),
    ] {
        f.apply(Import::parse(kind, csv.as_bytes(), None).expect("valid example"));
    }
    f
}

fn portfolio(s: &State, t: Theme) -> El {
    let f = &s.data.finance;
    let accounts = f
        .positions
        .iter()
        .map(|p| &p.account)
        .collect::<std::collections::BTreeSet<_>>();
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
    let mut tabs = row().w_full().scroll_x().gap(6.);
    for (i, a) in accounts.iter().enumerate() {
        let account = (*a).clone();
        tabs = tabs.child(t.button(format!("account-{i}"), *a, move |s| {
            s.account = account.clone();
            s.drill.clear();
            s.selected = None;
            Ok(())
        }));
    }
    c = c.child(tabs);
    let timeline = f.atlas(current, None, &s.drill);
    if timeline.is_empty() {
        return c;
    }
    let index = s
        .selected
        .unwrap_or(timeline.len() - 1)
        .min(timeline.len() - 1);
    let snap = &timeline[index];
    c = c
        .child(t.small(format!("{}   /   {}", current, snap.date)))
        .child(labelled(snap.total.to_string(), 28., 600., t.ink));
    if timeline.len() > 1 {
        let mut dates = row().w_full().scroll_x().gap(6.);
        for (i, day) in timeline.iter().enumerate() {
            dates = dates.child(t.button(format!("date-{i}"), &day.date, move |s| {
                s.selected = Some(i);
                Ok(())
            }));
        }
        c = c.child(dates);
    }
    if !s.drill.is_empty() {
        c = c.child(
            t.button("up", format!("Back from {}", s.drill.join(" / ")), |s| {
                s.drill.pop();
                Ok(())
            }),
        );
    }
    let max = snap
        .buckets
        .iter()
        .map(|b| b.value.cents().unsigned_abs())
        .max()
        .unwrap_or(1)
        .max(1);
    for (i, b) in snap.buckets.iter().enumerate() {
        let name = b.name.clone();
        let tag = format!("{}   ·   {}", b.name, b.value);
        let label = if s.drill.len() < 2 {
            t.button(format!("bucket-{i}"), tag, move |s| {
                s.drill.push(name.clone());
                Ok(())
            })
        } else {
            t.body(tag)
        };
        c = c.child(label).child(
            el().w(212. * b.value.cents().unsigned_abs() as f32 / max as f32)
                .h(5.)
                .fill(t.accent)
                .radius(3.),
        );
    }
    c = c.child(t.heading("Holdings"));
    for p in &snap.holdings {
        c = c.child(t.body(format!("{}   ·   {}   ·   {}", p.symbol, p.name, p.value)));
        if let Some(b) = p.basis {
            c = c.child(t.small(format!("Cost basis   {b}")));
        }
        for lot in f.open_lots(p) {
            c = c.child(t.small(format!(
                "{}   ·   {} shares   ·   {}",
                lot.acquired, lot.quantity, lot.basis
            )));
        }
    }
    if index > 0 {
        c = c.child(t.heading("Change since first snapshot"));
        for change in snap.changes_since(&timeline[0]) {
            let market = change
                .market
                .map_or_else(|| "Flow data unavailable".into(), |v| format!("Market {v}"));
            c = c.child(t.small(format!(
                "{}    {}    {market}",
                change.symbol, change.change
            )));
        }
    }
    c
}
pub(super) fn overview(s: &State, t: Theme) -> El {
    let f = &s.data.finance;
    let mut c = col().gap(14.).w_full().child(t.heading("Finance"));
    let mut net = t.card().child(t.heading("Net worth"));
    if f.balances.is_empty() {
        net = net.child(t.small("Import dated balances for a net worth history."));
    }
    for row in f.net_worth().iter().rev() {
        net = net
            .child(t.body(format!("{}    {}", row.date, row.net)))
            .child(t.small(format!(
                "Assets {}   ·   Liabilities {}",
                row.assets, row.liabilities
            )));
    }
    if !f.positions.is_empty() {
        c = c.child(portfolio(s, t));
    }
    c = c.child(net);
    if !f.transactions.is_empty() {
        let mut ledger = t
            .card()
            .child(t.heading("Spending"))
            .child(t.input(s, "Search transactions"));
        let mut tabs = row()
            .scroll_x()
            .w_full()
            .gap(6.)
            .child(t.button("all", "All", |s| {
                s.month = None;
                Ok(())
            }));
        for (i, m) in f.months().into_iter().rev().enumerate() {
            let month = m.date;
            tabs = tabs.child(t.button(
                format!("month-{i}"),
                format!("{}   {}", month, m.expense),
                move |s| {
                    s.month = Some(month.clone());
                    Ok(())
                },
            ));
        }
        ledger = ledger.child(tabs);
        for b in f.categories(s.month.as_deref()) {
            ledger = ledger.child(t.small(format!("{}   {}", b.name, b.value)));
        }
        ledger = ledger.child(t.heading("Transactions"));
        for tx in f.ledger(s.month.as_deref(), None, &s.input.text) {
            ledger = ledger
                .child(t.body(format!("{}   {}", tx.description, tx.amount)))
                .child(t.small(format!("{}    {}    {}", tx.date, tx.account, tx.category)));
        }
        c = c.child(ledger);
    }
    if !s.demo {
        let mut files=t.card().child(t.heading("Statements")).child(t.small("Choose a CSV file and review the totals. Enter the statement date for undated holdings."))
            .child(text_input(&s.body,TextStyle::new(15.,450.)).key("as-of").label("Statement date").placeholder("YYYY-MM-DD",t.quiet).w_full().h(44.).px(12.).radius(10.).color(t.ink).fill(t.bg).on_edit(|s:&mut State|&mut s.body));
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
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            c = c.child(google::finance(s, t));
        }
    }
    c
}
