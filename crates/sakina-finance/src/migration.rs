//! Read-only migration from 0.65. Native hosts supply bytes from their own
//! container. No legacy file or preference is updated here.
use crate::{Balance, Finance, Lot, Money, Position, Transaction, csv::iso, money::decimal};
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::value::RawValue;
use std::collections::HashSet;

#[derive(Default, Deserialize)]
struct Statement {
    rows: Vec<Transaction>,
}

#[derive(Default, Deserialize)]
struct ApplePortfolio {
    positions: Vec<Position>,
    balances: Vec<Balance>,
    #[serde(rename = "importedLots")]
    lots: Option<Vec<Lot>>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct AndroidPortfolio {
    holdings: Vec<Position>,
    lots: Vec<Lot>,
}

#[derive(Deserialize)]
struct AndroidBalance {
    date: String,
    name: String,
    dollars: Money,
    #[serde(default)]
    account: String,
    #[serde(default, rename = "type")]
    class: String,
}

fn read<T: Default + DeserializeOwned>(input: Option<&[u8]>, label: &str) -> Result<T, String> {
    let Some(bytes) = input else {
        return Ok(T::default());
    };
    serde_json::from_slice(bytes).map_err(|e| {
        format!(
            "Invalid saved {label} near line {}, column {}.",
            e.line(),
            e.column()
        )
    })
}

// Read the original decimal token from Apple's JSON. Going through
// serde_json::Value or f64 here would silently lose cents in large values.
pub(crate) fn token<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let token = Box::<RawValue>::deserialize(d)?;
    if token.get().starts_with('"') {
        serde_json::from_str(token.get()).map_err(serde::de::Error::custom)
    } else {
        Ok(token.get().into())
    }
}

pub(crate) fn money<'de, D: Deserializer<'de>>(d: D) -> Result<Money, D::Error> {
    Money::parse(&token(d)?).map_err(serde::de::Error::custom)
}
pub(crate) fn shares<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    decimal(&token(d)?, 12).ok_or_else(|| serde::de::Error::custom("Invalid share count"))
}
pub(crate) fn optional_money<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Money>, D::Error> {
    Option::<Box<RawValue>>::deserialize(d)?
        .map(|v| money(&*v).map_err(serde::de::Error::custom))
        .transpose()
}
pub(crate) fn optional_shares<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Option::<Box<RawValue>>::deserialize(d)?
        .map(|v| shares(&*v).map_err(serde::de::Error::custom))
        .transpose()
}

impl Finance {
    /// Supply statement.json and portfolio.json respectively. None means
    /// the file is known not to exist. Propagate I/O errors before calling.
    pub fn from_apple(statement: Option<&[u8]>, portfolio: Option<&[u8]>) -> Result<Self, String> {
        let statement: Statement = read(statement, "statement")?;
        let p: ApplePortfolio = read(portfolio, "portfolio")?;
        Self {
            transactions: statement.rows,
            balances: p.balances,
            positions: p.positions,
            lots: p.lots.unwrap_or_default(),
        }
        .validate()
    }

    /// The values of the statement, balances and portfolio_v1 preferences
    /// within the sakina_phone_sources DataStore, in that order.
    pub fn from_android(
        statement: Option<&[u8]>,
        balances: Option<&[u8]>,
        portfolio: Option<&[u8]>,
    ) -> Result<Self, String> {
        let p: AndroidPortfolio = read(portfolio, "portfolio")?;
        let balances: Vec<AndroidBalance> = read(balances, "balances")?;
        Self {
            transactions: read(statement, "statement")?,
            positions: p.holdings,
            lots: p.lots,
            balances: balances
                .into_iter()
                .map(|b| Balance {
                    date: b.date,
                    account: b.name,
                    account_class: b.class,
                    account_id: b.account,
                    balance: b.dollars,
                })
                .collect(),
        }
        .validate()
    }

    pub(crate) fn validate(mut self) -> Result<Self, String> {
        for t in &mut self.transactions {
            t.date = iso(&t.date)?;
            if t.description.trim().is_empty() {
                return Err("Missing saved transaction description.".into());
            }
            if t.category.is_empty() {
                t.category = "Uncategorized".into();
            }
        }
        let mut balances = HashSet::new();
        for b in &mut self.balances {
            b.date = iso(&b.date)?;
            if b.account_id.is_empty() {
                b.account_id.clone_from(&b.account);
            }
            if b.account.is_empty() || !balances.insert((&b.account_id, &b.date)) {
                return Err("Missing or duplicate saved account balance.".into());
            }
        }
        let mut positions = HashSet::new();
        for p in &mut self.positions {
            p.date = iso(&p.date)?;
            if p.account.is_empty()
                || p.symbol.is_empty()
                || p.value < Money::ZERO
                || !positions.insert((&p.account, &p.date, &p.symbol))
            {
                return Err("Invalid or duplicate saved holding.".into());
            }
        }
        for l in &mut self.lots {
            l.date = iso(&l.date)?;
            l.acquired = iso(&l.acquired)?;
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
}
