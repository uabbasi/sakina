//! Run the signed binary without a GUI to retain the same macOS permissions.
use crate::{Outcome, State};
use rune::{App, Tx};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
};

pub(crate) struct Session {
    child: Child,
    pending: Option<Receiver<String>>,
}

pub(crate) fn attach(app: App<State>) -> App<State> {
    if std::env::args().any(|arg| arg == "--browser") && !rune::is_headless() {
        app.handle().update(|s, tx| {
            if let Err(error) = open(s, tx) {
                s.notice = error;
            }
        });
    }
    app
}

pub(crate) fn stop(s: &mut State) -> Outcome {
    if let Some(mut session) = s.browser.take() {
        // Closing the pipe on normal quit leaves the browser running.
        if let Some(mut pipe) = session.child.stdin.take() {
            let _ = pipe.write_all(b"q");
        }
        std::thread::spawn(move || {
            let _ = session.child.wait();
        });
    }
    Ok(())
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let Some(session) = s.browser.as_mut() else {
        return false;
    };
    if matches!(session.child.try_wait(), Ok(Some(_))) {
        if session.pending.is_some() {
            s.notice =
                "Couldn’t open the browser workspace. Check your local workspace and try again."
                    .into();
        }
        s.browser = None;
        return true;
    }
    if s.blocked {
        let _ = stop(s);
        return true;
    }
    let Some(rx) = &session.pending else {
        tx.wake_after(Duration::from_secs(30));
        return false;
    };
    match rx.try_recv() {
        Ok(url) => {
            session.pending = None;
            let id = session.child.id();
            if tx
                .open_url_redacted_then(&url, move |s: &mut State, result, _| {
                    if result.is_err() && s.browser.as_ref().is_some_and(|b| b.child.id() == id) {
                        let _ = stop(s);
                        s.notice = "Couldn’t launch your default browser.".into();
                    }
                })
                .is_ok()
            {
                tx.wake_after(Duration::from_secs(30));
                return true;
            }
        }
        Err(TryRecvError::Empty) => {
            tx.wake_after(Duration::from_millis(100));
            return false;
        }
        Err(TryRecvError::Disconnected) => {}
    }
    let _ = stop(s);
    s.notice = "Couldn’t start browser access. Check the local workspace and retry.".into();
    true
}

pub(crate) fn open(s: &mut State, tx: &mut Tx) -> Outcome {
    if s.blocked {
        return Err("Open your workspace first.".into());
    }
    if s.browser.is_some() {
        return Err("Stop browser access before starting another session.".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(exe);
    cmd.arg("--browser-server");
    if s.demo {
        cmd.arg("--example");
    }
    let mut child = cmd
        .env_remove("SAKINA_VAULT")
        .env("SAKINA_DESKTOP_SESSION", "1")
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Open the packaged Mac app or run scripts/rune-web.sh --mac.")?;
    let pipe = child
        .stdout
        .take()
        .ok_or("Couldn’t start browser access.")?;
    let (send, pending) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        if BufReader::new(pipe).read_line(&mut line).is_ok()
            && let Ok(reply) = serde_json::from_str::<serde_json::Value>(&line)
            && let Some(url) = reply["url"]
                .as_str()
                .filter(|u| u.starts_with("http://127.0.0.1:"))
        {
            let _ = send.send(url.to_owned());
        }
    });
    s.browser = Some(Session {
        child,
        pending: Some(pending),
    });
    tx.wake_after(Duration::from_millis(50));
    Ok(())
}

pub(crate) fn serve() -> Outcome {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let resources = exe
        .parent()
        .and_then(|p| p.parent())
        .ok_or("Open the packaged Mac app.")?
        .join("Resources/RuneWeb");
    let service = if std::env::args().any(|a| a == "--example") {
        sakina_service::Service::example(false)?
    } else {
        let dirs =
            rune::dirs::AppDirs::new("org.sakina.rune").ok_or("Cannot open the Mac workspace.")?;
        sakina_service::Service::open(dirs.data(), None, false)?
            .with_apple_notes(crate::ui::apple::mac::browser_notes)
    };
    // macOS delivers Apple event replies on the main run loop, even without a window.
    use core_foundation::runloop::CFRunLoop;
    let main = CFRunLoop::get_current();
    let server = std::thread::spawn(move || {
        let result = sakina_web::serve(service, 0, true, Some(&resources));
        main.stop();
        result
    });
    CFRunLoop::run_current();
    server.join().map_err(|_| "Browser server stopped.")?
}
