use sakina_finance::{Finance, Import, Kind, Kind::*, Money};

fn load(book: &mut Finance, kind: Kind, csv: &str) {
    let preview = Import::parse(kind, csv.as_bytes(), None).unwrap();
    assert!(!preview.summary().is_empty());
    book.apply(preview.clone());
    let once = book.clone();
    book.apply(preview);
    assert_eq!(once, *book);
    let export = book.csv(kind);
    let mut restored = book.clone();
    restored.apply(Import::parse(kind, export.as_bytes(), None).unwrap());
    assert_eq!(*book, restored);
    let json = serde_json::to_string(book).unwrap();
    assert_eq!(*book, serde_json::from_str::<Finance>(&json).unwrap());
}

#[test]
fn cash_flow_and_visible_ledger() {
    let mut book = Finance::default();
    load(
        &mut book,
        Transactions,
        "\u{feff}Date,Payee,Amount,Category,Account,Type,Currency\r\n11/2/2026,\"Books, Inc.\",\"($1,240.50)\",Study,Cash,Expense,USD\r\n2026-11-03,\"A \"\"refund\"\"\",8.01,Study,Cash,Expense,USD\r\n11/2/2026,Card payment,-1200,Card,Bank,Transfer,USD\n11/3/2026,Salary,3000,Pay,Bank,Income,usd\n12/1/2026,\"Cup\nof tea\",-0.10,,, ,USD",
    );
    let months = book.months();
    assert_eq!(months[0].date, "2026-11");
    assert_eq!(months[0].income.to_string(), "$3,000.00");
    assert_eq!(months[0].expense.to_string(), "$1,232.49");
    assert_eq!(months[1].expense.cents(), 10);
    assert_eq!(book.categories(None)[1].name, "Uncategorized");
    assert_eq!(book.ledger(None, None, "bank").len(), 2);
    assert_eq!(
        book.ledger(Some("2026-11"), Some("Study"), "")[0].description,
        "A \"refund\""
    );
    load(
        &mut book,
        Transactions,
        "Date,Merchant,Amount\n2026-03-03,Store,-10",
    );
    assert_eq!(book.transactions.len(), 1);
}

#[test]
fn no_partial_imports_or_amount_prefixes() {
    for last in [
        "2026-02-29,Ticket,4,USD",
        "2026-11-03,Ticket,3ABC,USD",
        "2026-11-03,Ticket,25９,USD",
        "2026-11-03,Ticket,5.０１,USD",
        "2026-11-03,Ticket,3,EUR",
        "2026-11-03,Ticket,1.345,USD",
        "2026-11-03,Ticket,\"12,00\",USD",
        "2026-11-03,\"Ticket,3,USD",
        "2026-11-03,\"A\"B,1,USD",
        "2026-11-03,Ticket,1,USD,4",
    ] {
        let csv = format!("Date,Description,Amount,Currency\n2026-11-01,Books,-4,USD\n{last}");
        assert!(
            Import::parse(Transactions, csv.as_bytes(), None).is_err(),
            "{last}"
        );
    }
    let header = "Date,Payee,Amount\n";
    let csv = format!("{header}{}", "2026-12-01,Books,4\n".repeat(10_000));
    for input in [csv.trim_end(), &csv] {
        assert_eq!(
            Import::parse(Transactions, input.as_bytes(), None)
                .unwrap()
                .len(),
            10_000
        );
    }
    assert!(
        Import::parse(
            Transactions,
            format!("{csv}2026-12-01,Books,1").as_bytes(),
            None
        )
        .is_err()
    );
    for bad in ["Date,Payee,Amount,Amount\n2026-01-01,X,1,1", header, ""] {
        assert!(Import::parse(Transactions, bad.as_bytes(), None).is_err());
    }
    assert!(Import::parse(Transactions, &[0xff], None).is_err());
    assert!(Import::parse(Transactions, &vec![0; 2_000_001], None).is_err());
}

#[test]
fn spreadsheet_formulas_are_quoted_but_negative_numbers_stay_numeric() {
    let mut book = Finance::default();
    book.apply(
        Import::parse(
            Transactions,
            b"Date,Description,Amount,Category\n2026-01-01,=SUM(A1),-1.23,@foo",
            None,
        )
        .unwrap(),
    );
    assert!(
        book.csv(Transactions)
            .contains("\"'=SUM(A1)\",-1.23,\"'@foo\"")
    );
}

#[test]
fn balances_are_carried_and_debt_sign_depends_on_header() {
    let mut book = Finance::default();
    load(
        &mut book,
        Balances,
        "Date,Account,Class,Balance,Account ID\n11/1/2026,IRA,Asset,80,id1\n2026-11-02,Card,Liability,5,id2\n2026-11-03,IRA,Asset,95,id1",
    );
    load(
        &mut book,
        Balances,
        "Date,Account,Class,Signed Balance,Account ID\n2026-11-04,Credit,Liability,20,id2",
    );
    let history = book.net_worth();
    assert_eq!(
        history.iter().map(|p| p.net.cents()).collect::<Vec<_>>(),
        [8000, 7500, 9000, 11500]
    );
    assert_eq!(history[1].liabilities.cents(), 500);
    assert_eq!(history[3].accounts, 2);
    assert_eq!(book.accounts("2026-11-02")[1].date, "2026-11-01");
    assert!(
        Import::parse(
            Balances,
            b"Date,Account,Balance\n2026-11-01,IRA,1\n2026-11-01,IRA,2",
            None
        )
        .is_err()
    );
}

#[test]
fn snapshots_replace_by_account_date_and_compare_only_evidence() {
    let mut book = Finance::default();
    load(
        &mut book,
        Positions,
        "Date,Account,Symbol,Market Value,Cumulative Net Flows\n2026-10-14,IRA,Z,7,\n2026-10-15,IRA,A,100,0\n2026-10-15,IRA,B,200,\n2026-11-15,IRA,OLD,0,\n2026-11-15,Bank,A,9,",
    );
    let csv=b"Account,Ticker,Value,Cumulative Net Flows,Shares,Cost Basis\nIRA,A,130,20,1.123456789123,90\nIRA,B,250,,2,--";
    assert!(Import::parse(Positions, csv, None).is_err());
    book.apply(Import::parse(Positions, csv, Some("11/15/2026")).unwrap());
    let export = book.csv(Positions);
    load(&mut book, Positions, &export);
    assert_eq!(book.positions.len(), 6);
    assert!(book.net_worth().is_empty());
    let snapshots = book.atlas("IRA", Some(1), &[]);
    assert_eq!(snapshots.len(), 2);
    assert_eq!(snapshots[0].date, "2026-10-15");
    assert_eq!(snapshots[1].total.cents(), 38000);
    let moves = snapshots[1].changes_since(&snapshots[0]);
    let a = moves.iter().find(|m| m.symbol == "A").unwrap();
    assert_eq!(a.market.unwrap().cents(), 1000);
    assert_eq!(a.change.cents(), 3000);
    assert_eq!(a.moved.unwrap().cents(), 2000);
    assert_eq!(a.change_fraction(), Some(0.3));
    assert!(
        moves
            .iter()
            .find(|m| m.symbol == "B")
            .unwrap()
            .market
            .is_none()
    );
    let last = book
        .atlas("IRA", None, &["Investments".into(), "Unclassified".into()])
        .pop()
        .unwrap();
    assert_eq!(last.buckets[0].name, "B");
    assert_eq!(last.holdings[0].basis, None);
    assert_eq!(last.holdings[1].quantity.as_deref(), Some("1.123456789123"));
    assert_eq!(last.holdings[1].gain().unwrap().cents(), 4000);
}

#[test]
fn lots_preserve_duplicate_acquisition_days_and_do_not_double_count() {
    let mut book = Finance::default();
    load(
        &mut book,
        Positions,
        "Date,Account,Symbol,Market Value\n2026-11-20,IRA,ABC,140",
    );
    load(
        &mut book,
        Lots,
        "Account,Date,Symbol,Acquired,Quantity,Basis\nIRA,2026-11-20,ABC,2026-01-02,2,50\nIRA,2026-11-20,ABC,2026-01-02,3,75\nOther,2026-11-20,ABC,2026-01-02,5,100",
    );
    assert_eq!(book.open_lots(&book.positions[0]).len(), 2);
    assert!(book.net_worth().is_empty());
    assert_eq!(book.atlas("IRA", None, &[])[0].total.cents(), 14000);
    for bad in [
        "2026-12-01,3,75",
        "2026-01-02,0,50",
        "2026-01-02,1.1111111111111,50",
        "2026-01-02,3,-1",
    ] {
        let csv = format!("Account,Date,Symbol,Acquired,Quantity,Basis\nIRA,2026-11-20,ABC,{bad}");
        assert!(Import::parse(Lots, csv.as_bytes(), None).is_err());
    }
}

#[test]
fn cash_never_discards_cent_precision_on_round_trip() {
    let mut book = Finance::default();
    load(
        &mut book,
        Transactions,
        "Date,Payee,Amount\n2026-11-01,Books,10000000000000000.01\n2026-11-01,Books,-10000000000000000.00",
    );
    let nov = &book.months()[0];
    assert_eq!(nov.income - nov.expense, Money::from_cents(1));
}

#[test]
fn maximum_width_amounts_are_portable() {
    let mut book = Finance::default();
    load(
        &mut book,
        Transactions,
        "Date,Payee,Amount\n2026-11-01,Books,123456789012345678901234567.1",
    );
    assert!(Money::parse("+12345678901234567890123456789").is_err());
}

#[test]
fn malformed_csv_never_replaces_prior_report() {
    for item in [
        "Date,Symbol,Market Value\n2026-11-31,ABC,44",
        "Date,Symbol,Market Value\n2026-11-21,ABC,44oops",
        "Date,Symbol,Market Value\n2026-11-21,ABC,44\n2026-11-21,ABC,66",
        "Date,Symbol,Market Value\n2026-11-21,ABC,-4",
        "Date,Symbol,Market Value\n2026-11-21,ABC,44\n , , ",
    ] {
        assert!(
            Import::parse(Positions, item.as_bytes(), Some("2026-11-21")).is_err(),
            "{item}"
        );
    }
}

#[test]
fn month_end_sorting_and_missing_flows() {
    use sakina_finance::Sort;
    let mut book = Finance::default();
    load(
        &mut book,
        Positions,
        "Date,Symbol,Market Value,Basis\n2024-02-29,A,0,\n2024-03-31,B,10,25\n2024-03-31,A,20,\n2024-03-31,C,5,10",
    );
    let mut snaps = book.atlas("Portfolio", Some(1), &[]);
    let mut latest = snaps.pop().unwrap();
    let changes = latest.changes_since(&snaps[0]);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].change_fraction(), None);
    assert_eq!(changes[0].market, None);
    for (sort, desc, expected) in [
        (Sort::Basis, true, "BCA"),
        (Sort::Basis, false, "CBA"),
        (Sort::Holding, true, "CBA"),
        (Sort::Value, false, "CBA"),
    ] {
        latest.sort(sort, desc);
        assert_eq!(
            latest
                .holdings
                .iter()
                .map(|r| r.symbol.as_str())
                .collect::<String>(),
            expected
        );
    }
}
#[test]
fn atlas_sample_matches_months_buckets_flows_and_holdings() {
    use sakina_finance::{Rank, example};
    let f = example();
    assert_eq!(f.months().len(), 3);
    assert_eq!(f.months()[2].expense.cents(), 241000);
    assert_eq!(f.net_worth()[2].net.cents(), 18309000);
    let all = f.atlas("Example brokerage", None, &[]);
    assert_eq!(all.len(), 410);
    assert_eq!(all[0].date, "2025-10-07");
    let last = all.last().unwrap();
    assert_eq!(last.total.cents(), 18462000);
    assert_eq!(last.buckets.len(), 3);
    let subset = f.atlas(
        "Example brokerage",
        Some(3),
        &["Growth".into(), "US equities".into()],
    );
    let start = &subset[0];
    assert_eq!(start.date, "2026-08-20");
    let end = subset.last().unwrap();
    assert_eq!(end.holdings.len(), 2);
    for field in [Rank::Dollars, Rank::Percent, Rank::Market] {
        let changes = end.rank(start, field);
        assert_eq!(changes.len(), 2);
        let broad = changes.iter().find(|v| v.symbol == "BROAD").unwrap();
        assert_eq!(broad.moved.unwrap().cents(), 190000);
        assert_eq!(broad.market.unwrap(), broad.change - broad.moved.unwrap());
    }
}

#[test]
fn ranked_changes_filter_unreported_market_and_zero_opening() {
    use sakina_finance::Rank;
    let mut book = Finance::default();
    load(
        &mut book,
        Positions,
        "Date,Account,Symbol,Value,Cumulative Net Flows\n2026-01-01,X,A,1,\n2026-01-01,X,B,40,0\n2026-01-01,X,C,0,0\n2026-02-01,X,A,8,\n2026-02-01,X,B,20,1\n2026-02-01,X,C,1,1",
    );
    let range = book.atlas("X", None, &[]);
    let rank = |key| {
        range[1]
            .rank(&range[0], key)
            .into_iter()
            .map(|v| v.symbol)
            .collect::<Vec<_>>()
    };
    assert_eq!(rank(Rank::Dollars), ["B", "A", "C"]);
    assert_eq!(rank(Rank::Percent), ["A", "B"]);
    assert_eq!(rank(Rank::Market), ["B", "C"]);
}
