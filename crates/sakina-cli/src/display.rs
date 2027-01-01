//! Human-readable views. JSON callers receive the full service data.
use chrono::DateTime;
use chrono_tz::Tz;
use serde_json::Value;

fn rows(data: &Value) -> &[Value] {
    data.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn names(data: &Value) -> String {
    rows(data).iter().map(text).collect::<Vec<_>>().join(", ")
}

fn time(value: &Value, zone: Tz) -> String {
    value
        .as_i64()
        .and_then(DateTime::from_timestamp_millis)
        .map(|d| {
            d.with_timezone(&zone)
                .format("%Y-%m-%d %H:%M %Z")
                .to_string()
        })
        .unwrap_or_else(|| "—".into())
}

fn tasks(lines: &mut Vec<String>, tasks: &Value) {
    lines.push(format!("Tasks · {}", rows(tasks).len()));
    for task in rows(tasks) {
        let mark = if task["done"] == true { "x" } else { " " };
        lines.push(format!(
            "[{mark}] {}  ·  {}",
            text(&task["title"]),
            text(&task["id"])
        ));
    }
}

fn today(lines: &mut Vec<String>, data: &Value, zone: Tz) {
    lines.push(format!("Today · {} · {zone}", text(&data["day"])));
    if data["covered"] != true {
        lines.push("Calendar coverage is incomplete.".into());
    }
    for event in rows(&data["events"]) {
        lines.push(format!(
            "{}  ·  {}",
            time(&event["start"], zone),
            text(&event["title"])
        ));
    }
    for step in rows(&data["plan"]["accepted"]) {
        lines.push(format!(
            "Planned · {}  ·  {}  ·  {}",
            time(&step["start"], zone),
            text(&step["task"]["title"]),
            text(&step["task"]["id"])
        ));
    }
    let step = &data["plan"]["step"];
    if !step.is_null() {
        lines.push(format!(
            "Proposed · {}  ·  {}  ·  {}\n  {}  ·  start {}",
            time(&step["start"], zone),
            text(&step["task"]["title"]),
            text(&step["reason"]),
            text(&step["task"]["id"]),
            step["start"]
        ));
    }
    for item in rows(&data["prep"]) {
        lines.push(format!(
            "{}  ·  {}",
            text(&item["path"]),
            text(&item["text"])
        ));
    }
    tasks(lines, &data["tasks"]);
}

fn daybook(lines: &mut Vec<String>, data: &Value, zone: Tz) {
    lines.push(format!(
        "Daybook · {} · {zone}\nMoods · {}\nActivities · {}",
        text(&data["day"]),
        names(&data["moods"]),
        names(&data["activities"])
    ));
    for goal in rows(&data["goals"]) {
        let archived = if goal["archived"] == true {
            " (archived)"
        } else {
            ""
        };
        lines.push(format!(
            "Goal · {} · {}× {}{archived}",
            text(&goal["title"]),
            goal["times"],
            text(&goal["repeat"])
        ));
    }
    for fast in rows(&data["fasts"]) {
        let end = if fast["end"].is_null() {
            "ongoing".into()
        } else {
            time(&fast["end"], zone)
        };
        lines.push(format!(
            "Fast · {} to {end}  ·  target {} h",
            time(&fast["start"], zone),
            fast["target_hours"]
        ));
    }
    for weight in rows(&data["weights"]) {
        lines.push(format!(
            "{}  ·  {} kg",
            time(&weight["at"], zone),
            weight["kg"]
        ));
    }
    for entry in rows(&data["entries"]) {
        // A recorded local minute in a daylight-saving gap has no UTC instant.
        let at = match (entry["at"].is_null(), entry["minute"].as_u64()) {
            (true, Some(minute)) if minute < 1440 => format!(
                "{} {:02}:{:02} {zone}",
                text(&entry["date"]),
                minute / 60,
                minute % 60
            ),
            _ => time(&entry["at"], zone),
        };
        lines.push(format!(
            "{}  ·  {}  ·  {}\n{}",
            at,
            text(&entry["mood"]),
            names(&entry["activities"]),
            text(&entry["note"])
        ));
    }
}

fn plugins(lines: &mut Vec<String>, data: &Value) {
    let source = if data["example"] == true {
        "Example"
    } else {
        "Workspace"
    };
    let access = if data["read_only"] == true {
        "read only"
    } else {
        "editable"
    };
    let graph = if data["graph"] == true {
        "attached"
    } else {
        "unavailable"
    };
    lines.push(format!("{source} · {access} · graph {graph}"));
    for plugin in rows(&data["plugins"]) {
        let state = if plugin["enabled"] == true {
            "on"
        } else if plugin["installed"] == true {
            "blocked"
        } else {
            "off"
        };
        let mut line = format!(
            "{state:7}  {}  ·  {}  ·  {}",
            text(&plugin["id"]),
            text(&plugin["title"]),
            text(&plugin["description"])
        );
        let requires = names(&plugin["requires"]);
        if !requires.is_empty() {
            line.push_str(&format!("  ·  requires {requires}"));
        }
        lines.push(line);
    }
}

fn knowledge(lines: &mut Vec<String>, data: &Value) {
    lines.push(format!(
        "Knowledge · {} notes · {} issues",
        rows(&data["notes"]).len(),
        rows(&data["issues"]).len()
    ));
    for note in rows(&data["notes"]) {
        lines.push(format!("{}  ·  {}", text(&note["path"]), text(&note["id"])));
    }
    for suggestion in rows(&data["suggestions"]) {
        lines.push(format!(
            "{}  ·  {}\n{}",
            text(&suggestion["question"]),
            text(&suggestion["id"]),
            text(&suggestion["evidence"])
        ));
    }
}

pub fn render(method: &str, data: &Value) -> String {
    let zone = text(&data["zone"]).parse().unwrap_or(chrono_tz::UTC);
    let mut lines = Vec::new();
    match method {
        "home" => {
            let mode = text(&data["mode"]);
            lines.push(format!(
                "{} · {}",
                sakina_service::mode_label(mode),
                text(&data["day"])
            ));
            if let Some(reason) = data["unavailable"].as_str() {
                lines.push(reason.to_string());
            } else {
                match mode {
                    "Pace" | "Folio" => {
                        let active = rows(&data["tasks"]).iter().find(|t| {
                            (!data["focus"].is_null() || data["paused_ms"].is_i64())
                                && t["id"] == data["focus_task"]
                                && t["done"] != true
                        });
                        if mode == "Pace" || data["paused_ms"].is_i64() || !data["focus"].is_null()
                        {
                            let focus = &data["focus"];
                            if let Some(left) = data["paused_ms"].as_i64() {
                                lines.push(format!(
                                    "Paused · {}{} min left · focus resume or focus stop",
                                    active
                                        .map(|t| format!("{} · ", text(&t["title"])))
                                        .unwrap_or_default(),
                                    (left.clamp(1, 25 * 60_000) + 59_999) / 60_000
                                ));
                            } else if let Some(end) =
                                focus.get("Work").or_else(|| focus.get("Break"))
                            {
                                let left = (end.as_i64().unwrap_or_default()
                                    - data["now"].as_i64().unwrap_or_default()
                                    + 59_999)
                                    / 60_000;
                                let status = if left > 0 {
                                    format!(
                                        "{left} min left · until {}{}",
                                        time(end, zone),
                                        if focus.get("Work").is_some() {
                                            " · focus pause"
                                        } else {
                                            ""
                                        }
                                    )
                                } else if focus.get("Work").is_some() {
                                    "Complete · focus break".into()
                                } else {
                                    "Complete".into()
                                };
                                lines.push(format!(
                                    "{}{} · {status} · focus stop",
                                    if focus.get("Work").is_some() {
                                        "Focus"
                                    } else {
                                        "Break"
                                    },
                                    active
                                        .map(|t| format!(
                                            " · {}  ·  {}",
                                            text(&t["title"]),
                                            text(&t["id"])
                                        ))
                                        .unwrap_or_default()
                                ));
                            } else {
                                lines.push("tasks add TITLE · focus start [TASK_ID]".into());
                            }
                        }
                        if let Some(step) = active.and_then(|t| t["next_step"].as_str()) {
                            lines.push(step.to_owned());
                        }
                        if mode == "Folio" {
                            lines.push("assignment \"Practice Spanish greetings\"".into());
                            for a in rows(&data["assignments"]) {
                                lines.push(format!(
                                    "{} · {} · {}",
                                    text(&a["course"]),
                                    text(&a["title"]),
                                    time(&a["due"], zone)
                                ));
                            }
                        }
                        for task in rows(&data["tasks"])
                            .iter()
                            .filter(|t| t["done"] != true && Some(*t) != active)
                        {
                            let title = text(&task["title"]);
                            let title = if mode == "Folio" {
                                title.trim_start_matches("School · ")
                            } else {
                                title
                            };
                            lines.push(format!("[ ] {title}  ·  {}", text(&task["id"])));
                            if let Some(step) = task["next_step"].as_str() {
                                lines.push(step.to_owned());
                            }
                        }
                    }
                    "Rhythm" => {
                        let journal = &data["daybook"];
                        lines.push(format!(
                            "daybook entry MOOD [NOTE [ACTIVITY ...]] · {}",
                            names(&journal["moods"])
                        ));
                        if let Some(start) = journal["active"]["start"].as_i64() {
                            let minutes =
                                (data["now"].as_i64().unwrap_or(start) - start).max(0) / 60_000;
                            lines.push(format!(
                                "Fasting · {}h {:02}m · target {}h · daybook stop",
                                minutes / 60,
                                minutes % 60,
                                journal["active"]["target_hours"]
                            ));
                        } else {
                            lines.push("daybook start HOURS".into());
                        }
                        if let Some(week) = journal["week"].as_object().filter(|w| !w.is_empty()) {
                            let days = week
                                .iter()
                                .map(|(date, mood)| format!("{date} {}", text(mood)))
                                .collect::<Vec<_>>();
                            lines.push(format!("This week · {}", days.join(" · ")));
                        }
                        for e in rows(&journal["entries"]).iter().take(3) {
                            lines.push(format!(
                                "{} · {} · {}",
                                text(&e["date"]),
                                text(&e["mood"]),
                                names(&e["activities"])
                            ));
                        }
                    }
                    "Compass" => {
                        let m = &data["finance"]["spending"];
                        if let Some(left) = m["left"].as_str() {
                            let (amount, status) = left
                                .strip_prefix('-')
                                .map_or((left, "left"), |n| (n, "over budget"));
                            lines.push(format!("USD {amount} {status} · monthly budget ${} · {} days including today",text(&m["budget"]),m["days_left"]));
                        }
                        lines.push(format!(
                            "{} · Income ${} · Spent ${}",
                            text(&m["month"]),
                            text(&m["income"]),
                            text(&m["expense"])
                        ));
                        if let Some(amount) = m["reserved"].as_str().filter(|n| *n != "0") {
                            lines.push(format!("USD {amount} reserved for bills"));
                        }
                        lines.push("budget USD|off · expense CATEGORY USD · finance".into());
                        for c in rows(&data["categories"]) {
                            lines.push(format!("{} · ${}", text(&c["name"]), text(&c["value"])));
                        }
                    }
                    _ => {
                        lines.push("daily TEXT · notes".into());
                        lines.push(text(&data["daily"]["body"]).into());
                        for path in rows(&data["recent"]) {
                            lines.push(format!("Recent · {}", text(path)));
                        }
                        if let Some(path) = data["previous"]["path"].as_str()
                            && !rows(&data["recent"]).contains(&data["previous"]["path"])
                        {
                            lines.push(format!("Look back · {path}"));
                        }
                    }
                }
            }
            lines.push("mode notes|tasks|learning|health|money · privacy".into());
        }
        "mode.set" => lines.push(format!(
            "Home · {}",
            sakina_service::mode_label(text(&data["mode"]))
        )),
        "privacy" => {
            plugins(&mut lines, data);
            lines.push("Up to 10 earlier Markdown edits remain in this workspace. Preview with history PATH. Save a copy with recover PATH VERSION. Use the native app for encrypted backups.".into());
        }
        "daily" | "recover" => lines.push(format!("Saved · {}", text(&data["path"]))),
        "focus.set" => {
            lines.push("Timer updated. Run home in Tasks for the current session.".into())
        }
        "finance.budget" => lines.push("Monthly budget updated.".into()),
        "finance.expense" => lines.push("Expense recorded.".into()),
        "school.add" => tasks(&mut lines, data),
        "notes.history" => {
            if rows(data).is_empty() {
                lines.push("No earlier versions saved here.".into())
            }
            for (i, v) in rows(data).iter().enumerate() {
                lines.push(format!(
                    "Version {} · {}\n{}",
                    i + 1,
                    time(&v["when"], zone),
                    text(&v["body"])
                ));
            }
        }
        "settings" | "plugin.set" => plugins(&mut lines, data),
        "today" | "today.plan" => today(&mut lines, data, zone),
        "tasks" | "tasks.add" | "tasks.set" => tasks(&mut lines, data),
        "ask" => {
            lines.push(text(&data["summary"]).to_owned());
            lines.push(text(&data["scope"]).to_owned());
            for (i, source) in rows(&data["sources"]).iter().enumerate() {
                lines.push(format!(
                    "[{}] {}\n{}",
                    i + 1,
                    text(&source["label"]),
                    text(&source["text"])
                ));
            }
        }
        "notes" | "notes.create" => {
            lines.push(format!("Notes · {}", rows(data).len()));
            for note in rows(data) {
                lines.push(format!("{}\n{}", text(&note["path"]), text(&note["body"])));
            }
        }
        "knowledge" | "knowledge.apply" => knowledge(&mut lines, data),
        "knowledge.preview" => {
            lines.push(format!("Preview · no changes saved\n{}\n\nTo confirm, repeat this command with --confirm {}",text(&data["summary"]),text(&data["digest"])));
        }
        "knowledge.show" => {
            lines.push(format!(
                "{}\n{}",
                text(&data["note"]["path"]),
                text(&data["note"]["body"])
            ));
            for edge in rows(&data["related"]) {
                lines.push(format!(
                    "{} {}  ·  {}",
                    text(&edge["relation"]),
                    text(&edge["to"]),
                    text(&edge["source"])
                ));
            }
            for note in rows(&data["timeline"]) {
                lines.push(format!(
                    "{}  ·  {}",
                    text(&note["date"]),
                    text(&note["path"])
                ));
            }
        }
        "finance" => {
            lines.push(format!(
                "Finance · USD · {} transactions",
                rows(&data["transactions"]).len()
            ));
            if let Some(worth) = rows(&data["net_worth"]).last() {
                lines.push(format!(
                    "Net worth · {} · {}",
                    text(&worth["date"]),
                    text(&worth["net"])
                ));
            }
            for row in rows(&data["balances"]) {
                lines.push(format!(
                    "{}  ·  {}  ·  {}",
                    text(&row["date"]),
                    text(&row["account"]),
                    text(&row["balance"])
                ));
            }
            for row in rows(&data["positions"]) {
                lines.push(format!(
                    "{}  ·  {}  ·  {}  ·  {}",
                    text(&row["date"]),
                    text(&row["account"]),
                    text(&row["symbol"]),
                    text(&row["value"])
                ));
            }
            for row in rows(&data["transactions"]) {
                lines.push(format!(
                    "{}  ·  {}  ·  {}  ·  {}  ·  {}",
                    text(&row["date"]),
                    text(&row["account"]),
                    text(&row["category"]),
                    text(&row["description"]),
                    text(&row["amount"])
                ));
            }
        }
        "sources" => {
            for section in ["events", "assignments", "cards", "news", "quotes"] {
                lines.push(format!("{section} · {}", rows(&data[section]).len()));
                for item in rows(&data[section]) {
                    if section == "quotes" {
                        lines.push(format!(
                            "{}  ·  {}",
                            text(&item["text"]),
                            text(&item["attribution"])
                        ));
                    } else if section == "news" {
                        lines.push(format!(
                            "{}  ·  {}",
                            text(&item["title"]),
                            text(&item["description"])
                        ));
                    } else {
                        let when = if section == "events" {
                            &item["start"]
                        } else {
                            &item["due"]
                        };
                        lines.push(format!("{}  ·  {}", time(when, zone), text(&item["title"])));
                    }
                }
            }
        }
        m if m.starts_with("daybook") => daybook(&mut lines, data, zone),
        _ => lines.push(data.to_string()),
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::render;
    use serde_json::json;

    #[test]
    fn daybook_does_not_lose_a_civil_time_in_the_spring_gap() {
        let data = json!({"zone":"America/Los_Angeles","entries":[{"date":"2026-03-08","minute":150,"at":null}]});
        assert!(render("daybook", &data).contains("2026-03-08 02:30 America/Los_Angeles"));
    }

    #[test]
    fn money_uses_decimal_text_even_above_the_float_integer_limit() {
        let value = "9007199254740993.01";
        let data = json!({"net_worth":[{"date":"2026-03-08","net":value}]});
        assert!(render("finance", &data).contains(value));
    }
}
