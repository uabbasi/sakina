//! Desktop Google sign-in and explicitly requested read-only previews.
//! Previews are session-only. Remembering sign-in requires a separate Keychain opt-in.
use super::*;
use sakina_finance::tiller::{Sheet, Workbook, spreadsheet_id};
use sakina_google::{Client, Contact, ContactPage, Grant, Row, SOURCES, Source};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io::Read,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

mod discovery;
#[cfg(target_os = "macos")]
mod keychain;

pub(super) use discovery::people;

struct Selection(BTreeSet<Source>);
impl Default for Selection {
    fn default() -> Self {
        Self(BTreeSet::from([Source::Calendar]))
    }
}

#[derive(Default)]
pub(crate) struct Session {
    client: Option<Client>,
    client_invalid: bool,
    requested: Selection,
    advanced: bool,
    contacts: Option<ContactPage>,
    people: Option<Outcome<discovery::Preview>>,
    queue: VecDeque<Source>,
    failures: BTreeMap<Source, String>,
    #[cfg(target_os = "macos")]
    keychain: keychain::Storage,
    grant: Option<Arc<Grant>>,
    pending: Option<Work>,
    pub(super) entries: BTreeMap<Source, Vec<Row>>,
    events: Option<(String, chrono_tz::Tz, Vec<sakina_planner::Event>)>,
    // Session-only, also after an explicit copy to Today. Never reconstruct
    // this preview from an imported or previous account's workspace.
    for_graph: Option<(String, chrono_tz::Tz, Vec<sakina_planner::Event>)>,
    choices: Vec<Sheet>,
    input: TextEdit,
    preview: Option<Workbook>,
    pub(super) current: Option<Workbook>,
    status: String,
}

enum Reply {
    SignedIn(Grant),
    #[cfg(target_os = "macos")]
    NoLogin,
    #[cfg(target_os = "macos")]
    Saved,
    Disconnected,
    Contacts(ContactPage),
    People(discovery::Preview),
    Revoked,
    Metadata(Source, Vec<Row>),
    Calendar(String, chrono_tz::Tz, Vec<sakina_planner::Event>),
    Sheets(Vec<Sheet>),
    Preview(Workbook),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Job {
    Read(Source),
    People(sakina_google::PeopleSources),
    SignIn,
    #[cfg(target_os = "macos")]
    Restore,
    #[cfg(target_os = "macos")]
    Save,
    Disconnect,
}
impl Job {
    fn cancellable(self) -> bool {
        matches!(self, Self::SignIn | Self::Read(_) | Self::People(_))
    }
}

struct Work {
    job: Job,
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
    job: Job,
    operation: impl FnOnce(Arc<AtomicBool>) -> Outcome<Reply> + Send + 'static,
) -> Outcome {
    if !available(s) || s.google.pending.is_some() {
        return Err("Wait for Google or cancel the current request.".into());
    }
    let (send, receiver) = mpsc::channel();
    let active = Arc::new(AtomicBool::new(true));
    let worker = Arc::clone(&active);
    rune::task::spawn("Sakina Google", move || {
        let _ = send.send(operation(worker));
    })
    .map_err(message)?;
    s.google.pending = Some(Work {
        receiver,
        active,
        job,
    });
    s.google.status = status.into();
    tx.wake_after(POLL);
    Ok(())
}

impl Session {
    fn quick_choice(&self) -> bool {
        #[cfg(target_os = "macos")]
        if self.keychain.remember || self.keychain.retry_needed() {
            return false;
        }
        self.client.is_none()
            && !self.client_invalid
            && self.grant.is_none()
            && self.pending.is_none()
            && self.requested.0 == BTreeSet::from([Source::Calendar])
    }

    pub(super) fn graph_events(
        &self,
        today: &str,
        zone: chrono_tz::Tz,
    ) -> &[sakina_planner::Event] {
        if self.access(Source::Calendar).is_err()
            || self.pending.is_some()
            || self.failures.contains_key(&Source::Calendar)
        {
            return &[];
        }
        self.events
            .as_ref()
            .or(self.for_graph.as_ref())
            .filter(|(day, tz, _)| day == today && *tz == zone)
            .map_or(&[], |(_, _, events)| events.as_slice())
    }

    pub(crate) fn contacts(&self) -> &[Contact] {
        if self.access(Source::Contacts).is_err()
            || self.pending.is_some()
            || self.failures.contains_key(&Source::Contacts)
        {
            return &[];
        }
        self.contacts.as_ref().map_or(&[], |page| &page.contacts)
    }
    pub(crate) fn connected(&self) -> bool {
        self.grant.as_ref().is_some_and(|g| !g.expired())
    }
    fn access(&self, source: Source) -> Outcome<Arc<Grant>> {
        self.grant
            .as_ref()
            .filter(|g| g.authorized(source) && !g.expired())
            .cloned()
            .ok_or_else(|| format!("Connect {} in Settings.", source.name()))
    }

    /// Drop stale previews and stop using fields from old scopes before
    /// refresh. The person's own client file and source choices stay.
    fn expire(&mut self) {
        let old = std::mem::take(self);
        self.client = old.client;
        self.requested = old.requested;
        self.advanced = old.advanced;
        #[cfg(target_os = "macos")]
        if !old.keychain.saved() {
            self.keychain.session_only();
        }
        self.status = "Google session expired. Connect again.".into();
    }

    fn apply(&mut self, result: Outcome<Reply>) {
        if let Some(work) = self.pending.take() {
            if matches!(work.job, Job::People(_) | Job::Read(_))
                && let Err(error) = &result
                && sakina_google::access_lost(error)
            {
                // Revocation withdraws every preview, including people and the graph.
                #[cfg(target_os = "macos")]
                let saved = std::mem::take(&mut self.keychain);
                *self = Self::default();
                #[cfg(target_os = "macos")]
                self.keychain.invalidated(saved);
                self.status = error.clone();
                return;
            }
            if let Job::Read(source) = work.job {
                if let Err(error) = &result {
                    if matches!(source, Source::Calendar | Source::Gmail) {
                        self.people = None;
                    }
                    self.failures.insert(source, error.clone());
                } else {
                    self.failures.remove(&source);
                }
            }
            if matches!(work.job, Job::People(_))
                && let Err(error) = &result
            {
                self.people = Some(Err(error.clone()));
            }
            #[cfg(target_os = "macos")]
            self.keychain.completed(work.job, &result);
        }
        self.status = match result {
            Err(e) => e,
            Ok(Reply::SignedIn(grant)) => {
                self.events = None;
                self.for_graph = None;
                self.people = None;
                self.contacts = None;
                let approved = SOURCES
                    .into_iter()
                    .filter(|s| grant.authorized(*s))
                    .map(Source::name)
                    .collect::<Vec<_>>()
                    .join(", ");
                self.queue = [Source::Calendar, Source::Contacts, Source::Gmail]
                    .into_iter()
                    .filter(|s| grant.authorized(*s))
                    .collect();
                self.grant = Some(Arc::new(grant));
                format!("Read access granted for {approved}.")
            }
            #[cfg(target_os = "macos")]
            Ok(Reply::NoLogin) => String::new(),
            #[cfg(target_os = "macos")]
            Ok(Reply::Saved) => "Saved sign-in in Keychain.".into(),
            Ok(Reply::Disconnected) => {
                *self = Self::default();
                "Disconnected on this device.".into()
            }
            Ok(Reply::People(preview)) => {
                self.people = Some(Ok(preview));
                String::new()
            }
            Ok(Reply::Contacts(page)) => {
                let count = page.contacts.len();
                self.contacts = Some(page);
                format!("{count} Google contacts in this preview.")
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
            Ok(Reply::Calendar(day, zone, rows)) => {
                self.events = Some((day, zone, rows));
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
    if !available(s) {
        return false;
    }
    let mut changed = discovery::expire(s);
    if let Some(work) = &s.google.pending {
        let result = match work.receiver.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Disconnected) => Err("Google request stopped.".into()),
            Err(mpsc::TryRecvError::Empty) => {
                tx.wake_after(POLL);
                return false;
            }
        };
        if s.page == Page::Welcome {
            match &result {
                Ok(
                    Reply::Calendar(..)
                    | Reply::Contacts(_)
                    | Reply::Metadata(..)
                    | Reply::People(_),
                ) => s.measure(crate::study::Event::SourceReady),
                Err(_) => s.measure(crate::study::Event::Retry),
                _ => {}
            }
        }
        s.google.apply(result);
        changed = true;
    }
    if s.google.grant.is_some() && !s.google.connected() {
        s.google.expire();
        changed = true;
    }
    #[cfg(target_os = "macos")]
    if keychain::poll(s, tx) {
        return true;
    }
    if let Some(source) = s.google.queue.pop_front() {
        if let Err(error) = refresh(s, tx, source) {
            s.google.status = error;
            tx.wake_after(POLL);
        }
        return true;
    }
    changed
}

fn choose(s: &mut State, tx: &mut Tx) -> Outcome {
    if !available(s) {
        return Err("Google sign-in is unavailable.".into());
    }
    let page = s.page;
    tx.pick_file(
        FileDialogOptions::default(),
        move |s: &mut State, result, _| {
            if !available(s)
                || s.page != page
                || s.google.grant.is_some()
                || s.google.pending.is_some()
            {
                return;
            }
            let read = (|| {
                let Some(file) = result.map_err(|_| "Could not open the selected client file.")?
                else {
                    return Ok(());
                };
                s.google.client = Some(read_client(
                    file.reader()
                        .map_err(|_| "Could not read the selected client file.")?,
                )?);
                s.google.client_invalid = false;
                s.google.status = "Desktop client selected. Choose access below.".into();
                Ok(())
            })();
            if let Err(e) = read {
                // An invalid custom client must never fall back to another identity.
                s.google.client = None;
                s.google.client_invalid = true;
                s.google.status = e;
            }
        },
    );
    Ok(())
}

fn read_client(reader: impl Read) -> Outcome<Client> {
    let mut bytes = Vec::new();
    reader
        .take(65537)
        .read_to_end(&mut bytes)
        .map_err(|_| "Could not read the client file.")?;
    Client::read(&bytes)
}

fn app_client(executable: &std::path::Path) -> Option<std::path::PathBuf> {
    let bin = executable.parent()?;
    let contents = bin.parent()?;
    if bin.ends_with("MacOS") && contents.ends_with("Contents") {
        Some(contents.join("Resources").join("SakinaGoogleClient.json"))
    } else {
        None
    }
}

fn available(s: &State) -> bool {
    !s.demo && !s.scripted && !s.blocked && s.enabled(Page::Sources)
}

fn client_path() -> Option<std::path::PathBuf> {
    // A signed bundle must never silently inherit a different app identity.
    let executable = std::env::current_exe().ok()?;
    app_client(&executable)
        .or_else(|| std::env::var_os("SAKINA_GOOGLE_CLIENT_FILE").map(Into::into))
}

pub(crate) fn configured(s: &State) -> bool {
    available(s)
        && !s.google.client_invalid
        && (s.google.client.is_some() || client_path().is_some_and(|p| p.is_file()))
}

/// The shortcut always requests Calendar alone with the packaged identity.
/// Custom clients, remembered sign-in and additional services need the full form.
pub(crate) fn quick_available(s: &State) -> bool {
    s.google.quick_choice() && configured(s)
}

pub(crate) fn quick_connect(s: &mut State, tx: &mut Tx) -> Outcome {
    if !quick_available(s) {
        return Err("Review your Google services and sign-in settings first.".into());
    }
    connect(s, tx)
}

fn default_client() -> Outcome<Client> {
    let path = client_path();
    let missing = "Sakina’s Google sign-in is missing from this build. Use Advanced to choose your own client or install a configured build.";
    let file = std::fs::File::open(path.ok_or(missing)?).map_err(|_| missing)?;
    read_client(file).map_err(|_| {
        "Sakina’s Google sign-in is misconfigured. Try Advanced or install a configured build."
            .into()
    })
}

pub(crate) fn connect(s: &mut State, tx: &mut Tx) -> Outcome {
    if !available(s) || s.google.pending.is_some() || s.google.grant.is_some() {
        return Err("Start a new Google session first.".into());
    }
    #[cfg(target_os = "macos")]
    if s.google.keychain.retry_needed() {
        return Err("Retry or disconnect your saved connection first.".into());
    }
    if s.google.client_invalid {
        return Err("Choose a valid client or clear your selection first.".into());
    }
    let sources = s.google.requested.0.iter().copied().collect::<Vec<_>>();
    if sources.is_empty() {
        return Err("Choose at least one Google service.".into());
    }
    let client = match &s.google.client {
        Some(own) => own.clone(),
        None => default_client()?,
    };
    #[cfg(target_os = "macos")]
    let attempt = if s.google.keychain.remember {
        client.begin_remembered(&sources)?
    } else {
        client.begin(&sources)?
    };
    #[cfg(not(target_os = "macos"))]
    let attempt = client.begin(&sources)?;
    let url = attempt.browser().to_owned();
    run(
        s,
        tx,
        "Waiting for Google sign-in in your browser…",
        Job::SignIn,
        move |active| {
            attempt
                .finish(|| active.load(Ordering::Acquire))
                .map(Reply::SignedIn)
        },
    )?;
    // Host dispatch happens after this frame. A failure for a cancelled
    // attempt must never close a later sign-in or leak its URL to logs.
    let work = s.google.pending.as_ref().ok_or("Sign-in stopped.")?;
    let active = Arc::clone(&work.active);
    const BROWSER: &str =
        "Could not open the system browser. Check your default browser and try again.";
    tx.open_url_redacted_then(&url, move |s: &mut State, result, _| {
        if result.is_err() && active.load(Ordering::Acquire) {
            s.google.pending = None;
            s.google.status = BROWSER.into();
        }
    })
    .map_err(|_| {
        s.google.pending = None;
        s.google.status = BROWSER.into();
        BROWSER.to_owned()
    })
}

fn refresh(s: &mut State, tx: &mut Tx, source: Source) -> Outcome {
    let grant = s.google.access(source)?;
    let local = s.day();
    let day = local.parse::<chrono::NaiveDate>().map_err(message)?;
    let zone = s.zone;
    run(
        s,
        tx,
        "Reading selected source…",
        Job::Read(source),
        move |active| {
            let grant = grant.while_active(&active);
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
                    return Ok(Reply::Calendar(local, zone, events));
                }
                Source::Contacts => return Ok(Reply::Contacts(grant.contacts(None)?)),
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
        },
    )
}

fn use_calendar(s: &mut State) -> Outcome {
    s.tick();
    if !available(s)
        || s.google.failures.contains_key(&Source::Calendar)
        || s.google.pending.is_some()
        || s.google.grant.as_ref().is_some_and(|g| g.expired())
    {
        return Err("Refresh Google Calendar before saving.".into());
    }
    let (date, preview_zone, events) = s.google.events.clone().ok_or("Read the calendar first.")?;
    if s.day() != date || s.zone != preview_zone {
        return Err("Read today’s calendar again.".into());
    }
    let zone = s.zone.name().to_owned();
    s.update(|d, _| {
        d.google_calendar_zone = Some(zone);
        d.events.retain(|e| e.source != "Google Calendar");
        d.events.extend(events);
        d.covered_day = Some(date);
        Ok(())
    })?;
    invalidate_graph(s);
    s.google.for_graph = s.google.events.take();
    s.google.status = "Calendar saved. Today uses these events for time suggestions.".into();
    Ok(())
}

fn cancel(s: &mut State) -> Outcome {
    if s.google
        .pending
        .as_ref()
        .is_some_and(|w| !w.job.cancellable())
    {
        return Err("Wait for Google to finish.".into());
    }
    if let Some(Job::Read(source)) = s.google.pending.as_ref().map(|w| w.job) {
        if matches!(source, Source::Calendar | Source::Gmail) {
            s.google.people = None;
        }
        s.google
            .failures
            .insert(source, "Refresh cancelled.".into());
    }
    s.google.queue.clear();
    s.google.pending = None;
    s.google.status = "Stopped waiting for Google.".into();
    Ok(())
}

fn disconnect(s: &mut State, tx: &mut Tx, revoke: bool) -> Outcome {
    s.google.people = None;
    #[cfg(target_os = "macos")]
    if s.google.keychain.saved() || s.google.keychain.retry_needed() {
        return keychain::disconnect(s, tx, revoke);
    }
    if revoke {
        let grant = s.google.grant.clone().ok_or("Connect first.")?;
        run(
            s,
            tx,
            "Revoking Google access…",
            Job::Disconnect,
            move |_| {
                grant.revoke()?;
                Ok(Reply::Revoked)
            },
        )
    } else {
        s.google.apply(Ok(Reply::Disconnected));
        Ok(())
    }
}

fn disconnect_buttons(c: El, t: Theme) -> El {
    c.child(t.action("google-disconnect","Disconnect on this device",|s,tx|disconnect(s,tx,false)))
     .child(t.action("google-revoke","Revoke access at Google",|s,tx|disconnect(s,tx,true)))
     .child(t.small("Disconnect clears sign-in and previews. Saved calendar copies stay in your workspace. Revoking at Google can also affect other apps using the same project."))
}

fn controls(s: &State, t: Theme, mut c: El) -> El {
    let session = &s.google;
    let ready = configured(s);
    if !ready && !session.client_invalid {
        c=c.child(t.small("This build needs a Google client. Choose one from your own project in Advanced, or skip Google for now."));
    }
    c=c.child(t.small("Choose what to preview after sign-in. Google handles your password in your browser. Sakina requests read access only."));
    for source in SOURCES {
        let description = match source {
            Source::Calendar => {
                "Events on calendars you own. Preview today on your primary calendar."
            }
            Source::Contacts => {
                "Contact list access. Preview 20 names, addresses and organizations at a time."
            }
            Source::Gmail => {
                "Message metadata access. Preview the sender and subject of three inbox messages."
            }
            Source::Drive => "Read Drive metadata, including recent spreadsheet names.",
            Source::Fitbit => "Read Google Health activity and fitness data for today’s steps.",
            Source::Tiller => continue,
        };
        if !session.advanced
            && !matches!(source, Source::Calendar | Source::Contacts | Source::Gmail)
            && !session.requested.0.contains(&source)
        {
            continue;
        }
        let selected = session.requested.0.contains(&source);
        c = c
            .child(t.button(
                format!("select-{source:?}"),
                format!("{}{}", if selected { "✓ " } else { "" }, source.name()),
                move |s| {
                    if !s.google.requested.0.remove(&source) {
                        s.google.requested.0.insert(source);
                    }
                    Ok(())
                },
            ))
            .child(t.small(description));
    }
    #[cfg(target_os = "macos")]
    {
        c=c.child(t.button("google-remember",if session.keychain.remember{"✓ Keep me signed in on this Mac"}else{"Keep me signed in on this Mac"}, |s|{
            s.google.keychain.remember = !s.google.keychain.remember;
            Ok(())
        })).child(t.small("Optional. Save credentials in Keychain and refresh these previews when you return."));
    }
    #[cfg(not(target_os = "macos"))]
    {
        c = c.child(t.small("This sign-in ends when you quit."));
    }
    if session.client.is_some() || session.client_invalid {
        c = c
            .child(t.small(if session.client_invalid {
                "Your selected client is unavailable."
            } else {
                "Using your own Google Desktop client."
            }))
            .child(t.button(
                "google-default-client",
                if client_path().is_some_and(|p| p.is_file()) {
                    "Use Sakina’s client"
                } else {
                    "Clear selected client"
                },
                |s| {
                    s.google.client = None;
                    s.google.client_invalid = false;
                    s.google.status.clear();
                    Ok(())
                },
            ));
    }
    if ready {
        if session.requested.0.is_empty() {
            c = c.child(t.small("Select a service to sign in."));
        } else {
            let action = if quick_available(s) {
                quick_connect
            } else {
                connect
            };
            c = c.child(t.action("google-sign-in", "Continue with Google", action));
        }
    }
    c = c.child(t.button(
        "google-advanced",
        if session.advanced {
            "Hide advanced options"
        } else {
            "Advanced · More services and setup"
        },
        |s| {
            s.google.advanced = !s.google.advanced;
            Ok(())
        },
    ));
    if session.advanced || !ready {
        c=c.child(t.heading("Advanced · Your own Google client"))
           .child(t.small("Choose the OAuth client JSON for a Desktop app. Enable the APIs for the services you select. An API key alone cannot sign in."))
           .child(t.action("google-client","Choose desktop client JSON",choose))
           .child(t.action("google-console","Open Google Cloud credentials",|_,tx|tx.open_url("https://console.cloud.google.com/apis/credentials").map_err(|_|"Could not open Google Cloud.".into())));
    }
    c
}

/// A sign-in can show a live agenda without writing the calendar into
/// workspace.json or treating it as proof of complete availability.
pub(super) fn today(s: &State, t: Theme, agenda: El) -> El {
    if !available(s)
        || !s.data.rhythm.calendar
        || s.google.access(Source::Calendar).is_err()
        || s.google.pending.is_some()
        || s.google.failures.contains_key(&Source::Calendar)
    {
        return agenda;
    }
    let Some((day, zone, events)) = &s.google.events else {
        return agenda;
    };
    if day != &s.day() || *zone != s.zone {
        return agenda;
    }
    let mut agenda=agenda.child(t.heading("Google Calendar preview"))
        .child(t.small("Primary calendar · To include these events in planning, review and save them in Google settings."));
    let mut count = 0;
    for event in events
        .iter()
        .filter(|event| event.all_day || event.end.unwrap_or(event.start) >= s.now)
        .take(3)
    {
        let time = if event.all_day {
            "All day".into()
        } else {
            s.time(event.start)
        };
        agenda = agenda.child(t.body(format!("{time} · {}", event.title)));
        count += 1;
    }
    if count == 0 {
        agenda = agenda.child(t.small("No more events today."));
    }
    agenda.child(
        t.button("google-review-today", "Review Google Calendar", |s| {
            onboarding::google_options(s);
            Ok(())
        }),
    )
}

pub(super) fn settings(s: &State, t: Theme) -> El {
    if !available(s) {
        return col();
    }
    let session = &s.google;
    let mut c = t.card().child(t.heading("Google connections"));
    if !session.status.is_empty() {
        c = c.child(t.body(&session.status));
    }
    if let Some(work) = &session.pending {
        return if work.job.cancellable() {
            c.child(t.button("cancel-google", "Stop waiting", cancel))
        } else {
            c
        };
    }
    #[cfg(target_os = "macos")]
    if session.keychain.retry_needed() {
        return disconnect_buttons(
            c.child(t.action("google-retry", "Retry saved sign-in", keychain::restore)),
            t,
        );
    }
    let Some(grant) = &session.grant else {
        return controls(s, t, c);
    };
    #[cfg(target_os = "macos")]
    {
        c = c.child(t.small(session.keychain.summary()));
    }
    #[cfg(not(target_os = "macos"))]
    {
        c = c.child(t.small("Sign-in and previews last until you disconnect or quit."));
    }
    let names = SOURCES
        .into_iter()
        .filter(|source| grant.authorized(*source))
        .map(Source::name)
        .collect::<Vec<_>>()
        .join(", ");
    c = c.child(t.small(format!(
        "Google granted read access for {names}. Disconnect to switch accounts or change services."
    )));
    if !session.connected() {
        return disconnect_buttons(
            c.child(t.small("Session expired. Disconnect and sign in again.")),
            t,
        );
    }
    for (source, error) in &session.failures {
        c = c.child(t.small(format!(
            "{} · {error} Earlier previews may be out of date.",
            source.name()
        )));
    }
    for source in SOURCES
        .into_iter()
        .filter(|source| grant.authorized(*source))
    {
        if source == Source::Tiller {
            continue;
        }
        c = c.child(t.action(
            format!("refresh-{source:?}"),
            format!("Read {}", source.name()),
            move |s, tx| refresh(s, tx, source),
        ));
        if source == Source::Contacts {
            if let Some(page) = &session.contacts
                && !session.failures.contains_key(&source)
            {
                if page.contacts.is_empty() {
                    c = c.child(t.small("No contacts on this page."));
                }
                for contact in session.contacts() {
                    c = c.child(t.body(&contact.name));
                    if let Some(email) = &contact.email {
                        c = c.child(t.small(email));
                    }
                    if let Some(org) = &contact.organization {
                        c = c.child(t.small(format!("Organization · {org}")));
                    }
                }
                if page.next.is_some() {
                    c = c.child(t.action("google-contacts-next", "Next contacts", |s, tx| {
                        let grant = s.google.access(Source::Contacts)?;
                        let token = s
                            .google
                            .contacts
                            .as_ref()
                            .and_then(|p| p.next.clone())
                            .ok_or("Refresh contacts first.")?;
                        run(
                            s,
                            tx,
                            "Reading contacts…",
                            Job::Read(Source::Contacts),
                            move |active| {
                                Ok(Reply::Contacts(
                                    grant.while_active(&active).contacts(Some(&token))?,
                                ))
                            },
                        )
                    }));
                }
            }
            continue;
        }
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
    if let Some((day, zone, events)) = &session.events {
        if *zone != s.zone || day != &s.day() || session.failures.contains_key(&Source::Calendar) {
            return disconnect_buttons(
                c.child(t.small("Refresh Calendar for the current day and time zone.")),
                t,
            );
        }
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
    disconnect_buttons(c, t)
}

fn load(s: &mut State, tx: &mut Tx, input: &str) -> Outcome {
    let id = spreadsheet_id(input)
        .ok_or("Paste a Google Sheets link or workbook ID.")?
        .to_owned();
    let grant = s.google.access(Source::Tiller)?;
    s.google.preview = None;
    run(
        s,
        tx,
        "Reading selected Tiller columns…",
        Job::Read(Source::Tiller),
        move |active| {
            grant
                .while_active(&active)
                .workbook(&id)
                .map(Reply::Preview)
        },
    )
}

pub(super) fn finance(s: &State, t: Theme) -> El {
    if !available(s) {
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
            t.field(&session.input, "tiller-link", "Workbook link")
                .placeholder("Google Sheets link or ID", t.quiet)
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
    fn bundled_desktop_client_path_and_default_scope_are_explicit() {
        use std::path::Path;
        let app = Path::new("/Applications/Sakina Rune.app/Contents/MacOS/Sakina");
        assert_eq!(
            app_client(app).unwrap(),
            Path::new("/Applications/Sakina Rune.app/Contents/Resources/SakinaGoogleClient.json")
        );
        assert!(app_client(Path::new("/tmp/target/debug/sakina-app")).is_none());
        assert!(app_client(Path::new("/tmp/MacOS/Sakina")).is_none());
        let s = Session::default();
        assert_eq!(s.requested.0, BTreeSet::from([Source::Calendar]));
        assert!(s.client.is_none() && !s.advanced && !s.connected());
        assert!(read_client(&b"{}"[..]).is_err());
        assert!(read_client(&vec![0; 65537][..]).is_err());
        assert!(
            read_client(&br#"{"web":{"client_id":"wrong.apps.googleusercontent.com"}}"#[..])
                .is_err()
        );
        #[cfg(target_os = "macos")]
        assert!(!s.keychain.remember);
    }

    #[test]
    fn an_expired_sign_in_keeps_the_custom_client_and_drops_previews() {
        let mut s = Session {
            client: Client::read(
                br#"{"installed":{"client_id":"demo.apps.googleusercontent.com"}}"#,
            )
            .ok(),
            advanced: true,
            ..Default::default()
        };
        s.entries.insert(Source::Gmail, vec![]);
        s.expire();
        assert!(s.client.is_some() && s.advanced && s.entries.is_empty());
        assert!(s.status.contains("expired"));
    }

    #[test]
    fn configured_custom_client_is_ignored_in_demo_and_when_sources_off() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let client = || {
            Client::read(br#"{"installed":{"client_id":"demo.apps.googleusercontent.com"}}"#)
                .unwrap()
        };
        s.google.client = Some(client());
        assert!(configured(&s));
        s.google.client_invalid = true;
        assert!(!configured(&s));
        s.google.client_invalid = false;
        s.set_plugin("sources", false).unwrap();
        s.google.client = Some(client());
        assert!(!configured(&s));
        s.set_plugin("sources", true).unwrap();
        s.demo = true;
        assert!(!configured(&s));
        s.demo = false;
        s.scripted = true;
        assert!(!configured(&s));
    }

    #[test]
    fn cancelled_read_cannot_publish_a_late_page_or_read_another_service() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let (tx, receiver) = mpsc::channel();
        let active = Arc::new(AtomicBool::new(true));
        s.google.pending = Some(Work {
            job: Job::Read(Source::Contacts),
            receiver,
            active: active.clone(),
        });
        s.google.queue.push_back(Source::Gmail);
        cancel(&mut s).unwrap();
        assert!(!active.load(Ordering::Acquire));
        assert!(
            tx.send(Ok(Reply::Contacts(ContactPage {
                contacts: vec![],
                next: None
            })))
            .is_err()
        );
        assert!(s.google.queue.is_empty() && s.google.contacts.is_none());
    }

    #[test]
    fn contact_preview_is_temporary_and_disconnect_drops_all_pages() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.google.apply(Ok(Reply::Contacts(ContactPage {
            contacts: vec![Contact {
                id: "people/cPrivate".into(),
                name: "Sample contact".into(),
                email: Some("sample@example.org".into()),
                organization: None,
            }],
            next: Some("private-cursor".into()),
        })));
        s.update(|data, _| {
            data.light = true;
            Ok(())
        })
        .unwrap();
        assert_eq!(
            s.google.contacts.as_ref().unwrap().contacts[0].name,
            "Sample contact"
        );
        assert!(
            s.google.contacts().is_empty(),
            "A preview alone never authorizes a graph edit."
        );
        let raw = std::fs::read_to_string(root.path().join("workspace.json")).unwrap();
        for sensitive in [
            "people/cPrivate",
            "Sample contact",
            "sample@example.org",
            "private-cursor",
        ] {
            assert!(!raw.contains(sensitive));
        }
        s.google.apply(Ok(Reply::Disconnected));
        assert!(s.google.contacts.is_none());
        assert!(
            State::open(root.path())
                .unwrap()
                .google
                .contacts()
                .is_empty()
        );
    }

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
    fn saved_empty_calendar_is_available_today_after_restart() {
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
        s.google.apply(Ok(Reply::Calendar(s.day(), s.zone, vec![])));
        assert_eq!(count(&s), None);
        use_calendar(&mut s).unwrap();
        assert_eq!(count(&s), Some(0));
        let mut reopened = State::open(root.path()).unwrap();
        assert!(reopened.planning_inputs().2);
        assert_eq!(count(&reopened), Some(0));
        reopened.data.rhythm.calendar = false;
        assert_eq!(count(&reopened), None);
    }

    #[test]
    fn calendar_shortcut_never_inherits_advanced_choices() {
        let mut session = Session::default();
        assert!(session.quick_choice());
        session.requested.0.clear();
        assert!(!session.quick_choice());
        session
            .requested
            .0
            .extend([Source::Calendar, Source::Gmail]);
        assert!(!session.quick_choice());
        session.requested.0.remove(&Source::Gmail);
        session.client = Some(
            Client::read(br#"{"installed":{"client_id":"sample.apps.googleusercontent.com"}}"#)
                .unwrap(),
        );
        assert!(!session.quick_choice());
        session.client = None;
        #[cfg(target_os = "macos")]
        {
            session.keychain.remember = true;
            assert!(!session.quick_choice());
            session.keychain.remember = false;
            let mut saved = keychain::Storage::default();
            saved.completed(Job::Save, &Ok(Reply::Saved));
            session.keychain.invalidated(saved);
            assert!(!session.quick_choice());
            session.keychain.session_only();
        }
        let (_tx, receiver) = mpsc::channel();
        session.pending = Some(Work {
            job: Job::SignIn,
            receiver,
            active: Arc::new(AtomicBool::new(true)),
        });
        assert!(!session.quick_choice());
    }

    #[test]
    fn same_day_preview_in_another_zone_needs_a_fresh_read() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let zone = if s.zone == chrono_tz::UTC {
            chrono_tz::Asia::Tokyo
        } else {
            chrono_tz::UTC
        };
        s.google.apply(Ok(Reply::Calendar(s.day(), zone, vec![])));
        assert!(use_calendar(&mut s).is_err());
        assert!(s.data.google_calendar_zone.is_none());
    }

    #[test]
    fn google_calendar_preview_only_supplies_availability_after_saving() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.google.apply(Ok(Reply::Calendar(
            s.day(),
            s.zone,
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
        // A cached reply without a current grant must never seed the graph.
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        assert!(s.google.graph_events(&s.day(), s.zone).is_empty());
        use_calendar(&mut s).unwrap();
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        assert!(s.google.graph_events(&s.day(), s.zone).is_empty());
        assert!(s.planning_inputs().2);
        assert_eq!(
            State::open(root.path()).unwrap().data.events[0].title,
            "Test"
        );
    }
}
