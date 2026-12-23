//! A one-time index of already-authorized previews. The worker that obtained
//! each row owns its lifetime. Only explicitly selected plain text is saved.
use super::*;
use crate::study::Event as Milestone;
use sakina_graph::{CalendarSource, MAX_STARTERS, Starter};
use sakina_modules::features::Features;

const CHANGED: &str = "Your day, permissions or selection changed. Review your choices again.";

#[derive(Clone, PartialEq)]
struct Row {
    // Only for detecting changed cards and stale provider previews in memory.
    key: String,
    item: Starter,
}

#[derive(Default)]
pub(super) struct Selection {
    picked: Vec<Row>,
    page: usize,
    preview: Option<(Change, GraphPreview)>,
    saved: Option<String>,
}

fn enabled(s: &State) -> bool {
    !s.demo
        && !s.scripted
        && !s.blocked
        && s.enabled(Page::Knowledge)
        && !s
            .knowledge
            .folder
            .as_ref()
            .is_some_and(|f| f.example.is_some())
}

fn calendar(
    rows: &mut Vec<Row>,
    s: &State,
    events: &[sakina_planner::Event],
    source: CalendarSource,
) {
    let day = s.day();
    for event in events
        .iter()
        .filter(|e| e.all_day || s.display(e.start, "%F") == day)
        .take(50)
    {
        let when = if event.all_day {
            "All day".to_owned()
        } else {
            s.time(event.start)
        };
        rows.push(Row {
            key: format!("{}:{}", event.id, event.start),
            item: Starter::Event {
                title: event.title.clone(),
                when,
                source: source.clone(),
            },
        })
    }
}

fn candidates(s: &State, fresh: bool) -> Vec<Row> {
    let mut rows = vec![];
    if !enabled(s) {
        return rows;
    }
    if let Some(text) = if fresh {
        moment::fresh_focus(s)
    } else {
        moment::focus(s)
    } {
        rows.push(Row {
            key: s.day(),
            item: Starter::Intention { text },
        });
    }
    if s.enabled(Page::Sources) {
        if s.data.rhythm.calendar {
            let day = s.day();
            #[cfg(target_os = "macos")]
            calendar(
                &mut rows,
                s,
                &s.apple.graph_events(&day),
                CalendarSource::Apple,
            );
            calendar(
                &mut rows,
                s,
                s.google.graph_events(&day, s.zone),
                CalendarSource::Google,
            );
        }
        rows.extend(contacts::starters(s).map(|(key, item)| Row { key, item }));
    }
    rows
}

fn day_note(s: &State) -> Option<&Note> {
    let path = format!("Days/{}.md", s.day());
    s.knowledge.graph.current_notes().find(|n| n.path == path)
}

pub(in crate::ui) fn available(s: &State) -> bool {
    enabled(s)
        && (day_note(s).is_some()
            || candidates(s, false)
                .iter()
                .any(|r| r.item.validate().is_ok()))
}

fn current(s: &State) -> Outcome {
    if !enabled(s)
        || !onboarding::building(s)
        || s.storage.read("workspace.json").ok().as_ref() != Some(&s.raw)
        || !Features::load(s.storage.as_ref()).is_ok_and(|features| {
            s.features
                .as_ref()
                .is_ok_and(|f| f.revision() == features.revision())
        })
        || s.display(chrono::Utc::now().timestamp_millis(), "%F") != s.day()
        || iana_time_zone::get_timezone()
            .ok()
            .and_then(|z| z.parse::<chrono_tz::Tz>().ok())
            .is_some_and(|zone| zone != s.zone)
    {
        return Err(CHANGED.into());
    }
    Ok(())
}

fn toggle(s: &mut State, row: &Row) -> Outcome {
    current(s)?;
    if !candidates(s, false).contains(row) {
        return Err(CHANGED.into());
    }
    row.item.validate()?;
    let selection = &mut s.knowledge.starter;
    selection.preview = None;
    if let Some(i) = selection.picked.iter().position(|r| r == row) {
        selection.picked.remove(i);
    } else if selection.picked.len() < MAX_STARTERS {
        selection.picked.push(row.clone());
    } else {
        return Err(format!("Choose up to {MAX_STARTERS} things to begin."));
    }
    Ok(())
}

fn selected(s: &State) -> Outcome<Change> {
    current(s)?;
    let folder = s
        .knowledge
        .folder
        .as_ref()
        .ok_or("Choose a folder for your graph.")?;
    folder.verify()?;
    separate_from_workspace(s, &folder.path)?;
    let rows = candidates(s, true);
    let picked = &s.knowledge.starter.picked;
    if picked.is_empty() || picked.iter().any(|c| !rows.contains(c)) {
        return Err(CHANGED.into());
    }
    // Calendar order and the day note should be stable regardless of tap order.
    let items = rows
        .into_iter()
        .filter(|r| picked.contains(r))
        .map(|r| r.item)
        .collect::<Vec<_>>();
    if items.len() != picked.len() {
        return Err(CHANGED.into());
    }
    Ok(Change::Start {
        date: s.day(),
        items,
    })
}

fn preview(s: &mut State) -> Outcome {
    let change = selected(s)?;
    let plan = s.knowledge.graph.preview(&change)?;
    s.knowledge.starter.preview = Some((change, plan));
    s.measure(Milestone::GraphPreview);
    Ok(())
}

fn save(s: &mut State, digest: &str) -> Outcome {
    let (change, plan) = s.knowledge.starter.preview.take().ok_or(CHANGED)?;
    let live = selected(s)?;
    if plan.digest != digest || s.knowledge.graph.preview(&live)?.digest != digest {
        return Err(CHANGED.into());
    }
    let graph = s.knowledge.graph.apply(&change, digest).inspect_err(|_| {
        // An external editor may have changed a file since the preview.
        super::refresh(s);
    })?;
    s.knowledge.replace(graph);
    s.knowledge.starter = Selection {
        saved: day_note(s).map(|n| n.id.clone()),
        ..Default::default()
    };
    s.measure(Milestone::GraphSaved);
    Ok(())
}

fn read_day(s: &mut State) -> Outcome {
    current(s)?;
    let id = day_note(s).ok_or(CHANGED)?.id.clone();
    let just_saved = s.knowledge.starter.saved.as_ref() == Some(&id);
    onboarding::finish(s, Page::Knowledge)?;
    s.knowledge.select(&id)?;
    s.knowledge.show(Pane::Note);
    if just_saved {
        s.measure(Milestone::GraphOpened);
    }
    Ok(())
}

fn reset(s: &mut State) -> Outcome {
    s.knowledge.starter = Selection::default();
    Ok(())
}

fn failed(s: &mut State, operation: impl FnOnce(&mut State) -> Outcome) -> Outcome {
    let result = operation(s);
    if result.is_err() {
        s.measure(Milestone::Retry)
    }
    result
}

fn folder(s: &State, t: Theme) -> El {
    if let Some(folder) = &s.knowledge.folder {
        return t
            .card()
            .child(t.small("Your Markdown folder"))
            .child(t.body(folder.path.display().to_string()).wrap_anywhere())
            .child(
                t.button("start-change-folder", "Choose a different folder", |s| {
                    s.assistant.leave();
                    let picked = std::mem::take(&mut s.knowledge.starter.picked);
                    s.knowledge = Session::default();
                    s.knowledge.starter.picked = picked;
                    Ok(())
                }),
            );
    }
    t.card()
        .child(t.heading("Where should your graph live?"))
        .child(t.body("Choose an empty folder or your existing graph, separate from Notes. You can open the Markdown files in Obsidian and take them with you."))
        .child(t.small("Sakina reads this folder and its subfolders for this session. Anyone with access can read the files. A synced folder may send copies to the cloud."))
        .child(t.action("start-folder","Choose a folder",|_,tx|{
            tx.open_folder(FileDialogOptions::default(),|s:&mut State,result,_|{
                if current(s).is_err() {return}
                match result {
                    Ok(Some(path))=> if let Err(e)=failed(s,|s|open(s,path)){s.notice=e},
                    Err(e)=>s.notice=message(e),
                    _=>{}
                }
            });
            Ok(())
        }))
}

fn description(item: &Starter) -> (String, &'static str) {
    match item {
        Starter::Event {
            title,
            when,
            source,
        } => (format!("{when}  ·  {title}"), source.label()),
        Starter::Contact { name, source } => (name.clone(), source.label()),
        Starter::Intention { text } => (text.clone(), "Your focus"),
    }
}

pub(in crate::ui) fn page(s: &State, t: Theme) -> El {
    let mut body = col().w_full().gap(12.);
    if !enabled(s) {
        return body.child(t.body("Close the example graph to use your own notes."));
    }
    if let Some(note) = day_note(s) {
        let created = s.knowledge.starter.saved.as_ref() == Some(&note.id);
        let mut card = t
            .card()
            .child(t.small(s.display(s.now, "%A, %B %-d")))
            .child(t.heading(if created {
                "Your day is connected"
            } else {
                "Today’s note"
            }));
        if created {
            if let Some((_, body)) = note.body.split_once("## What matters today")
                && let Some(line) = body.trim_start().lines().next()
            {
                card = card.child(t.body(line.trim_start_matches("- ")).wrap_anywhere());
            }
            let graph = &s.knowledge.graph;
            for link in graph.mentions.iter().filter(|link| link.from == note.id) {
                if let Ok(target) = graph.lookup(&link.to)
                    && !target.owner
                {
                    card = card.child(t.body(&target.name).wrap_anywhere());
                }
            }
            card=card.child(t.small("Open the day in your Personal Knowledge Graph to follow the links back to their sources."));
        } else {
            card=card.child(t.small("A note for this date already exists. You can open it or choose a different folder."));
        }
        body = body.child(card.child(t.button("start-read", "Explore my day", read_day)));
        return if created {
            body
        } else {
            body.child(folder(s, t))
        };
    }
    let rows = candidates(s, false);
    let pick = &s.knowledge.starter;
    if pick.picked.iter().any(|r| !rows.contains(r)) {
        return body
            .child(t.body(CHANGED))
            .child(t.button("start-reset", "Review again", reset));
    }
    if let Some((_, plan)) = &pick.preview {
        let digest = plan.digest.clone();
        let path = s
            .knowledge
            .folder
            .as_ref()
            .map(|f| f.path.display().to_string())
            .unwrap_or_default();
        return body
            .child(t.heading("Here’s what I’ll remember"))
            .child(
                t.small(format!("New Markdown files in {path}"))
                    .wrap_anywhere(),
            )
            .child(t.card().child(t.body(&plan.summary).wrap_anywhere()))
            .child(
                t.button("start-save", "Save my Personal Knowledge Graph", move |s| {
                    failed(s, |s| save(s, &digest))
                }),
            )
            .child(t.button("start-edit", "Change my choices", |s| {
                s.knowledge.starter.preview = None;
                Ok(())
            }));
    }
    body=body.child(t.heading("What should I remember about today?"))
        .child(t.body("I’ll connect your choices in a note for today. Contact names stay separate. You decide what each person means to you."))
        .child(t.small(format!("{} selected  ·  Choose up to {MAX_STARTERS}. Nothing goes to an AI.",pick.picked.len())));
    if rows.is_empty() {
        return body.child(t.body("No current previews. Go back to connect a calendar, preview contacts or write one thing for today."));
    }
    if !pick.picked.is_empty() {
        if s.knowledge.folder.is_some() {
            body =
                body.child(t.button("start-preview", "Preview my notes", |s| failed(s, preview)));
        }
        body = body.child(folder(s, t));
    }
    const PAGE: usize = 5;
    let page = pick.page.min((rows.len() - 1) / PAGE);
    let from = page * PAGE;
    if rows.len() > PAGE {
        body = body.child(t.small(format!(
            "Showing {}–{} of {} previews",
            from + 1,
            (from + PAGE).min(rows.len()),
            rows.len()
        )));
        let mut nav = row().gap(8.);
        if page > 0 {
            nav = nav.child(t.button("start-previous", "Previous", move |s| {
                s.knowledge.starter.page = page - 1;
                Ok(())
            }));
        }
        if from + PAGE < rows.len() {
            nav = nav.child(t.button("start-next", "Next", move |s| {
                s.knowledge.starter.page = page + 1;
                Ok(())
            }));
        }
        body = body.child(nav);
    }
    for (i, row) in rows.into_iter().enumerate().skip(from).take(PAGE) {
        let (name, source) = description(&row.item);
        let mut line = t
            .card()
            .key(format!("starter-{i}"))
            .child(t.small(source))
            .child(t.body(name).wrap_anywhere());
        if let Err(e) = row.item.validate() {
            line = line.child(t.small(e));
        } else {
            let selected = pick.picked.contains(&row);
            line = line.child(t.button(
                format!("start-pick-{i}"),
                if selected {
                    "✓ Selected · Remove"
                } else {
                    "Include"
                },
                move |s| toggle(s, &row),
            ));
        }
        body = body.child(line);
    }
    body
}

#[cfg(test)]
mod tests;
