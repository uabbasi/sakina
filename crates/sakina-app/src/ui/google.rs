//! Desktop Google sign-in and explicitly requested read-only previews.
//! Credentials, browser callbacks, metadata and workbooks are session-only.
use super::*;
use sakina_finance::tiller::{Sheet, Workbook, spreadsheet_id};
use sakina_google::{Client, Grant, Row, SOURCES, Source};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

#[derive(Default)]
pub(crate) struct Session {
    client: Option<Client>,
    requested: BTreeSet<Source>,
    grant: Option<Arc<Grant>>,
    pending: Option<Work>,
    pub(super) entries: BTreeMap<Source, Vec<Row>>,
    events: Option<(String, Vec<sakina_planner::Event>)>,
    choices: Vec<Sheet>,
    input: TextEdit,
    preview: Option<Workbook>,
    pub(super) current: Option<Workbook>,
    status: String,
}

enum Reply {
    SignedIn(Grant),
    Revoked,
    Metadata(Source, Vec<Row>),
    Calendar(String, Vec<sakina_planner::Event>),
    Sheets(Vec<Sheet>),
    Preview(Workbook),
}

struct Work {
    receiver: mpsc::Receiver<Outcome<Reply>>,
    active: Arc<AtomicBool>,
}
impl Drop for Work {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}
const POLL: Duration = Duration::from_millis(150);
fn run(
    s: &mut State,
    tx: &mut Tx,
    status: &str,
    operation: impl FnOnce(Arc<AtomicBool>) -> Outcome<Reply> + Send + 'static,
) -> Outcome {
    if s.demo || s.google.pending.is_some() {
        return Err("Wait for Google or cancel the current request.".into());
    }
    let (send, receiver) = mpsc::channel();
    let active = Arc::new(AtomicBool::new(true));
    let worker = Arc::clone(&active);
    rune::task::spawn("Sakina Google", move || {
        let _ = send.send(operation(worker));
    })
    .map_err(message)?;
    s.google.pending = Some(Work { receiver, active });
    s.google.status = status.into();
    tx.wake_after(POLL);
    Ok(())
}

impl Session {
    fn access(&self, source: Source) -> Outcome<Arc<Grant>> {
        self.grant
            .as_ref()
            .filter(|g| g.authorized(source) && !g.expired())
            .cloned()
            .ok_or_else(|| format!("Connect {} in Settings.", source.name()))
    }

    fn apply(&mut self, result: Outcome<Reply>) {
        self.pending = None;
        self.status = match result {
            Err(e) => e,
            Ok(Reply::SignedIn(grant)) => {
                let approved = SOURCES
                    .into_iter()
                    .filter(|s| grant.authorized(*s))
                    .map(Source::name)
                    .collect::<Vec<_>>()
                    .join(", ");
                self.grant = Some(Arc::new(grant));
                format!("Read access granted for {approved}.")
            }
            Ok(Reply::Revoked) => {
                *self = Self::default();
                "Access revoked.".into()
            }
            Ok(Reply::Metadata(source, rows)) => {
                let text = if rows.is_empty() {
                    format!("No readings from {}.", source.name())
                } else {
                    format!("{} refreshed.", source.name())
                };
                self.entries.insert(source, rows);
                text
            }
            Ok(Reply::Calendar(day, rows)) => {
                self.events = Some((day, rows));
                "Review your primary calendar before using it on Today.".into()
            }
            Ok(Reply::Sheets(rows)) => {
                self.choices = rows;
                "Choose a sheet or paste a link.".into()
            }
            Ok(Reply::Preview(book)) => {
                self.preview = Some(book);
                "Review the workbook before using it.".into()
            }
        };
    }
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let Some(work) = &s.google.pending else {
        return false;
    };
    let result = match work.receiver.try_recv() {
        Ok(r) => r,
        Err(mpsc::TryRecvError::Disconnected) => Err("Google request stopped.".into()),
        Err(mpsc::TryRecvError::Empty) => {
            tx.wake_after(POLL);
            return false;
        }
    };
    s.google.apply(result);
    true
}

fn choose(s: &mut State, tx: &mut Tx) -> Outcome {
    if s.demo {
        return Err("Exit the example before connecting.".into());
    }
    tx.pick_file(FileDialogOptions::default(), |s: &mut State, result, _| {
        if s.demo
            || s.page != Page::Settings
            || s.google.grant.is_some()
            || s.google.pending.is_some()
        {
            return;
        }
        let read = (|| {
            let Some(file) = result.map_err(message)? else {
                return Ok(());
            };
            let mut bytes = Vec::new();
            file.reader()
                .map_err(message)?
                .take(65537)
                .read_to_end(&mut bytes)
                .map_err(message)?;
            s.google.client = Some(Client::read(&bytes)?);
            s.google.status = "Desktop client selected. Choose access below.".into();
            Ok(())
        })();
        if let Err(e) = read {
            s.google.status = e;
        }
    });
    Ok(())
}

fn sign_in(s: &mut State, tx: &mut Tx) -> Outcome {
    if s.demo || s.google.pending.is_some() || s.google.grant.is_some() {
        return Err("Start a new Google session first.".into());
    }
    let client = s
        .google
        .client
        .as_ref()
        .ok_or("Choose a Google Desktop app client file.")?;
    let attempt = client.begin(&s.google.requested.iter().copied().collect::<Vec<_>>())?;
    tx.open_url(attempt.browser())
        .map_err(|_| "Could not open the system browser.")?;
    run(
        s,
        tx,
        "Waiting for Google sign-in in your browser…",
        move |active| {
            attempt
                .finish(|| active.load(Ordering::Acquire))
                .map(Reply::SignedIn)
        },
    )
}

fn refresh(s: &mut State, tx: &mut Tx, source: Source) -> Outcome {
    let grant = s.google.access(source)?;
    let local = s.day();
    let day = local.parse::<chrono::NaiveDate>().map_err(message)?;
    let zone = s.zone;
    run(s, tx, "Reading selected source…", move |_| {
        let rows = match source {
            Source::Calendar => {
                let events = grant
                    .calendar(day, zone)?
                    .into_iter()
                    .map(|e| sakina_planner::Event {
                        id: e.id,
                        title: e.title,
                        start: e.start,
                        end: e.end,
                        busy: e.busy,
                        all_day: e.all_day,
                        source: "Google Calendar".into(),
                    })
                    .collect();
                return Ok(Reply::Calendar(local, events));
            }
            Source::Drive => grant.files()?,
            Source::Gmail => grant.inbox()?,
            Source::Fitbit => grant
                .steps(day)?
                .map(|count| Row {
                    title: format!("{count} steps"),
                    detail: local,
                    link: None,
                })
                .into_iter()
                .collect(),
            Source::Tiller => return Ok(Reply::Sheets(grant.sheets()?)),
        };
        Ok(Reply::Metadata(source, rows))
    })
}

fn use_calendar(s: &mut State) -> Outcome {
    let (date, events) = s.google.events.clone().ok_or("Read the calendar first.")?;
    s.tick();
    if s.day() != date {
        return Err("Read today’s calendar again.".into());
    }
    let zone = s.zone.name().to_owned();
    s.update(|d, _| {
        d.google_calendar_zone = Some(zone);
        d.events.retain(|e| e.source != "Google Calendar");
        d.events.extend(events);
        d.covered_day = None;
        Ok(())
    })?;
    s.google.events = None;
    s.google.status = "Calendar saved. Confirm coverage in Sources before scheduling.".into();
    Ok(())
}

fn cancel(s: &mut State) -> Outcome {
    s.google.pending = None;
    s.google.status = "Stopped waiting for Google.".into();
    Ok(())
}

pub(super) fn settings(s: &State, t: Theme) -> El {
    if s.demo || cfg!(any(target_os = "ios", target_os = "android")) {
        return col();
    }
    let session = &s.google;
    let mut c=t.card().child(t.heading("Google connections"))
        .child(t.small("Read-only access for this session. Closing the app forgets credentials and previews. Calendar events you explicitly save remain on this device."));
    if !session.status.is_empty() {
        c = c.child(t.body(&session.status));
    }
    if session.pending.is_some() {
        return c.child(t.button("cancel-google", "Stop waiting", cancel));
    }
    let Some(grant) = &session.grant else {
        c = c.child(t.action("google-client", "Choose desktop client JSON", choose));
        if session.client.is_none() {
            return c;
        }
        for source in SOURCES {
            let description = match source {
                Source::Calendar => "Read events on calendars you own.",
                Source::Drive => "Read Drive metadata, including recent spreadsheet names.",
                Source::Gmail => {
                    "Read message metadata. Sakina requests the subject and sender for three inbox messages."
                }
                Source::Fitbit => "Read Google Health activity and fitness data for today's steps.",
                Source::Tiller => {
                    "Read Google Sheets. Sakina reads selected Tiller columns on request."
                }
            };
            let selected = session.requested.contains(&source);
            c = c
                .child(t.button(
                    format!("select-{source:?}"),
                    format!("{}{}", if selected { "✓ " } else { "" }, source.name()),
                    move |s| {
                        if !s.google.requested.remove(&source) {
                            s.google.requested.insert(source);
                        }
                        Ok(())
                    },
                ))
                .child(t.small(description));
        }
        return c.child(t.action("google-sign-in", "Continue in browser", sign_in));
    };
    if grant.expired() {
        c = c.child(t.small("Session expired. Disconnect and sign in again."));
    }
    for source in SOURCES
        .into_iter()
        .filter(|source| grant.authorized(*source))
    {
        if source == Source::Tiller {
            c = c.child(t.button("show-tiller", "Open Tiller in Finance", |s| {
                s.navigate(Page::Finance);
                Ok(())
            }));
            continue;
        }
        c = c.child(t.action(
            format!("refresh-{source:?}"),
            format!("Read {}", source.name()),
            move |s, tx| refresh(s, tx, source),
        ));
        if let Some(rows) = session.entries.get(&source) {
            for (i, r) in rows.iter().enumerate() {
                c = c.child(t.body(&r.title)).child(t.small(&r.detail));
                if let Some(link) = &r.link {
                    let url = link.clone();
                    c = c.child(t.action(
                        format!("drive-file-{i}"),
                        "Open in Drive",
                        move |_, tx| tx.open_url(&url).map_err(message),
                    ));
                }
            }
        }
    }
    if let Some((day, events)) = &session.events {
        c = c.child(t.heading(format!("{} events · {day}", events.len())));
        for e in events {
            c = c.child(t.body(format!(
                "{} · {}",
                if e.all_day {
                    "All day".into()
                } else {
                    s.time(e.start)
                },
                e.title
            )));
        }
        c=c.child(t.small("Saving replaces the previously saved Google Calendar events. Imported calendar files stay separate."))
            .child(t.button("save-calendar","Save calendar events",use_calendar));
    }
    c.child(
        t.button("google-disconnect", "Disconnect on this device", |s| {
            s.google = Session::default();
            Ok(())
        }),
    )
    .child(
        t.action("google-revoke", "Revoke access at Google", |s, tx| {
            let grant = s.google.grant.clone().ok_or("Connect first.")?;
            run(s, tx, "Revoking Google access…", move |_| {
                grant.revoke()?;
                Ok(Reply::Revoked)
            })
        }),
    )
}

fn load(s: &mut State, tx: &mut Tx, input: &str) -> Outcome {
    let id = spreadsheet_id(input)
        .ok_or("Paste a Google Sheets link or workbook ID.")?
        .to_owned();
    let grant = s.google.access(Source::Tiller)?;
    s.google.preview = None;
    run(s, tx, "Reading selected Tiller columns…", move |_| {
        grant.workbook(&id).map(Reply::Preview)
    })
}

pub(super) fn finance(s: &State, t: Theme) -> El {
    if s.demo || cfg!(any(target_os = "ios", target_os = "android")) {
        return col();
    }
    let session = &s.google;
    let mut c = t.card().child(t.heading("Tiller"));
    if session.access(Source::Tiller).is_err() {
        return c.child(t.button("configure-google", "Connect in Settings", |s| {
            s.navigate(Page::Settings);
            Ok(())
        }));
    }
    c = c
        .child(t.small(
            "Separate from CSV imports. This preview lasts until you disconnect or close the app.",
        ))
        .child(t.small(&session.status));
    if session.pending.is_some() {
        return c.child(t.button("cancel-tiller", "Stop waiting", cancel));
    }
    if let Some(book) = &session.preview {
        return c
            .child(t.body(&book.title))
            .child(t.small(format!(
                "{} transactions · {} balances",
                book.snapshot.transactions.len(),
                book.snapshot.balances.len()
            )))
            .child(t.button("use-tiller", "Use this workbook", |s| {
                s.google.current = s.google.preview.take();
                s.google.status = "Workbook selected.".into();
                Ok(())
            }))
            .child(t.button("skip-tiller", "Discard preview", |s| {
                s.google.preview = None;
                s.google.status.clear();
                Ok(())
            }));
    }
    if let Some(book) = &session.current {
        c = c.child(t.heading(&book.title));
        for m in book.snapshot.months().iter().rev().take(12) {
            c = c.child(t.body(format!(
                "{}  ·  {} income  ·  {} spending",
                m.date, m.income, m.expense
            )));
        }
        if let Some(latest) = book.snapshot.net_worth().last() {
            c = c.child(t.body(format!("{} net worth · {}", latest.net, latest.date)));
        }
        c = c.child(t.action("refresh-tiller", "Refresh workbook", |s, tx| {
            let id = s
                .google
                .current
                .as_ref()
                .ok_or("Select a workbook.")?
                .id
                .clone();
            load(s, tx, &id)
        }));
    }
    c = c
        .child(
            text_input(&session.input, TextStyle::new(15., 450.))
                .key("tiller-link")
                .label("Workbook link")
                .placeholder("Google Sheets link or ID", t.quiet)
                .h(44.)
                .w_full()
                .px(12.)
                .radius(10.)
                .fill(t.bg)
                .color(t.ink)
                .on_edit(|s: &mut State| &mut s.google.input),
        )
        .child(t.action("read-tiller", "Preview workbook", |s, tx| {
            let input = s.google.input.text.clone();
            load(s, tx, &input)
        }));
    if session.access(Source::Drive).is_ok() {
        c = c.child(
            t.action("list-tiller", "List recent spreadsheets", |s, tx| {
                refresh(s, tx, Source::Tiller)
            }),
        );
        for (i, sheet) in session.choices.iter().enumerate() {
            let id = sheet.id.clone();
            c = c.child(t.body(&sheet.name)).child(t.action(
                format!("sheet-{i}"),
                "Preview sheet",
                move |s, tx| load(s, tx, &id),
            ));
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    #[test]
    fn google_preview_and_credentials_never_enter_workspace() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.google.client=Some(Client::read(br#"{"installed":{"client_id":"demo.apps.googleusercontent.com","client_secret":"DEMO_MARKER"}}"#).unwrap());
        s.google.apply(Ok(Reply::Preview(Workbook {
            id: "private-sheet".into(),
            title: "Test".into(),
            snapshot: Default::default(),
        })));
        s.update(|d, _| {
            d.light = true;
            Ok(())
        })
        .unwrap();
        let bytes = std::fs::read_to_string(root.path().join("workspace.json")).unwrap();
        assert!(!bytes.contains("DEMO_MARKER") && !bytes.contains("private-sheet"));
        let saved = State::open(root.path()).unwrap();
        assert!(saved.google.client.is_none() && saved.google.preview.is_none());
    }
    #[test]
    fn empty_calendar_inventory_survives_restart_without_planning_permission() {
        use sakina_model::Kind;
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let manifest = sakina_modules::Manifest::read(include_bytes!(
            "../../../../examples/modules/week-in-review.json"
        ))
        .unwrap();
        s.modules
            .as_mut()
            .unwrap()
            .install(manifest, &[Kind::Task, Kind::CalendarEvent])
            .unwrap();
        let count = |state: &State| {
            let index = crate::ui::modules::project(state).unwrap();
            state.modules.as_ref().unwrap().render(&index)[1].count
        };
        s.google.apply(Ok(Reply::Calendar(s.day(), vec![])));
        assert_eq!(count(&s), None);
        use_calendar(&mut s).unwrap();
        assert_eq!(count(&s), Some(0));
        let mut reopened = State::open(root.path()).unwrap();
        assert!(reopened.data.covered_day.is_none());
        assert_eq!(count(&reopened), Some(0));
        reopened.data.rhythm.calendar = false;
        assert_eq!(count(&reopened), None);
    }

    #[test]
    fn google_calendar_preview_is_explicit_and_does_not_confirm_availability() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.google.apply(Ok(Reply::Calendar(
            s.day(),
            vec![sakina_planner::Event {
                id: "event".into(),
                title: "Test".into(),
                source: "Google Calendar".into(),
                start: s.now,
                end: None,
                busy: true,
                all_day: false,
            }],
        )));
        assert!(s.data.events.is_empty());
        use_calendar(&mut s).unwrap();
        assert!(s.data.covered_day.is_none());
        assert_eq!(
            State::open(root.path()).unwrap().data.events[0].title,
            "Test"
        );
    }
}
