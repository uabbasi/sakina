//! Read-only Apple host services. System permission is only requested from
//! explicit Calendar and Lists jobs. Selecting a list never prompts again.

use serde::Deserialize;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub enum Read {
    Calendar,
    Lists,
    Reminders(String),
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
    pub events: Vec<Event>,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Records {
    Calendar(Day),
    Lists(Vec<ReminderList>),
    Reminders(Vec<Reminder>),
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
    pub fn decode(&self, bytes: &[u8]) -> Result<Records> {
        let records: Records = serde_json::from_slice(bytes).map_err(|_| READ_FAILED)?;
        match (self, &records) {
            (Self::Calendar, Records::Calendar(_)) | (Self::Lists, Records::Lists(_)) => {
                Ok(records)
            }
            (Self::Reminders(id), Records::Reminders(rows))
                if !id.is_empty() && rows.iter().all(|r| &r.list == id) =>
            {
                Ok(records)
            }
            _ => Err(READ_FAILED),
        }
    }
    pub fn start(self) -> Result<Job> {
        let kind = match &self {
            Self::Calendar => "calendar",
            Self::Lists => "lists",
            Self::Reminders(id) if !id.is_empty() => "reminders",
            _ => return Err("Choose a Reminders list first."),
        };
        let list = if let Self::Reminders(id) = &self {
            id.as_str()
        } else {
            ""
        };
        let request = host::Request::new(serde_json::json!({"kind":kind,"list":list}))?;
        Ok(Job {
            read: self,
            request,
        })
    }
    pub fn permitted(&self) -> bool {
        host::allowed(matches!(self, Self::Calendar))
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
    assert!(!std::thread::spawn(protected_data_available).join().unwrap());
}
