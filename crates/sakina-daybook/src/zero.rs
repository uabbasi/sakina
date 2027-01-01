//! Legacy Zero CSV stores a local start date, two clocks and whole hours.
use crate::{Fast, Import, Journal, Result};
use chrono::{NaiveDate, NaiveTime, TimeDelta, TimeZone};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Row {
    date: String,
    start: String,
    end: String,
    hours: u32,
}

impl Row {
    fn interval(&self, zone: &impl TimeZone) -> Option<(i64, i64)> {
        let day = NaiveDate::parse_from_str(&self.date, "%m/%d/%Y").ok()?;
        let clock = |s: &str| NaiveTime::parse_from_str(s, "%H:%M").ok();
        let start = zone
            .from_local_datetime(&day.and_time(clock(&self.start)?))
            .single()?;
        let end = day.and_time(clock(&self.end)?);
        // Pick the finish date using Hours, retaining exact clock minutes across DST.
        let expected = start
            .naive_local()
            .checked_add_signed(TimeDelta::hours(self.hours.into()))?;
        let days = (expected - end + TimeDelta::hours(12)).num_days();
        let end = zone
            .from_local_datetime(&end.checked_add_signed(TimeDelta::days(days))?)
            .single()?;
        let minutes = (end.timestamp_millis() - start.timestamp_millis()) / 60000;
        (minutes > 0 && (minutes - i64::from(self.hours) * 60).abs() <= 120)
            .then_some((start.timestamp_millis(), end.timestamp_millis()))
    }
}

impl Journal {
    pub fn read_zero_csv(&self, bytes: &[u8], now: i64, zone: &impl TimeZone) -> Result<Import> {
        const BAD: &str = "Choose a Zero CSV with Date, Start, End and Hours columns.";
        let mut csv = csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .from_reader(bytes);
        let headers = csv.headers().map_err(|_| BAD)?;
        if !["Date", "Start", "End", "Hours"]
            .iter()
            .all(|name| headers.iter().any(|v| v == *name))
        {
            return Err(BAD.into());
        }
        let mut import = Import::default();
        import.journal.settings = self.settings.clone();
        let mut occupied: BTreeMap<_, _> = self
            .sessions
            .iter()
            .map(|f| (f.start_epoch_millis, f.end_epoch_millis.unwrap_or(i64::MAX)))
            .collect();
        // Zero does not export a goal. Use the selected Daybook plan as a comparison only.
        let target_seconds = i64::from(self.settings.plan().2) * 60;
        for row in csv.deserialize::<Row>() {
            let Some((start, end)) = row.ok().and_then(|v| v.interval(zone)) else {
                import.skipped += 1;
                continue;
            };
            if start <= 0
                || end > now
                || occupied
                    .range(..end)
                    .next_back()
                    .is_some_and(|(_, &to)| to > start)
            {
                import.skipped += 1;
                continue;
            }
            occupied.insert(start, end);
            import.journal.sessions.push(Fast {
                plan_id: "zero".into(),
                plan_name: "Zero · Daybook target".into(),
                start_epoch_millis: start,
                end_epoch_millis: Some(end),
                target_seconds,
                created_epoch_millis: now,
                updated_epoch_millis: now,
                ..Default::default()
            });
        }
        if import.journal.sessions.is_empty() {
            return Err("No new completed fasts. Check the dates and whether these times are already in Daybook.".into());
        }
        Ok(import)
    }
}

#[test]
fn zero_preserves_clocks_skips_overlap_and_keeps_existing_timers() {
    use chrono::Utc;
    let now = Utc
        .with_ymd_and_hms(2026, 1, 5, 2, 0, 0)
        .unwrap()
        .timestamp_millis();
    let mut journal = Journal::fresh();
    journal.start_fast(now - 7200000).unwrap();
    let csv = b"Date,Start,End,Hours,Night Eating
1/1/2026,19:20,11:33,16,0
1/1/2026,22:00,10:01,12,0
1/2/2026,11:33,13:20,1,0
1/3/2026,20:00,21:00,25,0
1/5/2026,00:30,01:30,1,0
1/6/2026,12:00,14:00,2,0
bad,12:00,14:00,2,0";
    let import = journal.read_zero_csv(csv, now, &Utc).unwrap();
    assert_eq!(import.skipped, 4);
    let saved = import.apply(&journal, now);
    assert_eq!(saved.sessions.len(), 4);
    assert_eq!(saved.sessions[0].elapsed_seconds(now), (16 * 60 + 13) * 60);
    assert_eq!(saved.sessions[2].elapsed_seconds(now), 25 * 3600);
    assert_eq!(saved.active_fast(), journal.active_fast());
    assert!(saved.read_zero_csv(csv, now, &Utc).is_err());
    assert!(
        saved
            .read_zero_csv(b"Date,Hours\n1/2/2026,1", now, &Utc)
            .is_err()
    );
}
