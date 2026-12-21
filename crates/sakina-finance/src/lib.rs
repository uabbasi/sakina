//! Local USD records. Parse and review an import before applying it to a copy
//! of the book. Persist that copy atomically before replacing the current view.
mod csv;
mod money;
mod reports;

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
    pub description: String,
    pub amount: Money,
    pub category: String,
    pub account: String,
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
    pub quantity: String,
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
