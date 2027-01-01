//! Only a connected adapter with a create handler can receive a new item.
//! Stable IDs are scoped by kind. Display names never route a write.
use super::*;
use sakina_model::Kind::{self, CalendarEvent, Note, Person, Task};

type Create = fn(&mut State) -> Outcome;
pub(super) struct Source {
    kind: Kind,
    id: &'static str,
    label: &'static str,
    create: Option<Create>,
}

impl Source {
    pub(super) fn writer(
        kind: Kind,
        id: &'static str,
        label: &'static str,
        create: Create,
    ) -> Self {
        Self {
            kind,
            id,
            label,
            create: Some(create),
        }
    }
    pub(super) fn reader(kind: Kind, label: &'static str) -> Self {
        Self {
            kind,
            id: "",
            label,
            create: None,
        }
    }
}

fn catalog(s: &State) -> Vec<Source> {
    let mut list = vec![
        Source::writer(
            Note,
            "sakina",
            if s.data.vault.is_some() {
                "Markdown folder"
            } else {
                "Sakina"
            },
            notes::create_local,
        ),
        Source::writer(Task, "sakina", "Sakina", |s| s.edit_task(None)),
        Source::writer(CalendarEvent, "sakina", "Sakina", calendar::create_local),
    ];
    if s.demo {
        return list;
    }
    #[cfg(target_os = "macos")]
    apple::mac::destinations(s, &mut list);
    if s.enabled(Page::Sources) {
        sources::destinations(s, &mut list);
        #[cfg(target_os = "ios")]
        {
            if s.apple.connected() {
                list.push(Source::reader(CalendarEvent, "Apple Calendar"));
            }
            if s.apple.selected_reminders().next().is_some() {
                list.push(Source::reader(Task, "Apple Reminders"));
            }
        }
        #[cfg(target_os = "android")]
        if s.android_calendar.connected() {
            list.push(Source::reader(CalendarEvent, "Android Calendar"));
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if !s.google.contacts().is_empty() {
            list.push(Source::reader(Person, "Google Contacts"));
        }
    }
    #[cfg(target_os = "android")]
    if !s.android_folder.notes().is_empty() {
        list.push(Source::reader(Note, "Android folder"));
    }
    list
}

pub(super) fn primary(s: &State, kind: Kind) -> Option<&str> {
    if s.demo {
        return None;
    }
    s.data.primary.get(&kind).map(String::as_str)
}

fn target(s: &State, kind: Kind) -> &str {
    if kind == Note {
        // A recovered Markdown draft always belongs in its original folder.
        s.notebook.new_target.as_deref()
    } else {
        primary(s, kind)
    }
    .unwrap_or("sakina")
}

fn writer<'a>(list: &'a [Source], kind: Kind, id: &str) -> Option<&'a Source> {
    let mut matches = list
        .iter()
        .filter(|v| v.kind == kind && v.id == id && v.create.is_some());
    let item = matches.next()?;
    matches.next().is_none().then_some(item)
}

pub(super) fn save(s: &mut State, kind: Kind) -> Outcome {
    let list = catalog(s);
    let create = writer(&list, kind, target(s, kind))
        .and_then(|v| v.create)
        .ok_or(
            "Your default is unavailable. Reconnect the source before saving. Nothing was saved.",
        )?;
    create(s)
}

pub(super) fn hint(s: &State, kind: Kind) -> Option<String> {
    let id = target(s, kind);
    if kind == Note && id == "sakina" && s.inbox_route().is_some() && !s.demo {
        return Some(if s.input.text.trim().is_empty() {
            format!(
                "Saves to {}/. Add a title to save at the vault root.",
                s.inbox_dir()
            )
        } else {
            "Saves at the vault root.".into()
        });
    }
    let list = catalog(s);
    let Some(source) = writer(&list, kind, id) else {
        return Some("Save destination unavailable".into());
    };
    if id == "sakina" && !list.iter().any(|v| v.kind == kind && v.id != "sakina") {
        return None;
    }
    Some(format!("Saves to {}", source.label))
}

fn choose(s: &mut State, kind: Kind, id: &str) -> Outcome {
    if has_draft(s)
        || s.library.saved.pending
        || (s.panel.from == Some(Page::Tasks) && !s.input.text.is_empty())
    {
        return Err("Finish the current draft before changing destinations.".into());
    }
    if writer(&catalog(s), kind, id).is_none() {
        return Err("That source is no longer available.".into());
    }
    s.update(|d, _| {
        if id == "sakina" {
            d.primary.remove(&kind);
        } else {
            d.primary.insert(kind, id.into());
        }
        Ok(())
    })
}

pub(super) fn settings(s: &State, t: Theme) -> Option<El> {
    let list = catalog(s);
    let mut card=t.card().child(t.heading("Where new items go"))
        .child(t.small("Choose a default on this device. Sakina uses your Markdown folder. Edits stay with the original source."));
    let mut shown = false;
    for (kind, key, title) in [
        (Note, "notes", "Notes"),
        (Task, "tasks", "Tasks"),
        (CalendarEvent, "events", "Events"),
        (Person, "contacts", "Contacts"),
    ] {
        if (kind == Note && !s.enabled(Page::Notes)) || (kind == Task && !s.enabled(Page::Tasks)) {
            continue;
        }
        let selected = primary(s, kind).unwrap_or("sakina");
        let entries: Vec<_> = list.iter().filter(|v| v.kind == kind).collect();
        if selected == "sakina" && entries.iter().all(|v| v.id == "sakina") {
            continue;
        }
        shown = true;
        let mut line = row()
            .w_full()
            .flex_wrap()
            .center_y()
            .gap(6.)
            .child(t.body(title).min_w(76.).grow(1.));
        for source in entries.iter().filter(|v| v.create.is_some()) {
            let id = source.id;
            let active = selected == id;
            let label = if active {
                format!("✓  {}", source.label)
            } else {
                source.label.into()
            };
            line = line.child(
                t.button(format!("primary-{key}-{id}"), label, move |s| {
                    if active { Ok(()) } else { choose(s, kind, id) }
                })
                .fill(if active { t.tint } else { t.card })
                .px(9.),
            );
        }
        card = card.child(line);
        if selected != "sakina" && writer(&list, kind, selected).is_none() {
            card = card.child(
                t.small("Default unavailable. Reconnect the source or choose another default."),
            );
        }
        let readers: Vec<_> = entries
            .iter()
            .filter(|v| v.create.is_none())
            .map(|v| v.label)
            .collect();
        if !readers.is_empty() {
            card = card.child(
                t.small(format!("Included for viewing · {}", readers.join(" · ")))
                    .wrap_anywhere(),
            );
        }
    }
    shown.then_some(card)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unique_writers_of_the_requested_kind_are_eligible() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let mut list = catalog(&s);
        list.push(Source::reader(Task, "Team"));
        list.push(Source::writer(Note, "team", "Team", |_| Ok(())));
        assert!(writer(&list, Task, "team").is_none());
        assert!(writer(&list, Task, "").is_none());
        list.push(Source::writer(Task, "team", "Team", |s| {
            s.notice = "Team task".into();
            Ok(())
        }));
        let handler = writer(&list, Task, "team").unwrap().create.unwrap();
        handler(&mut s).unwrap();
        assert_eq!(s.notice, "Team task");
        list.push(Source::writer(Task, "team", "Other", |_| Ok(())));
        assert!(writer(&list, Task, "team").is_none());
        assert!(writer(&list, Note, "team").is_some());
    }
}
