use super::*;

const MODES: [&str; 5] = ["Calm", "Pace", "Folio", "Rhythm", "Compass"];

pub(super) fn mode(s: &Snapshot) -> &'static str {
    let profile = s
        .profile
        .as_deref()
        .and_then(|b| serde_json::from_slice::<Value>(b).ok())
        .unwrap_or_default();
    MODES
        .into_iter()
        .find(|m| profile["look"] == *m)
        .unwrap_or("Calm")
}

impl Service {
    pub(super) fn set_mode(&self, s: &Snapshot, p: &Value) -> Result<()> {
        let name = p["mode"].as_str().ok_or("Choose a mode.")?;
        let name = MODES
            .into_iter()
            .find(|m| m.eq_ignore_ascii_case(name) || mode_label(m).eq_ignore_ascii_case(name))
            .ok_or("Choose Notes, Tasks, Learning, Health or Money.")?;
        let mut profile = match &s.profile {
            Some(bytes) => serde_json::from_slice(bytes)
                .map_err(|_| "Check welcome.json before switching modes.")?,
            None => json!({"step":"Ready","complete":true,"name":""}),
        };
        if !profile.is_object() {
            return Err("Check welcome.json before switching modes.".into());
        }
        profile["look"] = json!(if name == "Calm" { "Still" } else { name });
        self.folder
            .replace(
                "welcome.json",
                s.profile.as_deref(),
                &serde_json::to_vec(&profile).map_err(|e| e.to_string())?,
            )
            .map_err(io)
    }

    pub(super) fn home(&self, s: &mut Snapshot, params: &Value) -> Result<Value> {
        // A tab can browse another mode without changing the workspace default.
        let mode = match params.get("mode") {
            None => mode(s),
            Some(value) => MODES
                .into_iter()
                .find(|m| value == *m)
                .ok_or("Unknown mode.")?,
        };
        let today = s
            .work
            .zone
            .timestamp_millis_opt(s.work.now)
            .unwrap()
            .date_naive();
        let day = today.to_string();
        let plugin = match mode {
            "Pace" | "Folio" => "tasks",
            "Rhythm" => "daybook",
            "Compass" => "finance",
            _ => "notes",
        };
        let mut out = json!({"mode":mode,"day":day,"zone":s.work.zone.name(),"plugin":plugin,"now":s.work.now});
        if self.check_access(s, plugin).is_err() {
            out["unavailable"] = json!(format!(
                "Check {plugin} in Settings or open the native app for an external folder."
            ));
            return Ok(out);
        }
        match mode {
            "Pace" | "Folio" => {
                let mut rows = domain::run(&mut s.work, "tasks", &json!({}))?;
                let tasks = rows.as_array_mut().ok_or("Cannot read tasks.")?;
                if mode == "Folio" {
                    tasks.retain(|v| {
                        v["title"]
                            .as_str()
                            .is_some_and(|t| t.starts_with(sakina_modules::experience::SCHOOL))
                    });
                    if self.enabled(&s.features, "sources") {
                        let mut sources = domain::run(&mut s.work, "sources", &json!({}))?;
                        let assignments = sources["assignments"]
                            .as_array_mut()
                            .ok_or("Cannot read course deadlines.")?;
                        assignments.retain(|a| {
                            a["due"].as_i64().is_some_and(|due| {
                                due >= s.work.now
                                    || (a["all_day"] == true
                                        && s.work
                                            .zone
                                            .timestamp_millis_opt(due)
                                            .single()
                                            .is_some_and(|dt| dt.date_naive().to_string() == day))
                            })
                        });
                        assignments.sort_by_key(|a| a["due"].as_i64());
                        out["assignments"] = sources["assignments"].take();
                    }
                }
                out["focus"] = s.work.data["focus"].clone();
                out["paused_ms"] = s.work.data["paused_ms"].clone();
                out["focus_task"] = s.work.data["focus_task"].clone();
                let plans: std::collections::HashMap<_, _> = sakina_planner::work_plans(
                    std::str::from_utf8(s.work.tasks.as_deref().unwrap_or_default())
                        .unwrap_or_default(),
                )
                .map(|(id, day, step)| {
                    (
                        id,
                        if day.is_empty() {
                            format!("Next · {step}")
                        } else {
                            format!("Work on {day} · {step}")
                        },
                    )
                })
                .collect();
                for task in tasks.iter_mut() {
                    if let Some(step) = task["id"].as_str().and_then(|id| plans.get(id)) {
                        task["next_step"] = json!(step);
                    }
                    if let Some((_, due)) =
                        sakina_planner::parse_deadline(task["title"].as_str().unwrap_or_default())
                    {
                        task["deadline"] = json!(due.to_string());
                    }
                }
                tasks.sort_by_key(|t| {
                    (
                        t["done"] == true,
                        t["deadline"].as_str().unwrap_or("9999").to_owned(),
                    )
                });
                out["tasks"] = rows;
            }
            "Compass" => {
                let book: sakina_finance::Finance =
                    serde_json::from_value(s.work.data["finance"].clone())
                        .map_err(|_| "Check the finance data.")?;
                let spending = book.spending(today);
                let latest = Some(spending.month.as_str());
                out["categories"] = json!(book.categories(latest));
                let expenses: Vec<_> = book.ledger(latest,None,"").into_iter()
                    .filter(|t| t.expense() != sakina_finance::Money::ZERO)
                    .map(|t|json!({"date":t.date,"description":t.description,"category":t.category,"amount":t.amount}))
                    .collect();
                out["finance"] = json!({"spending":spending,"transactions":expenses});
            }
            "Rhythm" => {
                let mut journal = domain::run(&mut s.work, "daybook", &json!({}))?;
                let monday = today
                    - chrono::Days::new(
                        chrono::Datelike::weekday(&today)
                            .num_days_from_monday()
                            .into(),
                    );
                if let Some(entries) = journal["entries"].as_array_mut() {
                    // Home needs the latest mood per day, without the week's private reflections.
                    let mut week = serde_json::Map::new();
                    let earliest = monday.to_string();
                    for entry in entries.iter() {
                        let Some(key) = entry["date"].as_str() else {
                            continue;
                        };
                        if key < earliest.as_str() {
                            break;
                        }
                        if key <= day.as_str() {
                            week.entry(key).or_insert_with(|| entry["mood"].clone());
                        }
                    }
                    out["daybook"]["week"] = Value::Object(week);
                    entries.truncate(3);
                }
                out["daybook"]["active"] = journal["fasts"]
                    .as_array()
                    .and_then(|rows| rows.iter().find(|f| f["end"].is_null()))
                    .cloned()
                    .unwrap_or_default();
                let days: Vec<_> = (0..7)
                    .map(|i| (monday + chrono::Days::new(i)).to_string())
                    .collect();
                out["daybook"]["days"] = json!(days);
                // Only show recent fasts here. The full journal and weight history stay off Home.
                let recent: Vec<_> = journal["fasts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(12)
                    .filter_map(|fast| {
                        let mut row = fast.clone();
                        let at = s
                            .work
                            .zone
                            .timestamp_millis_opt(fast["start"].as_i64()?)
                            .single()?;
                        row["date"] = json!(at.date_naive().to_string());
                        row["time"] = json!(at.format("%H:%M").to_string());
                        Some(row)
                    })
                    .collect();
                out["daybook"]["recent_fasts"] = json!(recent);
                for field in [
                    "day",
                    "zone",
                    "entries",
                    "activities",
                    "moods",
                    "levels",
                    "plan",
                    "plan_minutes",
                    "icons",
                    "soft",
                ] {
                    out["daybook"][field] = journal[field].take();
                }
            }
            _ => {
                let file = format!("Day {day}.md");
                out["daily"] = json!(s.work.notes.iter().find(|n| n.path == file));
                let mut recent: Vec<_> = s.work.notes.iter().filter(|n| n.path != file).collect();
                recent.sort_by_key(|n| std::cmp::Reverse(n.modified));
                out["recent"] = json!(recent.iter().take(3).map(|n| &n.path).collect::<Vec<_>>());
                out["previous"] = json!(
                    s.work
                        .notes
                        .iter()
                        .filter(|n| n.path.starts_with("Day ") && n.path != file)
                        .max_by_key(|n| n.modified)
                        .map(|n| json!({"path":n.path}))
                );
            }
        }
        Ok(out)
    }
}
