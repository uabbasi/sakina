//! One explicit request to the Mac Mail application. Never read its database,
//! accept a caller-supplied script, or copy a message into the workspace.
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipient {
    pub address: String,
    pub name: String,
    pub day: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preview {
    pub rows: Vec<Recipient>,
    pub owners: Vec<String>,
    pub checked: usize,
    pub limited: bool,
}

#[cfg(any(target_os = "macos", test))]
fn decode(data: &[u8]) -> Result<Preview, String> {
    const BAD: &str = "Couldn’t read the Mail preview. Try again.";
    let preview: Preview = serde_json::from_slice(data).map_err(|_| BAD)?;
    let address = |value: &str| {
        value.len() <= 254
            && !value
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || ",;<>/?#".contains(c))
            && value.split_once('@').is_some_and(|(name, domain)| {
                !name.is_empty() && !domain.is_empty() && !domain.contains('@')
            })
    };
    if preview.checked > 40
        || (preview.limited && preview.checked != 40)
        || preview.owners.len() > preview.checked
        || preview.owners.iter().any(|v| !address(v))
        || preview.rows.len() > preview.checked * 5
        || preview.rows.iter().any(|r| {
            r.day.len() != 10
                || !r.day.bytes().enumerate().all(|(i, c)| match i {
                    4 | 7 => c == b'-',
                    _ => c.is_ascii_digit(),
                })
                || !address(&r.address)
                || r.name.len() > 200
                || r.name.chars().any(char::is_control)
        })
    {
        return Err(BAD.into());
    }
    Ok(preview)
}

#[cfg(any(target_os = "macos", test))]
fn failure(code: isize) -> String {
    match code {
        -600 | -609 => "Open Mail on this Mac, then try again.",
        -1743 | -1744 | -10004 => "In System Settings, open Privacy & Security, then Automation. Allow Sakina Rune to access Mail and try again.",
        -1712 => "Mail took too long. Check that Mail is open and try again.",
        -1728 => "Mail couldn’t find the Sent mailbox. Check your accounts and try again.",
        -90001 => "Open the signed Sakina Rune app to request Mail access.",
        _ => "Couldn’t check Sent. Open Mail, check its accounts and try again.",
    }.into()
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn sakina_mail_permitted() -> bool;
    fn sakina_mail_scan(output: *mut u8, capacity: usize) -> isize;
}

/// Recheck an active preview without opening Mail or asking for permission.
pub fn permitted() -> bool {
    #[cfg(target_os = "macos")]
    // SAFETY: Scalar result only; this path does not run a script.
    unsafe {
        sakina_mail_permitted()
    }
    #[cfg(not(target_os = "macos"))]
    false
}

/// Only call from an explicit action on a worker. The permission prompt can
/// outlive the caller. Don't queue another script behind a stuck prompt.
#[cfg(target_os = "macos")]
pub fn scan() -> Result<Preview, String> {
    bounded_read(std::time::Duration::from_secs(65), |bytes| {
        // SAFETY: The worker owns the writable buffer until the synchronous
        // Swift call returns. The bridge never retains or exceeds that slice.
        unsafe { sakina_mail_scan(bytes.as_mut_ptr(), bytes.len()) }
    })
}

#[cfg(any(target_os = "macos", test))]
fn bounded_read(
    timeout: std::time::Duration,
    read: impl FnOnce(&mut [u8]) -> isize + Send + 'static,
) -> Result<Preview, String> {
    use std::{
        sync::{
            atomic::{AtomicBool, Ordering},
            mpsc,
        },
        thread,
    };
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::AcqRel) {
        return Err("Mail is still responding. Check for a permission request on this Mac.".into());
    }
    let (tx, rx) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("Sakina Mail".into())
        .spawn(move || {
            let mut bytes = vec![0u8; 1_048_576];
            let count = read(&mut bytes);
            let result = match usize::try_from(count) {
                Ok(n) if n > 0 && n <= bytes.len() => decode(&bytes[..n]),
                _ => Err(failure(count)),
            };
            BUSY.store(false, Ordering::Release);
            let _ = tx.send(result);
        })
        .map_err(|_| {
            BUSY.store(false, Ordering::Release);
            failure(0)
        })?;
    rx.recv_timeout(timeout).map_err(|_| failure(-1712))?
}

#[cfg(not(target_os = "macos"))]
pub fn scan() -> Result<Preview, String> {
    Err("Mail is available on a Mac.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sent_preview_rejects_extra_fields_and_unbounded_or_malformed_rows() {
        let row = json!({"day":"2026-03-01","address":"guest@example.org","name":"Guest"});
        let preview = json!({"rows":[row],"owners":["me@example.org"],"checked":1,"limited":false});
        let read = |d: &serde_json::Value| decode(&serde_json::to_vec(d).unwrap());
        let result = read(&preview).unwrap();
        assert_eq!(result.rows[0].address, "guest@example.org");
        assert_eq!(result.owners, ["me@example.org"]);
        for (key, value) in [
            ("subject", json!("private")),
            ("rows", json!(vec![row; 6])),
            ("owners", json!(["one@example.org", "two@example.org"])),
            ("owners", json!(["invalid"])),
            ("checked", json!(41)),
            ("limited", json!(true)),
        ] {
            let mut data = preview.clone();
            data[key] = value;
            assert!(read(&data).is_err());
        }
        for (key, value) in [
            ("address", "one@example.org\ntwo@example.org"),
            ("day", "2026-XX-10"),
            ("name", "a\nb"),
            ("body", "private"),
        ] {
            let mut data = preview.clone();
            data["rows"][0][key] = json!(value);
            assert!(read(&data).is_err());
        }
    }

    #[test]
    fn timeout_does_not_queue_more_permission_requests_or_deliver_late_data() {
        use std::{sync::mpsc, time::Duration};
        let (release, wait) = mpsc::channel();
        let (finished, done) = mpsc::channel();
        let timed_out = bounded_read(Duration::ZERO, move |bytes| {
            wait.recv().unwrap();
            let data = br#"{"owners":[],"rows":[],"checked":0,"limited":false}"#;
            bytes[..data.len()].copy_from_slice(data);
            finished.send(()).unwrap();
            data.len() as isize
        });
        assert_eq!(timed_out.err().as_deref(), Some(failure(-1712).as_str()));
        let busy = bounded_read(Duration::ZERO, |_| panic!("unexpected second read"));
        assert!(busy.err().unwrap().contains("still responding"));
        release.send(()).unwrap();
        done.recv_timeout(Duration::from_secs(5)).unwrap();
    }

    #[test]
    fn errors_never_forward_script_replies() {
        assert!(failure(-600).contains("Open Mail"));
        assert!(failure(-1743).contains("Automation"));
        assert!(failure(-1712).contains("too long"));
        assert_eq!(failure(-4321), failure(1234));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn mac_only() {
        assert!(!permitted());
        assert!(scan().is_err());
    }
}
