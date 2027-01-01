//! Local USD records. Parse and review an import before applying it to a copy
//! of the book. Persist that copy atomically before replacing the current view.
mod csv;
mod example;
pub use example::example;
mod money;
mod reports;
pub mod tiller;

pub use csv::{Import, Kind, transactions_csv};
pub use money::Money;
pub use reports::*;

impl Finance {
    pub fn set_budget(&mut self, amount: &str) -> Result<(), String> {
        self.monthly_budget = if amount == "off" {
            None
        } else {
            let limit = Money::parse(amount.trim())?;
            if limit <= Money::ZERO {
                return Err("Enter a monthly budget greater than zero.".into());
            }
            Some(limit)
        };
        Ok(())
    }

    pub fn record_expense(
        &mut self,
        day: &str,
        category: &str,
        amount: &str,
    ) -> Result<(), String> {
        let category = category.trim();
        if day.parse::<chrono::NaiveDate>().is_err()
            || category.is_empty()
            || category.chars().count() > 80
            || category.chars().any(char::is_control)
        {
            return Err("Check the date and enter a category up to 80 characters.".into());
        }
        let amount = Money::parse(amount.trim())?;
        if amount <= Money::ZERO {
            return Err("Enter a positive USD amount.".into());
        }
        self.transactions.push(Transaction {
            date: day.into(),
            description: category.into(),
            amount: -amount,
            category: category.into(),
            account: "Manual".into(),
            kind: "Expense".into(),
        });
        Ok(())
    }
}

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finance {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monthly_budget: Option<Money>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bills: Vec<Bill>,
    pub transactions: Vec<Transaction>,
    pub balances: Vec<Balance>,
    pub positions: Vec<Position>,
    pub lots: Vec<Lot>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bill {
    pub month: String,
    pub name: String,
    pub amount: Money,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transaction {
    pub date: String,
    pub description: String,
    pub amount: Money,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub account: String,
    #[serde(default, rename = "type")]
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Balance {
    pub date: String,
    pub account: String,
    pub account_id: String,
    pub account_class: String,
    pub balance: Money,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub date: String,
    pub account: String,
    pub symbol: String,
    pub name: String,
    pub group: String,
    pub asset_class: String,
    pub value: Money,
    /// Exact decimal shares. Never convert via a floating-point value.
    #[serde(default, deserialize_with = "optional_shares")]
    pub quantity: Option<String>,
    pub basis: Option<Money>,
    pub net_flows: Option<Money>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lot {
    pub date: String,
    pub account: String,
    pub symbol: String,
    pub acquired: String,
    #[serde(deserialize_with = "shares")]
    pub quantity: String,
    pub basis: Money,
}

fn shares<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    money::decimal(&String::deserialize(d)?, 12)
        .ok_or_else(|| serde::de::Error::custom("Invalid share count"))
}

fn optional_shares<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Option::<String>::deserialize(d)?
        .map(|s| {
            money::decimal(&s, 12).ok_or_else(|| serde::de::Error::custom("Invalid share count"))
        })
        .transpose()
}

impl Finance {
    pub(crate) fn validate(mut self) -> Result<Self, String> {
        for t in &mut self.transactions {
            t.date = csv::iso(&t.date)?;
            if t.description.trim().is_empty() {
                return Err("Missing saved transaction description.".into());
            }
            if t.category.is_empty() {
                t.category = "Uncategorized".into();
            }
        }
        let mut balances = HashSet::new();
        for b in &mut self.balances {
            b.date = csv::iso(&b.date)?;
            if b.account_id.is_empty() {
                b.account_id.clone_from(&b.account);
            }
            if b.account.is_empty() || !balances.insert((&b.account_id, &b.date)) {
                return Err("Missing or duplicate saved account balance.".into());
            }
        }
        let mut positions = HashSet::new();
        for p in &mut self.positions {
            p.date = csv::iso(&p.date)?;
            if p.account.is_empty()
                || p.symbol.is_empty()
                || p.value < Money::ZERO
                || !positions.insert((&p.account, &p.date, &p.symbol))
            {
                return Err("Invalid or duplicate saved holding.".into());
            }
        }
        for l in &mut self.lots {
            l.date = csv::iso(&l.date)?;
            l.acquired = csv::iso(&l.acquired)?;
            if l.account.is_empty()
                || l.symbol.is_empty()
                || l.acquired > l.date
                || l.quantity == "0"
                || l.quantity.starts_with('-')
                || l.basis < Money::ZERO
            {
                return Err("Invalid saved open lot.".into());
            }
        }
        Ok(self)
    }

    /// A statement replaces the current transaction view. Holdings snapshots
    /// are complete for each supplied account/date, lots for each security.
    /// Do not combine lots just because they share an acquisition date.
    pub fn apply(&mut self, preview: Import) {
        match preview {
            Import::Transactions(rows) => self.transactions = rows,
            Import::Balances(rows) => {
                let key = |b: &Balance| (b.account_id.clone(), b.date.clone());
                let keys: HashSet<_> = rows.iter().map(key).collect();
                self.balances.retain(|r| !keys.contains(&key(r)));
                self.balances.extend(rows);
            }
            Import::Positions(rows) => {
                let key = |p: &Position| (p.account.clone(), p.date.clone());
                let keys: HashSet<_> = rows.iter().map(key).collect();
                self.positions.retain(|r| !keys.contains(&key(r)));
                self.positions.extend(rows);
            }
            Import::Lots(rows) => {
                let key = |l: &Lot| (l.account.clone(), l.date.clone(), l.symbol.clone());
                let keys: HashSet<_> = rows.iter().map(key).collect();
                self.lots.retain(|r| !keys.contains(&key(r)));
                self.lots.extend(rows);
            }
        }
    }
}
