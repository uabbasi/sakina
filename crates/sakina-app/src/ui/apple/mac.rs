use super::*;
use sakina_apple::vault::{Catalog, Item, Request};
use sakina_planner::Note;
use std::sync::mpsc;
use std::time::Instant;

const KEY: &str = "apple-access.json";

#[derive(Debug, Default, Clone, Copy, serde::Deserialize, serde::Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Access {
    pub reminders: bool,
    pub notes: bool,
    #[serde(default)]
    pub catalog: bool,
    #[serde(default)]
    pub directory: bool,
}

#[derive(Default)]
pub(super) struct Link {
    pub started: bool,
    pub saved: Access,
    pending: Access,
    prompt: bool,
    attempted: bool,
    worker: Option<mpsc::Receiver<Outcome<NoteRead>>>,
    first: bool,
    receipt: Option<(Page, bool)>,
    entries: Vec<(Item, Note)>,
    note_count: Option<usize>,
    revision: Option<u64>,
    fetch: Option<Request>,
    contacts: Option<Request>,
    retry_contacts: Option<Instant>,
    retries: usize,
    contacts_error: Option<&'static str>,
    change: Option<(Request, Item)>,
    draft: Option<(Item, TextEdit, bool)>,
    return_from_notes: bool,
    last_check: Option<Instant>,
    calendar_revision: Option<u64>,
    saving: Option<String>,
    error: Option<String>,
}

fn read_library(prompt: bool) -> Outcome<NoteRead> {
    let read = sakina_apple::library_notes(prompt)?;
    let warning = (read.skipped + read.limited > 0).then(|| format!(
        "Skipped {} notes. {} have incomplete attachment or sharing details. Let Notes finish syncing, then retry (code {}).",
        read.skipped, read.limited, read.code
    ));
    if read.rows.is_empty()
        && let Some(error) = warning
    {
        return Err(error);
    }
    Ok((
        read.rows.into_iter().map(super::rich::read).collect(),
        warning,
    ))
}

mod browser;
pub(crate) use browser::browser_notes;

type NoteRead = (Vec<(Item, String)>, Option<String>);
impl Session {
    pub(crate) fn visible(&self) -> impl Iterator<Item = &Note> {
        self.link.entries.iter().map(|(_, note)| note)
    }
    pub(in crate::ui) fn item(&self, i: usize) -> Option<&Item> {
        self.link.entries.get(i).map(|(item, _)| item)
    }
}
pub(crate) fn invalidate(s: &mut State) {
    s.knowledge.clear_vault_history();
    s.note_index.take();
    notes::sources_changed(s);
}
fn replace(
    s: &mut State,
    keep: impl Fn(&Item) -> bool,
    rows: impl Iterator<Item = (Item, String)>,
) {
    let rows: Vec<_> = rows.collect();
    let mut old = s.apple.link.entries.iter().filter(|(v, _)| !keep(v));
    if rows
        .iter()
        .all(|(v, text)| old.next().is_some_and(|(o, n)| o == v && n.body == *text))
        && old.next().is_none()
    {
        return;
    }
    let selected = s
        .selected
        .and_then(|i| i.checked_sub(s.notes.len()))
        .and_then(|i| s.apple.item(i))
        .map(|v| (v.kind.clone(), v.id.clone(), v.start));
    s.apple.link.entries.retain(|(item, _)| keep(item));
    let mut suffix = std::collections::HashMap::new();
    let mut taken: std::collections::HashSet<_> =
        s.visible_notes().map(|n| n.path.to_lowercase()).collect();
    let mut seen = std::collections::HashSet::new();
    for (item, body) in rows {
        let occurrence = if item.kind == "Calendar" {
            item.start
        } else {
            None
        };
        if !seen.insert((item.kind.clone(), item.id.clone(), occurrence)) {
            continue;
        }
        let leaf = item
            .title
            .replace(['/', '\\', '\n', '\r'], " ")
            .trim()
            .to_owned();
        let leaf = if leaf.is_empty() { "Untitled" } else { &leaf };
        let base = format!("Apple {}/{}", item.kind, leaf);
        let mut path = format!("{base}.md");
        let count = suffix.entry(base.to_lowercase()).or_insert(1);
        while !taken.insert(path.to_lowercase()) {
            *count += 1;
            path = format!("{base} ({count}).md");
        }
        let modified = if item.kind == "Notes" {
            item.modified.unwrap_or_default()
        } else {
            0
        };
        s.apple.link.entries.push((
            item,
            Note {
                path,
                body,
                modified,
            },
        ));
    }
    invalidate(s);
    if let Some((kind, id, start)) = selected
        && let Some(pos) = s
            .apple
            .link
            .entries
            .iter()
            .position(|(v, _)| v.id == id && v.kind == kind && v.start == start)
    {
        s.selected = Some(s.notes.len() + pos);
    }
}
pub(super) fn disconnect_contacts(s: &mut State) -> Outcome {
    let link = &s.apple.link;
    if link
        .change
        .as_ref()
        .is_some_and(|(_, item)| item.kind == "Contacts")
        || link
            .draft
            .as_ref()
            .is_some_and(|(item, _, _)| item.kind == "Contacts")
    {
        return Err("Finish editing the contact before disconnecting.".into());
    }
    if link.saved.directory {
        remember(
            s,
            Access {
                directory: false,
                ..link.saved
            },
        )?;
    }
    let link = &mut s.apple.link;
    link.pending.directory = false;
    link.contacts = None;
    link.retry_contacts = None;
    link.retries = 0;
    link.contacts_error = None;
    link.revision = None;
    Ok(())
}

pub(super) fn forget(s: &mut State, service: Service) {
    let kind = match service {
        Service::Contacts => "Contacts",
        Service::Calendar => "Calendar",
        Service::Reminders => "Reminders",
    };
    if s.apple
        .link
        .draft
        .as_ref()
        .is_some_and(|(item, _, _)| item.kind == kind)
    {
        s.apple.link.draft = None;
    }
    if s.apple
        .link
        .entries
        .iter()
        .any(|(item, _)| item.kind == kind)
    {
        replace(s, |item| item.kind != kind, std::iter::empty());
    }
}
// A first permission grant can invalidate the directory while it is being read.
// Never publish stale rows or prompt again while waiting for the store to settle.
fn receive_contacts(s: &mut State, result: Option<Catalog>, current: u64) {
    s.apple.link.retry_contacts = None;
    s.apple.link.revision = None;
    if current == 0 {
        forget(s, Service::Contacts);
        s.apple.link.contacts_error = Some(
            "Access is off. Allow Sakina Rune in Privacy & Security → Contacts, then refresh.",
        );
    } else if let Some(catalog) = result
        && catalog.contacts == Some(current)
    {
        let rows = catalog
            .items
            .into_iter()
            .filter(|item| item.kind == "Contacts")
            .map(|item| {
                let body = item.detail.clone();
                (item, body)
            });
        replace(s, |item| item.kind != "Contacts", rows);
        s.apple.link.revision = Some(current);
        s.apple.link.contacts_error = None;
        s.apple.link.retries = 0;
        if !s.apple.link.saved.directory
            && let Err(error) = remember(
                s,
                Access {
                    directory: true,
                    ..s.apple.link.saved
                },
            )
        {
            s.notice = error;
        }
    } else {
        forget(s, Service::Contacts);
        if let Some(delay) = [350, 1000].get(s.apple.link.retries) {
            s.apple.link.retries += 1;
            s.apple.link.retry_contacts = Some(Instant::now() + Duration::from_millis(*delay));
        } else {
            s.apple.link.contacts_error = Some(
                "Access is on, but the contact list didn’t finish loading. Choose Refresh Apple to try again.",
            );
        }
    }
}

fn start_contacts(s: &mut State, prompt: bool) {
    match Request::fetch(prompt, false, false, true) {
        Ok(request) => s.apple.link.contacts = Some(request),
        Err(_) => receive_contacts(s, None, contacts_revision()),
    }
}

// Store only successful opt-ins next to the workspace. Never persist the rows.
pub(super) fn remember(s: &mut State, next: Access) -> Outcome {
    let previous = s.storage.read(KEY).map_err(message)?;
    let bytes = serde_json::to_vec(&next).map_err(message)?;
    s.storage
        .replace(KEY, previous.as_deref(), &bytes)
        .map_err(message)?;
    s.apple.link.saved = next;
    Ok(())
}

fn retry_notes(s: &mut State, tx: &mut Tx) -> Outcome {
    if !enabled(s)
        || !s.enabled(Page::Notes)
        || s.apple.link.worker.is_some()
        || s.notebook.apple_original.is_some()
        || editing(s)
    {
        return Err("Finish the current edit or request first.".into());
    }
    s.apple.link.prompt = true;
    s.apple.link.error = None;
    s.apple.link.pending.notes = true;
    tx.wake_after(Duration::ZERO);
    Ok(())
}

fn statuses(s: &State) -> Vec<(&'static str, bool)> {
    let a = &s.apple;
    let mut rows = vec![
        ("Calendar", a.connected()),
        ("Reminders", a.all_reminders),
        ("Contacts", a.link.revision.is_some()),
    ];
    if s.enabled(Page::Notes) {
        rows.push((
            "Notes",
            a.link.note_count.is_some() && a.link.error.is_none(),
        ));
    }
    rows
}

fn complete(s: &mut State, tx: &mut Tx) -> bool {
    s.apple.link.last_check = Some(Instant::now());
    // Keep errors in reach. Never displace an editor or follow a user who left setup.
    if !statuses(s).iter().all(|v| v.1) || !s.notice.is_empty() {
        return true;
    }
    let first = std::mem::take(&mut s.apple.link.first);
    let target = if s.enabled(Page::Knowledge)
        && s.enabled(Page::Notes)
        && s.apple
            .link
            .entries
            .iter()
            .any(|(item, _)| item.kind != "Contacts")
    {
        Page::Knowledge
    } else if s.enabled(Page::Today) {
        Page::Today
    } else {
        Page::Notes
    };
    if onboarding::apple_open(s) && s.enabled(target) {
        if let Err(e) = onboarding::finish(s, target) {
            s.notice = e;
            return true;
        }
    } else if s.page == Page::Settings && s.settings == Settings::Apple && s.panel.from.is_some() {
        close_settings(s, tx);
        if first && !has_draft(s) && s.enabled(target) && s.input.text.is_empty() {
            nav::select(s, tx, target);
        }
    } else {
        return true;
    }
    s.apple.link.receipt = Some((s.page, first));
    if first {
        tx.scroll_to_instant(scroll_key(s), 0., 0.);
    }
    true
}

pub(in crate::ui) fn receipt(s: &State, t: Theme) -> Option<El> {
    let a = &s.apple;
    if s.page == Page::Today && enabled(s) && a.link.started && !a.link.prompt && a.job.is_none() {
        let calendar = s.data.apple_calendar
            && !s.data.apple_calendar_scoped
            && s.data.rhythm.calendar
            && a.paused
            && !a.connected();
        let reminders = a.link.saved.reminders && !a.link.pending.reminders && !a.all_reminders;
        let status = match (calendar, reminders) {
            (true, true) => Some("Calendar and Reminders haven’t loaded."),
            (true, false) => Some("Calendar hasn’t loaded."),
            (false, true) => Some("Reminders haven’t loaded."),
            _ => None,
        };
        if let Some(status) = status {
            return Some(
                row()
                    .w_full()
                    .gap(8.)
                    .center_y()
                    .flex_wrap()
                    .child(t.body(status).color(t.error))
                    .child(
                        t.action("apple-recover", "Check Apple settings  ›", |s, tx| {
                            nav::select(s, tx, Page::Settings);
                            if s.page == Page::Settings {
                                s.settings = Settings::Apple;
                                s.panel.detail = true;
                            }
                            Ok(())
                        }),
                    ),
            );
        }
    }
    let (page, first) = s.apple.link.receipt?;
    if page != s.page || !enabled(s) {
        return None;
    }
    let count = s.apple.link.entries.len();
    let title = if first {
        "✓  Apple connected"
    } else {
        "✓  Apple refreshed"
    };
    let mut line = col()
        .min_w(0.)
        .w(0.)
        .grow(1.)
        .gap(4.)
        .child(t.heading(title).color(t.accent));
    if first {
        line = line.child(t.small(format!(
            "{count} items indexed on this Mac. Search by name or explore the links between them."
        )));
    }
    Some(
        row()
            .w_full()
            .center_y()
            .gap(8.)
            .padding(12.)
            .radius(12.)
            .fill(t.tint)
            .child(line)
            .child(
                t.button("apple-receipt-done", "Done", |s| {
                    s.apple.link.receipt = None;
                    Ok(())
                })
                .fill(t.card),
            ),
    )
}

pub(in crate::ui) fn connect_all(s: &mut State, tx: &mut Tx) -> Outcome {
    if s.notebook.apple_original.is_some()
        || !enabled(s)
        || s.apple.job.is_some()
        || s.apple.link.worker.is_some()
        || s.apple.link.contacts.is_some()
        || s.apple.link.fetch.is_some()
        || s.apple.link.change.is_some()
        || s.apple.link.draft.is_some()
    {
        return Err("Wait for the current request to finish.".into());
    }
    invalidate(s);
    s.apple.link = Link {
        started: true,
        prompt: true,
        attempted: true,
        first: s.apple.link.first
            || (!s.data.apple_calendar && s.apple.link.saved == Access::default()),
        saved: s.apple.link.saved,
        pending: Access {
            reminders: true,
            notes: s.enabled(Page::Notes),
            catalog: true,
            directory: true,
        },
        ..Default::default()
    };
    s.apple.clear(Service::Calendar);
    s.apple.clear(Service::Reminders);
    match Read::Calendar.start() {
        Ok(job) => s.apple.job = Some(job),
        Err(e) => s.notice = e.into(),
    }
    tx.wake_after(Duration::from_millis(100));
    s.refresh()
}

fn stop(s: &mut State) -> Outcome {
    if s.apple.link.change.is_some()
        || s.notebook.apple_original.is_some()
        || s.apple.link.draft.is_some()
    {
        return Err("Finish the open Apple edit first.".into());
    }
    invalidate(s);
    s.apple.link = Link {
        started: true,
        ..Default::default()
    };
    s.apple.clear(Service::Reminders);
    let saved = remember(s, Access::default());
    disconnect(s, Service::Calendar)?;
    saved
}

pub(super) fn poll(s: &mut State, tx: &mut Tx, check_calendar: bool) -> bool {
    if !s.apple.link.started {
        let link = &mut s.apple.link;
        link.started = true;
        match s.storage.read(KEY) {
            Ok(Some(raw)) => match serde_json::from_slice(&raw) {
                Ok(saved) => {
                    link.saved = saved;
                    link.pending = saved;
                }
                Err(_) => {
                    s.notice =
                        "Could not restore Apple access. Reconnect in Settings → Apple.".into()
                }
            },
            Ok(None) => {}
            Err(e) => s.notice = message(e),
        }
    }
    let prompt = s.apple.link.prompt;
    if prompt
        && (s.page != Page::Settings || s.settings != Settings::Apple)
        && !onboarding::apple_open(s)
    {
        s.apple.link.pending = Access::default();
        s.apple.link.prompt = false;
    }
    if s.apple.link.receipt.is_some_and(|(page, _)| page != s.page) {
        s.apple.link.receipt = None;
    }
    if !s.enabled(Page::Notes) {
        s.apple.link.pending.notes = false;
        s.apple.link.worker = None;
        if s.apple.link.note_count.take().is_some() {
            replace(s, |item| item.kind != "Notes", std::iter::empty());
        }
    }
    if let Some((request, item)) = &s.apple.link.change {
        let Some(result) = request.poll() else {
            tx.wake_after(Duration::from_millis(100));
            return false;
        };
        let kind = item.kind.clone();
        let creating = item.id.is_empty();
        let input = item.title.clone();
        let saved = s.apple.link.saving.take();
        s.apple.link.change = None;
        if result.is_err() && creating {
            s.notice = format!(
                "Couldn’t confirm the save in {kind}. Check the original app before retrying."
            );
        } else if result.is_err() {
            s.notice =
                format!("Couldn’t update {kind}. Check access or refresh if the original changed.");
        } else if kind == "Notes" {
            if let Some(sent) = saved {
                if s.body.text == sent
                    && (s.notebook.apple_original.is_some()
                        || (creating
                            && s.notebook.new_target.as_deref() == Some("apple")
                            && s.input.text == input))
                {
                    if let Err(e) = notes::finish(s) {
                        s.notice = e;
                    } else {
                        s.notice = "Saved in Apple Notes.".into();
                    }
                } else {
                    s.notice =
                        "The previous version was saved. Keep your newer edits before refreshing."
                            .into();
                }
                s.apple.link.prompt = false;
                s.apple.link.pending.notes = true;
            } else {
                s.apple.link.return_from_notes = true;
            }
        } else {
            if creating && kind == "Reminders" && s.input.text == input {
                s.input = TextEdit::default();
            }
            if creating && kind == "Calendar" {
                s.event_draft = None;
            }
            s.apple.link.draft = None;
            s.notice = format!("Saved in {kind}.");
            s.apple.link.prompt = false;
            if kind == "Contacts" {
                // The write also produces a store change notification.
                receive_contacts(s, None, contacts_revision());
            } else {
                s.apple.link.pending.catalog = true;
            }
            if kind == "Reminders" {
                s.apple.link.pending.reminders = true;
            }
            if kind == "Calendar" && s.apple.job.is_none() {
                resume_calendar(s);
            }
        }
        tx.wake_after(Duration::from_millis(100));
        return true;
    }
    if s.apple
        .link
        .revision
        .is_some_and(|v| v != contacts_revision())
    {
        // Leave the rest of an explicit Connect sequence intact, including Notes.
        receive_contacts(s, None, contacts_revision());
        tx.wake_after(Duration::from_millis(100));
        return true;
    }
    if let Some(request) = &s.apple.link.contacts {
        let Some(result) = request.poll() else {
            tx.wake_after(Duration::from_millis(100));
            return false;
        };
        s.apple.link.contacts = None;
        receive_contacts(s, result.ok(), contacts_revision());
        tx.wake_after(Duration::from_millis(100));
        return true;
    }
    if let Some(at) = s.apple.link.retry_contacts {
        if let Some(wait) = at.checked_duration_since(Instant::now()) {
            tx.wake_after(wait);
            return false;
        }
        s.apple.link.retry_contacts = None;
        if contacts_revision() == 0 {
            receive_contacts(s, None, 0);
        } else {
            start_contacts(s, false);
        }
        tx.wake_after(Duration::from_millis(100));
        return true;
    }
    if let Some(request) = &s.apple.link.fetch {
        let Some(result) = request.poll() else {
            tx.wake_after(Duration::from_millis(100));
            return false;
        };
        s.apple.link.fetch = None;
        match result {
            Err(e) => s.notice = e.into(),
            Ok(catalog) => {
                let events = Read::Calendar.permitted() && s.apple.connected();
                let reminders = Read::Lists.permitted() && s.apple.all_reminders;
                let rows = catalog
                    .items
                    .into_iter()
                    .filter(|item| match item.kind.as_str() {
                        "Calendar" => events,
                        "Reminders" => reminders,
                        _ => false,
                    })
                    .map(|item| {
                        let mut parts = vec![item.detail.clone()];
                        if let Some(ms) = item.start {
                            parts.push(s.display(ms, "%Y-%m-%d %H:%M"));
                        }
                        if !item.location.is_empty() {
                            parts.push(item.location.clone());
                        }
                        if !item.people.is_empty() {
                            parts.push(item.people.join(", "));
                        }
                        if item.kind == "Reminders" {
                            parts
                                .push(if item.completed { "Completed" } else { "Open" }.to_owned());
                        }
                        (item, parts.join("\n\n"))
                    })
                    .collect::<Vec<_>>();
                replace(
                    s,
                    |v| matches!(v.kind.as_str(), "Notes" | "Contacts"),
                    rows.into_iter(),
                );
                if prompt
                    && let Err(e) = remember(
                        s,
                        Access {
                            catalog: events || reminders,
                            ..s.apple.link.saved
                        },
                    )
                {
                    s.notice = e;
                }
            }
        }
        tx.wake_after(Duration::from_millis(100));
        return true;
    }
    if let Some(worker) = &s.apple.link.worker {
        let result = match worker.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => {
                tx.wake_after(Duration::from_millis(100));
                return false;
            }
            Err(_) => Err("Apple Notes stopped responding. Try again.".into()),
        };
        s.apple.link.worker = None;
        match result {
            Ok((notes, warning)) => {
                s.apple.link.error = warning;
                s.apple.link.note_count = Some(notes.len());
                replace(s, |v| v.kind != "Notes", notes.into_iter());
                if prompt
                    && !s.apple.link.saved.notes
                    && let Err(e) = remember(
                        s,
                        Access {
                            notes: true,
                            ..s.apple.link.saved
                        },
                    )
                {
                    s.notice = e;
                }
            }
            Err(e) => {
                s.apple.link.error = Some(e);
                s.apple.link.note_count = None;
                replace(s, |item| item.kind != "Notes", std::iter::empty());
            }
        }
        tx.wake_after(Duration::ZERO);
        return true;
    }
    if s.apple.job.is_some() {
        return false;
    }
    if std::mem::take(&mut s.apple.link.pending.reminders) {
        if prompt {
            s.apple.clear(Service::Reminders);
        }
        match if prompt {
            Read::AllReminders.start()
        } else {
            Read::resume_reminders()
        } {
            Ok(job) => s.apple.job = Some(job),
            Err(e) => s.notice = e.into(),
        }
    } else if std::mem::take(&mut s.apple.link.pending.catalog) {
        let events = s.apple.day.as_ref().is_some_and(|day| day.scope.is_none());
        match Request::fetch(false, events, s.apple.all_reminders, false) {
            Ok(req) => s.apple.link.fetch = Some(req),
            Err(e) => s.notice = e.into(),
        }
    } else if std::mem::take(&mut s.apple.link.pending.directory) {
        start_contacts(s, prompt);
    } else if std::mem::take(&mut s.apple.link.pending.notes) {
        let (send, recv) = mpsc::channel();
        match std::thread::Builder::new().spawn(move || {
            let result = read_library(prompt);
            let _ = send.send(result);
        }) {
            Ok(_) => s.apple.link.worker = Some(recv),
            Err(e) => s.apple.link.error = Some(message(e)),
        }
    } else {
        if std::mem::take(&mut s.apple.link.prompt) {
            return complete(s, tx);
        }
        // The revision bridge also queries EventKit authorization. Share the
        // revocation check cadence, while still polling pending jobs above.
        if check_calendar
            && !editing(s)
            && !s.notebook.editing()
            && (s.apple.all_reminders
                || s.apple.day.as_ref().is_some_and(|day| day.scope.is_none()))
        {
            let revision = sakina_apple::people::revision();
            if s.apple
                .link
                .calendar_revision
                .replace(revision)
                .is_some_and(|old| old != revision && revision != 0)
            {
                reconcile(s, false);
                tx.wake_after(Duration::from_millis(100));
                return true;
            }
        }
        return false;
    }
    tx.wake_after(Duration::from_millis(100));
    true
}

pub(in crate::ui) fn destinations(s: &State, list: &mut Vec<destinations::Source>) {
    use destinations::Source;
    use sakina_model::Kind::*;
    if !enabled(s) {
        return;
    }
    if s.apple.link.note_count.is_some() {
        list.push(Source::writer(Note, "apple", "Apple Notes", create_note));
    }
    if s.apple.all_reminders {
        list.push(Source::writer(
            Task,
            "apple",
            "Apple Reminders",
            create_task,
        ));
    } else if s.apple.selected.is_some() {
        list.push(Source::reader(Task, "Apple Reminders"));
    }
    if let Some(day) = &s.apple.day {
        if day.scope.is_none() {
            list.push(Source::writer(
                CalendarEvent,
                "apple",
                "Apple Calendar",
                create_event,
            ));
        } else {
            list.push(Source::reader(CalendarEvent, "Apple Calendar"));
        }
    }
    if s.apple.link.revision.is_some() {
        list.push(Source::reader(Person, "Apple Contacts"));
    }
}

pub(in crate::ui) fn setup(s: &State, t: Theme) -> El {
    let mut page = col().w_full().gap(16.);
    if !enabled(s) {
        return page
            .child(t.small("Open your own workspace with Sources enabled to connect Apple apps."));
    }
    let a = &s.apple;
    let link = &a.link;
    let connected = s.data.apple_calendar
        || a.connected()
        || a.selected.is_some()
        || a.all_reminders
        || link.note_count.is_some()
        || link.saved != Access::default();
    let busy = link.contacts.is_some()
        || link.retry_contacts.is_some()
        || link.fetch.is_some()
        || link.change.is_some()
        || a.job.is_some()
        || link.worker.is_some()
        || link.pending != Access::default();
    let mut actions = row().gap(10.).w_full().flex_wrap().items_center();
    if busy {
        actions = actions.child(
            t.body(
                if link.retry_contacts.is_some() || (link.contacts.is_some() && link.retries > 0) {
                    "Refreshing Contacts…"
                } else if link.prompt {
                    "Connecting… Check for a Mac permission prompt."
                } else {
                    "Refreshing Apple…"
                },
            )
            .wrap_anywhere(),
        );
    } else {
        actions = actions.child(t.primary(
            "apple-connect",
            if connected && !s.data.apple_calendar_scoped {
                "Refresh Apple"
            } else {
                "Connect Apple"
            },
            connect_all,
        ));
    }
    if (connected || busy) && link.change.is_none() {
        actions = actions.child(t.button("apple-disconnect", "Disconnect Apple", stop));
    }
    page = page
        .child(t.body(if busy {
            "Indexing on this Mac. Your originals stay in Apple’s apps."
        } else if connected {
            "Refresh to check for changes. Your originals stay in Apple’s apps."
        } else {
            "Allow access when your Mac asks. Your originals stay in Apple’s apps."
        }))
        .child(actions);
    if !busy && statuses(s).iter().any(|(_, ready)| !ready) {
        let ready = statuses(s)
            .into_iter()
            .filter_map(|(name, ok)| ok.then_some(name))
            .collect::<Vec<_>>();
        if !ready.is_empty() {
            let mut summary = col().w_full().gap(6.).child(
                t.body(format!("✓  Ready to explore · {}", ready.join(", ")))
                    .color(t.accent),
            );
            if s.enabled(Page::Knowledge)
                && s.enabled(Page::Notes)
                && !has_draft(s)
                && (s.panel.from.is_some() || onboarding::apple_open(s))
            {
                summary = summary.child(row().child(t.action(
                    "apple-explore",
                    "Explore graph  ›",
                    |s, tx| {
                        if onboarding::apple_open(s) {
                            return onboarding::finish(s, Page::Knowledge);
                        }
                        close_settings(s, tx);
                        nav::select(s, tx, Page::Knowledge);
                        Ok(())
                    },
                )));
            }
            page = page.child(summary);
        }
    }
    let section =
        |title: &str, scope: &str| col().gap(6.).child(t.heading(title)).child(t.small(scope));
    let mut calendar = section(
        "Calendar",
        if s.data.rhythm.calendar {
            "Search all calendars for the past and next year. Today shows your schedule."
        } else {
            "Search the past and next year. Calendar is hidden in Today."
        },
    );
    if let Some(status) = views::calendar_status(s) {
        calendar = calendar.child(
            t.body(status)
                .color(t.accent)
                .wrap_anywhere()
                .key("apple-calendar-status"),
        );
    } else if a.loading(Service::Calendar) {
        calendar = calendar.child(t.body("Reading Calendar…"));
    } else if !busy && (link.attempted || s.data.apple_calendar) {
        calendar = calendar.child(
            t.body(if Read::Calendar.permitted() {
                "Calendar access is allowed. Refresh Apple to reload events."
            } else {
                access_message(Service::Calendar)
            })
            .color(t.error),
        );
    } else if !busy {
        calendar = calendar.child(t.small("Not connected"));
    }
    let mut reminders = section(
        "Reminders",
        "Search all lists. Unfinished reminders also appear in Tasks.",
    );
    if a.all_reminders || a.selected.is_some() {
        let name = a
            .lists
            .as_ref()
            .and_then(|rows| rows.iter().find(|r| a.selected.as_ref() == Some(&r.id)))
            .map(views::list_name)
            .unwrap_or_else(|| "All lists".into());
        let count = match a.selected_reminders().count() {
            0 => "No unfinished reminders".into(),
            1 => "1 unfinished reminder".into(),
            n => format!("{n} unfinished reminders"),
        };
        reminders = reminders.child(
            t.body(format!("Connected · {name} · {count}"))
                .color(t.accent)
                .wrap_anywhere()
                .key("apple-reminders-status"),
        );
    } else if a.loading(Service::Reminders) {
        reminders = reminders.child(t.body("Reading Reminders…"));
    } else if !link.pending.reminders && (link.attempted || link.saved.reminders) {
        reminders = reminders.child(
            t.body(if Read::Lists.permitted() {
                "Reminders access is allowed. Refresh Apple to reload lists."
            } else {
                access_message(Service::Reminders)
            })
            .color(t.error),
        );
    } else if !busy {
        reminders = reminders.child(t.small("Not connected"));
    }
    let mut notes = section(
        "Notes",
        "Edit supported notes here. Open complex notes in Apple Notes to keep their formatting.",
    );
    if !s.enabled(Page::Notes) {
        notes = notes.child(t.small("Notes is turned off in this workspace."));
    } else if let Some(count) = link.note_count {
        let label = match count {
            0 => "No unlocked notes".into(),
            1 => "1 unlocked note".into(),
            n => format!("{n} unlocked notes"),
        };
        notes = notes.child(
            t.body(format!("Connected · {label}"))
                .color(t.accent)
                .key("apple-notes-status"),
        );
        if count > 0 {
            notes = notes.child(row().child(t.action(
                "apple-browse",
                "Browse Apple Notes  ›",
                notes::reader::apple_library,
            )));
        }
    } else if link.worker.is_some() {
        notes = notes.child(t.body("Reading Apple Notes…"));
    } else if !busy && link.error.is_none() {
        notes = notes.child(t.small("Not connected"));
    }
    if let Some(e) = &link.error
        && !busy
        && s.enabled(Page::Notes)
    {
        notes = notes
            .child(
                t.body(e)
                    .color(t.error)
                    .wrap_anywhere()
                    .key("apple-notes-error"),
            )
            .child(
                row()
                    .gap(8.)
                    .flex_wrap()
                    .child(t.action("retry-apple-notes", "Retry Notes", retry_notes))
                    .child(t.button("open-apple-notes", "Open Notes ↗", |_| {
                        sakina_apple::open_notes()
                            .then_some(())
                            .ok_or("Couldn’t open Notes.".into())
                    })),
            );
    }
    let mut contacts = section(
        "Contacts",
        "Find names and organizations in search and the graph.",
    );
    if link.revision.is_some() {
        let count = link
            .entries
            .iter()
            .filter(|(v, _)| v.kind == "Contacts")
            .count();
        contacts = contacts.child(
            t.body(format!("Connected · {count} contacts"))
                .color(t.accent)
                .key("apple-contacts-status"),
        );
    } else if link.contacts.is_some() || link.retry_contacts.is_some() {
        contacts = contacts.child(t.small("Loading contacts…"));
    } else if let Some(reason) = link.contacts_error {
        contacts = contacts.child(
            t.body(reason)
                .color(t.error)
                .wrap_anywhere()
                .key("apple-contacts-error"),
        );
    } else if !busy {
        contacts = contacts.child(t.small("Not connected"));
    }
    if link.saved.directory || link.revision.is_some() {
        contacts = contacts.child(t.button("apple-directory-off", "Disconnect Contacts", |s| {
            disconnect(s, Service::Contacts)
        }));
    }
    page.child(views::service(t, &nav::CALENDAR, calendar))
        .child(views::service(t, &nav::TASKS, reminders))
        .child(views::service(t, &nav::NOTES, notes))
        .child(views::service(t, &nav::GRAPH, contacts))
        .child(t.small("Manage Mac permissions in System Settings → Privacy & Security."))
}

fn resume_calendar(s: &mut State) {
    match Read::resume_calendar() {
        Ok(job) => s.apple.job = Some(job),
        Err(e) => {
            s.apple.clear(Service::Calendar);
            s.notice = e.into();
        }
    }
}

fn reconcile(s: &mut State, notes: bool) {
    let calendar = s.apple.day.as_ref().is_some_and(|d| d.scope.is_none())
        && !s.data.apple_calendar_scoped
        && s.data.apple_calendar;
    let reminders = s.apple.all_reminders && s.apple.link.saved.reminders;
    let link = &mut s.apple.link;
    link.prompt = false;
    link.last_check = Some(Instant::now());
    link.pending.notes |= notes && link.saved.notes && link.error.is_none();
    link.pending.reminders |= reminders;
    link.pending.catalog |= link.saved.catalog && (calendar || reminders);
    if calendar {
        resume_calendar(s);
    }
}

pub(crate) fn refocus(s: &mut State) {
    let link = &s.apple.link;
    if !enabled(s)
        || editing(s)
        || s.notebook.editing()
        || s.apple.job.is_some()
        || link.prompt
        || link.fetch.is_some()
        || link.worker.is_some()
        || link.pending != Access::default()
        || link.contacts.is_some()
        || !link.started
    {
        return;
    }
    if std::mem::take(&mut s.apple.link.return_from_notes)
        || s.apple
            .link
            .last_check
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(15))
    {
        reconcile(s, true);
        if let Err(error) = s.refresh() {
            s.notice = error;
        }
    }
}

pub(in crate::ui) fn saving(s: &State) -> bool {
    s.apple.link.saving.is_some()
}
pub(crate) fn editing(s: &State) -> bool {
    s.apple.link.draft.is_some() || s.apple.link.change.is_some()
}

fn create(
    s: &mut State,
    kind: &str,
    value: &str,
    day: Option<&str>,
    times: Option<(i64, i64)>,
) -> Outcome {
    let link = &s.apple.link;
    if !enabled(s)
        || editing(s)
        || link.prompt
        || link.fetch.is_some()
        || link.worker.is_some()
        || s.apple.job.is_some()
        || link.pending != Access::default()
    {
        return Err("Wait for Apple to finish refreshing or check Settings → Apple.".into());
    }
    if s.storage.read("workspace.json").map_err(message)? != s.raw {
        return Err("Settings changed. Reload Sakina before saving.".into());
    }
    let connected = match kind {
        "Notes" => {
            s.enabled(Page::Notes)
                && link.note_count.is_some()
                && s.notebook.new_target.as_deref() == Some("apple")
        }
        "Reminders" => s.enabled(Page::Tasks) && s.apple.all_reminders,
        "Calendar" => s.apple.day.as_ref().is_some_and(|d| d.scope.is_none()),
        _ => false,
    };
    if !connected {
        return Err(format!(
            "Reconnect {kind} in Settings → Apple. Nothing was saved."
        ));
    }
    let request = Request::create(kind, value, day, times).map_err(message)?;
    // A creation has no original identifier until the provider refreshes.
    s.apple.link.change = Some((
        request,
        Item {
            kind: kind.into(),
            title: s.input.text.clone(),
            ..Item::default()
        },
    ));
    s.notice = format!("Saving in {kind}…");
    Ok(())
}

fn create_note(s: &mut State) -> Outcome {
    let title = s.input.text.trim();
    if title.contains(['\r', '\n'])
        || (s.notebook.daily.is_some()
            && s.apple
                .link
                .entries
                .iter()
                .any(|(v, _)| v.kind == "Notes" && v.title == title))
    {
        return Err("Check the title. A daily note may already exist.".into());
    }
    let mut html = format!(
        "<h1>{}</h1>",
        title
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    );
    if !s.body.text.trim().is_empty() {
        html.push_str(&super::rich::html(&s.body.text)?);
    }
    create(s, "Notes", &html, None, None)?;
    s.apple.link.saving = Some(s.body.text.clone());
    Ok(())
}

pub(in crate::ui) fn reminder_items(s: &State) -> impl Iterator<Item = &Item> {
    s.apple
        .link
        .entries
        .iter()
        .map(|(v, _)| v)
        .filter(|v| s.apple.all_reminders && v.kind == "Reminders")
}

pub(in crate::ui) fn toggle_reminder(s: &mut State, item: &Item) -> Outcome {
    if !enabled(s) || editing(s) || !s.enabled(Page::Tasks) || !reminder_items(s).any(|v| v == item)
    {
        return Err("Reminders changed. Refresh Apple before trying again.".into());
    }
    let request = Request::change(item, &item.title, !item.completed).map_err(message)?;
    s.apple.link.change = Some((request, item.clone()));
    Ok(())
}

fn create_task(s: &mut State) -> Outcome {
    let input = s.input.text.trim();
    sakina_planner::capture("", &uuid::Uuid::new_v4().to_string(), input).map_err(message)?;
    let (title, due) = sakina_planner::parse_deadline(input).map_or_else(
        || (input.to_owned(), None),
        |(name, date)| (name, Some(date.to_string())),
    );
    create(s, "Reminders", &title, due.as_deref(), None)
}

fn create_event(s: &mut State) -> Outcome {
    let (title, start, end) = calendar::fields(s)?;
    create(
        s,
        "Calendar",
        &title,
        None,
        Some((start.timestamp_millis(), end.timestamp_millis())),
    )
}

pub(in crate::ui) fn write_note(s: &mut State) -> Outcome {
    let original = s
        .notebook
        .apple_original
        .as_ref()
        .ok_or("Reopen this note.")?;
    if s.apple.link.change.is_some() || !enabled(s) || original.html.is_none() {
        return Err("Finish the current Apple request first.".into());
    }
    let html = super::rich::html(&s.body.text)?;
    let job = Request::change(original, &html, true).map_err(message)?;
    s.apple.link.change = Some((job, original.clone()));
    s.apple.link.saving = Some(s.body.text.clone());
    Ok(())
}

fn show_note(s: &mut State, tx: &mut Tx, item: Item) -> Outcome {
    if s.apple.link.change.is_some() || !enabled(s) || item.kind != "Notes" {
        return Err("Finish the current request first.".into());
    }
    s.apple.link.change = Some((
        Request::change(&item, "open", false).map_err(message)?,
        item,
    ));
    tx.wake_after(Duration::from_millis(100));
    Ok(())
}

pub(in crate::ui) fn open_original(s: &mut State, tx: &mut Tx) -> Outcome {
    let item = selected(s).ok_or("Reopen the note.")?.clone();
    show_note(s, tx, item)
}
pub(in crate::ui) fn form(s: &State, t: Theme) -> Option<El> {
    let (item, _, _) = s.apple.link.draft.as_ref()?;
    Some(
        col()
            .w_full()
            .max_w(720.)
            .gap(12.)
            .child(t.small(format!("Apple {}", item.kind)))
            .child(t.heading(&item.title).wrap_anywhere())
            .child(fields(s, t, item)),
    )
}

pub(in crate::ui) fn fields(s: &State, t: Theme, item: &Item) -> El {
    let mut page = col().w_full().gap(9.);
    if let Some((original, text, done)) = &s.apple.link.draft
        && original.id == item.id
        && original.kind == item.kind
    {
        if s.apple.link.change.is_some() {
            return page.child(t.body("Saving changes…"));
        }
        let label = if item.kind == "Contacts" {
            "Organization"
        } else {
            "Title"
        };
        page = page.child(t.small(label)).child(
            t.field(text, "record-value", label)
                .fill(t.card)
                .on_edit(|s: &mut State| &mut s.apple.link.draft.as_mut().unwrap().1),
        );
        let mut actions = row().w_full().gap(8.).flex_wrap();
        if item.kind == "Reminders" {
            actions = actions.child(t.button(
                "record-done",
                if *done {
                    "Completed  ✓"
                } else {
                    "Mark complete"
                },
                |s| {
                    let done = &mut s.apple.link.draft.as_mut().unwrap().2;
                    *done = !*done;
                    Ok(())
                },
            ));
        }
        return page.child(
            actions
                .child(
                    t.action("record-save", format!("Save to {}", item.kind), |s, tx| {
                        let (original, text, done) =
                            s.apple.link.draft.as_ref().ok_or("Reopen the item.")?;
                        if s.apple.link.change.is_some() || !enabled(s) {
                            return Err("Finish the current request first.".into());
                        }
                        let req =
                            Request::change(original, text.text.trim(), *done).map_err(message)?;
                        s.apple.link.change = Some((req, original.clone()));
                        tx.wake_after(Duration::from_millis(100));
                        Ok(())
                    }),
                )
                .child(
                    t.button("record-cancel", "Cancel", |s| {
                        s.apple.link.draft = None;
                        Ok(())
                    })
                    .fill(t.bg),
                ),
        );
    }
    if item.kind == "Notes" {
        if item.html.is_none() {
            page = page.child(
                t.small("Click the text to edit in Apple Notes. This keeps the original formatting and attachments."),
            );
        }
    } else if item.writable {
        let label = if item.kind == "Contacts" {
            "Edit organization"
        } else {
            "Edit"
        };
        page = page.child(row().child(t.action("record-edit", label, |s, tx| {
            if editing(s) {
                return Err("Finish the open Apple edit first.".into());
            }
            let item = selected(s).ok_or("Reopen the item.")?.clone();
            let value = TextEdit::new(if item.kind == "Contacts" {
                &item.detail
            } else {
                &item.title
            });
            let done = item.completed;
            s.apple.link.draft = Some((item, value, done));
            tx.focus("record-value", false);
            Ok(())
        })));
    } else {
        page = page.child(t.small(format!(
            "Edit shared, repeating or restricted items in {}.",
            item.kind
        )));
    }
    page
}

pub(in crate::ui) fn attachments(t: Theme, item: &Item, cache: &notes::media::Cache) -> El {
    let mut page = col().w_full().gap(5.);
    for (i, (file, name)) in item.files.iter().enumerate() {
        let (file, name, id) = (file.clone(), name.clone(), item.id.clone());
        if !file.is_empty() && sakina_storage::is_attachment(&name) {
            if !name.to_lowercase().ends_with(".pdf") {
                let key = format!("apple-attachment:{file}");
                if let Some(Some(image)) = cache.images.get(&key) {
                    let (w, h) = image.size();
                    page = page.child(
                        el().w_full()
                            .h((h as f32).min(320.).min(520. * h as f32 / w.max(1) as f32))
                            .pixels_fit(image, SurfaceFit::Fit)
                            .label(&name),
                    );
                } else if !cache.images.contains_key(&key) {
                    page = page.child(el().w_full().h(1.).key(key.clone()).on_visible(
                        move |s: &mut State, visible, tx| {
                            if visible {
                                notes::media::enqueue(s, &key, tx, false);
                            }
                        },
                    ));
                }
            }
            page = page.child(row().child(t.button(
                format!("apple-file-{i}"),
                format!("Open {name}"),
                move |s| {
                    if !s.apple.link.entries.iter().any(|(v, _)| {
                        v.kind == "Notes" && v.id == id && v.files.iter().any(|(f, _)| f == &file)
                    }) {
                        return Err("Reopen this attachment.".into());
                    }
                    notes::attachment::apple(s, &name, id.clone(), file.clone())
                },
            )));
        } else {
            page = page.child(row().child(t.action(
                format!("apple-file-{i}"),
                format!("{name} · Open note in Apple Notes  ↗"),
                move |s, tx| {
                    let item = s
                        .apple
                        .link
                        .entries
                        .iter()
                        .find(|(v, _)| v.kind == "Notes" && v.id == id)
                        .ok_or("Reopen this note.")?
                        .0
                        .clone();
                    show_note(s, tx, item)
                },
            )));
        }
    }
    page
}

pub(in crate::ui) fn attachment_id(s: &State, file: &str) -> Option<String> {
    if file.is_empty() {
        return None;
    }
    s.apple
        .link
        .entries
        .iter()
        .find(|(v, _)| v.files.iter().any(|(f, _)| f == file))
        .map(|(v, _)| v.id.clone())
}
pub(in crate::ui) fn selected(s: &State) -> Option<&Item> {
    s.selected
        .and_then(|i| i.checked_sub(s.notes.len()))
        .and_then(|i| s.apple.item(i))
}

#[cfg(test)]
pub(in crate::ui) fn graph_sample(s: &mut State) {
    let record = |kind: &str, title: &str, detail: &str| Item {
        kind: kind.into(),
        title: title.into(),
        id: title.into(),
        detail: detail.into(),
        ..Default::default()
    };
    s.set_notes(vec![
        Note {
            path: "Projects/Seed library.md".into(),
            body: "Meet Mira van Patel at River Park. #garden/summer/beans".into(),
            modified: 0,
        },
        Note {
            path: "Recipes.md".into(),
            body: "[[Seed library]] #garden/summer/herbs".into(),
            modified: 0,
        },
    ]);
    let mut rows = vec![
        (
            record("Contacts", "Mira van Patel", "Garden Club"),
            String::new(),
        ),
        (
            record("Contacts", "Robin Chen", "Garden Club"),
            String::new(),
        ),
        (
            record("Notes", "Spanish vocabulary", ""),
            "Robin Chen at Garden Club".into(),
        ),
        (
            record("Notes", "Garden design", ""),
            "Seed library with Mira van Patel.".into(),
        ),
        (
            record("Reminders", "Order Spanish books", "Family"),
            String::new(),
        ),
        (
            record("Reminders", "Garden design sketches", "Studio"),
            String::new(),
        ),
        (
            record("Calendar", "Spanish class", "Classes"),
            String::new(),
        ),
    ];
    for day in 0..365 {
        rows.push((
            Item {
                start: Some(1767225600000 + day * 86400000),
                location: "River Park".into(),
                people: vec!["Mira van Patel".into()],
                ..record("Calendar", "Garden walk", "Family")
            },
            String::new(),
        ));
        rows.push((
            Item {
                start: Some(1767225600000 + day * 86400000),
                ..record("Reminders", "Exercise", "Family")
            },
            String::new(),
        ));
    }
    rows.push((
        record("Contacts", "Directory Only", "Garden Club"),
        String::new(),
    ));
    replace(s, |_| false, rows.into_iter());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_tasks_keep_same_names_from_distinct_sources_and_reconcile_removals() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.input = TextEdit::new("Lunch");
        s.edit_task(None).unwrap();
        let reminders = ["a", "b", "a"]
            .into_iter()
            .map(|id| sakina_apple::Reminder {
                id: id.into(),
                list: "Family".into(),
                title: "Lunch".into(),
                all_day: false,
                due: None,
            })
            .collect();
        s.apple.apply(Records::AllReminders(reminders));
        assert_eq!(crate::ui::TaskList::new(&s, true).items.len(), 3);
        assert_eq!(s.planning_inputs().1.len(), 3);
        s.apple.apply(Records::AllReminders(vec![]));
        assert_eq!(crate::ui::TaskList::new(&s, true).items, s.tasks);
    }

    #[test]
    fn shared_defaults_can_be_changed_from_settings() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Today);
        s.apple.all_reminders = true;
        nav::select(&mut s, &mut Tx::default(), Page::Settings);
        let mut rt =
            rune::Runtime::new(s, crate::ui::view, (1120., 1080.), rune::Env::new(true, 1.));
        for apple in [true, false] {
            rt.frame(0.2);
            let (x, y) = rt
                .find(if apple {
                    "primary-tasks-apple"
                } else {
                    "primary-tasks-sakina"
                })
                .unwrap();
            assert!((0.0..1080.).contains(&y), "{y}");
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.2);
            let saved = State::open(root.path()).unwrap();
            assert_eq!(saved.data.primary.len(), usize::from(apple));
            assert_eq!(
                destinations::primary(&saved, sakina_model::Kind::Task),
                apple.then_some("apple")
            );
        }
    }
    #[test]
    fn shared_destinations_persist_without_copying_to_an_unavailable_provider() {
        let root = tempfile::tempdir().unwrap();
        let s = State::open(root.path()).unwrap();
        let mut old = serde_json::to_value(&s.data).unwrap();
        for key in ["new_apple_notes", "new_apple_events", "new_apple_tasks"] {
            old[key] = true.into();
        }
        s.storage
            .replace(
                "workspace.json",
                s.raw.as_deref(),
                &serde_json::to_vec(&old).unwrap(),
            )
            .unwrap();
        let mut s = State::open(root.path()).unwrap();
        assert_eq!(s.data.primary.len(), 3);
        s.update(|d, _| {
            d.light = !d.light;
            Ok(())
        })
        .unwrap();
        assert_eq!(
            State::open(root.path()).unwrap().data.primary,
            s.data.primary
        );
        s.input = TextEdit::new("Lunch");
        assert!(crate::ui::capture_task(&mut s).is_err());
        assert_eq!(s.input.text, "Lunch");
        assert!(s.tasks.is_empty());
        let rows = ["a", "b", "a"].into_iter().map(|id| {
            (
                Item {
                    kind: "Notes".into(),
                    id: id.into(),
                    title: "Lunch".into(),
                    ..Default::default()
                },
                String::new(),
            )
        });
        replace(&mut s, |_| false, rows);
        assert_eq!(s.apple.link.entries.len(), 2);
    }

    #[test]
    fn change_after_first_grant_retries_and_only_indexes_a_current_snapshot() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.apple.link.pending.notes = true;
        s.apple.link.prompt = true;
        let snapshot = |rev| {
            Some(Catalog {
                contacts: Some(rev),
                items: vec![Item {
                    kind: "Contacts".into(),
                    title: "Mira Patel".into(),
                    id: "card".into(),
                    ..Default::default()
                }],
            })
        };
        receive_contacts(&mut s, snapshot(2), 4);
        assert!(s.apple.link.retry_contacts.is_some());
        assert_eq!(s.apple.visible().count(), 0);
        assert!(s.storage.read(KEY).unwrap().is_none());
        receive_contacts(&mut s, snapshot(4), 4);
        assert!(s.apple.link.pending.notes && s.apple.link.prompt);
        assert_eq!(s.apple.visible().count(), 1);
        assert!(s.apple.link.retry_contacts.is_none());
        assert!(s.apple.link.saved.directory);
        assert!(
            notes::index(&s)
                .resolve("Apple Contacts/Mira Patel.md")
                .is_ok()
        );
        receive_contacts(&mut s, snapshot(4), 0);
        assert!(s.apple.link.retry_contacts.is_none());
        assert!(
            s.apple
                .link
                .contacts_error
                .unwrap()
                .contains("Access is off")
        );
        assert!(
            notes::index(&s)
                .resolve("Apple Contacts/Mira Patel.md")
                .is_err()
        );
    }

    #[test]
    fn disconnect_contacts_survives_restart_and_cancels_retries() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.apple.link.started = true;
        remember(
            &mut s,
            Access {
                notes: true,
                ..Default::default()
            },
        )
        .unwrap();
        receive_contacts(
            &mut s,
            Some(Catalog {
                contacts: Some(4),
                items: vec![Item {
                    kind: "Contacts".into(),
                    title: "Mira".into(),
                    ..Default::default()
                }],
            }),
            4,
        );
        s.apple.link.retry_contacts = Some(Instant::now());
        s.apple.link.pending.directory = true;
        disconnect(&mut s, Service::Contacts).unwrap();
        assert!(s.apple.link.revision.is_none());
        assert!(s.apple.link.retry_contacts.is_none());
        assert!(!s.apple.link.pending.directory);
        assert_eq!(s.apple.visible().count(), 0);
        let mut next = s.reopen().unwrap();
        // Keep the poll from starting any real Apple requests.
        next.apple.link.worker = Some(mpsc::channel().1);
        poll(&mut next, &mut Tx::default(), false);
        assert!(next.apple.link.saved.notes);
        assert!(!next.apple.link.saved.directory);
        assert!(!next.apple.link.pending.directory);
        assert!(next.apple.link.contacts.is_none());
    }

    #[test]
    fn authorized_directory_failures_are_bounded_and_distinct_from_denial() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        for _ in 0..3 {
            receive_contacts(&mut s, None, 2);
        }
        assert!(s.apple.link.retry_contacts.is_none());
        assert!(
            s.apple
                .link
                .contacts_error
                .unwrap()
                .contains("Access is on")
        );
        assert!(!s.apple.link.saved.directory);
    }

    #[test]
    fn unified_index_keeps_originals_distinct_and_revokes_rows() {
        use rune::{Env, Runtime};
        let temp = tempfile::tempdir().unwrap();
        let mut s = State::open(temp.path()).unwrap();
        s.set_notes(vec![Note {
            path: "Garden.md".into(),
            body: "Mira Patel #garden".into(),
            modified: 0,
        }]);
        let record = |kind: &str, id: &str, title: &str| Item {
            kind: kind.into(),
            id: id.into(),
            title: title.into(),
            writable: true,
            ..Default::default()
        };
        let note = |id: &str| Item {
            html: Some("<div>Mira Patel</div>".into()),
            ..record("Notes", id, "Garden")
        };
        replace(
            &mut s,
            |_| false,
            [
                (
                    record("Contacts", "card", "Mira Patel"),
                    "Garden Club".into(),
                ),
                (record("Calendar", "event", "Meet"), "Meeting".into()),
                (record("Reminders", "task", "Water"), "Water plants".into()),
                (note("a"), "First".into()),
                (note("b"), "Mira Patel".into()),
            ]
            .into_iter(),
        );
        assert_eq!(
            notes::index(&s)
                .resolve("Apple Notes/Garden (2).md")
                .unwrap(),
            5
        );
        s.navigate(Page::Knowledge);
        let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
        rt.frame(0.1);
        assert!(rt.find("vault-link-0").is_some());
        assert!(rt.find("vault-search").is_some());
        let s = &mut rt.state;
        notes::open(s, 5).unwrap();
        forget(s, Service::Calendar);
        assert_eq!(selected(s).unwrap().id, "b");
        assert!(notes::index(s).resolve("Apple Calendar/Meet.md").is_err());
        rt.invalidate();
        rt.frame(0.2);
        assert!(rt.find("edit-note").is_some());
        let (x, y) = rt.find("note-text-1").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.1);
        let s = &mut rt.state;
        assert!(s.body.focused);
        assert_eq!(s.notebook.apple_original.as_ref().unwrap().id, "b");
        assert_eq!(s.body.text, "Mira Patel");
        s.body = TextEdit::new("changed");
        notes::recovery::flush(s).unwrap();
        assert!(!State::open(temp.path()).unwrap().library.saved.pending);
        notes::finish(s).unwrap();

        // Refresh after both Apple notes moved to Recently Deleted.
        let (send, recv) = mpsc::channel();
        send.send(Ok((vec![], None))).unwrap();
        s.apple.link.worker = Some(recv);
        rt.update(|s, tx| {
            poll(s, tx, false);
        });
        let s = &mut rt.state;
        assert_eq!(s.apple.link.note_count, Some(0));
        assert!(notes::index(s).resolve("Apple Notes/Garden.md").is_err());
        assert!(
            notes::index(s)
                .resolve("Apple Notes/Garden (2).md")
                .is_err()
        );
        assert_eq!(s.visible_notes().count(), 3);

        stop(s).unwrap();
        assert_eq!(s.visible_notes().count(), 1);
        assert_eq!(s.notes[0].body, "Mira Patel #garden");
        assert!(notes::index(s).resolve("Apple Notes/Garden.md").is_err());
    }
    #[test]
    fn apple_notes_mix_with_local_notes_by_edit_time() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Notes);
        s.set_notes(vec![Note {
            path: "Local.md".into(),
            body: "Outline".into(),
            modified: s.now - 60_000,
        }]);
        let rows = [("Archive", None), ("Garden", Some(s.now))]
            .into_iter()
            .map(|(name, modified)| {
                super::super::rich::read(sakina_apple::vault::NativeNote {
                    id: name.into(),
                    title: name.into(),
                    html: format!("<div><b>{name}</b></div><div>Pick up seeds.</div>"),
                    modified,
                    ..Default::default()
                })
            });
        replace(&mut s, |_| false, rows);
        let mut rt = rune::Runtime::new(s, view, (393., 852.), rune::Env::new(true, 1.));
        rt.frame(0.);
        let top = |key| rt.find(key).unwrap().1;
        assert!(top("note-2") < top("note-0") && top("note-0") < top("note-1"));
        let elements = rt.elements();
        assert!(
            elements
                .iter()
                .any(|e| e.text.as_deref() == Some("Pick up seeds."))
        );
        assert!(
            elements
                .iter()
                .any(|e| e.text.as_deref() == Some("Undated"))
        );
    }

    #[test]
    fn protected_note_press_requests_original_without_starting_a_local_draft() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        let row = super::super::rich::read(sakina_apple::vault::NativeNote {
            id: "native".into(),
            title: "Plan".into(),
            html: "<div>Keep the attachment</div>".into(),
            files: vec![("file".into(), "plan.pdf".into())],
            ..Default::default()
        });
        replace(&mut s, |_| false, std::iter::once(row));
        notes::open(&mut s, 0).unwrap();
        s.scripted = true; // The native opener refuses scripted requests before contacting Notes.
        let mut rt = rune::Runtime::new(s, view, (1120., 780.), rune::Env::new(true, 1.));
        rt.frame(0.1);
        assert!(rt.find("edit-note").is_none());
        let (x, y) = rt.find("note-text-1").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.1);
        assert_eq!(rt.state.notice, "Finish the current request first.");
        assert!(!rt.state.notebook.editing());
    }

    #[test]
    fn table_uses_the_same_grid_and_write_destination() {
        use rune::{Env, Runtime};
        let temp = tempfile::tempdir().unwrap();
        let mut s = State::open(temp.path()).unwrap();
        let row=super::super::rich::read(sakina_apple::vault::NativeNote{
            id:"native".into(),title:"Orchard".into(),
            html:"<div><b>Orchard</b></div><table><tr><th>Tree</th><th>Fruit</th></tr><tr><td>Plum</td><td>3</td></tr></table>".into(),
            ..Default::default()
        });
        replace(&mut s, |_| false, std::iter::once(row));
        notes::open(&mut s, 0).unwrap();
        let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
        for key in ["edit-table-4", "grid-row"] {
            rt.frame(0.15);
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
        }
        rt.frame(0.1);
        assert!(rt.find("cell-2-0").is_some());
        let s = &mut rt.state;
        notes::recovery::flush(s).unwrap();
        assert!(s.notes.is_empty());
        assert_eq!(s.notebook.apple_original.as_ref().unwrap().id, "native");
        assert_eq!(
            super::super::rich::html(&s.body.text)
                .unwrap()
                .matches("<tr>")
                .count(),
            3
        );
    }
    #[test]
    fn first_success_explores_the_graph_refresh_returns_and_failures_stay_visible() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Today);
        graph_sample(&mut s);
        let mut tx = Tx::default();
        nav::select(&mut s, &mut tx, Page::Settings);
        s.settings = Settings::Apple;
        s.apple.link.first = true;
        s.apple.link.revision = Some(1);
        s.apple.day = Some(sakina_apple::Day {
            day: s.day(),
            scope: None,
            events: vec![],
        });
        s.apple.all_reminders = true;
        s.apple.link.error = Some("Read failed".into());
        complete(&mut s, &mut tx);
        assert!(s.page == Page::Settings);
        retry_notes(&mut s, &mut tx).unwrap();
        assert!(s.apple.link.pending.notes && !s.apple.link.pending.directory);
        s.apple.link.note_count = Some(2);
        s.apple.link.pending.notes = false;
        s.notice.clear();
        complete(&mut s, &mut tx);
        assert!(s.page == Page::Knowledge && s.panel.from.is_none());
        assert!(receipt(&s, Theme::new(false)).is_some());
        s.navigate(Page::Tasks);
        nav::select(&mut s, &mut tx, Page::Settings);
        s.settings = Settings::Apple;
        complete(&mut s, &mut tx);
        assert!(s.page == Page::Tasks && s.panel.from.is_none());
    }
    #[test]
    fn saved_reminders_recover_without_a_stale_notice() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Today);
        s.apple.link.started = true;
        s.apple.link.saved.reminders = true;
        let t = Theme::new(false);
        super::super::invalidate(&mut s, Service::Reminders, None);
        assert!(s.notice.is_empty() && receipt(&s, t).is_some());
        s.apple.apply(Records::AllReminders(vec![]));
        assert!(receipt(&s, t).is_none());
        super::super::invalidate(&mut s, Service::Reminders, Some("Read failed".into()));
        assert_eq!(s.notice, "Read failed");
    }

    #[test]
    fn restore_only_successful_reads_and_disconnect_without_copying_data() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Today);
        nav::select(&mut s, &mut Tx::default(), Page::Settings);
        s.settings = Settings::Apple;
        s.apple.link = Link {
            started: true,
            prompt: true,
            ..Default::default()
        };
        let mut tx = Tx::default();
        let (send, recv) = mpsc::channel();
        send.send(Err("Notes unavailable".into())).unwrap();
        s.apple.link.worker = Some(recv);
        assert!(poll(&mut s, &mut tx, true));
        assert!(s.apple.link.note_count.is_none());
        assert!(s.storage.read(KEY).unwrap().is_none());
        let rows = ["home", "work"].map(|list| Reminder {
            id: list.into(),
            list: list.into(),
            title: "Sample reminder".into(),
            due: None,
            all_day: false,
        });
        finish(&mut s, Records::AllReminders(rows.into())).unwrap();
        assert_eq!(s.apple.selected_reminders().count(), 2);
        assert_eq!(
            s.apple.link.saved,
            Access {
                reminders: true,
                notes: false,
                ..Default::default()
            }
        );
        let (send, recv) = mpsc::channel();
        send.send(Ok((
            vec![(
                Item {
                    kind: "Notes".into(),
                    id: "id".into(),
                    title: "Garden".into(),
                    ..Default::default()
                },
                "Sample text".into(),
            )],
            None,
        )))
        .unwrap();
        s.apple.link.worker = Some(recv);
        assert!(poll(&mut s, &mut tx, true));
        notes::reader::apple_library(&mut s, &mut tx).unwrap();
        assert!(s.library.reader.is_some());
        notes::reader::close(&mut s, &mut tx);
        assert_eq!(
            s.storage.read(KEY).unwrap().unwrap(),
            br#"{"reminders":true,"notes":true,"catalog":false,"directory":false}"#
        );
        assert!(s.notes.is_empty());
        let mut reopened = State::open(root.path()).unwrap();
        let mut tx = Tx::default();
        // A waiting worker holds the queue before any real system request.
        let (_send, recv) = mpsc::channel();
        reopened.apple.link.worker = Some(recv);
        assert!(!poll(&mut reopened, &mut tx, true));
        assert!(!reopened.apple.link.prompt);
        assert!(reopened.apple.link.pending.reminders && reopened.apple.link.pending.notes);
        stop(&mut s).unwrap();
        assert!(s.apple.link.note_count.is_none());
        assert_eq!(s.apple.selected_reminders().count(), 0);
        assert_eq!(
            s.storage.read(KEY).unwrap().unwrap(),
            br#"{"reminders":false,"notes":false,"catalog":false,"directory":false}"#
        );
    }
}
