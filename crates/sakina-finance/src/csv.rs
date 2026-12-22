use crate::{Balance, Finance, Lot, Money, Position, Transaction, money::decimal};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fmt};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Transactions,
    Balances,
    Positions,
    Lots,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Transactions => "Transactions",
            Self::Balances => "Balances",
            Self::Positions => "Holdings",
            Self::Lots => "Open lots",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Import {
    Transactions(Vec<Transaction>),
    Balances(Vec<Balance>),
    Positions(Vec<Position>),
    Lots(Vec<Lot>),
}

impl Import {
    pub fn len(&self) -> usize {
        match self {
            Self::Transactions(r) => r.len(),
            Self::Positions(r) => r.len(),
            Self::Balances(r) => r.len(),
            Self::Lots(r) => r.len(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn summary(&self) -> String {
        let count = self.len();
        match self {
            Self::Transactions(rows) => {
                let (spent, received) =
                    rows.iter().fold((Money::ZERO, Money::ZERO), |(s, r), t| {
                        (s - t.amount.min(Money::ZERO), r + t.amount.max(Money::ZERO))
                    });
                format!(
                    "{count} transactions · {spent} out · {received} in. Replace the saved statement."
                )
            }
            Self::Balances(_) => {
                format!("{count} balances. Replace only matching accounts and dates.")
            }
            Self::Positions(_) => format!(
                "{count} holdings. Replace complete snapshots for these accounts and dates."
            ),
            Self::Lots(_) => {
                format!("{count} open lots. Replace lots for matching accounts, dates and symbols.")
            }
        }
    }

    /// The optional date applies to undated holdings only. No implicit use
    /// of the current date, including when the file has a malformed date.
    pub fn parse(kind: Kind, bytes: &[u8], as_of: Option<&str>) -> Result<Self, String> {
        if bytes.len() > 2_000_000 {
            return Err("Choose a UTF-8 CSV up to 2 MB.".into());
        }
        let text = std::str::from_utf8(bytes).map_err(|_| "Choose a UTF-8 CSV.")?;
        let mut rows = records(text.trim_start_matches('\u{feff}'))?.into_iter();
        let names: Vec<_> = rows
            .next()
            .ok_or("Missing header.")?
            .into_iter()
            .map(|v| v.to_lowercase())
            .collect();
        if names.iter().collect::<HashSet<_>>().len() != names.len() {
            return Err("Give each column a different name.".into());
        }
        if rows.len() == 0 {
            return Err("Include at least one data row.".into());
        }
        let mut preview = match kind {
            Kind::Transactions => Self::Transactions(vec![]),
            Kind::Balances => Self::Balances(vec![]),
            Kind::Positions => Self::Positions(vec![]),
            Kind::Lots => Self::Lots(vec![]),
        };
        let mut seen = HashSet::new();
        for (i, cells) in rows.enumerate() {
            let row = Record {
                names: &names,
                cells: &cells,
            };
            let error = |msg: &str| format!("Record {}. {msg}", i + 2);
            if cells.len() != names.len() {
                return Err(error("Wrong number of columns."));
            }
            if let Some(currency) = row.get(&["currency"])
                && !currency.eq_ignore_ascii_case("usd")
            {
                return Err(error("Choose a USD file."));
            }
            match &mut preview {
                Self::Transactions(rows) => rows.push(row.transaction().map_err(error)?),
                Self::Balances(rows) => {
                    let b = row.balance().map_err(error)?;
                    if !seen.insert((b.account_id.clone(), b.date.clone(), String::new())) {
                        return Err(error("Keep one balance per account and date."));
                    }
                    rows.push(b);
                }
                Self::Positions(rows) => {
                    let p = row.position(as_of).map_err(error)?;
                    if !seen.insert((p.account.clone(), p.date.clone(), p.symbol.clone())) {
                        return Err(error(
                            "Combine lots into one holding per account, symbol and date.",
                        ));
                    }
                    rows.push(p);
                }
                Self::Lots(rows) => rows.push(row.lot().map_err(error)?),
            }
        }
        Ok(preview)
    }
}

// Strict CSV, including multiline text. A quote can open a field only at
// its start. After a closing quote only a delimiter or record end is valid.
fn records(text: &str) -> Result<Vec<Vec<String>>, String> {
    let mut rows = vec![];
    let mut row = vec![];
    let mut field = String::new();
    let mut quoted = false;
    let mut row_has_content = false;
    let mut closed = false;
    let mut chars = text.chars().chain(['\n']).peekable();
    while let Some(ch) = chars.next() {
        if quoted {
            if ch != '"' {
                field.push(ch);
            } else if chars.peek() == Some(&'"') {
                chars.next();
                field.push('"');
            } else {
                quoted = false;
                closed = true;
            }
        } else if ch == ',' || ch == '\n' || ch == '\r' {
            row_has_content |= !field.is_empty();
            row.push(field.trim().to_owned());
            field.clear();
            closed = false;
            if ch != ',' {
                if row_has_content {
                    rows.push(std::mem::take(&mut row));
                }
                row.clear();
                row_has_content = false;
                if rows.len() > 10_001 {
                    return Err("Choose up to 10,000 data rows.".into());
                }
            } else if row.len() >= 200 {
                return Err("Choose up to 200 columns.".into());
            }
        } else if ch == '"' && field.is_empty() && !closed {
            quoted = true;
        } else if closed || ch == '"' {
            return Err(format!(
                "Check quotation marks in record {}.",
                rows.len() + 1
            ));
        } else {
            field.push(ch);
        }
        if field.len() > 32_768 {
            return Err("A CSV field is too long.".into());
        }
    }
    if quoted {
        return Err("The last quoted field is incomplete.".into());
    }
    Ok(rows)
}

pub(crate) fn iso(s: &str) -> Result<String, &'static str> {
    let fail = "Use YYYY-MM-DD or M/D/YYYY and a valid calendar date.";
    let (y, m, d) = if s.contains('/') {
        let mut fields = s.split('/');
        let (Some(m), Some(d), Some(y), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err(fail);
        };
        if y.len() != 4 || m.len() > 2 || d.len() > 2 {
            return Err(fail);
        }
        (y, m, d)
    } else {
        let mut fields = s.split('-');
        let (Some(y), Some(m), Some(d), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err(fail);
        };
        if y.len() != 4 || m.len() != 2 || d.len() != 2 {
            return Err(fail);
        }
        (y, m, d)
    };
    if y == "0000"
        || ![y, m, d]
            .iter()
            .all(|s| s.bytes().all(|v| v.is_ascii_digit()))
    {
        return Err(fail);
    }
    NaiveDate::from_ymd_opt(
        y.parse().map_err(|_| fail)?,
        m.parse().map_err(|_| fail)?,
        d.parse().map_err(|_| fail)?,
    )
    .map(|d| d.to_string())
    .ok_or(fail)
}

struct Record<'a> {
    names: &'a [String],
    cells: &'a [String],
}
const SYMBOL: &[&str] = &["symbol", "ticker"];
const BASIS: &[&str] = &["cost basis total", "cost basis", "basis"];
const SHARES: &[&str] = &["quantity", "shares"];
const ACCOUNT: &[&str] = &["account", "account name", "account number"];
const DATE: &[&str] = &["date", "as of", "as of date"];

impl<'a> Record<'a> {
    fn get(&self, keys: &[&str]) -> Option<&'a str> {
        keys.iter()
            .find_map(|k| self.names.iter().position(|n| n == k))
            .map(|i| self.cells[i].as_str())
    }
    fn text(&self, keys: &[&str]) -> Option<&'a str> {
        self.get(keys).filter(|s| !s.is_empty())
    }
    fn number(&self, keys: &[&str]) -> Option<&'a str> {
        self.text(keys).filter(|s| *s != "--")
    }
    fn transaction(&self) -> Result<Transaction, &'static str> {
        let required = "Transactions need Date, Description (or Payee or Merchant) and Amount.";
        Ok(Transaction {
            date: iso(self.text(&["date"]).ok_or(required)?)?,
            description: self
                .text(&["description", "payee", "merchant"])
                .ok_or(required)?
                .into(),
            amount: Money::parse(self.text(&["amount"]).ok_or(required)?)?,
            category: self.text(&["category"]).unwrap_or("Uncategorized").into(),
            account: self.get(&["account"]).unwrap_or_default().into(),
            kind: self.get(&["type"]).unwrap_or_default().into(),
        })
    }
    fn balance(&self) -> Result<Balance, &'static str> {
        let required = "Balances need Date, Account and Balance.";
        let account = self.text(ACCOUNT).ok_or(required)?;
        let class = self.get(&["class", "account class"]).unwrap_or_default();
        let mut balance = Money::parse(
            self.text(&["signed balance", "balance", "amount"])
                .ok_or(required)?,
        )?;
        if self.get(&["signed balance"]).is_none()
            && matches!(
                class.to_ascii_lowercase().as_str(),
                "liability" | "liabilities"
            )
        {
            balance = -balance.abs();
        }
        Ok(Balance {
            date: iso(self.text(DATE).ok_or(required)?)?,
            account: account.into(),
            account_id: self.text(&["account id"]).unwrap_or(account).into(),
            account_class: class.into(),
            balance,
        })
    }
    fn position(&self, as_of: Option<&str>) -> Result<Position, &'static str> {
        let required = "Include a holding and a nonnegative market value.";
        let date = iso(self
            .text(DATE)
            .or(as_of)
            .ok_or("Set the statement date for undated holdings.")?)?;
        let symbol = self
            .text(&["symbol", "ticker", "holding", "name", "description"])
            .ok_or(required)?;
        let value = Money::parse(
            self.number(&["market value", "current value", "value"])
                .ok_or(required)?,
        )?;
        if value < Money::ZERO {
            return Err(required);
        }
        Ok(Position {
            date,
            account: self.text(ACCOUNT).unwrap_or("Portfolio").into(),
            symbol: symbol.into(),
            name: self
                .text(&["name", "description", "holding"])
                .unwrap_or(symbol)
                .into(),
            group: self
                .text(&["group", "allocation group"])
                .unwrap_or("Investments")
                .into(),
            asset_class: self
                .text(&["asset class", "class"])
                .unwrap_or("Unclassified")
                .into(),
            value,
            quantity: self
                .number(SHARES)
                .map(|s| decimal(s, 12).ok_or("Invalid share count."))
                .transpose()?,
            basis: self.number(BASIS).map(Money::parse).transpose()?,
            net_flows: self
                .number(&["cumulative net flows"])
                .map(Money::parse)
                .transpose()?,
        })
    }
    fn lot(&self) -> Result<Lot, &'static str> {
        let required = "Lots need Date, Account, Symbol, Date Acquired, Quantity and Cost Basis.";
        let date = iso(self.text(DATE).ok_or(required)?)?;
        let acquired = iso(self
            .text(&["acquired", "date acquired", "acquisition date"])
            .ok_or(required)?)?;
        let quantity =
            decimal(self.text(SHARES).ok_or(required)?, 12).ok_or("Invalid share count.")?;
        let basis = Money::parse(self.text(BASIS).ok_or(required)?)?;
        if acquired > date || quantity.starts_with('-') || quantity == "0" || basis < Money::ZERO {
            return Err("Check acquisition date, positive share count and nonnegative cost basis.");
        }
        Ok(Lot {
            date,
            acquired,
            quantity,
            basis,
            account: self.text(ACCOUNT).ok_or(required)?.into(),
            symbol: self.text(SYMBOL).ok_or(required)?.into(),
        })
    }
}

fn quote(text: &str) -> String {
    let guard = if text.trim_start().starts_with(['=', '+', '-', '@'])
        || text.starts_with(['\t', '\r', '\n'])
    {
        "'"
    } else {
        ""
    };
    format!("\"{guard}{}\"", text.replace('"', "\"\""))
}

pub fn transactions_csv<'a>(rows: impl IntoIterator<Item = &'a Transaction>) -> String {
    let mut out = "Date,Description,Amount,Category,Account,Type".to_owned();
    for r in rows {
        out.push_str("\r\n");
        out.push_str(
            &[
                quote(&r.date),
                quote(&r.description),
                r.amount.decimal(),
                quote(&r.category),
                quote(&r.account),
                quote(&r.kind),
            ]
            .join(","),
        );
    }
    out
}

impl Finance {
    pub fn csv(&self, kind: Kind) -> String {
        let (header, rows): (&str, Vec<String>) = match kind {
            Kind::Transactions => return transactions_csv(&self.transactions),
            Kind::Balances => (
                "Date,Account,Signed Balance,Class,Account ID",
                self.balances
                    .iter()
                    .map(|r| {
                        [
                            quote(&r.date),
                            quote(&r.account),
                            r.balance.decimal(),
                            quote(&r.account_class),
                            quote(&r.account_id),
                        ]
                        .join(",")
                    })
                    .collect(),
            ),
            Kind::Positions => (
                "Date,Account,Symbol,Name,Group,Asset Class,Market Value,Quantity,Cost Basis,Cumulative Net Flows",
                self.positions
                    .iter()
                    .map(|r| {
                        [
                            quote(&r.date),
                            quote(&r.account),
                            quote(&r.symbol),
                            quote(&r.name),
                            quote(&r.group),
                            quote(&r.asset_class),
                            r.value.decimal(),
                            r.quantity.clone().unwrap_or_default(),
                            r.basis.map(Money::decimal).unwrap_or_default(),
                            r.net_flows.map(Money::decimal).unwrap_or_default(),
                        ]
                        .join(",")
                    })
                    .collect(),
            ),
            Kind::Lots => (
                "Date,Account,Symbol,Date Acquired,Quantity,Cost Basis",
                self.lots
                    .iter()
                    .map(|r| {
                        [
                            quote(&r.date),
                            quote(&r.account),
                            quote(&r.symbol),
                            quote(&r.acquired),
                            r.quantity.clone(),
                            r.basis.decimal(),
                        ]
                        .join(",")
                    })
                    .collect(),
            ),
        };
        std::iter::once(header)
            .chain(rows.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join("\r\n")
    }
}
