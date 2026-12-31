//! Read-only Tiller adapter. The host supplies an authenticated Google
//! GET callback. It must limit each response to 48 MB and refuse redirects.
//! Keep this snapshot separate from the user's CSV book.
use crate::{Balance, Finance, Money, Transaction, csv::iso, money::decimal};
use chrono::{Days, NaiveDate};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use url::Url;

const BAD: &str = "Invalid Google workbook response.";
type Result<T> = std::result::Result<T, String>;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Sheet {
    pub id: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Workbook {
    pub id: String,
    pub title: String,
    pub snapshot: Finance,
}

/// Return only the validated ID, never a user-controlled request host.
pub fn spreadsheet_id(input: &str) -> Option<&str> {
    let text = input.trim();
    let id = if let Some(path) = text.strip_prefix("https://docs.google.com/spreadsheets/") {
        let mut parts = path.split(['/', '?', '#']);
        parts.find(|v| *v == "d")?;
        parts.next()?
    } else {
        text
    };
    ((10..=160).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')))
    .then_some(id)
}

fn request<T: DeserializeOwned>(
    url: &Url,
    get: &mut impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<T> {
    let bytes = get(url.as_str())?;
    if bytes.len() > 48_000_000 {
        return Err("Choose a smaller workbook.".into());
    }
    serde_json::from_slice(&bytes).map_err(|_| BAD.into())
}

pub fn list_tiller(mut get: impl FnMut(&str) -> Result<Vec<u8>>) -> Result<Vec<Sheet>> {
    #[derive(Deserialize)]
    struct Files {
        files: Vec<Sheet>,
    }
    let mut url = Url::parse("https://www.googleapis.com/drive/v3/files").unwrap();
    url.query_pairs_mut().extend_pairs([
        (
            "q",
            "trashed = false and mimeType = 'application/vnd.google-apps.spreadsheet'",
        ),
        ("orderBy", "modifiedTime desc"),
        ("pageSize", "12"),
        ("fields", "files(id,name)"),
        ("spaces", "drive"),
    ]);
    let data: Files = request(&url, &mut get)?;
    Ok(data
        .files
        .into_iter()
        .filter(|f| spreadsheet_id(&f.id) == Some(&f.id))
        .take(12)
        .collect())
}

#[derive(Deserialize)]
struct Properties {
    title: String,
    #[serde(default)]
    locale: String,
}
#[derive(Deserialize)]
struct Tab {
    properties: Properties,
}
#[derive(Deserialize)]
struct Metadata {
    properties: Properties,
    sheets: Vec<Tab>,
}
#[derive(Deserialize)]
struct Values {
    #[serde(default)]
    values: Vec<Vec<Box<RawValue>>>,
}
#[derive(Deserialize)]
struct Ranges {
    #[serde(rename = "valueRanges")]
    ranges: Vec<Values>,
}

fn column(mut n: usize) -> String {
    let mut s = String::new();
    while n > 0 {
        n -= 1;
        s.insert(0, (b'A' + (n % 26) as u8) as char);
        n /= 26;
    }
    s
}

fn ranges(
    base: &str,
    paths: &[String],
    dimension: &str,
    get: &mut impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<Vec<Vec<Cell>>> {
    let mut url = Url::parse(&format!("{base}/values:batchGet")).map_err(|_| BAD)?;
    for path in paths {
        url.query_pairs_mut().append_pair("ranges", path);
    }
    url.query_pairs_mut().extend_pairs([
        ("valueRenderOption", "UNFORMATTED_VALUE"),
        ("dateTimeRenderOption", "SERIAL_NUMBER"),
        ("majorDimension", dimension),
    ]);
    let result: Ranges = request(&url, get)?;
    if result.ranges.len() != paths.len() {
        return Err(BAD.into());
    }
    result
        .ranges
        .into_iter()
        .map(|r| {
            if r.values.len() > 1 {
                return Err(BAD.into());
            }
            r.values
                .into_iter()
                .next()
                .unwrap_or_default()
                .into_iter()
                .map(|token| Cell::read(token.get()))
                .collect()
        })
        .collect()
}

const TABS: &[(&str, &[&str], &[&str])] = &[
    (
        "Transactions",
        &["date", "description", "amount"],
        &["category", "account", "transaction id", "currency"],
    ),
    (
        "Balance History",
        &["date", "account", "balance", "class"],
        &["account id", "account #", "institution", "time", "currency"],
    ),
    ("Categories", &["category", "type"], &[]),
];

/// Request metadata, then relevant tab headers, then only the fields used
/// by the finance views. In particular, do not download private notes tabs.
pub fn read_tiller(input: &str, mut get: impl FnMut(&str) -> Result<Vec<u8>>) -> Result<Workbook> {
    let id = spreadsheet_id(input).ok_or("Choose a Google Sheets workbook.")?;
    let base = format!("https://sheets.googleapis.com/v4/spreadsheets/{id}");
    let mut metadata = Url::parse(&base).map_err(|_| BAD)?;
    metadata.query_pairs_mut().append_pair(
        "fields",
        "properties(title,locale),sheets(properties(title))",
    );
    let data: Metadata = request(&metadata, &mut get)?;
    let tabs = TABS
        .iter()
        .filter(|(name, _, _)| data.sheets.iter().any(|s| s.properties.title == *name))
        .collect::<Vec<_>>();
    if !tabs.iter().any(|(name, _, _)| *name != "Categories") {
        return Err("Choose a workbook with Transactions or Balance History.".into());
    }
    let paths = tabs
        .iter()
        .map(|(name, _, _)| format!("'{name}'!1:1"))
        .collect::<Vec<_>>();
    let headers = ranges(&base, &paths, "ROWS", &mut get)?;
    let mut fields = vec![];
    let mut paths = vec![];
    for ((tab, required, optional), header) in tabs.into_iter().zip(headers) {
        let names = header
            .iter()
            .map(|v| v.text.to_lowercase())
            .collect::<Vec<_>>();
        if !required.iter().all(|n| names.iter().any(|v| v == n)) {
            if *tab == "Categories" {
                continue;
            }
            return Err(format!("The {tab} tab requires {}.", required.join(", ")));
        }
        for key in required.iter().chain(*optional) {
            if let Some(index) = names.iter().position(|s| s == key) {
                let col = column(index + 1);
                paths.push(format!("'{tab}'!{col}2:{col}"));
                fields.push((*tab, *key));
            }
        }
    }
    let columns = ranges(&base, &paths, "COLUMNS", &mut get)?;
    let mut tables: HashMap<&str, Table> = HashMap::new();
    for ((tab, key), cells) in fields.into_iter().zip(columns) {
        tables.entry(tab).or_default().columns.insert(key, cells);
    }
    let snapshot = read_tables(&tables, &data.properties.locale)?;
    Ok(Workbook {
        id: id.into(),
        title: data.properties.title,
        snapshot,
    })
}

#[derive(Default)]
struct Cell {
    text: String,
    number: bool,
}

impl Cell {
    fn read(raw: &str) -> Result<Self> {
        match raw {
            "true" | "false" | "null" => Ok(Self::default()),
            s if s.starts_with('"') => Ok(Self {
                text: serde_json::from_str::<String>(s)
                    .map_err(|_| BAD)?
                    .trim()
                    .into(),
                number: false,
            }),
            s if s.starts_with(|c: char| c.is_ascii_digit() || c == '-') => Ok(Self {
                text: s.into(),
                number: true,
            }),
            _ => Err(BAD.into()),
        }
    }
    fn date(&self, locale: &str) -> Option<String> {
        if self.number {
            let whole = self.text.split('.').next()?.parse::<u64>().ok()?;
            if !(1..=150_000).contains(&whole) {
                return None;
            }
            Some(
                NaiveDate::from_ymd_opt(1899, 12, 30)?
                    .checked_add_days(Days::new(whole))?
                    .to_string(),
            )
        } else if !self.text.contains('/') || locale.starts_with("en_US") {
            iso(&self.text).ok()
        } else {
            None
        }
    }
    // Compare fractional days lexically after removing trailing zeros.
    fn fraction(&self) -> &str {
        self.text
            .split_once('.')
            .map(|(_, s)| s.trim_end_matches('0'))
            .filter(|s| s.bytes().all(|c| c.is_ascii_digit()))
            .unwrap_or("")
    }
    fn dollars(&self) -> Option<Money> {
        if self.text.contains(['$', '(', ')']) {
            return None;
        }
        // A formula that nets to zero can arrive as a residue such as 1.13E-13.
        if self.number && self.text.contains(['e', 'E']) {
            let residue = self.text.parse::<f64>().ok()?;
            return (residue.abs() < 0.005).then_some(Money::ZERO);
        }
        let amount = decimal(&self.text, 28)?;
        let Some((whole, part)) = amount.split_once('.') else {
            return Money::parse(&amount).ok();
        };
        if part.len() <= 2 {
            return Money::parse(&amount).ok();
        }
        let mut rounded = Money::parse(&format!("{whole}.{}", &part[..2])).ok()?;
        if part.as_bytes()[2] >= b'5' {
            rounded = rounded + Money::from_cents(if whole.starts_with('-') { -1 } else { 1 });
        }
        Some(rounded)
    }
}

#[derive(Default)]
struct Table {
    columns: HashMap<&'static str, Vec<Cell>>,
}
impl Table {
    fn count(&self) -> usize {
        self.columns
            .values()
            .map(Vec::len)
            .max()
            .unwrap_or_default()
    }
    fn get(&self, key: &str, i: usize) -> &Cell {
        static EMPTY: Cell = Cell {
            text: String::new(),
            number: false,
        };
        self.columns
            .get(key)
            .and_then(|v| v.get(i))
            .unwrap_or(&EMPTY)
    }
    fn text(&self, key: &str, i: usize) -> &str {
        &self.get(key, i).text
    }
    fn blank(&self, keys: &[&str], i: usize) -> bool {
        keys.iter().all(|k| self.text(k, i).is_empty())
    }
    fn check_currency(&self, i: usize) -> Result<()> {
        if !matches!(
            self.text("currency", i).to_ascii_uppercase().as_str(),
            "" | "USD"
        ) {
            return Err("Choose a USD workbook.".into());
        }
        Ok(())
    }
}

fn read_tables(tables: &HashMap<&str, Table>, locale: &str) -> Result<Finance> {
    let mut out = Finance::default();
    let mut categories = HashMap::new();
    if let Some(t) = tables.get("Categories") {
        for i in 0..t.count() {
            categories.insert(t.text("category", i).to_lowercase(), t.text("type", i));
        }
    }
    if let Some(t) = tables.get("Transactions") {
        let mut seen = HashSet::new();
        for i in 0..t.count() {
            if t.blank(&["date", "description", "amount"], i) {
                continue;
            }
            t.check_currency(i)?;
            let row = || {
                format!(
                    "Check the date, description and amount in Transactions row {}.",
                    i + 2
                )
            };
            let date = t.get("date", i).date(locale).ok_or_else(row)?;
            let amount = t.get("amount", i).dollars().ok_or_else(row)?;
            let description = t.text("description", i);
            if description.is_empty() {
                return Err(row());
            }
            let id = t.text("transaction id", i);
            if !id.is_empty() && !seen.insert(id) {
                continue;
            }
            let category = t.text("category", i);
            let kind = categories
                .get(&category.to_lowercase())
                .copied()
                .unwrap_or_default();
            out.transactions.push(Transaction {
                date,
                description: description.into(),
                amount,
                category: category.into(),
                account: t.text("account", i).into(),
                kind: kind.into(),
            });
        }
    }
    if let Some(t) = tables.get("Balance History") {
        out.balances = read_balances(t, locale)?;
    }
    if out.transactions.is_empty() && out.balances.is_empty() {
        return Err("Workbook has no transaction or balance records.".into());
    }
    out.validate()
}

fn read_balances(t: &Table, locale: &str) -> Result<Vec<Balance>> {
    let legacy = |i| {
        [
            t.text("institution", i),
            t.text("account", i),
            t.text("account #", i),
        ]
        .join("\u{1f}")
    };
    let mut known = HashMap::new();
    for i in 0..t.count() {
        let id = t.text("account id", i);
        if !id.is_empty() {
            known
                .entry(legacy(i))
                .or_insert_with(HashSet::new)
                .insert(id);
        }
    }
    let mut latest = BTreeMap::new();
    for i in 0..t.count() {
        if t.blank(&["date", "account", "balance"], i) {
            continue;
        }
        t.check_currency(i)?;
        let row = || {
            format!(
                "Check date, account, class and balance in Balance History row {}.",
                i + 2
            )
        };
        let stamp = t.get("date", i);
        let date = stamp.date(locale).ok_or_else(row)?;
        let account = t.text("account", i);
        if account.is_empty() {
            return Err(row());
        }
        let raw = t.get("balance", i).dollars().ok_or_else(row)?;
        let class = t.text("class", i);
        // Tiller encodes a credit on a liability as a negative debt.
        let balance = match class.to_ascii_lowercase().as_str() {
            "liability" => -raw,
            "asset" => raw,
            _ => return Err(row()),
        };
        let mut id = t.text("account id", i).to_owned();
        if id.is_empty() {
            let key = legacy(i);
            id = match known.get(&key) {
                Some(ids) if ids.len() > 1 => {
                    return Err(format!(
                        "Multiple account IDs match Balance History row {}.",
                        i + 2
                    ));
                }
                Some(ids) => ids.iter().next().ok_or(BAD)?.to_string(),
                None => format!("legacy:{:x}", Sha256::digest(key.as_bytes())),
            };
        }
        let time = if stamp.fraction().is_empty() {
            t.get("time", i).fraction()
        } else {
            stamp.fraction()
        };
        let key = (date.clone(), id.clone());
        if latest.get(&key).is_some_and(|&(last, _)| last >= time) {
            continue;
        }
        latest.insert(
            key,
            (
                time,
                Balance {
                    date,
                    account: account.into(),
                    balance,
                    account_class: class.into(),
                    account_id: id,
                },
            ),
        );
    }
    Ok(latest.into_values().map(|(_, balance)| balance).collect())
}
