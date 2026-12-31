use sakina_finance::tiller::{list_tiller, read_tiller, spreadsheet_id};
use serde_json::{Value, json};

#[test]
fn only_extract_spreadsheet_ids_and_limit_drive_fields() {
    let id = "AbC_fixture-1234";
    assert_eq!(spreadsheet_id(id), Some(id));
    assert_eq!(
        spreadsheet_id("https://docs.google.com/spreadsheets/d/AbC_fixture-1234/edit#gid=0"),
        Some(id)
    );
    for bad in [
        "https://docs.google.com.example.org/spreadsheets/d/AbC_fixture-1234",
        "https://docs.google.com/presentation/d/AbC_fixture-1234",
        "https://docs.google.com/spreadsheets/d/%2e%2e",
    ] {
        assert_eq!(spreadsheet_id(bad), None);
    }
    let files=list_tiller(|url| {
        assert!(url.starts_with("https://www.googleapis.com/drive/v3/files?"));
        assert!(url.contains("fields=files%28id%2Cname%29"));
        Ok(br#"{"files":[{"id":"AbC_fixture-1234","name":"Sample"},{"id":"..","name":"Invalid"}]}"#.to_vec())
    }).unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].name, "Sample");
}

fn workbook(
    locale: &str,
    balances: Value,
    currency: &str,
    amount: &str,
) -> Result<sakina_finance::Finance, String> {
    let mut phase = 0;
    let book = read_tiller("TillerFixture123", |url| {
        assert!(url.starts_with("https://sheets.googleapis.com/v4/spreadsheets/TillerFixture123"));
        assert!(!url.contains("Private"));
        phase += 1;
        let result = match phase {
            1 => {
                json!({"properties":{"title":"Sample","locale":locale},"sheets":[{"properties":{"title":"Transactions"}},{"properties":{"title":"Balance History"}},{"properties":{"title":"Categories"}},{"properties":{"title":"Private notes"}}]})
            }
            2 => json!({"valueRanges":[
                {"values":[["Description","Amount","Date","Category","Transaction ID","Currency","Private memo"]]},
                {"values":[["Date","Account","Balance","Class","Account ID","Time"]]},
                {"values":[["Category","Type"]]}
            ]}),
            3 => {
                assert!(url.contains("valueRenderOption=UNFORMATTED_VALUE"));
                assert!(!url.contains("G2%3AG"));
                let columns = vec![
                    json!([45658, 45659, 45659]),
                    json!(["Tea", "Transfer", "Transfer"]),
                    json!([amount, -100, -100]),
                    json!(["Cafe", "Move", "Move"]),
                    json!(["a", "b", "b"]),
                    json!([currency]),
                ];
                let items = columns
                    .into_iter()
                    .chain(balances.as_array().unwrap().iter().cloned())
                    .chain([json!(["Cafe", "Move"]), json!(["Expense", "Transfer"])])
                    .map(|column| json!({"values":[column]}))
                    .collect::<Vec<_>>();
                json!({"valueRanges":items})
            }
            _ => panic!("unexpected request"),
        };
        Ok(result.to_string().into_bytes())
    })?;
    assert_eq!(phase, 3);
    assert_eq!(book.title, "Sample");
    Ok(book.snapshot)
}

#[test]
fn read_only_selected_sheet_columns_and_preserve_transfer_semantics() {
    let cols = json!([
        [45658, 45658, 45658],
        ["Card", "Card", "Bank"],
        [100, 85, 1234],
        ["Liability", "Liability", "Asset"],
        ["a", "a", "b"],
        [0.2, 0.5, 0.4]
    ]);
    let book = workbook("en_US", cols, "USD", "-12.445").unwrap();
    assert_eq!(book.transactions.len(), 2);
    assert_eq!(book.months()[0].expense.cents(), 1245);
    assert_eq!(book.transactions[1].kind, "Transfer");
    assert_eq!(book.balances[0].date, "2025-01-01");
    assert_eq!(book.balances[0].balance.cents(), -8500);
    assert_eq!(book.net_worth()[0].net.cents(), 114900);
}

#[test]
fn a_float_residue_reads_as_zero_and_a_large_exponent_is_refused() {
    let cols = |balance: f64| json!([[45658], ["Bank"], [balance], ["Asset"], ["b"], [0.4]]);
    let book = workbook("en_US", cols(1.1368683772161603e-13), "USD", "-12.445").unwrap();
    assert_eq!(book.balances[0].balance.cents(), 0);
    assert!(workbook("en_US", cols(1.5e22), "USD", "-12.445").is_err());
}

#[test]
fn reconcile_legacy_account_identity_and_use_fractional_dates_for_latest_observation() {
    let cols = json!([
        [45658.10001, 45658.10002, 45659],
        ["Card", "Card", "Card"],
        [20, -25, 10],
        ["Liability", "Liability", "Liability"],
        ["", "", "a"],
        []
    ]);
    let book = workbook("en_US", cols, "USD", "0").unwrap();
    assert_eq!(book.balances.len(), 2);
    assert_eq!(book.balances[0].balance.cents(), 2500);
    assert_eq!(book.balances[0].account_id, "a");
    assert_eq!(book.net_worth()[1].accounts, 1);
}
#[test]
fn reject_ambiguous_legacy_rows_mixed_currency_and_dates() {
    let cols = json!([["01/02/2026"], ["Cash"], [20], ["Asset"], [], []]);
    assert!(workbook("en_GB", cols.clone(), "USD", "23").is_err());
    assert!(workbook("en_US", cols.clone(), "CAD", "23").is_err());
    assert!(workbook("en_US", cols.clone(), "USD", "1.2oops").is_err());
    assert!(
        workbook("en_US", cols, "USD", "23").unwrap().balances[0]
            .account_id
            .starts_with("legacy:")
    );
    let ambiguous = json!([
        [45658, 45659, 45659],
        ["Card", "Card", "Card"],
        [20, -25, 10],
        ["Liability", "Liability", "Liability"],
        ["", "x", "a"],
        []
    ]);
    assert!(workbook("en_US", ambiguous, "USD", "23").is_err());
}
