//! Local USD records. Parse and review an import before applying it to a copy
//! of the book. Persist that copy atomically before replacing the current view.
mod csv;
mod example;
pub use example::example;
mod migration;
mod money;
mod reports;
pub mod tiller;

pub use csv::{Import, Kind, transactions_csv};
pub use money::Money;
pub use reports::*;

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finance {
    pub transactions: Vec<Transaction>,
    pub balances: Vec<Balance>,
    pub positions: Vec<Position>,
    pub lots: Vec<Lot>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transaction {
    pub date: String,
    #[serde(alias = "name")]
    pub description: String,
    #[serde(alias = "dollars", deserialize_with = "migration::money")]
    pub amount: Money,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub account: String,
    #[serde(default, rename = "type", alias = "kind")]
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Balance {
    pub date: String,
    pub account: String,
    #[serde(alias = "accountID")]
    pub account_id: String,
    #[serde(alias = "accountClass")]
    pub account_class: String,
    #[serde(deserialize_with = "migration::money")]
    pub balance: Money,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub date: String,
    pub account: String,
    pub symbol: String,
    pub name: String,
    pub group: String,
    #[serde(alias = "assetClass")]
    pub asset_class: String,
    #[serde(deserialize_with = "migration::money")]
    pub value: Money,
    /// Exact decimal shares. Never convert via a floating-point value.
    #[serde(default, deserialize_with = "migration::optional_shares")]
    pub quantity: Option<String>,
    #[serde(default, deserialize_with = "migration::optional_money")]
    pub basis: Option<Money>,
    #[serde(
        default,
        alias = "flows",
        alias = "netFlows",
        deserialize_with = "migration::optional_money"
    )]
    pub net_flows: Option<Money>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lot {
    pub date: String,
    pub account: String,
    pub symbol: String,
    pub acquired: String,
    #[serde(deserialize_with = "migration::shares")]
    pub quantity: String,
    #[serde(deserialize_with = "migration::money")]
    pub basis: Money,
}

impl Finance {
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
