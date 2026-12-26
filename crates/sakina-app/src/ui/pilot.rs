//! Enrollment, review and transport are deliberately separate from app data.
//! The only outgoing projection comes from the typed study report.
use super::*;
use crate::study::{self, Event};
use sakina_storage::Storage;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};
use url::Url;

struct Delivery {
    active: Arc<AtomicBool>,
    result: mpsc::Receiver<bool>,
}

impl Drop for Delivery {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}

#[derive(Default)]
pub(crate) struct Session {
    data: study::Session,
    details: bool,
    preview: Option<String>,
    sharing: Option<String>,
    changed: bool,
    sending: Option<Delivery>,
    status: String,
}

impl Session {
    pub(crate) fn load(storage: &dyn Storage) -> Self {
        Self {
            data: study::Session::load(storage),
            ..Default::default()
        }
    }
    pub(crate) fn leave(&mut self) {
        self.details = false;
        self.preview = None;
    }
    fn pause(&mut self) {
        self.sharing = None;
        if self.sending.take().is_some() {
            self.status = "Sharing stopped. A report already in transit may still arrive.".into();
        }
        self.changed = false;
    }
}

fn clock() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn personal(s: &State) -> bool {
    !s.demo && !s.blocked && !s.scripted
}

impl State {
    pub(crate) fn measure(&mut self, event: Event) {
        if !personal(self) || !self.pilot.data.enabled() {
            return;
        }
        let pilot = &mut self.pilot;
        let revision = pilot.data.revision();
        if let Err(error) = pilot.data.record(self.storage.as_ref(), clock(), event) {
            pilot.pause();
            pilot.status = error;
        } else if revision != pilot.data.revision() {
            pilot.changed = true;
        }
        pilot.preview = None;
    }
}

// Only an operator building Sakina can designate a receiver. Nothing in a
// workspace, note, model answer, or external module can select a destination.
fn endpoint(config: Option<&str>) -> Option<Url> {
    let raw = config?;
    let authority = raw.strip_prefix("https://")?.strip_suffix("/v1/study")?;
    if authority.contains(['@', '/', '\\', '?', '#'])
        || raw.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    (url.scheme() == "https"
        && url.host_str().is_some()
        && url.path() == "/v1/study"
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none())
    .then_some(url)
}

fn destination() -> Option<Url> {
    endpoint(option_env!("SAKINA_STUDY_URL"))
}

fn consent(s: &mut State, share: bool) -> Outcome {
    if !personal(s)
        || !onboarding::can_join(s)
        || s.pilot.data.enabled()
        || (share && destination().is_none())
    {
        return Err("Start from the invitation on your first welcome screen.".into());
    }
    s.pilot.data.start(s.storage.as_ref(), clock())?;
    s.pilot.sharing = if share {
        s.pilot.data.participant().map(str::to_owned)
    } else {
        None
    };
    s.pilot.changed = true;
    s.pilot.details = false;
    s.pilot.status.clear();
    Ok(())
}

fn review(s: &mut State) -> Outcome {
    if !personal(s) {
        return Err("Open your own workspace first.".into());
    }
    s.pilot.preview = None;
    s.pilot.data.observe(s.storage.as_ref(), clock())?;
    s.pilot.preview = Some(s.pilot.data.report()?);
    Ok(())
}

fn latest(s: &State) -> Outcome<String> {
    if !personal(s) {
        return Err("Open your own workspace first.".into());
    }
    let report = s.pilot.data.report()?;
    if study::Session::load(s.storage.as_ref()).report().as_ref() != Ok(&report) {
        return Err("The study changed. Review the latest report.".into());
    }
    Ok(report)
}

fn reviewed(s: &State, displayed: &str) -> Outcome<String> {
    let report = latest(s)?;
    if s.pilot.preview.as_deref() != Some(displayed) || displayed != report {
        return Err("Review the latest report first.".into());
    }
    Ok(report)
}

fn send(s: &mut State, report: String, tx: &mut Tx) -> Outcome {
    let url = destination().ok_or("No study server is configured.")?;
    if report.len() > 8192 || s.pilot.sending.is_some() {
        return Err("Check the report and try again.".into());
    }
    let (sender, result) = mpsc::channel();
    let active = Arc::new(AtomicBool::new(true));
    let worker = active.clone();
    let store = s.storage.clone();
    let participant = s
        .pilot
        .data
        .participant()
        .ok_or("The study is off.")?
        .to_owned();
    std::thread::Builder::new()
        .name("sakina-pilot".into())
        .spawn(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .max_redirects(0)
                .https_only(true)
                .proxy(None)
                .timeout_global(Some(Duration::from_secs(8)))
                .build()
                .into();
            // Honor a pause or another window's opt-out while queued.
            if study::Session::load(store.as_ref()).participant() != Some(&participant)
                || !worker.load(Ordering::Acquire)
            {
                return;
            }
            let ok = agent
                .post(url.as_str())
                .header("Content-Type", "application/json")
                .send(report.as_bytes())
                .is_ok_and(|response| response.status() == 204);
            let _ = sender.send(ok);
        })
        .map_err(|_| "Couldn’t start sending the report.".to_owned())?;
    s.pilot.sending = Some(Delivery { active, result });
    s.pilot.changed = false;
    s.pilot.status = "Sending study report…".into();
    tx.wake_after(Duration::from_millis(250));
    Ok(())
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    if !personal(s) || !s.pilot.data.enabled() {
        return false;
    }
    if let Some(receiver) = &s.pilot.sending {
        let sent = match receiver.result.try_recv() {
            Ok(done) => done,
            Err(mpsc::TryRecvError::Empty) => {
                tx.wake_after(Duration::from_millis(250));
                return false;
            }
            Err(_) => false,
        };
        s.pilot.sending = None;
        s.pilot.status = if sent {
            "Report sent."
        } else {
            "Couldn’t send the report. You can export it instead."
        }
        .into();
        tx.wake_after(Duration::from_millis(100));
        return true;
    }
    if s.pilot.sharing.is_none() {
        return false;
    }
    if s.pilot.sharing.as_deref() != s.pilot.data.participant() {
        s.pilot.pause();
        return true;
    }
    if let Some(delay) = s.pilot.data.until_checkpoint(clock()) {
        if delay.is_zero() {
            if s.pilot
                .data
                .checkpoint(s.storage.as_ref(), clock())
                .is_err()
            {
                s.pilot.pause();
                return true;
            }
            s.pilot.preview = None;
            s.pilot.changed = true;
        } else {
            tx.wake_after(delay);
        }
    }
    if !s.pilot.changed {
        return false;
    }
    if let Err(error) = latest(s).and_then(|report| send(s, report, tx)) {
        s.pilot.pause();
        s.pilot.status = error;
    }
    true
}

pub(super) fn invite(s: &State, t: Theme) -> El {
    let enrolled = s.pilot.data.enabled();
    if !s.pilot.details && s.pilot.sharing.is_none() {
        return t.button(
            "pilot-about",
            if enrolled {
                "Setup study"
            } else {
                "Help improve setup · Optional"
            },
            |s| {
                s.pilot.details = true;
                Ok(())
            },
        );
    }
    if enrolled {
        return settings(s, t);
    }
    let mut card=t.card().child(t.heading("Help us see where setup gets hard"))
        .child(t.body("For eight days, count setup steps and useful actions and measure time between them. Your notes, answers, names and account details stay out. A random study ID links your reports."))
        .child(t.small("Timing starts when you join. You can review, export or clear your report in Settings."))
        .child(t.button("pilot-local","Join and keep my report here",|s|consent(s,false)));
    if let Some(url) = destination() {
        card=card.child(t.small(format!("For live feedback, send counts and time ranges after actions and at milestones to {} for this session. The server can see your network address and when reports arrive. You can stop sharing at any time.",url.origin().ascii_serialization())))
            .child(t.button("pilot-share","Join and share this session",|s|consent(s,true)));
    }
    card.child(t.button("pilot-no", "No thanks", |s| {
        s.pilot.leave();
        Ok(())
    }))
}

pub(super) fn stop_sharing(s: &State, t: Theme) -> El {
    if !personal(s) || s.pilot.sharing.is_none() {
        return col().key("study-sharing-off");
    }
    t.button("pilot-pause", "Stop sharing", |s| {
        s.pilot.pause();
        Ok(())
    })
}

pub(super) fn settings(s: &State, t: Theme) -> El {
    if !personal(s) || !s.pilot.data.enabled() {
        return col().key("study-off");
    }
    let mut card = t
        .card()
        .key("pilot")
        .child(t.heading("Setup study"))
        .child(t.small(s.pilot.data.summary()));
    if s.pilot.sharing.is_some() {
        card = card
            .child(t.body("Sharing this session’s progress."))
            .child(stop_sharing(s, t));
    } else {
        card = card.child(t.small("Automatic sharing is off."));
    }
    if !s.pilot.status.is_empty() {
        card = card.child(t.small(&s.pilot.status));
    }
    if let Some(report) = &s.pilot.preview {
        let displayed = report.clone();
        card = card
            .child(t.body(report).selectable(true).wrap_anywhere())
            .child(t.action(
                "pilot-export",
                "Save a copy of this report",
                move |s, tx| {
                    crate::transfer::save_export(
                        tx,
                        "Sakina-study.json".into(),
                        reviewed(s, &displayed)?.into_bytes(),
                    );
                    Ok(())
                },
            ));
        if let Some(url) = destination()
            && s.pilot.sharing.is_none()
            && s.pilot.sending.is_none()
        {
            let displayed = report.clone();
            card = card
                .child(t.small(format!(
                    "The server at {} can see your network address.",
                    url.origin().ascii_serialization()
                )))
                .child(
                    t.action("pilot-send", "Send this report once", move |s, tx| {
                        send(s, reviewed(s, &displayed)?, tx)
                    }),
                );
        }
        card = card.child(t.button("pilot-close", "Close report", |s| {
            s.pilot.leave();
            Ok(())
        }));
    } else {
        card = card.child(t.button("pilot-review", "Review my report", review));
    }
    card.child(t.small("Stopping won’t recall copies already sent, in transit or exported."))
        .child(
            t.button("pilot-stop", "Stop and clear my local report", |s| {
                if !personal(s) {
                    return Err("Open your own workspace first.".into());
                }
                s.pilot.pause();
                s.pilot.data.stop(s.storage.as_ref())?;
                s.pilot = Session::load(s.storage.as_ref());
                Ok(())
            }),
        )
}

#[cfg(test)]
mod tests;
