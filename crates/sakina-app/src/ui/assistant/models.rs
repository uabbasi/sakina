//! Local weights are optional. Probe at the user's request, never in the render loop.
use super::*;
use ai::Engine;
use std::{ffi::CString, path::Path, sync::atomic::AtomicU64};

const GIB: u64 = 1 << 30;

#[derive(Clone, Copy)]
pub(super) struct Hardware {
    memory: u64,
    space: Option<u64>,
}

impl Hardware {
    pub(super) fn read(root: &Path) -> Self {
        // SAFETY: sysconf takes only a system constant. statvfs receives a
        // NUL-terminated path and a writable struct read only after success.
        let memory = unsafe {
            (libc::sysconf(libc::_SC_PHYS_PAGES).max(0) as u64)
                .saturating_mul(libc::sysconf(libc::_SC_PAGESIZE).max(0) as u64)
        };
        let models = root.join("Models");
        let path = if models.exists() {
            models.as_path()
        } else {
            root
        };
        let space = CString::new(path.as_os_str().as_encoded_bytes())
            .ok()
            .and_then(|path| {
                let mut out = std::mem::MaybeUninit::uninit();
                let fs = unsafe {
                    if libc::statvfs(path.as_ptr(), out.as_mut_ptr()) != 0 {
                        return None;
                    }
                    out.assume_init()
                };
                #[allow(clippy::unnecessary_cast)]
                Some((fs.f_bavail as u64).saturating_mul(fs.f_frsize as u64))
            });
        Self { memory, space }
    }
    // Conservative defaults for the two bundled quantizations. This is a
    // recommendation, not a throughput or available-memory measurement.
    fn preferred(self) -> Option<Engine> {
        match self.memory / GIB {
            8.. => Some(Engine::Qwen),
            4..=7 => Some(Engine::Gemma),
            _ => None,
        }
    }
    fn check(self, e: Engine, low: bool) -> Outcome {
        if low {
            return Err("Connect power before downloading a model below 20% battery.".into());
        }
        let min = if e == Engine::Qwen { 8 } else { 4 };
        if self.memory < min * GIB {
            return Err(format!(
                "Allow at least {min} GiB of memory for {}.",
                e.label()
            ));
        }
        let available = self
            .space
            .ok_or("Couldn’t check storage. Reopen model options to retry.")?;
        if available < e.download_bytes().ok_or("Unknown download size.")? + GIB {
            return Err("Free enough space for the model and 1 GiB of working space.".into());
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn low_battery() -> bool {
    let Ok(output) = std::process::Command::new("/usr/bin/pmset")
        .args(["-g", "batt"])
        .output()
    else {
        return false;
    };
    let status = String::from_utf8_lossy(&output.stdout);
    status.contains("Battery Power")
        && status
            .split_whitespace()
            .filter_map(|part| part.split_once('%')?.0.parse::<u8>().ok())
            .any(|n| n < 20)
}
#[cfg(target_os = "linux")]
fn low_battery() -> bool {
    use std::fs::{read_dir, read_to_string};
    read_dir("/sys/class/power_supply")
        .into_iter()
        .flatten()
        .flatten()
        .any(|p| {
            read_to_string(p.path().join("status")).is_ok_and(|v| v.trim() == "Discharging")
                && read_to_string(p.path().join("capacity"))
                    .ok()
                    .and_then(|v| v.trim().parse::<u8>().ok())
                    .is_some_and(|n| n < 20)
        })
}

pub(super) fn options(s: &State, t: Theme, mut controls: El) -> El {
    let Some(hw) = s.assistant.providers.hardware else {
        return controls;
    };
    let dir = s.root.join("Models");
    let free = hw.space.map_or_else(
        || "Storage unknown".to_owned(),
        |v| format!("{:.1} GiB free", v as f64 / GIB as f64),
    );
    controls = controls.child(t.small(format!(
        "{} GiB memory · {free}. Downloads come from Hugging Face. No notes are sent.",
        hw.memory / GIB
    )));
    let mut engines = [Engine::Gemma, Engine::Qwen];
    if hw.preferred() == Some(Engine::Qwen) {
        engines.reverse()
    }
    for engine in engines {
        if engine
            .filename()
            .is_some_and(|name| dir.join(name).is_file())
        {
            continue;
        }
        if let Err(reason) = hw.check(engine, false) {
            controls = controls.child(t.small(format!("{} · {reason}", engine.label())));
            continue;
        }
        let best = if Some(engine) == hw.preferred() {
            "Recommended · "
        } else {
            ""
        };
        let mb = engine.download_bytes().unwrap().div_ceil(1_000_000);
        controls = controls.child(t.action(
            format!("download-{}", engine.label()),
            format!("{best}Download {} · {mb} MB", engine.label()),
            move |s, tx| {
                Hardware::read(&s.root).check(engine, low_battery())?;
                let dir = s.root.join("Models");
                let bytes = Arc::new(AtomicU64::new(0));
                let count = bytes.clone();
                begin(s, tx, None, move |active| {
                    engine.download_with_progress(
                        &dir,
                        || active.load(Ordering::Acquire),
                        |n| count.store(n, Ordering::Relaxed),
                    )?;
                    Ok(Answer {
                        text: "Verified and installed locally.".into(),
                        model: engine.label().into(),
                    })
                })?;
                s.assistant.last_mb = 0;
                s.assistant.download = Some((engine, bytes));
                Ok(())
            },
        ));
    }
    controls
}

#[test]
fn size_storage_and_battery_checks_precede_network() {
    let mut h = Hardware {
        memory: 4 * GIB,
        space: Some(2 * GIB),
    };
    assert_eq!(h.preferred(), Some(Engine::Gemma));
    assert!(h.check(Engine::Qwen, false).is_err());
    assert!(h.check(Engine::Gemma, true).is_err());
    assert!(h.check(Engine::Gemma, false).is_ok());
    h.memory = 8 * GIB;
    assert!(h.check(Engine::Qwen, false).is_err());
    h.space = Some(3 * GIB);
    assert!(h.check(Engine::Qwen, false).is_ok());
    h.space = None;
    assert!(h.check(Engine::Gemma, false).is_err());
    let here = Hardware::read(&std::env::temp_dir());
    assert!(here.memory > 0 && here.space.is_some());
}
