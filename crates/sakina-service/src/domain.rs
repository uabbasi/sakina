//! Translate authorized requests into native domain operations. No disk I/O,
//! network access, provider credentials or delivery decisions belong here.
use crate::{Result, Workspace};
use chrono::DateTime;
use chrono_tz::Tz;
use sakina_planner::{self as planner, Task};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use uuid::Uuid;

mod daybook;
mod reports;
#[cfg(test)]
mod tests;
mod today;

pub(crate) fn run(w: &mut Workspace, method: &str, p: &Value) -> Result<Value> {
    if !w.data.is_object() {
        return Err("Cannot read this workspace.".into());
    }
    match method {
        "today" => {
            empty(p)?;
            today::show(w, None)
        }
        "today.plan" => today::show(w, Some(p)),
        "tasks" => {
            empty(p)?;
            Ok(json!(tasks(w)?))
        }
        "focus.set" => {
            use sakina_modules::experience::Focus;
            let id = p.get("id").and_then(Value::as_str);
            let paused = w.data["paused_ms"].as_i64();
            let focus = match p["action"].as_str() {
                Some("pause") => {
                    let end = w.data["focus"]["Work"]
                        .as_i64()
                        .filter(|end| *end > w.now)
                        .ok_or("Start a focus session before pausing.")?;
                    w.data["paused_ms"] = json!(end - w.now);
                    w.data["focus"] = Value::Null;
                    return Ok(Value::Null);
                }
                Some("resume") if w.data["focus"].is_null() => {
                    let left = paused
                        .ok_or("There is no paused session.")?
                        .clamp(1, 25 * 60_000);
                    w.data["focus"] = json!(Focus::Work(w.now + left));
                    w.data["paused_ms"] = Value::Null;
                    return Ok(Value::Null);
                }
                Some("start") if paused.is_some() => {
                    return Err("Resume or end the paused session first.".into());
                }
                Some("start") => {
                    if !w.data["focus"].is_null() {
                        return Err("End the current timer first.".into());
                    }
                    if let Some(id) = id
                        && !tasks(w)?.iter().any(|v| !v.done && v.id == id)
                    {
                        return Err("Choose an open task.".into());
                    }
                    Some(Focus::start(w.now))
                }
                Some("break")
                    if w.data["focus"]["Work"]
                        .as_i64()
                        .is_some_and(|end| end <= w.now) =>
                {
                    Some(Focus::rest(w.now))
                }
                Some("stop") => None,
                _ => {
                    return Err(
                        "Start, pause, resume or end a session. Take a break after completing one."
                            .into(),
                    );
                }
            };
            w.data["focus"] = json!(focus);
            w.data["paused_ms"] = Value::Null;
            w.data["focus_task"] = if p["action"] == "start" {
                json!(id)
            } else {
                Value::Null
            };
            Ok(Value::Null)
        }
        "finance.budget" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Budget {
                amount: String,
            }
            let request: Budget = params(p)?;
            let mut book: sakina_finance::Finance = field(w, "finance")?;
            book.set_budget(&request.amount)?;
            w.data["finance"]["monthly_budget"] = json!(book.monthly_budget);
            Ok(Value::Null)
        }
        "finance.expense" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Expense {
                category: String,
                amount: String,
            }
            let e: Expense = params(p)?;
            let mut book: sakina_finance::Finance = field(w, "finance")?;
            book.record_expense(
                &local_time(w)?.date_naive().to_string(),
                &e.category,
                &e.amount,
            )?;
            w.data["finance"]["transactions"]
                .as_array_mut()
                .ok_or("Cannot read transactions.")?
                .push(json!(book.transactions.last()));
            Ok(Value::Null)
        }
        "tasks.add" | "school.add" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Add {
                title: String,
            }
            let mut add: Add = params(p)?;
            if method == "school.add" {
                if add.title.trim().is_empty() {
                    return Err("Enter a study task.".into());
                }
                add.title = format!("{}{}", sakina_modules::experience::SCHOOL, add.title.trim());
            }
            let text =
                planner::capture(task_text(w)?, &Uuid::new_v4().to_string(), add.title.trim())
                    .map_err(message)?;
            save_tasks(w, text)
        }
        "tasks.set" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Set {
                id: String,
                done: bool,
            }
            let set: Set = params(p)?;
            let text = planner::complete(task_text(w)?, &set.id, set.done).map_err(message)?;
            save_tasks(w, text)
        }
        "notes" => {
            empty(p)?;
            Ok(json!(w.notes))
        }
        "notes.create" => create_note(w, p),
        "ask" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Ask {
                query: String,
                #[serde(default)]
                meaning: bool,
                #[serde(default)]
                grounded: bool,
            }
            let ask: Ask = params(p)?;
            if !w.can_prep && (ask.meaning || ask.grounded) {
                return Err("Enable Notes to search.".into());
            }
            if ask.grounded {
                return today::answer(w, &ask.query);
            }
            let mut matches = planner::search(&ask.query, &w.notes);
            if ask.meaning
                && ask.query.trim().len() >= 3
                && matches.len() < 10
                && let Some(query) = sakina_search::Vector::query(&ask.query)
            {
                let mut hits: Vec<_> = w
                    .notes
                    .iter()
                    .filter_map(|note| {
                        if matches.iter().any(|p| p.path == note.path) {
                            return None;
                        }
                        let vector = sakina_search::Vector::note(&note.path, &note.body)?;
                        let score = query.similarity(&vector);
                        (score >= sakina_search::MIN_SIMILARITY).then_some((score, note))
                    })
                    .collect();
                hits.sort_by(|a, b| b.0.total_cmp(&a.0));
                for (_, note) in hits.into_iter().take(10 - matches.len()) {
                    matches.push(planner::Passage {
                        path: note.path.clone(),
                        title: note.path.clone(),
                        text: note.body.chars().take(240).collect(),
                        line: 1,
                    });
                }
            }
            Ok(json!(matches))
        }
        "daybook" | "daybook.entry" | "daybook.weight" | "daybook.start" | "daybook.stop"
        | "daybook.goal" => daybook::run(w, method, p),
        "finance" => {
            empty(p)?;
            reports::finance(w)
        }
        "sources" => {
            empty(p)?;
            reports::sources(w)
        }
        _ => Err("Unknown service method.".into()),
    }
}

fn message(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn params<T: DeserializeOwned>(p: &Value) -> Result<T> {
    if !p.is_object() {
        return Err("Use named parameters.".into());
    }
    T::deserialize(p).map_err(|_| "Check the request fields and values.".into())
}
fn empty(p: &Value) -> Result<()> {
    if p.as_object().is_some_and(|fields| fields.is_empty()) {
        Ok(())
    } else {
        Err("This action takes no parameters.".into())
    }
}

fn field<T: DeserializeOwned + Default>(w: &Workspace, name: &str) -> Result<T> {
    w.data
        .get(name)
        .map(T::deserialize)
        .transpose()
        .map_err(|_| format!("Check the saved {name} data."))
        .map(Option::unwrap_or_default)
}

fn local_time(w: &Workspace) -> Result<DateTime<Tz>> {
    DateTime::from_timestamp_millis(w.now)
        .map(|dt| dt.with_timezone(&w.zone))
        .ok_or_else(|| "Check the current time.".into())
}

fn task_text(w: &Workspace) -> Result<&str> {
    std::str::from_utf8(w.tasks.as_deref().unwrap_or_default())
        .map_err(|_| "Save the task note as UTF-8.".into())
}
fn tasks(w: &Workspace) -> Result<Vec<Task>> {
    planner::parse_tasks(task_text(w)?).map_err(message)
}
fn save_tasks(w: &mut Workspace, text: String) -> Result<Value> {
    let result = planner::parse_tasks(&text).map_err(message)?;
    w.tasks = Some(text.into_bytes());
    Ok(json!(result))
}

fn create_note(w: &mut Workspace, p: &Value) -> Result<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Create {
        #[serde(default)]
        title: String,
        body: String,
    }
    let create: Create = params(p)?;
    let (title, source) = if create.title.trim().is_empty() {
        if create.body.trim().is_empty() {
            return Err("Write something before saving.".into());
        }
        let fallback = local_time(w)?.format("Note %Y-%m-%d %H%M").to_string();
        (
            sakina_storage::capture_title(
                &create.body,
                w.notes.iter().map(|n| n.path.as_str()),
                &fallback,
            ),
            create.body,
        )
    } else {
        let title = create.title.trim();
        (title.to_owned(), format!("# {title}\n\n{}\n", create.body))
    };
    let path = format!("{title}.md");
    if title.is_empty()
        || title.starts_with('.')
        || title.contains(['/', '\\', ':'])
        || title.chars().any(char::is_control)
        || path.len() > 255
        || path.eq_ignore_ascii_case(sakina_storage::TASKS)
        || path.to_lowercase().starts_with("sakina coach - ")
    {
        return Err("Choose a plain note title without folders or reserved names.".into());
    }
    if w.notes
        .iter()
        .any(|n| n.path.to_lowercase() == path.to_lowercase())
    {
        return Err("A note already has this name.".into());
    }
    if source.contains('\0') || source.len() > 4 * 1024 * 1024 {
        return Err("Check the note body and size.".into());
    }
    w.new_note = Some((title, source));
    // The service refreshes the notes list after a successful exclusive create.
    Ok(json!([]))
}
