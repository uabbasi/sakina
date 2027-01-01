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
    person: Option<Box<familiar::Person>>,
}

#[derive(Default)]
pub(super) struct Selection {
    picked: Vec<Row>,
    links: Vec<(Row, String)>,
    page: usize,
    preview: Option<(Change, GraphPreview)>,
    saved: Option<String>,
    adding: bool,
    names: Vec<(familiar::Person, String)>,
    naming: Option<familiar::Person>,
    input: TextEdit,
}

fn enabled(s: &State) -> bool {
    !cfg!(target_os = "android")
        && !s.demo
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
            person: None,
            item: Starter::Event {
                title: event.title.clone(),
                when,
                source: source.clone(),
            },
        })
    }
}

fn frequent(person: familiar::Person, names: &[(familiar::Person, String)]) -> Row {
    let [apple_days, google_days, mail_days] = person.counts();
    let name = names
        .iter()
        .find(|(p, _)| p == &person)
        .map_or(&person.name, |(_, n)| n)
        .clone();
    Row {
        key: person.address.clone(),
        item: Starter::Frequent {
            name,
            apple_days,
            google_days,
            mail_days,
            correspondence: person.correspondence(),
        },
        person: Some(Box::new(person)),
    }
}

fn candidates(s: &State, fresh: bool) -> Vec<Row> {
    let mut rows = vec![];
    if !enabled(s) {
        return rows;
    }
    rows.extend(
        familiar::people(s)
            .into_iter()
            .map(|p| frequent(p, &s.knowledge.starter.names)),
    );
    if let Some(text) = if fresh {
        moment::fresh_focus(s)
    } else {
        moment::focus(s)
    } {
        rows.push(Row {
            key: s.day(),
            person: None,
            item: Starter::Intention { text },
        });
    }
    if s.enabled(Page::Sources) {
        #[cfg(not(target_os = "android"))]
        if s.data.rhythm.calendar {
            let day = s.day();
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            calendar(
                &mut rows,
                s,
                &s.apple.graph_events(&day),
                CalendarSource::Apple,
            );
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            calendar(
                &mut rows,
                s,
                s.google.graph_events(&day, s.zone),
                CalendarSource::Google,
            );
        }
        rows.extend(contacts::starters(s).map(|(key, item)| Row {
            key,
            item,
            person: None,
        }));
    }
    if day_note(s).is_some() {
        rows.retain(|r| matches!(r.item, Starter::Frequent { .. } | Starter::Contact { .. }));
    }
    rows
}

// A person match belongs to the reviewed files, even when another folder
// contains an identical path. Keep the user's labels, never their old consent.
pub(super) fn attached(s: &mut State) {
    let existing = day_note(s).is_some();
    let pick = &mut s.knowledge.starter;
    pick.preview = None;
    pick.links.clear();
    pick.saved = None;
    pick.page = 0;
    if existing {
        pick.picked.retain(|r| person_name(r).is_some());
    }
    pick.adding = existing && !pick.picked.is_empty();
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
                .any(|r| r.person.is_some() || r.item.validate().is_ok()))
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
        selection.links.retain(|(candidate, _)| candidate != row);
    } else if selection.picked.len() < MAX_STARTERS {
        selection.picked.push(row.clone());
    } else {
        return Err(format!("Choose up to {MAX_STARTERS} things to begin."));
    }
    Ok(())
}

fn person_name(row: &Row) -> Option<&str> {
    match &row.item {
        Starter::Contact { name, .. } | Starter::Frequent { name, .. } => Some(name),
        _ => None,
    }
}

fn confirm_link(s: &mut State, row: &Row, id: &str) -> Outcome {
    current(s)?;
    let Some(note) = person_name(row).and_then(|name| s.knowledge.graph.matching_person(name))
    else {
        return Err(CHANGED.into());
    };
    if note.id != id || !candidates(s, true).contains(row) {
        return Err(CHANGED.into());
    }
    if !s.knowledge.starter.picked.contains(row) {
        toggle(s, row)?;
    }
    let pick = &mut s.knowledge.starter;
    pick.preview = None;
    pick.links.retain(|(choice, _)| choice != row);
    pick.links.push((row.clone(), id.to_owned()));
    Ok(())
}

fn chosen(graph: &Graph, pick: &Selection, row: Row) -> Outcome<Starter> {
    let Some((_, id)) = pick.links.iter().find(|(r, _)| r == &row) else {
        return Ok(row.item);
    };
    if person_name(&row)
        .and_then(|name| graph.matching_person(name))
        .is_none_or(|n| &n.id != id)
    {
        return Err(CHANGED.into());
    }
    Ok(Starter::Existing { id: id.clone() })
}

fn selected(s: &State) -> Outcome<Change> {
    current(s)?;
    let folder = s
        .knowledge
        .folder
        .as_ref()
        .ok_or("Choose a folder for the Markdown files.")?;
    folder.verify()?;
    separate_from_workspace(s, &folder.path)?;
    let rows = candidates(s, true);
    let picked = &s.knowledge.starter.picked;
    if picked.iter().any(|r| {
        r.person
            .as_ref()
            .is_some_and(|p| p.correspondence().sent_mail > 0)
    }) {
        conversations::verify(s)?;
    }
    if picked.is_empty() || picked.iter().any(|c| !rows.contains(c)) {
        return Err(CHANGED.into());
    }
    // Calendar order and the day note should be stable regardless of tap order.
    let items = rows
        .into_iter()
        .filter(|r| picked.contains(r))
        .map(|r| chosen(&s.knowledge.graph, &s.knowledge.starter, r))
        .collect::<Outcome<Vec<_>>>()?;
    if items.len() != picked.len() {
        return Err(CHANGED.into());
    }
    Ok(if day_note(s).is_some() {
        Change::AddToDay {
            date: s.day(),
            items,
        }
    } else {
        Change::Start {
            date: s.day(),
            items,
        }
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
        attached(s);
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

pub(super) fn folder(s: &State, t: Theme) -> El {
    if let Some(folder) = &s.knowledge.folder {
        return t
            .card()
            .child(t.small("Your Markdown folder"))
            .child(t.body(folder.path.display().to_string()).wrap_anywhere())
            .child(
                t.button("start-change-folder", "Choose a different folder", |s| {
                    s.assistant.leave();
                    let selection = std::mem::take(&mut s.knowledge.starter);
                    s.knowledge = Session::default();
                    s.knowledge.starter = selection;
                    Ok(())
                }),
            );
    }
    let contact = s.page == Page::Knowledge && s.knowledge.pane == Pane::Contacts;
    t.card()
        .child(t.heading("Where should the files go?"))
        .child(t.body("Choose a folder outside your notebook for the Markdown copies. You can open them in Obsidian."))
        .child(t.small("Sakina reads this folder and its subfolders for this session. Anyone with access can read the files. A synced folder may send copies to the cloud."))
        .child(t.action("start-folder","Choose a folder",move |_,tx|{
            tx.open_folder(FileDialogOptions::default(),move |s:&mut State,result,_|{
                if contact {
                    if s.page != Page::Knowledge || s.knowledge.pane != Pane::Contacts {return}
                } else if current(s).is_err() {return}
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
        Starter::Frequent { name, .. } => (name.clone(), "Recent activity"),
        Starter::Existing { .. } => ("Linked person".into(), "Your Markdown folder"),
        Starter::Contact { name, source } => (name.clone(), source.label()),
        Starter::Intention { text } => (text.clone(), "Your focus"),
    }
}

fn repeated_names(rows: &[Row]) -> Vec<&str> {
    let mut seen = std::collections::BTreeSet::new();
    rows.iter()
        .filter_map(person_name)
        .filter(|name| !seen.insert(Graph::name_key(name)))
        .collect()
}

fn shortlist(graph: &Graph, rows: &[Row]) -> Vec<Row> {
    let mut counts = std::collections::BTreeMap::new();
    for row in rows.iter().filter(|r| r.person.is_some()) {
        if let Some(name) = person_name(row) {
            *counts.entry(Graph::name_key(name)).or_insert(0) += 1;
        }
    }
    rows.iter()
        .filter(|r| {
            r.person.is_some()
                && r.item.validate().is_ok()
                && person_name(r).is_some_and(|name| {
                    counts.get(&Graph::name_key(name)) == Some(&1) && !graph.name_taken(name)
                })
        })
        .take(3)
        .cloned()
        .collect()
}

fn rename(pick: &mut Selection, target: &familiar::Person, name: String) -> Outcome {
    let change = (target.clone(), name);
    let renamed = frequent(target.clone(), std::slice::from_ref(&change));
    renamed.item.validate()?;
    if let Some(row) = pick
        .picked
        .iter_mut()
        .find(|r| r.person.as_deref() == Some(target))
    {
        *row = renamed;
    }
    pick.links
        .retain(|(r, _)| r.person.as_deref() != Some(target));
    pick.names.retain(|(p, _)| p != target);
    pick.names.push(change);
    pick.preview = None;
    Ok(())
}

fn name_card(s: &State, person: &familiar::Person, t: Theme) -> El {
    let target = person.clone();
    t.card()
        .child(t.heading("What do you call this person?"))
        .child(t.small(&person.address).wrap_anywhere())
        .child(
            t.field(
                &s.knowledge.starter.input,
                "start-name-input",
                "Name for the note",
            )
            .on_edit(|s: &mut State| &mut s.knowledge.starter.input),
        )
        .child(t.button("start-name-done", "Use this name", move |s| {
            current(s)?;
            if !familiar::people(s).contains(&target) {
                return Err(CHANGED.into());
            }
            let pick = &mut s.knowledge.starter;
            if pick.naming.as_ref() != Some(&target) {
                return Err(CHANGED.into());
            }
            rename(pick, &target, pick.input.text.trim().to_owned())?;
            pick.naming = None;
            pick.input = TextEdit::default();
            Ok(())
        }))
        .child(t.button("start-name-cancel", "Cancel", |s| {
            s.knowledge.starter.naming = None;
            s.knowledge.starter.input = TextEdit::default();
            Ok(())
        }))
}

pub(in crate::ui) fn page(s: &State, t: Theme) -> El {
    let mut body = col().w_full().gap(12.);
    if !enabled(s) {
        return body.child(t.body("Close the example graph to use your own notes."));
    }
    if let Some(note) = day_note(s)
        && !s.knowledge.starter.adding
        && s.knowledge.starter.picked.is_empty()
    {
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
            card = card.child(t.small("Open the saved day to follow links to the other files."));
        } else {
            card=card.child(t.small("A note for this date already exists. You can open it or choose a different folder."));
        }
        body = body.child(card.child(t.button("start-read", "Explore my day", read_day)));
        if !candidates(s, false).is_empty() {
            body = body.child(t.button("start-more", "Add people to this day", |s| {
                s.knowledge.starter.adding = true;
                s.knowledge.starter.saved = None;
                Ok(())
            }));
        }
        return if created {
            body
        } else {
            body.child(folder(s, t))
        };
    }
    let rows = candidates(s, false);
    let pick = &s.knowledge.starter;
    if pick.picked.iter().any(|r| !rows.contains(r))
        || pick
            .naming
            .as_ref()
            .is_some_and(|person| !rows.iter().any(|r| r.person.as_deref() == Some(person)))
    {
        return body
            .child(t.body("This selection no longer matches your day or folder. If today's note already exists you can add people to it."))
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
                t.small(format!("Markdown changes in {path}"))
                    .wrap_anywhere(),
            )
            .child(t.card().child(t.body(&plan.summary).wrap_anywhere()))
            .child(t.button("start-save", "Save Markdown files", move |s| {
                failed(s, |s| save(s, &digest))
            }))
            .child(t.button("start-edit", "Change my choices", |s| {
                s.knowledge.starter.preview = None;
                Ok(())
            }));
    }
    if let Some(person) = &pick.naming {
        return name_card(s, person, t);
    }
    let count = rows.iter().filter(|r| r.person.is_some()).count();
    body = body.child(t.heading(if count > 0 {
        "People in your last 30 days"
    } else {
        "A page for today"
    }));
    if day_note(s).is_some() {
        body = body.child(t.small("Today’s note already exists. You can add people here. Your other entries stay as written."));
    }
    if count > 0 {
        let subject = if count == 1 {
            "contact appeared"
        } else {
            "contacts appeared"
        };
        body = body.child(t.body(format!(
            "{count} {subject} on at least two different days. Each new person’s note gets a name, sources and day counts."
        )));
    } else {
        body=body.child(t.body("I’ll connect your choices in a note for today. You decide what each person means to you."));
    }
    body = body.child(t.small(format!(
        "{} selected  ·  Choose up to {MAX_STARTERS}. Nothing goes to an AI.",
        pick.picked.len()
    )));
    if pick.picked.is_empty() {
        let choices = shortlist(&s.knowledge.graph, &rows);
        if choices.len() >= 2 {
            body = body
                .child(t.small("Suggested group").wrap_anywhere())
                .child(
                    t.body(
                        choices
                            .iter()
                            .filter_map(|r| {
                                if let Starter::Frequent { name, .. } = &r.item {
                                    Some(name.as_str())
                                } else {
                                    None
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(", "),
                    )
                    .wrap_anywhere(),
                )
                .child(t.button(
                    "start-top",
                    format!("Include these {} people", choices.len()),
                    move |s| {
                        current(s)?;
                        if choices != shortlist(&s.knowledge.graph, &candidates(s, true)) {
                            return Err(CHANGED.into());
                        }
                        s.knowledge.starter.picked = choices.clone();
                        Ok(())
                    },
                ));
        }
    }
    if rows.is_empty() {
        return body.child(t.body("No current previews. Go back to connect a calendar, preview contacts or write one thing for today."));
    }
    if !pick.picked.is_empty() {
        let collisions = pick
            .picked
            .iter()
            .filter(|row| !pick.links.iter().any(|(r, _)| r == *row))
            .filter_map(person_name)
            .filter(|name| s.knowledge.graph.name_taken(name))
            .collect::<Vec<_>>();
        let repeated = repeated_names(&pick.picked);
        if !repeated.is_empty() {
            body = body.child(
                t.small(format!(
                    "You selected {} more than once. Remove a duplicate or choose a different name for one person.",
                    repeated.join(", ")
                ))
                .wrap_anywhere(),
            );
        } else if !collisions.is_empty() {
            body = body.child(
                t.small(format!(
                    "Review these names below before saving · {}",
                    collisions.join(", ")
                ))
                .wrap_anywhere(),
            );
        } else if s.knowledge.folder.is_some() {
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
        let mut line = t.card().key(format!("starter-{i}"));
        if let Some(person) = row.person.as_deref() {
            if !name.is_empty() {
                line = line.child(t.heading(name).wrap_anywhere());
            }
            let target = person.clone();
            line = line
                .child(t.small(&person.address).wrap_anywhere())
                .child(person.strip(t))
                .child(t.body(person.evidence()))
                .child(
                    t.button(format!("start-name-{i}"), "Choose a name", move |s| {
                        current(s)?;
                        if !familiar::people(s).contains(&target) {
                            return Err(CHANGED.into());
                        }
                        let selection = &mut s.knowledge.starter;
                        selection.input = TextEdit::default();
                        selection.naming = Some(target.clone());
                        Ok(())
                    }),
                );
        } else {
            line = line
                .child(t.small(source))
                .child(t.body(name).wrap_anywhere());
        }
        if let Err(e) = row.item.validate() {
            line = line.child(t.small(if row.person.is_some() {
                "Choose a name before including this person."
            } else {
                &e
            }));
        } else {
            let selected = pick.picked.contains(&row);
            if let Some(name) = person_name(&row)
                && s.knowledge.graph.name_taken(name)
            {
                let linked = pick.links.iter().any(|(r, _)| r == &row);
                if let Some(note) = s.knowledge.graph.matching_person(name) {
                    let already = day_note(s).is_some_and(|day| {
                        s.knowledge
                            .graph
                            .mentions
                            .iter()
                            .any(|m| m.from == day.id && m.to == note.id)
                    });
                    if already {
                        line = line.child(t.small("This name already has a link on today’s page."));
                    } else if linked {
                        line = line
                            .child(t.small("You chose the existing note. It will stay unchanged."));
                    } else {
                        let id = note.id.clone();
                        let candidate = row.clone();
                        line=line.child(t.small(format!("Is this the same person as {}? Linking keeps the existing note unchanged.",note.path)).wrap_anywhere())
                            .child(t.button(format!("start-link-{i}"),"Yes, link to this note",move|s|confirm_link(s,&candidate,&id)));
                    }
                } else {
                    line=line.child(t.small("This name is taken or ambiguous. Use a different name to make a separate note."));
                }
                if !selected {
                    body = body.child(line);
                    continue;
                }
            }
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

pub(in crate::ui) fn sample_person(s: &mut State) -> Outcome {
    sample_entity(s, "Nadia Rahman")
}

pub(in crate::ui) fn sample_entity(s: &mut State, name: &str) -> Outcome {
    sample_day(s)?;
    s.knowledge.follow(name)
}

// Prepare only fictional data while the reader explores the first two steps.
pub(in crate::ui) fn prepare_tour(s: &mut State) {
    if !s.demo || !s.enabled(Page::Knowledge) {
        return;
    }
    let change = sample_change(s);
    let look = s.onboarding.look();
    s.knowledge.tour = std::thread::Builder::new()
        .spawn(move || {
            let (temp, graph) = super::new_sample()?;
            let graph = seed(&temp, &graph, change, look)?;
            Ok((temp, graph))
        })
        .ok();
}

fn sample_change(s: &State) -> Change {
    let mut items = familiar::example_people(s)
        .into_iter()
        .map(|p| frequent(p, &[]).item)
        .collect::<Vec<_>>();
    let mut events = vec![];
    calendar(&mut events, s, &s.data.events, CalendarSource::Apple);
    items.extend(events.into_iter().map(|row| row.item));
    Change::Start {
        date: s.day(),
        items,
    }
}

fn seed(folder: &TempDir, graph: &Graph, change: Change, look: Look) -> Outcome<Graph> {
    graph.apply(&change, &graph.preview(&change)?.digest)?;
    let story = sample::story(look);
    sample::graph_files(folder, &story)?;
    let graph = Graph::open(folder.path())?;
    let tip = look::sample_tip(look);
    let id = graph.lookup("Nadia Rahman")?.id.clone();
    let body = format!(
        "{}\n\n{tip}\n\nSee [[{}]] with [[Mira Chen]].",
        graph.editable_body(&id)?,
        story.project
    );
    let edit = Change::EditNote { id, body };
    let graph = graph.apply(&edit, &graph.preview(&edit)?.digest)?;
    Ok(graph)
}

pub(in crate::ui) fn sample_day(s: &mut State) -> Outcome {
    if !s.demo
        || !s.enabled(Page::Knowledge)
        || s.knowledge
            .folder
            .as_ref()
            .is_some_and(|f| f.example.is_none())
    {
        return Err("Open the sample day first.".into());
    }
    if s.knowledge.folder.is_none() {
        super::example(s)?;
    }
    if day_note(s).is_none() {
        let folder = s
            .knowledge
            .folder
            .as_ref()
            .and_then(|f| f.example.as_ref())
            .ok_or(CHANGED)?;
        let graph = seed(
            folder,
            &s.knowledge.graph,
            sample_change(s),
            s.onboarding.look(),
        )?;
        s.knowledge.replace(graph);
    }
    let id = day_note(s).ok_or(CHANGED)?.id.clone();
    s.onboarding.tour_step = 3;
    s.navigate(Page::Knowledge);
    s.knowledge.select(&id)?;
    s.knowledge.show(Pane::Note);
    Ok(())
}

#[cfg(test)]
mod tests;
