use crate::{Balance, Finance, Lot, Money, Position, Transaction};
use chrono::{Months, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

impl Transaction {
    pub fn income(&self) -> Money {
        match self.kind.to_ascii_lowercase().as_str() {
            "transfer" | "expense" => Money::ZERO,
            "income" => self.amount,
            _ => self.amount.max(Money::ZERO),
        }
    }
    pub fn expense(&self) -> Money {
        match self.kind.to_ascii_lowercase().as_str() {
            "transfer" | "income" => Money::ZERO,
            "expense" => -self.amount,
            _ => (-self.amount).max(Money::ZERO),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Month {
    pub date: String,
    pub income: Money,
    pub expense: Money,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bucket {
    pub name: String,
    pub value: Money,
}

#[test]
fn budget_tracks_calendar_month_in_cents() {
    let mut f = Finance::default();
    f.set_budget("10").unwrap();
    assert!(f.set_budget("-1").is_err());
    f.record_expense("2028-02-29", "Lunch", "10.01").unwrap();
    let feb = f.spending("2028-02-29".parse().unwrap());
    assert_eq!(feb.days_left, 1);
    assert_eq!(feb.left.unwrap().cents(), -1);
    assert_eq!(
        f.spending("2028-03-01".parse().unwrap())
            .left
            .unwrap()
            .cents(),
        1000
    );
}

fn buckets<'a>(amounts: impl Iterator<Item = (&'a str, Money)>) -> Vec<Bucket> {
    let mut totals = BTreeMap::new();
    for (key, amount) in amounts {
        let current = totals.entry(key).or_insert(Money::ZERO);
        *current = *current + amount;
    }
    let mut out: Vec<_> = totals
        .into_iter()
        .map(|(name, value)| Bucket {
            name: name.into(),
            value,
        })
        .collect();
    out.sort_by_key(|b| std::cmp::Reverse(b.value));
    out
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetWorth {
    pub date: String,
    pub assets: Money,
    pub liabilities: Money,
    pub net: Money,
    pub accounts: usize,
}

/// Home uses this calendar month, even when the newest import is older.
#[derive(Debug, Serialize)]
pub struct Spending {
    pub month: String,
    pub expense: Money,
    pub income: Money,
    pub budget: Option<Money>,
    pub left: Option<Money>,
    pub reserved: Money,
    pub days_left: i64,
}

impl Finance {
    pub fn spending(&self, today: NaiveDate) -> Spending {
        use chrono::Datelike;
        let month = today.format("%Y-%m").to_string();
        let (income, expense) = self
            .transactions
            .iter()
            .filter(|t| t.date.starts_with(&month))
            .fold((Money::ZERO, Money::ZERO), |(i, e), t| {
                (i + t.income(), e + t.expense())
            });
        let next = today
            .with_day(1)
            .unwrap()
            .checked_add_months(Months::new(1));
        let reserved = self
            .bills
            .iter()
            .filter(|b| b.month == month)
            .fold(Money::ZERO, |sum, b| sum + b.amount);
        Spending {
            month,
            reserved,
            expense,
            income,
            budget: self.monthly_budget,
            left: self
                .monthly_budget
                .map(|budget| budget - expense - reserved),
            days_left: next.map_or(0, |n| (n - today).num_days()),
        }
    }

    pub fn months(&self) -> Vec<Month> {
        let mut months = BTreeMap::new();
        for t in &self.transactions {
            let key = t.date.get(..7).unwrap_or(&t.date);
            let month = months.entry(key).or_insert_with(|| Month {
                date: key.to_owned(),
                income: Money::ZERO,
                expense: Money::ZERO,
            });
            month.income = month.income + t.income();
            month.expense = month.expense + t.expense();
        }
        months.into_values().collect()
    }

    pub fn categories(&self, month: Option<&str>) -> Vec<Bucket> {
        buckets(
            self.transactions
                .iter()
                .filter(|t| month.is_none_or(|m| t.date.starts_with(m)))
                .map(|t| (t.category.as_str(), t.expense()))
                .filter(|(_, amount)| *amount != Money::ZERO),
        )
    }

    pub fn ledger(
        &self,
        month: Option<&str>,
        category: Option<&str>,
        search: &str,
    ) -> Vec<&Transaction> {
        let query = search.to_lowercase();
        let mut rows: Vec<_> = self
            .transactions
            .iter()
            .filter(|t| {
                month.is_none_or(|m| t.date.starts_with(m))
                    && category.is_none_or(|c| t.category == c)
                    && (query.is_empty()
                        || [&t.description, &t.category, &t.account]
                            .iter()
                            .any(|v| v.to_lowercase().contains(&query)))
            })
            .collect();
        rows.sort_by(|a, b| b.date.cmp(&a.date));
        rows
    }

    /// Each account contributes its most recent balance as of this date.
    /// Never add the value of the underlying positions or open lots again.
    pub fn accounts(&self, as_of: &str) -> Vec<&Balance> {
        let mut latest = HashMap::<&str, &Balance>::new();
        for row in &self.balances {
            if row.date.as_str() <= as_of
                && latest
                    .get(row.account_id.as_str())
                    .is_none_or(|prior| prior.date <= row.date)
            {
                latest.insert(&row.account_id, row);
            }
        }
        let mut rows: Vec<_> = latest.into_values().collect();
        rows.sort_by_key(|r| (&r.account, &r.account_id));
        rows
    }
    pub fn net_worth(&self) -> Vec<NetWorth> {
        let mut observed = BTreeMap::new();
        for row in &self.balances {
            observed.entry(&row.date).or_insert_with(Vec::new).push(row);
        }
        let mut latest = HashMap::new();
        let mut assets = Money::ZERO;
        let mut liabilities = Money::ZERO;
        observed
            .into_iter()
            .map(|(date, records)| {
                for r in records {
                    let previous = latest.insert(&r.account_id, r.balance).unwrap_or_default();
                    assets = assets + r.balance.max(Money::ZERO) - previous.max(Money::ZERO);
                    liabilities =
                        liabilities - r.balance.min(Money::ZERO) + previous.min(Money::ZERO);
                }
                NetWorth {
                    date: date.clone(),
                    assets,
                    liabilities,
                    net: assets - liabilities,
                    accounts: latest.len(),
                }
            })
            .collect()
    }

    pub fn open_lots(&self, position: &Position) -> Vec<&Lot> {
        let mut rows: Vec<_> = self
            .lots
            .iter()
            .filter(|r| {
                r.account == position.account
                    && r.date == position.date
                    && r.symbol == position.symbol
            })
            .collect();
        rows.sort_by_key(|l| &l.acquired);
        rows
    }

    /// Each point is an actual account snapshot. Scope the buckets from
    /// allocation group to asset class to symbol. Never fill missing dates.
    pub fn atlas(&self, account: &str, months: Option<u32>, path: &[String]) -> Vec<Snapshot> {
        let mut days = BTreeMap::new();
        for p in self.positions.iter().filter(|p| p.account == account) {
            let rows = days.entry(&p.date).or_insert_with(Vec::new);
            if path.first().is_none_or(|s| s == &p.group)
                && path.get(1).is_none_or(|s| s == &p.asset_class)
            {
                rows.push(p.clone());
            }
        }
        if let Some(n) = months
            && let Some((date, _)) = days.last_key_value()
            && let Ok(end) = date.parse::<NaiveDate>()
            && let Some(start) = end.checked_sub_months(Months::new(n))
        {
            let first = start.to_string();
            days.retain(|d, _| **d >= first);
        }
        days.into_iter()
            .map(|(date, holdings)| {
                let buckets = buckets(holdings.iter().map(|p| {
                    let key = match path.len() {
                        0 => &p.group,
                        1 => &p.asset_class,
                        _ => &p.symbol,
                    };
                    (key.as_str(), p.value)
                }));
                let total = buckets.iter().fold(Money::ZERO, |sum, b| sum + b.value);
                let mut snapshot = Snapshot {
                    date: date.clone(),
                    holdings,
                    buckets,
                    total,
                };
                snapshot.sort(Sort::Value, true);
                snapshot
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub date: String,
    pub holdings: Vec<Position>,
    pub buckets: Vec<Bucket>,
    pub total: Money,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    Value,
    Holding,
    Basis,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub symbol: String,
    pub name: String,
    pub opening: Money,
    pub change: Money,
    pub moved: Option<Money>,
    pub market: Option<Money>,
}
impl Change {
    /// Display ratio only. Changes and flows are always computed in cents.
    pub fn change_fraction(&self) -> Option<f64> {
        (self.opening != Money::ZERO)
            .then(|| self.change.cents() as f64 / self.opening.cents() as f64)
    }
}
impl Position {
    pub fn gain(&self) -> Option<Money> {
        self.basis.map(|cost| self.value - cost)
    }
}
impl Snapshot {
    pub fn sort(&mut self, field: Sort, descending: bool) {
        self.holdings.sort_by(|a, b| {
            let order = match field {
                Sort::Value => a.value.cmp(&b.value),
                Sort::Holding => a.symbol.cmp(&b.symbol),
                Sort::Basis if a.basis.is_some() != b.basis.is_some() => {
                    return a.basis.is_none().cmp(&b.basis.is_none());
                }
                Sort::Basis => a.basis.cmp(&b.basis),
            };
            let order = if descending { order.reverse() } else { order };
            order.then_with(|| a.symbol.cmp(&b.symbol))
        });
    }
    pub fn changes_since(&self, start: &Self) -> Vec<Change> {
        if start.date >= self.date {
            return Vec::new();
        }
        let opening: HashMap<_, _> = start
            .holdings
            .iter()
            .map(|p| ((&p.account, &p.symbol), p))
            .collect();
        self.holdings
            .iter()
            .filter_map(|p| {
                let first = opening.get(&(&p.account, &p.symbol))?;
                let moved = p
                    .net_flows
                    .zip(first.net_flows)
                    .map(|(after, before)| after - before);
                let change = p.value - first.value;
                Some(Change {
                    symbol: p.symbol.clone(),
                    name: p.name.clone(),
                    opening: first.value,
                    change,
                    moved,
                    market: moved.map(|net| change - net),
                })
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Rank {
    #[default]
    Dollars,
    Percent,
    Market,
}
impl Snapshot {
    /// Compare only positions present at both endpoints. A share change
    /// needs a nonzero opening. A market move needs both cumulative flows.
    pub fn rank(&self, start: &Self, by: Rank) -> Vec<Change> {
        let mut changes = self.changes_since(start);
        match by {
            Rank::Dollars => {
                changes.sort_by_key(|c| std::cmp::Reverse(c.change.cents().unsigned_abs()))
            }
            Rank::Market => {
                changes.retain(|c| c.market.is_some());
                changes
                    .sort_by_key(|c| std::cmp::Reverse(c.market.map(|v| v.cents().unsigned_abs())));
            }
            Rank::Percent => {
                changes.retain(|c| c.change_fraction().is_some());
                let metric = |c: &Change| c.change_fraction().unwrap_or_default().abs();
                changes.sort_by(|a, b| metric(b).total_cmp(&metric(a)))
            }
        }
        changes
    }
}
