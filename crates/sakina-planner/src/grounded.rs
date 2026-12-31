//! Local answers quote the evidence directly. Hosts provide only authorized inputs.
//! This output is for display, never a prompt for a provider.
use crate::{Event, Note, Passage, Policy, Task, meeting_passages, parse_deadline, search};
use chrono::DateTime;
use chrono_tz::Tz;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Debug, Serialize)]
pub struct Answer {
    pub summary: String,
    pub scope: String,
    pub sources: Vec<Source>,
}

#[derive(Debug, Serialize)]
pub struct Source {
    pub kind: &'static str,
    pub label: String,
    pub text: String,
    pub path: Option<String>,
    pub line: Option<usize>,
}

pub fn note_label(path: &str, line: usize, modified: i64, now: i64, zone: Tz) -> String {
    let date = DateTime::from_timestamp_millis(modified)
        .filter(|_| modified > 0 && modified <= now)
        .map(|t| format!("Edited {}", t.with_timezone(&zone).format("%b %-d, %Y")))
        .unwrap_or_else(|| "Edit date unknown".into());
    format!("{path} · Line {line} · {date}")
}

// Only flag different explicit values for the same field. File timestamps
// establish when an excerpt was edited, never which claim is correct.
pub fn disagreement<'a>(passages: impl IntoIterator<Item = &'a Passage>) -> Option<String> {
    let mut fields = std::collections::BTreeMap::new();
    for p in passages {
        for line in p.text.lines() {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let key = key.trim_matches([' ', '*', '-']).to_lowercase();
            let value = value.trim_matches([' ', '*', '.']).to_lowercase();
            if value.is_empty()
                || !matches!(
                    key.split_whitespace().last().unwrap_or_default(),
                    "deadline"
                        | "due"
                        | "date"
                        | "time"
                        | "location"
                        | "venue"
                        | "owner"
                        | "status"
                        | "room"
                )
            {
                continue;
            }
            if let Some(previous) = fields.insert(key.clone(), value.clone())
                && previous != value
            {
                return Some(format!(
                    "The {key} values differ. Check both entries before deciding."
                ));
            }
        }
    }
    None
}

pub struct Schedule<'a> {
    pub policy: Policy,
    pub events: Option<&'a [Event]>,
    pub tasks: Option<&'a [Task]>,
    pub hidden_prep: &'a BTreeSet<String>,
    pub prep: bool,
    pub covered: bool,
}

// Match whole messages only. A greeting inside a note query is still a search.
pub fn quick_reply(query: &str) -> Option<&'static str> {
    let words = query
        .trim()
        .trim_end_matches(['!', '?', '.', ','])
        .trim_end()
        .to_lowercase();
    match words.as_str() {
        "hi" | "hey" | "hello" | "hi sakina" | "hey sakina" | "hello sakina" | "good morning"
        | "good evening" | "how are you" | "how are you doing" | "how are you today"
        | "how’s it going" | "how's it going" => {
            Some("Hi! I’m ready to help. Want to see what’s next today?")
        }
        "thanks" | "thank you" => Some("You’re welcome!"),
        "help" | "what can you do" | "who are you" => {
            Some("I’m Sakina. Ask “What’s next today?” or type a name or phrase to find a note.")
        }
        _ => None,
    }
}

// Keep note titles like “tomorrow’s reading list” out of the schedule.
pub fn asks_day(query: &str) -> bool {
    let q = query.to_lowercase().replace(['’', '\''], "");
    let words: BTreeSet<_> = q
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |list: &str| list.split_whitespace().any(|w| words.contains(w));
    (has("today tomorrow todays tomorrows")
        && has(
            "calendar schedule day agenda tasks due meetings meeting events prepare prep next appointments",
        ))
        || (has("next upcoming") && has("appointment event meeting"))
        || matches!(
            q.trim().trim_end_matches(['?', '.', '!']).trim_end(),
            "whats next"
                | "what is next"
                | "what should i prepare"
                | "whats on my calendar"
                | "what is on my calendar"
                | "show my calendar"
                | "whats on my schedule"
                | "what is on my schedule"
                | "show my schedule"
                | "whats my schedule"
                | "what is my schedule"
        )
}

pub fn answer<'a>(
    query: &str,
    notes_iter: impl IntoIterator<Item = &'a Note>,
    now: i64,
    zone: Tz,
    schedule: Option<Schedule<'_>>,
) -> Answer {
    if let Some(reply) = quick_reply(query) {
        return Answer {
            summary: reply.into(),
            scope: "Built-in reply · No notes searched".into(),
            sources: vec![],
        };
    }
    let mut out = Answer {
        summary: String::new(),
        scope: "Local notes only".into(),
        sources: vec![],
    };
    let Some(local) = DateTime::from_timestamp_millis(now).map(|t| t.with_timezone(&zone)) else {
        out.summary = "Check the device clock and try again.".into();
        return out;
    };
    let notes: Vec<_>;
    let mut hits;
    if asks_day(query) {
        let Some(day) = schedule else {
            out.scope = "Schedule unavailable".into();
            out.summary =
                "I can’t check your schedule here. Open Today on a connected device.".into();
            return out;
        };
        let tomorrow = query.to_lowercase().contains("tomorrow");
        let Some(date) = local
            .date_naive()
            .checked_add_days(chrono::Days::new(u64::from(tomorrow)))
        else {
            out.summary = "Check the device clock and try again.".into();
            return out;
        };
        let on_day = |ms| {
            DateTime::from_timestamp_millis(ms)
                .map(|t| t.with_timezone(&zone))
                .filter(|t| t.date_naive() == date)
        };
        // An event that began on an earlier day still belongs to a day it overlaps.
        let bounds = crate::planning::at(date, 0, zone).ok().zip(
            date.succ_opt()
                .and_then(|d| crate::planning::at(d, 0, zone).ok()),
        );
        let clock = |ms| {
            DateTime::from_timestamp_millis(ms).map_or_else(String::new, |t| {
                let t = t.with_timezone(&zone);
                let other_day = t.date_naive() != date;
                t.format(if other_day {
                    "%a %-I:%M %p"
                } else {
                    "%-I:%M %p"
                })
                .to_string()
            })
        };
        let next = query
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w.eq_ignore_ascii_case("next"));
        let mut events: Vec<_> = day
            .events
            .unwrap_or_default()
            .iter()
            .filter(|e| match bounds {
                Some((from, to)) => {
                    e.start < to && e.end.unwrap_or(e.start).max(e.start.saturating_add(1)) > from
                }
                None => on_day(e.start).is_some(),
            })
            .filter(|e| {
                if next {
                    crate::planning::upcoming(e, now, day.policy)
                } else {
                    e.all_day || e.end.unwrap_or(e.start) > now
                }
            })
            .collect();
        events.sort_by(|a, b| {
            a.all_day
                .cmp(&b.all_day)
                .then_with(|| crate::planning::event_order(a, b, day.policy))
        });
        let tasks: Vec<_> = day
            .tasks
            .unwrap_or_default()
            .iter()
            .filter(|t| {
                !t.done
                    && match t.due {
                        Some(ms) => on_day(ms).is_some(),
                        None => parse_deadline(&t.title).is_some_and(|(_, d)| d == date),
                    }
            })
            .collect();
        let calendar = match day.events {
            None => "Calendar unavailable",
            Some(_) if !day.covered || tomorrow => "Calendar may be incomplete",
            _ => "Calendar",
        };
        let task_scope = if day.tasks.is_none() {
            "Tasks unavailable".into()
        } else if tasks.is_empty() {
            "No tasks due in this list".into()
        } else if tasks.len() == 1 {
            "1 task due".into()
        } else {
            format!("{} tasks due", tasks.len())
        };
        out.scope = format!(
            "{calendar} · {task_scope} · Checked {} {zone}",
            local.format("%b %-d, %H:%M")
        );
        out.summary = format!(
            "{} · {}",
            date.format("%A, %b %-d"),
            match events.first() {
                Some(e) if e.all_day => format!("All day · {}", e.title),
                Some(e) if e.start <= now => format!("In progress · {}", e.title),
                Some(e) => format!("{} at {}", e.title, clock(e.start)),
                None if tasks.is_empty() =>
                    "I couldn’t find an upcoming event or a task due in the available sources."
                        .into(),
                None => "Here’s what’s due.".into(),
            }
        );
        for e in events.iter().take(5) {
            let when = if e.all_day {
                "All day".into()
            } else {
                clock(e.start)
            };
            out.sources.push(Source {
                kind: "calendar",
                label: format!("{} · {when}", e.source),
                text: e.title.clone(),
                path: None,
                line: None,
            });
        }
        for task in tasks.iter().take(5) {
            out.sources.push(Source {
                kind: "task",
                label: format!("{} · Due {date}", task.source),
                text: task.title.clone(),
                path: None,
                line: None,
            });
        }
        if events.len() > 5 || tasks.len() > 5 {
            out.scope.push_str(" · Showing up to five of each");
        }
        let Some(e) = events
            .first()
            .filter(|e| day.prep && !day.hidden_prep.contains(&e.id))
        else {
            return out;
        };
        notes = notes_iter.into_iter().collect();
        hits = meeting_passages(Policy::Mac, &e.title, notes.iter().copied());
        out.scope.push_str(if hits.is_empty() {
            " · No matching prep note"
        } else {
            " · Related notes for the first event"
        });
    } else {
        out.scope = format!(
            "Local notes · Checked {} {zone}",
            local.format("%b %-d, %H:%M")
        );
        notes = notes_iter.into_iter().collect();
        hits = search(query, notes.iter().copied());
        // Cite the actual field line when ranking included a preceding heading.
        let q = query.to_lowercase();
        for p in &mut hits {
            if let Some((offset, line)) = p.text.lines().enumerate().find(|(_, line)| {
                line.split_once(':').is_some_and(|(field, value)| {
                    let key = field.trim_matches([' ', '*', '-']).to_lowercase();
                    !value.trim().is_empty() && key.len() >= 3 && q.contains(&key)
                })
            }) {
                p.line += offset;
                p.text = line.to_owned();
            }
        }
        out.summary = if hits.is_empty() {
            "I couldn’t find that in your notes. Try a name or phrase from the note."
        } else {
            "From your notes"
        }
        .into();
    }
    if let Some(warning) = disagreement(&hits) {
        out.summary = if out.sources.is_empty() {
            warning
        } else {
            format!("{}\n{warning}", out.summary)
        };
    }
    for p in hits {
        let Some(n) = notes
            .iter()
            .find(|n| n.path == p.path && n.body.contains(&p.text))
        else {
            continue;
        };
        out.sources.push(Source {
            kind: "note",
            label: note_label(&p.path, p.line, n.modified, now, zone),
            text: p.text,
            path: Some(p.path),
            line: Some(p.line),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: i64 = 1798761600000; // Jan 1 UTC, still Dec 31 in California.
    fn note(path: &str, body: &str) -> Note {
        Note {
            path: path.into(),
            body: body.into(),
            modified: NOW,
        }
    }
    #[test]
    fn greetings_skip_private_notes_but_longer_queries_still_search() {
        let notes = std::iter::once_with(|| panic!("greeting read a note"));
        let reply = answer(" How are you?! ", notes, 0, chrono_tz::UTC, None);
        assert!(reply.summary.starts_with("Hi!") && reply.sources.is_empty());
        assert!(quick_reply("help with homework").is_none());
        assert!(quick_reply("How are you preparing for today's meeting?").is_none());
        assert!(quick_reply("hello world").is_none());
    }

    #[test]
    fn ordinary_schedule_questions_do_not_fall_through_to_notes() {
        for q in [
            "What’s on my calendar?",
            "Show my schedule.",
            "What is my schedule?",
        ] {
            let notes = std::iter::once_with(|| panic!("read notes without a schedule"));
            let result = answer(q, notes, NOW, Tz::UTC, None);
            assert_eq!(result.scope, "Schedule unavailable");
            assert!(result.sources.is_empty());
        }
        assert!(!asks_day("Find my notes about what's due"));
    }

    #[test]
    fn competing_values_keep_each_line_and_never_pick_a_winner() {
        let mut notes = [
            note("Atlas.md", "# Atlas\nDeadline: Friday"),
            note("Atlas plan.md", "Deadline: Monday"),
        ];
        notes[0].modified = 0;
        let result = answer("Atlas deadline", &notes, NOW, Tz::UTC, None);
        assert!(result.summary.contains("differ"), "{result:?}");
        assert_eq!(result.sources.len(), 2);
        assert!(
            result
                .sources
                .iter()
                .any(|s| s.label.contains("Line 2 · Edit date unknown"))
        );
        assert!(
            result
                .sources
                .iter()
                .any(|s| s.label.contains("Edited Jan 1, 2027"))
        );
        notes[1].body = "Deadline: FRIDAY.".into();
        assert!(
            !answer("Atlas deadline", &notes, NOW, Tz::UTC, None)
                .summary
                .contains("differ")
        );
        let missing = answer("jasmines", &notes, NOW, Tz::UTC, None);
        assert!(missing.sources.is_empty());
        assert!(missing.summary.contains("couldn’t"));
    }
    #[test]
    fn tomorrow_in_local_time_respects_completed_tasks_and_hidden_prep() {
        let events = [Event {
            id: "e".into(),
            title: "Atlas launch".into(),
            source: "Team".into(),
            start: NOW + 12 * 3600000,
            end: None,
            all_day: false,
            busy: true,
        }];
        let notes = [note(
            "Atlas launch.md",
            "Bring the blue Atlas launch folder.",
        )];
        let mut done = Task::new("1", "Already done due 2027-01-01");
        done.done = true;
        let tasks = [Task::new("2", "Print map due 2027-01-01"), done];
        let run = |q: &str, hidden: &BTreeSet<String>| {
            answer(
                q,
                &notes,
                NOW,
                Tz::America__Los_Angeles,
                Some(Schedule {
                    policy: Policy::Mac,
                    events: Some(&events),
                    tasks: Some(&tasks),
                    prep: true,
                    hidden_prep: hidden,
                    covered: true,
                }),
            )
        };
        let hidden = BTreeSet::new();
        let q = "What should I prepare for tomorrow?";
        assert_eq!(
            run(q, &hidden)
                .sources
                .iter()
                .map(|s| s.kind)
                .collect::<Vec<_>>(),
            ["calendar", "task", "note"]
        );
        assert_eq!(run(q, &BTreeSet::from(["e".into()])).sources.len(), 2);
        assert!(run("What’s next today?", &hidden).sources.is_empty());
        assert!(answer(q, &notes, NOW, Tz::UTC, None).sources.is_empty());
        assert!(!asks_day("tomorrow's reading list"));
    }
    #[test]
    fn a_day_includes_events_that_began_earlier_and_still_overlap_it() {
        const DAY: i64 = 86_400_000;
        let today = NOW - NOW.rem_euclid(DAY);
        let event = |id: &str, start, end, all_day| Event {
            id: id.into(),
            title: id.into(),
            source: "Team".into(),
            start,
            end: Some(end),
            all_day,
            busy: true,
        };
        let events = [
            event("Conference", today - DAY, today + 2 * DAY, true),
            event(
                "Night shift",
                today + DAY - 3_600_000,
                today + DAY + 3_600_000,
                false,
            ),
            event("Ended at midnight", today - DAY, today, true),
        ];
        let hidden = BTreeSet::new();
        let run = |q: &str| {
            answer(
                q,
                [],
                NOW,
                Tz::UTC,
                Some(Schedule {
                    policy: Policy::Mac,
                    events: Some(&events),
                    tasks: None,
                    prep: false,
                    hidden_prep: &hidden,
                    covered: true,
                }),
            )
        };
        let titles = |q: &str| {
            let sources = run(q).sources;
            sources.into_iter().map(|s| s.text).collect::<Vec<_>>()
        };
        assert_eq!(
            titles("What's on my calendar today?"),
            ["Night shift", "Conference"]
        );
        assert_eq!(
            titles("What's on my calendar tomorrow?"),
            ["Night shift", "Conference"]
        );
        assert!(
            run("What's on my calendar tomorrow?")
                .summary
                .contains("Night shift at ")
        );
    }
}
