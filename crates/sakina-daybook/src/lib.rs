//! Local Daybook journal. Hosts own storage, permissions, reminders and clock.
//! Timestamps are Unix milliseconds. Pass the device's UTC offset in minutes
//! at the supplied instant for local calendar decisions.
#![forbid(unsafe_code)]
mod backup;
mod journal;
mod model;
mod trends;

pub use backup::Import;
use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeDelta};
pub use model::*;
pub use trends::{Period, Trends};

pub type Result<T> = std::result::Result<T, String>;

fn local(ms: i64, offset: i32) -> Result<NaiveDateTime> {
    DateTime::from_timestamp_millis(ms)
        .filter(|_| (-1439..=1439).contains(&offset))
        .and_then(|t| {
            t.naive_utc()
                .checked_add_signed(TimeDelta::minutes(offset.into()))
        })
        .ok_or_else(|| "Invalid journal time or offset".into())
}
fn day(value: &str) -> Option<NaiveDate> {
    let d = value.parse::<NaiveDate>().ok()?;
    (value.len() == 10 && value == d.to_string() && !value.starts_with("0000")).then_some(d)
}
pub use journal::PLANS;
mod archive;
mod daylio;
pub use daylio::{DaylioRead, read_daylio_csv};
pub mod apple;
mod preview;
pub use preview::{Changes, Summary};
pub mod note;
mod zero;
