use crate::*;
use chrono::{Datelike, Days, Months};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Period {
    pub start: String,
    pub done: i32,
    pub needed: i32,
    pub finished: bool,
}
impl Period {
    pub fn met(&self) -> bool {
        self.done >= self.needed
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Trends {
    pub completed: usize,
    pub total_seconds: i64,
    pub longest_seconds: i64,
    pub reached_target: usize,
    pub streak: usize,
    pub latest_kg: Option<f64>,
    pub weight_change_kg: Option<f64>,
    pub projected_target_ms: Option<i64>,
    pub logged_days: usize,
    pub mood_counts: BTreeMap<String, usize>,
    pub scale_metrics: BTreeMap<String, i64>,
}
impl Journal {
    pub fn periods(&self, g: &Goal, today: &str) -> Result<Vec<Period>> {
        if !g.valid() {
            return Err("Invalid goal.".into());
        }
        let today = day(today).ok_or("Invalid day.")?;
        let start = day(&g.start_date).ok_or("Invalid goal start.")?;
        let days: HashSet<_> = self
            .mood
            .entries
            .iter()
            .filter(|e| e.activity_uids.contains(&g.activity_uid))
            .filter_map(|e| day(&e.date))
            .collect();
        let next = self
            .mood
            .goals
            .iter()
            .filter(|o| o.activity_uid == g.activity_uid && o.start_date > g.start_date)
            .filter_map(|o| day(&o.start_date))
            .min();
        let stop = g.end_date.as_deref().and_then(day).or_else(|| {
            g.archived.then(|| {
                days.iter()
                    .copied()
                    .filter(|&d| d >= start && next.is_none_or(|n| d < n))
                    .max()
                    .unwrap_or(start)
            })
        });
        let last = stop.map_or(today, |d| d.min(today));
        let monthly = g.repeat == "monthly";
        let mut period = if monthly {
            start.with_day(1)
        } else {
            start.checked_sub_days(Days::new(start.weekday().num_days_from_monday().into()))
        }
        .ok_or("Invalid period.")?;
        let mut result = Vec::new();
        while period <= last {
            let next = if monthly {
                period.checked_add_months(Months::new(1))
            } else {
                period.checked_add_days(Days::new(7))
            }
            .ok_or("Invalid period.")?;
            let mut cursor = period.max(start);
            let mut done = 0;
            let mut needed = 0;
            while cursor < next && stop.is_none_or(|end| cursor <= end) {
                if g.repeat != "daily"
                    || g.weekdays
                        .iter()
                        .any(|w| w == WEEKDAYS[cursor.weekday().num_days_from_monday() as usize])
                {
                    needed += 1;
                    if days.contains(&cursor) {
                        done += 1
                    }
                }
                cursor = cursor.succ_opt().ok_or("Invalid date.")?;
            }
            if g.repeat != "daily" {
                needed = needed.min(g.times)
            }
            if needed > 0 {
                result.push(Period {
                    start: period.to_string(),
                    done,
                    needed,
                    finished: next <= today && cursor == next,
                })
            }
            period = next;
        }
        Ok(result)
    }
    /// The host supplies a time-zone-aware conversion for each timestamp, including DST.
    pub fn trends(
        &self,
        today: &str,
        range: u32,
        offset_at: impl Fn(i64) -> i32,
    ) -> Result<Trends> {
        let today = day(today).ok_or("Invalid day.")?;
        let start = today
            .checked_sub_days(Days::new(
                range.checked_sub(1).ok_or("Invalid range.")?.into(),
            ))
            .ok_or("Invalid range.")?;
        let window = start..=today;
        let mut out = Trends::default();
        let mut dates = HashSet::new();
        for f in self
            .sessions
            .iter()
            .filter(|f| f.end_epoch_millis.is_some())
        {
            let ms = f.start_epoch_millis;
            let date = local(ms, offset_at(ms))?.date();
            dates.insert(date);
            if window.contains(&date) {
                let seconds = f.elapsed_seconds(ms);
                out.completed += 1;
                out.total_seconds = out.total_seconds.saturating_add(seconds);
                out.longest_seconds = out.longest_seconds.max(seconds);
                out.reached_target += usize::from(seconds >= f.target_seconds);
            }
        }
        let mut cursor = if dates.contains(&today) {
            Some(today)
        } else {
            today.pred_opt()
        };
        while let Some(d) = cursor.filter(|d| dates.contains(d)) {
            out.streak += 1;
            cursor = d.pred_opt()
        }
        let mut weights = Vec::new();
        for w in &self.weights {
            let ms = w.recorded_epoch_millis;
            if window.contains(&local(ms, offset_at(ms))?.date()) {
                weights.push(w)
            }
        }
        weights.sort_by_key(|w| w.recorded_epoch_millis);
        if let (Some(first), Some(last)) = (weights.first(), weights.last()) {
            out.latest_kg = Some(last.weight_kg);
            if weights.len() > 1 {
                out.weight_change_kg = Some(last.weight_kg - first.weight_kg)
            }
            out.projected_target_ms = self
                .settings
                .target_weight_kg
                .and_then(|t| projection(weights, t));
        }
        dates.clear();
        let mut totals = BTreeMap::<&str, (i64, i64)>::new();
        for e in &self.mood.entries {
            if let Some(d) = day(&e.date).filter(|d| window.contains(d)) {
                dates.insert(d);
                *out.mood_counts.entry(e.mood_uid.clone()).or_default() += 1;
                for (id, v) in &e.scale_values {
                    let (sum, count) = totals.entry(id).or_default();
                    *sum += i64::from(*v);
                    *count += 1;
                }
            }
        }
        out.logged_days = dates.len();
        for s in &self.mood.scales {
            if let Some(&(sum, count)) = totals.get(s.uid.as_str()) {
                out.scale_metrics.insert(
                    s.uid.clone(),
                    if s.metric == "sum" {
                        sum
                    } else {
                        (sum as f64 / count as f64).round() as i64
                    },
                );
            }
        }
        Ok(out)
    }
}

fn projection(mut points: Vec<&Weight>, target: f64) -> Option<i64> {
    points.dedup_by_key(|w| w.recorded_epoch_millis);
    if points.len() < 2 {
        return None;
    }
    let n = points.len() as f64;
    let last = points.last()?;
    let x = |w: &Weight| {
        (w.recorded_epoch_millis as f64 - points[0].recorded_epoch_millis as f64) / 86_400_000.
    };
    let mx = points.iter().map(|w| x(w)).sum::<f64>() / n;
    let my = points.iter().map(|w| w.weight_kg).sum::<f64>() / n;
    let slope = points
        .iter()
        .map(|w| (x(w) - mx) * (w.weight_kg - my))
        .sum::<f64>()
        / points.iter().map(|w| (x(w) - mx).powi(2)).sum::<f64>();
    let days = (target - last.weight_kg) / slope;
    if !days.is_finite() || days <= 0. {
        return None;
    }
    let ms = last
        .recorded_epoch_millis
        .checked_add((days * 86_400_000.).round() as i64)?;
    chrono::DateTime::from_timestamp_millis(ms).map(|_| ms)
}
