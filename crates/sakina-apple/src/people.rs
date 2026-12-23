//! A separate one-shot scan. It cannot prompt, change the calendar
//! connection, or return a title, meeting ID, timestamp or contact card.
use super::{Duration, Instant, Result, host};
use serde::Deserialize;

const FAILED: &str =
    "Couldn’t finish checking calendar invitations. Try again or choose one calendar.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attendance {
    pub day: String,
    pub address: String,
    pub name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    revision: u64,
    scope: Option<String>,
    rows: Vec<Attendance>,
}

/// Zero means that the previous grant has been withdrawn or is unavailable.
pub fn revision() -> u64 {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn sakina_calendar_revision() -> u64;
        }
        // SAFETY: No pointers cross the boundary, only the change counter.
        unsafe { sakina_calendar_revision() }
    }
    #[cfg(not(target_os = "macos"))]
    {
        0
    }
}

fn decode(bytes: &[u8], scope: Option<&str>, expected: u64) -> Result<Vec<Attendance>> {
    let reply: Reply = serde_json::from_slice(bytes).map_err(|_| FAILED)?;
    if expected == 0
        || reply.revision != expected
        || scope == Some("")
        || reply.scope.as_deref() != scope
        || reply.rows.len() > 4096
        || reply.rows.iter().any(|row| {
            row.day.len() != 10
                || row.address.len() > 254
                || row.name.len() > 200
                || row.name.chars().any(char::is_control)
                || row
                    .address
                    .chars()
                    .any(|c| c.is_control() || c.is_whitespace() || ",;<>/?#".contains(c))
                || !row.address.split_once('@').is_some_and(|(local, domain)| {
                    !local.is_empty() && !domain.is_empty() && !domain.contains('@')
                })
        })
    {
        return Err(FAILED);
    }
    Ok(reply.rows)
}

pub struct Scan {
    started: Instant,
    request: host::Request,
    scope: Option<String>,
    expected: u64,
}

impl Scan {
    pub fn start(day: &super::Day, zone: &str, expected: u64) -> Result<Self> {
        if expected == 0 || expected != revision() || day.scope.as_deref() == Some("") {
            return Err(FAILED);
        }
        let request = host::Request::new(serde_json::json!({
            "kind":"people", "list":day.scope, "day":day.day, "zone":zone, "revision":expected
        }))?;
        Ok(Self {
            started: Instant::now(),
            request,
            scope: day.scope.clone(),
            expected,
        })
    }

    pub fn poll(&self) -> Option<Result<Vec<Attendance>>> {
        if self.started.elapsed() >= Duration::from_secs(20) || self.expected != revision() {
            return Some(Err(FAILED));
        }
        self.request
            .poll()
            .map(|response| decode(&response?, self.scope.as_deref(), self.expected))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stale_changed_or_unscoped_results_fail_closed() {
        let selected = br#"{"revision":7,"scope":"chosen","rows":[]}"#;
        let all = br#"{"revision":7,"rows":[]}"#;
        assert!(decode(selected, Some("chosen"), 7).unwrap().is_empty());
        assert!(decode(all, None, 7).unwrap().is_empty());
        assert!(decode(selected, None, 7).is_err());
        assert!(decode(selected, Some("other"), 7).is_err());
        assert!(decode(all, Some("chosen"), 7).is_err());
        assert!(decode(all, None, 8).is_err());
        assert!(decode(br#"{"revision":0,"rows":[]}"#, None, 0).is_err());
        assert!(decode(b"{}", None, 7).is_err());
    }

    #[test]
    fn only_bounded_invitee_metadata_is_accepted() {
        let row = json!({"address":"robin@example.org","name":"Robin","day":"2025-03-01"});
        let read = |rows| {
            decode(
                &serde_json::to_vec(&json!({"revision":1,"rows":rows})).unwrap(),
                None,
                1,
            )
        };
        assert_eq!(read(vec![row.clone()]).unwrap().len(), 1);
        for (field, value) in [
            ("id", "private"),
            ("title", "meeting"),
            ("notes", "sensitive"),
            ("address", "mailto:bad@example.org?cc=x"),
            ("address", "bad@@example.org"),
            ("name", "bad\nvalue"),
        ] {
            let mut invalid = row.clone();
            invalid[field] = json!(value);
            assert!(read(vec![invalid]).is_err());
        }
        assert!(read(vec![row; 4097]).is_err());
    }
}
