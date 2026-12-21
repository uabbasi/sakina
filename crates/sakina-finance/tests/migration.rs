use sakina_finance::Finance;

#[test]
fn apple_statement_and_portfolio_preserve_decimal_tokens_and_optionals() {
    let book=Finance::from_apple(
        Some(br#"{"rows":[{"date":"3/2/2026","amount":10000000000000000.01,"description":"Book"}]}"#),
        Some(br#"{"positions":[{"date":"2026-02-10","account":"IRA","symbol":"A","name":"ABC","group":"Stock","assetClass":"US","value":38.11,"quantity":0.012345678912,"netFlows":0}],"balances":[{"date":"2026-02-10","account":"Card","accountClass":"Liability","accountID":"cc1","balance":25}]}"#)
    ).unwrap();
    let tx = &book.transactions[0];
    assert_eq!(tx.amount.cents(), 1000000000000000001);
    assert_eq!(tx.date, "2026-03-02");
    assert_eq!(tx.category, "Uncategorized");
    assert_eq!(
        book.positions[0].quantity.as_deref(),
        Some("0.012345678912")
    );
    assert_eq!(book.positions[0].net_flows.unwrap().cents(), 0);
    assert_eq!(book.positions[0].basis, None);
    assert_eq!(book.balances[0].account_id, "cc1");
    assert_eq!(book.net_worth()[0].net.cents(), 2500);
    assert!(book.lots.is_empty());
    assert_eq!(
        book,
        serde_json::from_slice(&serde_json::to_vec(&book).unwrap()).unwrap()
    );
}

#[test]
fn android_datastore_decoding_preserves_identity_and_amounts() {
    let book=Finance::from_android(
        Some(br#"[{"date":"2026-02-10","name":"Library","dollars":"-55"}]"#),
        Some(br#"[{"date":"2026-02-10","name":"Credit","dollars":"-5.02","account":"a1","type":"Liability"}]"#),
        Some(br#"{"holdings":[{"date":"2026-02-10","account":"IRA","symbol":"A","name":"ABC","group":"Stock","assetClass":"US","value":"38.11","quantity":"1","flows":"12"}],"lots":[{"date":"2026-02-10","account":"IRA","symbol":"A","acquired":"2025-02-10","quantity":"1","basis":"12"}]}"#)
    ).unwrap();
    assert_eq!(book.transactions[0].description, "Library");
    assert_eq!(book.months()[0].expense.cents(), 5500);
    assert_eq!(book.balances[0].account_id, "a1");
    assert_eq!(book.balances[0].account, "Credit");
    assert_eq!(book.net_worth()[0].net.cents(), -502);
    assert_eq!(book.positions[0].net_flows.unwrap().cents(), 1200);
    assert_eq!(book.open_lots(&book.positions[0])[0].basis.cents(), 1200);
}

#[test]
fn invalid_data_does_not_become_a_partial_book() {
    let statement =
        Some(br#"{"rows":[{"date":"3/2/2026","amount":25,"description":"Book"}]}"#.as_slice());
    assert!(Finance::from_apple(statement, Some(b"{}")).is_err());
    assert!(Finance::from_apple(statement,Some(br#"{"positions":[],"balances":[{"date":"2026-02-30","account":"Card","accountClass":"Liability","accountID":"cc1","balance":25}]}"#)).is_err());
    assert!(Finance::from_android(None,None,Some(br#"{"holdings":[],"lots":[{"date":"2026-02-10","account":"IRA","symbol":"A","acquired":"2025-02-10","quantity":"=SUM(1)","basis":"12"}]}"#)).is_err());
    assert!(Finance::from_android(None, None, Some(br#"{"positions":[],"balances":[]}"#)).is_err());
}
