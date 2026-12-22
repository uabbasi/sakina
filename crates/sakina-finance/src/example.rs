//! The same fictional household as FinanceDashboard and the 410-day Atlas fixture.
//! Only the generated example price wiggle uses floating point.
use crate::{Balance, Finance, Money, Position, Transaction};
use chrono::{Days, NaiveDate};
pub fn example() -> Finance {
    let dollars = |value: i64| Money::from_cents(i128::from(value) * 100);
    let mut f = Finance::default();
    for month in 9..=11 {
        for (day, description, value, category) in [
            (1, "Paycheck", 5850, "Income"),
            (3, "Rent", -1700, "Housing"),
            (9, "Neighborhood market", -475 + month, "Groceries"),
            (14, "Transit pass", -85, "Transport"),
            (19, "Books and supplies", -100 - month, "Education"),
            (20, "Utilities", -50, "Utilities"),
        ] {
            f.transactions.push(Transaction {
                date: format!("2026-{month:02}-{day:02}"),
                description: description.into(),
                category: category.into(),
                amount: dollars(value),
                account: "Example checking".into(),
                kind: if value > 0 { "Income" } else { "Expense" }.into(),
            });
        }
    }
    for (date, assets, debt) in [
        ("2026-09-20", 177850, 1980),
        ("2026-10-20", 182480, 1740),
        ("2026-11-20", 184620, 1530),
    ] {
        for (account, amount, kind, id) in [
            (
                "Investment and cash accounts",
                assets,
                "Asset",
                "example-assets",
            ),
            ("Credit card", -debt, "Liability", "example-card"),
        ] {
            f.balances.push(Balance {
                date: date.into(),
                account: account.into(),
                balance: dollars(amount),
                account_class: kind.into(),
                account_id: id.into(),
            });
        }
    }
    let holdings = [
        (
            "Growth",
            "US equities",
            "BROAD",
            "Broad market fund",
            52800,
            45800,
            1900,
            43000,
        ),
        (
            "Growth",
            "US equities",
            "SMALL",
            "Small company fund",
            13400,
            12700,
            800,
            11900,
        ),
        (
            "Growth",
            "International equities",
            "WORLD",
            "International index fund",
            22400,
            21300,
            650,
            20200,
        ),
        (
            "Defensive",
            "Bonds",
            "TREASURY",
            "Treasury ladder",
            24900,
            24100,
            570,
            24100,
        ),
        (
            "Defensive",
            "Bonds",
            "CORE",
            "Core bond fund",
            14000,
            14800,
            400,
            14500,
        ),
        (
            "Defensive",
            "Cash",
            "RESERVE",
            "Cash reserve",
            25500,
            23100,
            2400,
            25500,
        ),
        (
            "Real assets",
            "Property",
            "REIT",
            "Property fund",
            19600,
            16800,
            300,
            16500,
        ),
        (
            "Real assets",
            "Precious metals",
            "GOLD",
            "Gold fund",
            12020,
            10700,
            100,
            10700,
        ),
    ];
    let end = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap();
    for index in 0..410 {
        let date = (end - Days::new(409 - index)).to_string();
        for (j, (group, class, symbol, name, value, base, moved, cost)) in
            holdings.iter().copied().enumerate()
        {
            let before = index < 393 - 2 * j as u64;
            let (i, j) = (index as f64, j as f64);
            let t = i / 409.;
            let v = value as f64;
            let wiggle = (i / 8. + j).sin() * v * 0.025 + (i / 3.7 + j).sin() * v * 0.008;
            let slow = if index < 379 { (t - 1.) * v * 0.18 } else { 0. };
            let shock = if (391..399).contains(&index) {
                -v * 0.021
            } else {
                0.
            };
            let price = v - (value - base) as f64 * (1. - t) * 3.3
                + slow
                + (wiggle + shock) * ((409. - i) / 4.).min(1.)
                - if before { moved as f64 } else { 0. };
            f.positions.push(Position {
                date: date.clone(),
                account: "Example brokerage".into(),
                symbol: symbol.into(),
                name: name.into(),
                group: group.into(),
                asset_class: class.into(),
                value: dollars(price.round() as i64),
                quantity: None,
                basis: Some(dollars(if before { cost - moved } else { cost })),
                net_flows: Some(dollars(if before { 0 } else { moved })),
            });
        }
    }
    f
}
