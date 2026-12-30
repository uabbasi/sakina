use super::*;
use std::{
    collections::HashMap,
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
};

type Callback = extern "C" fn(u64, *const u8, usize);
unsafe extern "C" {
    fn sakina_apple_start(id: u64, input: *const u8, count: usize, deliver: Callback);
    fn sakina_apple_cancel(id: u64);
    fn sakina_apple_allowed(events: bool) -> bool;
    fn sakina_contacts_revision() -> u64;
}
static NEXT: AtomicU64 = AtomicU64::new(1);
type Channel = mpsc::Sender<Vec<u8>>;
static JOBS: LazyLock<Mutex<HashMap<u64, Channel>>> = LazyLock::new(Mutex::default);

extern "C" fn receive(id: u64, data: *const u8, count: usize) {
    if let Some(channel) = JOBS.lock().ok().and_then(|mut map| map.remove(&id)) {
        if data.is_null() || count > 16 * 1024 * 1024 {
            return;
        }
        // SAFETY: Swift's Data.withUnsafeBytes lends this slice only for
        // the duration of this callback. Never retain the pointer.
        let bytes = unsafe { std::slice::from_raw_parts(data, count) };
        let _ = channel.send(bytes.to_vec());
    }
}

pub fn contacts_revision() -> u64 {
    // SAFETY: No pointers, just a scalar observation of the native store.
    unsafe { sakina_contacts_revision() }
}

pub fn allowed(events: bool) -> bool {
    // SAFETY: Only a scalar argument and result cross the ABI.
    unsafe { sakina_apple_allowed(events) }
}

pub struct Request {
    id: u64,
    rx: mpsc::Receiver<Vec<u8>>,
    start: Instant,
}
impl Request {
    pub fn new(value: serde_json::Value) -> Result<Self> {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let bytes = serde_json::to_vec(&value).map_err(|_| UNAVAILABLE)?;
        let (tx, rx) = mpsc::channel();
        JOBS.lock().map_err(|_| UNAVAILABLE)?.insert(id, tx);
        // SAFETY: The Swift entry point copies this buffer synchronously.
        // The callback has static lifetime and resolves an opaque ID only.
        unsafe { sakina_apple_start(id, bytes.as_ptr(), bytes.len(), receive) }
        Ok(Self {
            id,
            rx,
            start: Instant::now(),
        })
    }
    pub fn poll(&self) -> Option<Result<Vec<u8>>> {
        match self.rx.try_recv() {
            Ok(data) => Some(Ok(data)),
            Err(mpsc::TryRecvError::Empty) if self.start.elapsed() < Duration::from_secs(120) => {
                None
            }
            Err(_) => Some(Err(UNAVAILABLE)),
        }
    }
}
impl Drop for Request {
    fn drop(&mut self) {
        if JOBS
            .lock()
            .ok()
            .and_then(|mut map| map.remove(&self.id))
            .is_some()
        {
            // SAFETY: Cancellation passes an ID, never a borrowed address.
            unsafe { sakina_apple_cancel(self.id) }
        }
    }
}

#[test]
fn malformed_request_returns_without_calling_system_services() {
    let req = Request::new(serde_json::json!({"kind":"invalid"})).unwrap();
    assert_eq!(req.poll().unwrap().unwrap(), b"{}");
    assert!(!JOBS.lock().unwrap().contains_key(&req.id));
}

unsafe extern "C" {
    fn sakina_timer_widget_available() -> bool;
    fn sakina_exclude_backup(path: *const u8, len: usize) -> bool;
    #[cfg(target_os = "macos")]
    fn sakina_timer_menu() -> bool;
}

#[cfg(target_os = "ios")]
pub fn quick_notes_path() -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn sakina_quick_notes_path(buffer: *mut u8, capacity: usize) -> bool;
    }
    let mut bytes = [0; 4096];
    // SAFETY: Swift writes at most capacity bytes synchronously and retains no pointer.
    if !unsafe { sakina_quick_notes_path(bytes.as_mut_ptr(), bytes.len()) } {
        return None;
    }
    let path = std::ffi::CStr::from_bytes_until_nul(&bytes).ok()?;
    Some(std::ffi::OsStr::from_bytes(path.to_bytes()).into())
}

pub fn timer_widget_available() -> bool {
    // SAFETY: The synchronous Swift function takes no arguments and returns a bool.
    unsafe { sakina_timer_widget_available() }
}

pub fn exclude_backup(root: &std::path::Path) -> bool {
    let bytes = root.as_os_str().as_encoded_bytes();
    // SAFETY: Swift copies bytes into an owned URL before returning.
    unsafe { sakina_exclude_backup(bytes.as_ptr(), bytes.len()) }
}
#[cfg(target_os = "macos")]
pub fn menu_requested() -> bool {
    // SAFETY: Called from the UI poll loop. No borrowed data crosses the ABI.
    unsafe { sakina_timer_menu() }
}
pub struct TimerJob(Request);
impl TimerJob {
    pub fn start(state: serde_json::Value) -> Result<Self> {
        Request::new(serde_json::json!({"kind":"timer","timer":state})).map(Self)
    }
    pub fn poll(&self) -> Option<Result<()>> {
        self.0.poll().map(|r| {
            r.and_then(|b| match &b[..] {
                b"true" => Ok(()),
                b"group" => Err("This build lacks the shared Daybook widget app group."),
                b"false" => Err("Daybook notification permission is off in system settings."),
                _ => Err("Daybook could not schedule notifications."),
            })
        })
    }
}
