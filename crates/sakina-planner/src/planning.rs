use crate::{Block, Choices, Error, Event, Plan, Policy, Step, Task};
use chrono::{DateTime, Days, NaiveDate, TimeZone};
use chrono_tz::Tz;
use regex::Regex;
use std::sync::LazyLock;

const MINUTE: i64 = 60_000;
const DURATION: i64 = 15 * MINUTE;
const WINDOW_END: &str = "the 9 AM–5 PM planning window ends";

fn local_day(now: i64, zone: Tz) -> Result<NaiveDate, Error> {
    let date = DateTime::from_timestamp_millis(now).ok_or(Error::InvalidDate)?;
    Ok(date.with_timezone(&zone).date_naive())
}

pub(super) fn at(day: NaiveDate, hour: u32, zone: Tz) -> Result<i64, Error> {
    // Some zones advance at midnight. Use the first representable instant.
    let time = day.and_hms_opt(hour, 0, 0).ok_or(Error::InvalidDate)?;
    for minutes in 0..=180 {
        let candidate = time
            .checked_add_signed(chrono::Duration::minutes(minutes))
            .ok_or(Error::InvalidDate)?;
        if let Some(date) = zone.from_local_datetime(&candidate).earliest() {
            return Ok(date.timestamp_millis());
        }
    }
    Err(Error::InvalidDate)
}
fn round_up(ms: i64) -> Result<i64, Error> {
    ms.checked_add(MINUTE - 1)
        .and_then(|n| n.div_euclid(MINUTE).checked_mul(MINUTE))
        .ok_or(Error::InvalidDate)
}

pub fn parse_deadline(title: &str) -> Option<(String, NaiveDate)> {
    static DATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:\bdue\b(?:\s+on)?\s*:?\s*|📅\s*)([0-9]{4}-[0-9]{2}-[0-9]{2})").unwrap()
    });
    static INVALID_TAIL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:[\w-]|\s+(?:at\b|noon\b|midnight\b|[0-9]{1,2}(?::|\s*[ap]m\b)))")
            .unwrap()
    });
    let m = DATE
        .captures_iter(title)
        .find(|m| !INVALID_TAIL.is_match(&title[m.get(0).unwrap().end()..]))?;
    let date = m[1].parse().ok()?;
    let mut label = title.to_owned();
    label.replace_range(m.get(0)?.range(), "");
    Some((
        if label.trim().is_empty() {
            title
        } else {
            label.trim()
        }
        .into(),
        date,
    ))
}

impl Task {
    fn key(&self) -> (String, String) {
        (self.source.clone(), self.id.clone())
    }
}

impl Block {
    fn matches(&self, task: &Task) -> bool {
        self.source == task.source && self.id == task.id
    }
}

impl Choices {
    /// Call before the first edit of each local day and persist alongside the originating workspace.
    pub fn for_day(&mut self, now: i64, zone: &str) -> Result<(), Error> {
        let day = local_day(now, zone.parse().map_err(|_| Error::UnknownZone)?)?.to_string();
        if day != self.date {
            *self = Self {
                date: day,
                ..Default::default()
            }
        }
        Ok(())
    }
    pub fn add(&mut self, step: &Step) -> bool {
        if self.dismissed.contains(&step.task.key())
            || self.untimed.contains(&step.task.key())
            || step.end.checked_sub(step.start) != Some(DURATION)
            || self.saved.iter().any(|slot| {
                slot.matches(&step.task) || slot.start < step.end && slot.end > step.start
            })
        {
            return false;
        }
        self.saved.push(Block {
            source: step.task.source.clone(),
            id: step.task.id.clone(),
            start: step.start,
            end: step.end,
        });
        true
    }
    pub fn dismiss(&mut self, task: &Task) {
        self.dismissed.insert(task.key());
    }
    pub fn remove(&mut self, task: &Task) {
        self.saved.retain(|s| !s.matches(task));
    }
    pub fn restore(&mut self) {
        self.dismissed.clear();
    }
}

struct Candidate {
    task: Task,
    due_day: Option<NaiveDate>,
    deadline: Option<i64>,
}
impl Candidate {
    fn new(task: &Task, zone: Tz) -> Result<Self, Error> {
        let mut task = task.clone();
        if task.due.is_none()
            && task.source == "Sakina Tasks.md"
            && let Some((label, date)) = parse_deadline(&task.title)
        {
            task.title = label;
            task.due = Some(at(date, 0, zone)?);
            task.all_day = true;
        }
        let due_day = task.due.map(|t| local_day(t, zone)).transpose()?;
        let deadline = if let Some(date) = due_day
            && task.all_day
        {
            Some(at(date.succ_opt().ok_or(Error::InvalidDate)?, 0, zone)?)
        } else {
            task.due
        };
        Ok(Self {
            task,
            due_day,
            deadline,
        })
    }
}

pub(super) fn event_order(a: &Event, b: &Event, policy: Policy) -> std::cmp::Ordering {
    if policy == Policy::Android {
        a.start.cmp(&b.start)
    } else {
        (a.start, &a.source, &a.id).cmp(&(b.start, &b.source, &b.id))
    }
}

// Callers bound the end of the requested calendar window.
pub(super) fn upcoming(e: &Event, now: i64, policy: Policy) -> bool {
    e.busy
        && !e.all_day
        && if policy == Policy::Android {
            e.end.is_none_or(|end| end > now)
        } else {
            e.start >= now
        }
}

struct Window {
    day: NaiveDate,
    day_end: i64,
    start: i64,
    limit: i64,
}

impl Window {
    fn proposal(
        &self,
        policy: Policy,
        events: &[Event],
        candidates: &[&Candidate],
    ) -> Result<Option<Step>, Error> {
        let mut start = self.start;
        let mut boundary = None;
        let android = policy == Policy::Android;
        for event in events {
            if event.start > self.limit || android && event.start == self.limit {
                break;
            }
            let until = event
                .end
                .filter(|end| android || *end > event.start)
                .unwrap_or(self.day_end);
            if until <= start {
                continue;
            }
            if event.start >= start + DURATION {
                boundary = Some(event.clone());
                break;
            }
            if until >= self.limit {
                return Ok(None);
            }
            start = round_up(until)?;
        }
        let end = start + DURATION;
        if end > self.limit {
            return Ok(None);
        }
        let Some(chosen) = candidates
            .iter()
            .find(|c| android || c.deadline.is_none_or(|d| d >= end))
        else {
            return Ok(None);
        };
        let reason = if android {
            let priority = match chosen.due_day {
                None => "This is your next undated task.".into(),
                Some(d) if d < self.day => "This task is overdue.".into(),
                Some(d) if d == self.day => "This task is due today.".into(),
                Some(d) => format!("This task is due {d}."),
            };
            let before = boundary
                .as_ref()
                .map_or("the 5 PM planning window ends", |e| e.title.as_str());
            format!("{priority} Your phone calendar has 15 minutes open before {before}.")
        } else {
            let due = chosen.deadline.unwrap_or(self.limit);
            boundary = boundary.filter(|e| e.start <= due);
            let before = boundary.as_ref().map_or(
                if due < self.limit {
                    "the task is due"
                } else {
                    WINDOW_END
                },
                |e| e.title.as_str(),
            );
            let minutes =
                (due.min(boundary.as_ref().map_or(self.limit, |e| e.start)) - start) / MINUTE;
            let hours = minutes / 60;
            let mins = minutes % 60;
            let mut parts = vec![];
            if hours > 0 {
                parts.push(format!("{hours} hour{}", if hours == 1 { "" } else { "s" }));
            }
            if mins > 0 {
                parts.push(format!("{mins} minute{}", if mins == 1 { "" } else { "s" }));
            }
            let remaining = parts.join(", ");
            let suggestion = if chosen.deadline.is_none() {
                "This task has no due date. Try a 15-minute start."
            } else {
                "Use 15 minutes to get started."
            };
            format!("Your calendar has {remaining} open before {before}. {suggestion}")
        };
        Ok(Some(Step {
            task: chosen.task.clone(),
            start,
            end,
            reason,
            boundary,
        }))
    }
}

/// Evaluate one local day. A false coverage flag always prevents a timed suggestion.
pub fn plan(
    policy: Policy,
    now: i64,
    zone: &str,
    events: &[Event],
    tasks: &[Task],
    covered: bool,
    choices: &Choices,
) -> Result<Plan, Error> {
    let zone = zone.parse::<Tz>().map_err(|_| Error::UnknownZone)?;
    let day = local_day(now, zone)?;
    let day_end = at(day.succ_opt().ok_or(Error::InvalidDate)?, 0, zone)?;
    let horizon = day
        .checked_add_days(Days::new(7))
        .ok_or(Error::InvalidDate)?;
    let empty = Choices::default();
    let choices = if choices.date.is_empty() || choices.date == day.to_string() {
        choices
    } else {
        &empty
    };
    let android = policy == Policy::Android;
    let mut open = tasks
        .iter()
        .filter(|t| !t.done)
        .map(|t| Candidate::new(t, zone))
        .collect::<Result<Vec<_>, _>>()?;
    // Preserve input order for equal Android deadlines and all undated tasks.
    open.sort_by(|a, b| match (a.deadline, b.deadline) {
        (Some(x), Some(y)) if !android => {
            (x, &a.task.source, &a.task.id).cmp(&(y, &b.task.source, &b.task.id))
        }
        _ => (a.deadline.is_none(), a.deadline).cmp(&(b.deadline.is_none(), b.deadline)),
    });
    let mut busy: Vec<_> = events
        .iter()
        .filter(|e| e.busy && (!android || e.end.is_none_or(|t| t > now)))
        .cloned()
        .collect();
    busy.sort_by(|a, b| event_order(a, b, policy));
    let next = busy
        .iter()
        .find(|e| upcoming(e, now, policy) && (android || e.start < day_end))
        .cloned();
    let due = open
        .iter()
        .filter(|c| c.due_day.is_some_and(|d| d == day || android && d < day))
        .map(|c| c.task.clone())
        .collect();
    let mut accepted = vec![];
    if covered || policy != Policy::Iphone {
        for block in &choices.saved {
            if let Some(c) = open.iter().find(|c| block.matches(&c.task)) {
                busy.push(Event {
                    id: block.id.clone(),
                    title: if policy == Policy::Iphone {
                        "Your day plan".into()
                    } else {
                        c.task.title.clone()
                    },
                    source: "Your day plan".into(),
                    start: block.start,
                    end: Some(block.end),
                    busy: true,
                    all_day: false,
                });
                accepted.push(Step {
                    task: c.task.clone(),
                    start: block.start,
                    end: block.end,
                    reason: String::new(),
                    boundary: None,
                });
            }
        }
    }
    let candidates: Vec<_> = open
        .iter()
        .filter(|c| {
            c.due_day.is_none_or(|d| d <= horizon)
                && !choices.saved.iter().any(|s| s.matches(&c.task))
                && (policy == Policy::Mac || !choices.dismissed.contains(&c.task.key()))
                && (!android || !choices.untimed.contains(&c.task.key()))
        })
        .collect();
    let ahead = if android {
        candidates.first().copied()
    } else {
        open.iter()
            .find(|c| c.due_day.is_none_or(|d| d > day && d <= horizon))
    }
    .map(|c| c.task.clone());
    let step = if covered && !candidates.is_empty() {
        busy.sort_by(|a, b| event_order(a, b, policy));
        let window = Window {
            day,
            day_end,
            start: at(day, 9, zone)?.max(round_up(now)?),
            limit: at(day, 17, zone)?,
        };
        // macOS suppresses a dismissed proposal after ranking. Phones skip it before ranking.
        window
            .proposal(policy, &busy, &candidates)?
            .filter(|s| !choices.dismissed.contains(&s.task.key()))
    } else {
        None
    };
    Ok(Plan {
        next,
        due,
        ahead,
        step,
        accepted,
    })
}
