//! Apple host services. System permission is only requested from
//! explicit user requests. Refreshes and detail reads never prompt.

use serde::Deserialize;
use std::time::{Duration, Instant};

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub mod messages;
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
pub mod people;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub mod sent;

#[cfg(target_os = "macos")]
pub mod vault;

#[cfg(target_os = "macos")]
pub fn open_notes() -> bool {
    unsafe extern "C" {
        fn sakina_open_notes() -> bool;
    }
    // SAFETY: Called on the UI thread. The bridge opens only the Notes app.
    unsafe { sakina_open_notes() }
}

/// Called on a worker only after an explicit request. Never forward script errors containing text.
#[cfg(target_os = "macos")]
pub fn selected_notes() -> Result<Vec<(String, String)>> {
    read_notes(false, true).map_err(|(_, message)| message)
}

#[cfg(target_os = "macos")]
#[derive(Deserialize)]
pub struct LibraryNotes {
    pub rows: Vec<vault::NativeNote>,
    pub skipped: usize,
    pub limited: usize,
    pub code: i32,
}

#[cfg(target_os = "macos")]
pub fn library_notes(prompt: bool) -> std::result::Result<LibraryNotes, String> {
    read_notes(true, prompt).map_err(|(code, reason)| format!("{reason} (code {code})"))
}

#[cfg(target_os = "macos")]
fn read_notes<T: serde::de::DeserializeOwned>(
    library: bool,
    prompt: bool,
) -> std::result::Result<T, (isize, &'static str)> {
    unsafe extern "C" {
        fn sakina_notes_read(bytes: *mut u8, capacity: usize, library: bool, prompt: bool)
        -> isize;
    }
    static READING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = READING.try_lock().map_err(|_| {
        (
            -90006,
            "Apple Notes is still responding. Try again shortly.",
        )
    })?;
    let mut bytes = vec![0; (if library { 64 } else { 4 }) * 1024 * 1024];
    // SAFETY: Swift copies at most capacity bytes before returning and retains no pointer.
    let result = unsafe { sakina_notes_read(bytes.as_mut_ptr(), bytes.len(), library, prompt) };
    let failed = if library {
        "Notes stopped the read. Open Notes, let it finish syncing, then retry."
    } else {
        "Could not read Apple Notes. Select a note and try again."
    };
    match result {
        -90001 => Err("Automation support is missing. Reinstall Sakina Rune."),
        -1728 | -1700 | -90004 if library => {
            Err("A note changed or could not be read. Let Notes finish syncing, then retry.")
        }
        -600 | -609 if library => Err("Sakina lost contact with Notes. Open Notes, then retry."),
        -1744 if library => {
            Err("Notes needs Automation permission. Choose Retry Notes and allow access.")
        }
        -90002 if library => Err("The Apple Notes library exceeds the 64 MB text limit."),
        -1712 if library => {
            Err("Apple Notes timed out. Let Notes finish syncing, then choose Retry Notes.")
        }
        -600 => Err("Open Apple Notes, select a note, then return here and try again."),
        -90003 => {
            Err("Select an unlocked note outside Recently Deleted in Apple Notes, then try again.")
        }
        -90002 => Err("Select fewer notes (up to 50 and 4 MB of text)."),
        -1743 | -1744 | -10004 => Err(
            "Access denied. Check System Settings → Privacy & Security → Automation → Sakina Rune.",
        ),
        -1712 => Err("Apple Notes timed out. Try a smaller selection."),
        n if n > 0 && n as usize <= bytes.len() => {
            serde_json::from_slice(&bytes[..n as usize]).map_err(|_| failed)
        }
        _ => Err(failed),
    }
    .map_err(|reason| (if result > 0 { -90007 } else { result }, reason))
}

#[derive(Clone)]
pub enum Read {
    Calendar,
    Calendars,
    CalendarOnly(String),
    Lists,
    AllReminders,
    Reminders(String),
    Contacts(String),
    Match(Vec<String>),
    Contact { id: String, revision: u64 },
    Phone { id: String, revision: u64 },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Service {
    Calendar,
    Reminders,
    Contacts,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContactName {
    pub id: String,
    pub name: String,
}

#[derive(Deserialize)]
pub struct Matches {
    pub revision: u64,
    pub names: Vec<ContactName>,
}

pub const MAX_HANDLES: usize = 30;

/// One group per requested handle. Two distinct names flag a conflict for
/// review. No address, number, card identifier or unrelated field comes back.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Matched {
    pub revision: u64,
    pub names: Vec<Vec<String>>,
}

fn valid_handles(handles: &[String]) -> bool {
    (1..=MAX_HANDLES).contains(&handles.len())
        && handles.iter().enumerate().all(|(index, handle)| {
            if handle.len() > 254 || handles[..index].contains(handle) {
                return false;
            }
            if let Some((local, domain)) = handle.split_once('@') {
                !local.is_empty()
                    && !domain.is_empty()
                    && !domain.contains('@')
                    && handle
                        .bytes()
                        .all(|b| b.is_ascii_graphic() && !b.is_ascii_uppercase())
                    && !handle.contains(['<', '>', ',', ';', '[', ']'])
            } else {
                let digits = handle.strip_prefix('+').unwrap_or(handle);
                (7..=15).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
            }
        })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contact {
    pub revision: u64,
    pub id: String,
    pub name: String,
    pub email: Option<String>,
    pub organization: Option<String>,
    /// Set only by an explicit matching request for this selected card.
    #[serde(skip)]
    pub phone: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectedPhone {
    pub id: String,
    pub revision: u64,
    pub number: Option<String>,
}

/// Returns zero when the host has no access. A changed revision invalidates
/// even a previously selected card, including edits to iOS limited access.
pub fn contacts_revision() -> u64 {
    #[cfg(target_os = "ios")]
    if !protected_data_available() {
        return 0;
    }
    host::contacts_revision()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderList {
    pub id: String,
    pub name: String,
    pub account: Option<String>,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub id: String,
    pub list: String,
    pub title: String,
    pub due: Option<i64>,
    pub all_day: bool,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: String,
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub busy: bool,
}
#[derive(Debug, Deserialize)]
pub struct Day {
    pub day: String,
    pub scope: Option<String>,
    pub events: Vec<Event>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Records {
    Calendar(Day),
    Calendars(Vec<ReminderList>),
    Matches(Matches),
    Matched(Matched),
    Contact(Contact),
    Phone(SelectedPhone),
    Lists(Vec<ReminderList>),
    Reminders(Vec<Reminder>),
    AllReminders(Vec<Reminder>),
}

pub type Result<T> = std::result::Result<T, &'static str>;
const UNAVAILABLE: &str = "This Apple service is unavailable.";
const READ_FAILED: &str =
    "Could not read that source. Check access in Privacy & Security and try again.";

pub struct Job {
    read: Read,
    request: host::Request,
}
impl Read {
    pub fn service(&self) -> Service {
        match self {
            Self::Calendar | Self::Calendars | Self::CalendarOnly(_) => Service::Calendar,
            Self::Lists | Self::AllReminders | Self::Reminders(_) => Service::Reminders,
            Self::Contacts(_) | Self::Match(_) | Self::Contact { .. } | Self::Phone { .. } => {
                Service::Contacts
            }
        }
    }
    pub fn decode(&self, bytes: &[u8]) -> Result<Records> {
        let records: Records = serde_json::from_slice(bytes).map_err(|_| READ_FAILED)?;
        let valid = match (self, &records) {
            (Self::Calendar, Records::Calendar(day)) => day.scope.is_none(),
            (Self::CalendarOnly(id), Records::Calendar(day)) => {
                !id.is_empty() && day.scope.as_ref() == Some(id)
            }
            (Self::Calendars, Records::Calendars(rows)) | (Self::Lists, Records::Lists(rows)) => {
                rows.iter().all(|row| !row.id.is_empty())
            }
            (Self::AllReminders, Records::AllReminders(rows)) => {
                rows.iter().all(|r| !r.list.is_empty())
            }
            (Self::Reminders(id), Records::Reminders(rows)) => {
                !id.is_empty() && rows.iter().all(|r| &r.list == id)
            }
            (Self::Contacts(_), Records::Matches(matches)) => {
                matches.revision > 0
                    && matches.names.len() <= 20
                    && matches
                        .names
                        .iter()
                        .all(|n| !n.id.is_empty() && !n.name.trim().is_empty())
            }
            (Self::Match(handles), Records::Matched(result)) => {
                valid_handles(handles)
                    && result.revision != 0
                    && result.names.len() == handles.len()
                    && result.names.iter().all(|group| {
                        group.len() <= 2
                            && group.iter().all(|name| {
                                name.len() <= 160
                                    && name.chars().any(char::is_alphabetic)
                                    && name.chars().filter(|c| c.is_numeric()).count() < 7
                                    && !name.chars().any(char::is_control)
                                    && !name.contains('@')
                            })
                    })
            }
            (Self::Contact { id, revision }, Records::Contact(card)) => {
                !id.is_empty()
                    && *id == card.id
                    && *revision > 0
                    && *revision == card.revision
                    && !card.name.trim().is_empty()
            }
            (Self::Phone { id, revision }, Records::Phone(phone)) => {
                !id.is_empty()
                    && *id == phone.id
                    && *revision != 0
                    && *revision == phone.revision
                    && phone.number.as_deref().is_none_or(|number| {
                        number.len() <= 96
                            && number.bytes().any(|b| b.is_ascii_digit())
                            && !number.chars().any(char::is_control)
                    })
            }
            _ => false,
        };
        valid.then_some(records).ok_or(READ_FAILED)
    }
    fn input(&self, prompt: bool) -> Result<serde_json::Value> {
        use serde_json::json;
        Ok(match self {
            Self::Calendar => json!({"kind":"calendar","promptAllowed":prompt}),
            Self::Calendars => json!({"kind":"calendars","promptAllowed":prompt}),
            Self::AllReminders => json!({"kind":"allReminders","promptAllowed":prompt}),
            Self::Lists => json!({"kind":"lists","promptAllowed":prompt}),
            Self::CalendarOnly(id) if !id.is_empty() => json!({"kind":"calendar","list":id}),
            Self::Reminders(id) if !id.is_empty() => json!({"kind":"reminders","list":id}),
            Self::Contacts(query) => {
                let name = query.trim();
                if name.is_empty() || name.chars().count() > 120 {
                    return Err("Enter a contact name of up to 120 characters.");
                }
                json!({"kind":"contacts","name":name,"promptAllowed":prompt})
            }
            Self::Match(handles) if valid_handles(handles) => {
                json!({"kind":"match","handles":handles,"promptAllowed":prompt})
            }
            Self::Contact { id, revision } if !id.is_empty() && *revision > 0 => {
                json!({"kind":"contact","list":id,"revision":revision})
            }
            Self::Phone { id, revision } if !id.is_empty() && *revision > 0 => {
                json!({"kind":"phone","list":id,"revision":revision})
            }
            _ => return Err("Choose an item from the current list."),
        })
    }
    pub fn start(self) -> Result<Job> {
        self.launch(true)
    }
    pub fn resume_reminders() -> Result<Job> {
        Self::AllReminders.launch(false)
    }
    pub fn resume_calendar() -> Result<Job> {
        Self::Calendar.launch(false)
    }
    fn launch(self, prompt: bool) -> Result<Job> {
        #[cfg(target_os = "ios")]
        if !protected_data_available() {
            return Err(UNAVAILABLE);
        }
        let request = host::Request::new(self.input(prompt)?)?;
        Ok(Job {
            read: self,
            request,
        })
    }
    pub fn permitted(&self) -> bool {
        #[cfg(target_os = "ios")]
        if !protected_data_available() {
            return false;
        }
        match self.service() {
            Service::Calendar => host::allowed(true),
            Service::Reminders => host::allowed(false),
            Service::Contacts => contacts_revision() != 0,
        }
    }
}

#[cfg(test)]
#[test]
fn reminders_cannot_cross_scope_boundaries() {
    let all = br#"{"allReminders":[{"id":"1","title":"Milk","list":"home","allDay":false}]}"#;
    assert!(Read::AllReminders.decode(all).is_ok());
    assert!(Read::Reminders("home".into()).decode(all).is_err());
    assert!(Read::AllReminders.decode(br#"{"reminders":[]}"#).is_err());
    assert!(
        Read::AllReminders
            .decode(br#"{"allReminders":[{"id":"1","title":"Milk","list":"","allDay":false}]}"#)
            .is_err()
    );
}

#[cfg(test)]
#[test]
fn only_an_explicit_first_read_can_prompt() {
    for request in [
        Read::Calendar,
        Read::Calendars,
        Read::Lists,
        Read::AllReminders,
        Read::Contacts("A".into()),
        Read::Match(vec!["a@example.org".into(), "+12025550123".into()]),
    ] {
        assert_eq!(request.input(true).unwrap()["promptAllowed"], true);
        assert_eq!(request.input(false).unwrap()["promptAllowed"], false);
    }
    for request in [
        Read::Contact {
            id: "a".into(),
            revision: 1,
        },
        Read::Phone {
            id: "a".into(),
            revision: 1,
        },
        Read::CalendarOnly("a".into()),
        Read::Reminders("a".into()),
    ] {
        assert!(request.input(true).unwrap().get("promptAllowed").is_none());
    }
}

impl Job {
    pub fn source(&self) -> &Read {
        &self.read
    }
    pub fn poll(&self) -> Option<Result<Records>> {
        self.request
            .poll()
            .map(|response| response.and_then(|bytes| self.read.decode(&bytes)))
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub fn language_model_ready() -> bool {
    unsafe extern "C" {
        fn sakina_language_model_ready() -> bool;
    }
    // SAFETY: the bridge returns a Boolean and retains no pointers.
    unsafe { sakina_language_model_ready() }
}

/// Run on a worker thread. Dropping an outstanding request detaches its
/// callback, so revocation cannot display a late answer in a new session.
pub fn answer(instructions: &str, prompt: &str, active: impl Fn() -> bool) -> Result<String> {
    #[derive(Deserialize)]
    struct Response {
        answer: String,
    }
    if !active() {
        return Err(UNAVAILABLE);
    }
    let request = host::Request::new(
        serde_json::json!({"kind":"answer","instructions":instructions,"prompt":prompt}),
    )?;
    let start = Instant::now();
    while active() && start.elapsed() < Duration::from_secs(120) {
        if let Some(reply) = request.poll() {
            let result: Response = serde_json::from_slice(&reply?).map_err(|_| UNAVAILABLE)?;
            if !active() || result.answer.trim().is_empty() {
                break;
            }
            return Ok(result.answer);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(UNAVAILABLE)
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod host;
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
mod host {
    use super::*;
    pub fn contacts_revision() -> u64 {
        0
    }
    pub fn allowed(_: bool) -> bool {
        false
    }
    pub struct Request;
    impl Request {
        pub fn new(_: serde_json::Value) -> Result<Self> {
            Err(UNAVAILABLE)
        }
        pub fn poll(&self) -> Option<Result<Vec<u8>>> {
            Some(Err(UNAVAILABLE))
        }
    }
}

#[cfg(target_os = "macos")]
pub use host::menu_requested;
#[cfg(target_os = "ios")]
pub use host::quick_notes_path;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use host::{TimerJob, exclude_backup, timer_widget_available};

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod bookmark;

/// Ask UIKit at the point of use. Workers and non-app hosts cannot grant access.
#[cfg(target_os = "ios")]
pub fn protected_data_available() -> bool {
    unsafe extern "C" {
        fn sakina_protected_data_available() -> bool;
    }
    // SAFETY: The Swift entry point checks main-thread eligibility before
    // accessing UIKit. Only a boolean result crosses the boundary.
    unsafe { sakina_protected_data_available() }
}

#[cfg(all(test, target_os = "ios"))]
#[test]
fn a_worker_cannot_approve_access_to_protected_data() {
    std::thread::spawn(|| {
        assert!(!protected_data_available());
        assert!(!Read::Calendar.permitted());
        assert_eq!(people::revision(), 0);
        assert_eq!(contacts_revision(), 0);
    })
    .join()
    .unwrap();
}

#[cfg(test)]
#[test]
fn noncanonical_or_excessive_match_requests_fail_before_prompt() {
    for handles in [
        vec![],
        vec!["".into()],
        vec!["202-555-0199".into()],
        vec!["+123".into()],
        vec!["+1234567890123456".into()],
        vec!["a@b@example.org".into()],
        vec!["other name@example.org".into()],
        vec!["*".into()],
        vec!["a@example.org".into(), "a@example.org".into()],
        (0..31).map(|i| format!("a{i}@example.org")).collect(),
    ] {
        assert!(Read::Match(handles).input(true).is_err());
    }
}
