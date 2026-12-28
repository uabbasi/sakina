use super::*;
use chrono::Timelike;
use planner::{Choices, Event, Plan, Policy};
use sakina_android_transfer::RhythmSettings;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    choice: String,
    id: Option<String>,
    start: Option<i64>,
}

fn change(
    edit: Edit,
    plan: &Plan,
    choices: &mut Choices,
    prepared: &mut Option<i64>,
    now: i64,
) -> Result<()> {
    match edit.choice.as_str() {
        "accept" | "dismiss" => {
            let step = plan.step.as_ref().ok_or("No suggestion is available.")?;
            if edit.id.as_ref().is_some_and(|id| id != &step.task.id)
                || edit.start.is_some_and(|start| start != step.start)
                || step.start < now
            {
                return Err("The suggested time or task changed. Refresh Today.".into());
            }
            if edit.choice == "dismiss" {
                choices.dismiss(&step.task);
            } else if !choices.add(step) {
                return Err("This time is no longer available.".into());
            }
        }
        "remove" => {
            let step = plan
                .accepted
                .iter()
                .find(|s| {
                    Some(&s.task.id) == edit.id.as_ref()
                        && edit.start.is_none_or(|start| start == s.start)
                })
                .ok_or("Select a saved plan block.")?;
            choices.remove(&step.task);
        }
        "restore" if edit.id.is_none() && edit.start.is_none() => choices.restore(),
        "prepare" if edit.id.is_none() && edit.start.is_none() => *prepared = Some(now),
        _ => return Err("Choose a supported plan action.".into()),
    }
    Ok(())
}

fn step_view(step: &planner::Step) -> Value {
    json!({
        "task": step.task, "start": step.start, "end": step.end,
        "reason": step.reason, "boundary": step.boundary.as_ref().map(reports::event)
    })
}

pub(super) fn show(w: &mut Workspace, edit: Option<&Value>) -> Result<Value> {
    let local = local_time(w)?;
    let day = local.date_naive().to_string();
    let mut choices: Choices = field(w, "choices")?;
    let previous = choices.date.clone();
    choices.for_day(w.now, w.zone.name()).map_err(message)?;
    let mut hidden: BTreeSet<String> = field(w, "hidden_prep")?;
    let mut prepared: Option<i64> = field(w, "prepared_at")?;
    if !previous.is_empty() && previous != day {
        hidden.clear();
        prepared = None;
    }
    let rhythm: RhythmSettings = field(w, "rhythm")?;
    // Web and CLI only see saved imports. Live device events stay in native memory.
    let covered = rhythm.calendar
        && w.data["apple_calendar"] != true
        && w.data["android_calendar_required"] != true
        && w.data["covered_day"].as_str() == Some(day.as_str());
    let events: Vec<Event> = if rhythm.calendar {
        field(w, "events")?
    } else {
        vec![]
    };
    let tasks = if rhythm.tasks { tasks(w)? } else { vec![] };
    let build = |choices: &Choices| -> Result<Plan> {
        let mut plan = planner::plan(
            Policy::Mac,
            w.now,
            w.zone.name(),
            &events,
            &tasks,
            covered,
            choices,
        )
        .map_err(message)?;
        if !rhythm.suggest {
            plan.step = None;
        }
        Ok(plan)
    };
    let can_prep = rhythm.prep && w.can_prep;
    let mut plan = build(&choices)?;
    if let Some(p) = edit {
        let edit: Edit = params(p)?;
        if matches!(edit.choice.as_str(), "hide-prep" | "show-prep") {
            let event = plan
                .next
                .as_ref()
                .filter(|event| {
                    can_prep
                        && edit.id.is_none()
                        && edit.start.is_none_or(|start| start == event.start)
                })
                .ok_or("Meeting prep is unavailable. Refresh Today.")?;
            if edit.choice == "hide-prep" {
                hidden.insert(event.id.clone());
            } else {
                hidden.remove(&event.id);
            }
        } else {
            change(edit, &plan, &mut choices, &mut prepared, w.now)?;
        }
        plan = build(&choices)?;
        // Keep provider-specific workspace fields intact.
        for (name, value) in json!(choices).as_object().unwrap() {
            w.data["choices"][name] = value.clone();
        }
        w.data["prepared_at"] = json!(prepared);
        w.data["hidden_prep"] = json!(hidden);
    }
    let prep_hidden = can_prep
        && plan
            .next
            .as_ref()
            .is_some_and(|event| hidden.contains(&event.id));
    let prep = plan
        .next
        .as_ref()
        .filter(|event| {
            can_prep && !prep_hidden && event.start.saturating_sub(w.now) <= 30 * 60_000
        })
        .map(|event| {
            planner::meeting_passages(Policy::Mac, &event.title, &w.notes)
                .into_iter()
                .take(2)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let ready = prepared
        .and_then(DateTime::from_timestamp_millis)
        .is_some_and(|dt| dt.with_timezone(&w.zone).date_naive() == local.date_naive())
        || local.num_seconds_from_midnight() as i32 / 60 >= rhythm.brief_minute;
    let events: Vec<_> = events.iter().map(reports::event).collect();
    let plan = json!({
        "next": plan.next.as_ref().map(reports::event),
        "due": plan.due, "ahead": plan.ahead,
        "step": plan.step.as_ref().map(step_view),
        "accepted": plan.accepted.iter().map(step_view).collect::<Vec<_>>()
    });
    Ok(
        json!({"now":w.now,"zone":w.zone.name(),"day":day,"plan":plan,"events":events,"tasks":tasks,"covered":covered,
        "news":reports::today_news(w),"brief_ready":ready,"prepared_at":prepared,"prep":prep,"prep_hidden":prep_hidden,"has_dismissed":rhythm.tasks&&!choices.dismissed.is_empty()}),
    )
}
