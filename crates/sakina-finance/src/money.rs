use serde::{Deserialize, Serialize};
use std::{
    fmt,
    ops::{Add, Neg, Sub},
};

/// USD, exact down to the cent. A statement of 10,000 records of the
/// maximum accepted width fits in i128 with room to spare.
#[derive(Default, Copy, Clone, Debug, PartialOrd, Ord, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Money(i128);

impl Money {
    pub const ZERO: Self = Self(0);
    pub const fn from_cents(value: i128) -> Self {
        Self(value)
    }
    pub const fn cents(self) -> i128 {
        self.0
    }
    pub fn abs(self) -> Self {
        Self(self.0.checked_abs().expect("USD amount overflow"))
    }
    pub fn decimal(self) -> String {
        let abs = self.0.unsigned_abs();
        let mut s = format!("{}{}", if self.0 < 0 { "-" } else { "" }, abs / 100);
        if !abs.is_multiple_of(100) {
            s.push_str(format!(".{:02}", abs % 100).trim_end_matches('0'));
        }
        s
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cents = self.0.unsigned_abs();
        let dollars = (cents / 100).to_string();
        f.write_str(if self.0 < 0 { "-$" } else { "$" })?;
        for (i, c) in dollars.chars().enumerate() {
            if i > 0 && (dollars.len() - i).is_multiple_of(3) {
                f.write_str(",")?;
            }
            write!(f, "{c}")?;
        }
        write!(f, ".{:02}", cents % 100)
    }
}

impl From<Money> for String {
    fn from(value: Money) -> Self {
        value.decimal()
    }
}
impl TryFrom<String> for Money {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl Add for Money {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self(self.0.checked_add(other.0).expect("USD total overflow"))
    }
}
impl Sub for Money {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self(
            self.0
                .checked_sub(other.0)
                .expect("USD difference overflow"),
        )
    }
}
impl Neg for Money {
    type Output = Self;
    fn neg(self) -> Self {
        Self(self.0.checked_neg().expect("USD sign overflow"))
    }
}

impl Money {
    pub fn parse(raw: &str) -> Result<Self, &'static str> {
        let text = decimal(raw, 2).ok_or("Invalid USD amount")?;
        let (whole, part) = text
            .trim_start_matches('-')
            .split_once('.')
            .unwrap_or((text.trim_start_matches('-'), ""));
        let cents = format!("{whole}{part:0<2}")
            .parse::<i128>()
            .map_err(|_| "Invalid USD amount")?;
        Ok(Self(if text.starts_with('-') { -cents } else { cents }))
    }
}

/// Validate grouping before stripping commas. Reject prefixes, non-ASCII
/// digits, exponents, incomplete fractions and unbalanced parentheses.
pub(crate) fn decimal(raw: &str, places: usize) -> Option<String> {
    let mut s = raw;
    let parens = s.starts_with('(');
    if parens {
        s = s.strip_prefix('(')?.strip_suffix(')')?;
    }
    let minus_dollar = s.starts_with("-$");
    if minus_dollar {
        s = &s[2..];
    } else {
        s = s.strip_prefix('$').unwrap_or(s);
    }
    let mut negative = parens || minus_dollar;
    let signed = s.starts_with(['+', '-']);
    if !negative && signed {
        negative = s.starts_with('-');
        s = &s[1..];
    } else if parens && minus_dollar {
        return None;
    }
    if s.len() + usize::from(negative || signed) >= 30 {
        return None;
    }
    let (whole, part) = s.split_once('.').unwrap_or((s, ""));
    if s.ends_with('.') || part.len() > places || !part.bytes().all(|v| v.is_ascii_digit()) {
        return None;
    }
    let mut groups = whole.split(',');
    let first = groups.next()?;
    if first.is_empty()
        || !first.bytes().all(|v| v.is_ascii_digit())
        || (whole.contains(',') && first.len() > 3)
        || groups.any(|g| g.len() != 3 || !g.bytes().all(|v| v.is_ascii_digit()))
    {
        return None;
    }
    let digits = whole.replace(',', "");
    let digits = digits.trim_start_matches('0');
    let part = part.trim_end_matches('0');
    let mut out = if negative && !(digits.is_empty() && part.is_empty()) {
        "-".to_string()
    } else {
        String::new()
    };
    out.push_str(if digits.is_empty() { "0" } else { digits });
    if !part.is_empty() {
        out.push('.');
        out.push_str(part);
    }
    Some(out)
}
