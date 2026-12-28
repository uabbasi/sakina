use super::*;
use sakina_planner::Note;
use std::sync::{Arc, mpsc};

const KEY: &str = "apple-access.json";

#[derive(Debug, Default, Clone, Copy, serde::Deserialize, serde::Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Access {
    pub reminders: bool,
    pub notes: bool,
}

#[derive(Default)]
pub(super) struct Link {
    pub started: bool,
    pub saved: Access,
    pending: Access,
    prompt: bool,
    worker: Option<mpsc::Receiver<Outcome<Arc<Vec<Note>>>>>,
    notes: Option<Arc<Vec<Note>>>,
    error: Option<String>,
}

impl Session {
    pub(in crate::ui) fn notes(&self) -> Option<&Arc<Vec<Note>>> {
        self.link.notes.as_ref()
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

pub(in crate::ui) fn connect_all(s: &mut State, tx: &mut Tx) -> Outcome {
    if !enabled(s) || s.apple.job.is_some() || s.apple.link.worker.is_some() {
        return Err("Wait for the current request to finish.".into());
    }
    s.apple.link = Link {
        started: true,
        prompt: true,
        saved: s.apple.link.saved,
        pending: Access {
            reminders: true,
            notes: s.enabled(Page::Notes),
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
    s.apple.link = Link {
        started: true,
        ..Default::default()
    };
    s.apple.clear(Service::Reminders);
    let saved = remember(s, Access::default());
    disconnect(s, Service::Calendar)?;
    saved
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) -> bool {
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
    }
    if !s.enabled(Page::Notes) {
        s.apple.link.pending.notes = false;
        s.apple.link.worker = None;
        s.apple.link.notes = None;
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
            Ok(notes) => {
                s.apple.link.error = None;
                s.apple.link.notes = Some(notes);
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
            Err(e) => s.apple.link.error = Some(e),
        }
        return true;
    }
    if s.apple.job.is_some() {
        return false;
    }
    if std::mem::take(&mut s.apple.link.pending.reminders) {
        s.apple.clear(Service::Reminders);
        match if prompt {
            Read::AllReminders.start()
        } else {
            Read::resume_reminders()
        } {
            Ok(job) => s.apple.job = Some(job),
            Err(e) => s.notice = e.into(),
        }
    } else if std::mem::take(&mut s.apple.link.pending.notes) {
        let (send, recv) = mpsc::channel();
        match std::thread::Builder::new().spawn(move || {
            let result = sakina_apple::library_notes(prompt)
                .map(notes::reader::plain_notes)
                .map_err(message);
            let _ = send.send(result);
        }) {
            Ok(_) => s.apple.link.worker = Some(recv),
            Err(e) => s.apple.link.error = Some(message(e)),
        }
    } else {
        return false;
    }
    tx.wake_after(Duration::from_millis(100));
    true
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
        || link.notes.is_some()
        || link.saved != Access::default();
    let busy = a.job.is_some() || link.worker.is_some() || link.pending != Access::default();
    let mut actions = row().gap(10.).w_full().flex_wrap().items_center();
    if busy {
        actions = actions.child(
            t.body(if link.prompt {
                "Connecting… Check for a Mac permission prompt."
            } else {
                "Refreshing Apple…"
            })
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
    if connected || busy {
        actions = actions.child(t.button("apple-disconnect", "Disconnect Apple", stop));
    }
    page = page
        .child(t.body(if connected {
            "Refresh to see changes from all three apps. Your originals stay in Apple’s apps."
        } else {
            "Allow access when your Mac asks. Your originals stay in Apple’s apps."
        }))
        .child(actions);
    let section =
        |title: &str, scope: &str| col().gap(6.).child(t.heading(title)).child(t.small(scope));
    let mut calendar = section(
        "Calendar",
        if s.data.rhythm.calendar {
            "See events from all calendars in Today."
        } else {
            "Read today’s events from all calendars. Calendar is hidden in Today."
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
    } else if link.prompt || s.data.apple_calendar {
        calendar = calendar.child(t.body("Calendar unavailable. Check access and try again."));
    }
    let mut reminders = section(
        "Reminders",
        "Unfinished reminders from all lists appear in Tasks.",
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
    } else if !link.pending.reminders && (link.prompt || link.saved.reminders) {
        reminders = reminders.child(t.body("Reminders unavailable. Check access and try again."));
    }
    let mut notes = section(
        "Notes",
        "Browse and search all unlocked notes as plain text in Library → Apple Notes.",
    );
    if !s.enabled(Page::Notes) {
        notes = notes.child(t.small("Notes is turned off in this workspace."));
    } else if let Some(rows) = a.notes() {
        let label = match rows.len() {
            0 => "No unlocked notes".into(),
            1 => "1 unlocked note".into(),
            n => format!("{n} unlocked notes"),
        };
        notes = notes.child(
            t.body(format!("Connected · {label}"))
                .color(t.accent)
                .key("apple-notes-status"),
        );
        if !rows.is_empty() {
            notes = notes.child(row().child(t.action(
                "apple-browse",
                "Browse Apple Notes  ›",
                notes::reader::apple_library,
            )));
        }
    } else if link.worker.is_some() {
        notes = notes.child(t.body("Reading Apple Notes…"));
    } else if let Some(e) = &link.error {
        notes = notes.child(t.body(e).wrap_anywhere());
    }
    page.child(views::service(t, &nav::CALENDAR, calendar))
        .child(views::service(t, &nav::TASKS, reminders))
        .child(views::service(t, &nav::NOTES, notes))
        .child(t.small("Manage Mac permissions in System Settings → Privacy & Security."))
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert!(poll(&mut s, &mut tx));
        assert!(s.apple.notes().is_none());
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
                notes: false
            }
        );
        let (send, recv) = mpsc::channel();
        send.send(Ok(notes::reader::plain_notes(vec![(
            "Garden".into(),
            "Sample text".into(),
        )])))
        .unwrap();
        s.apple.link.worker = Some(recv);
        assert!(poll(&mut s, &mut tx));
        notes::reader::apple_library(&mut s, &mut tx).unwrap();
        assert!(s.library.reader.is_some());
        notes::reader::close(&mut s, &mut tx);
        assert_eq!(
            s.storage.read(KEY).unwrap().unwrap(),
            br#"{"reminders":true,"notes":true}"#
        );
        assert!(s.notes.is_empty());
        let mut reopened = State::open(root.path()).unwrap();
        let mut tx = Tx::default();
        // A waiting worker holds the queue before any real system request.
        let (_send, recv) = mpsc::channel();
        reopened.apple.link.worker = Some(recv);
        assert!(!poll(&mut reopened, &mut tx));
        assert!(!reopened.apple.link.prompt);
        assert!(reopened.apple.link.pending.reminders && reopened.apple.link.pending.notes);
        stop(&mut s).unwrap();
        assert!(s.apple.notes().is_none());
        assert_eq!(s.apple.selected_reminders().count(), 0);
        assert_eq!(
            s.storage.read(KEY).unwrap().unwrap(),
            br#"{"reminders":false,"notes":false}"#
        );
    }
}
