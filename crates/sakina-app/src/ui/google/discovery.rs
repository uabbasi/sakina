//! One opt-in per sample. This job never joins the sign-in refresh queue.
use super::*;
use crate::ui::familiar::Interaction;
use sakina_google::{EVENT_LIMIT, MAIL_LIMIT, People, PeopleSources};

pub(super) struct Preview {
    day: String,
    zone: chrono_tz::Tz,
    sources: PeopleSources,
    summary: String,
    rows: Vec<Interaction>,
    owner_addresses: Vec<String>,
}

impl Preview {
    fn new(day: String, zone: chrono_tz::Tz, sources: PeopleSources, result: People) -> Self {
        let mut checks = vec![];
        if sources.calendar {
            checks.push(format!("{} calendar events", result.events_checked));
        }
        if sources.mail {
            checks.push(format!("{} sent messages", result.messages_checked));
        }
        let mut summary = format!("Checked {}.", checks.join(" and "));
        if result.limited {
            summary.push_str(" There’s more history beyond this sample.");
        }
        if result.interactions.is_empty() {
            summary.push_str(" No direct interactions found in the last 30 days.");
        }
        let rows = result
            .interactions
            .into_iter()
            .map(|p| Interaction {
                address: p.address,
                name: p.name,
                day: p.day,
                sent: p.sent,
            })
            .collect();
        Self {
            day,
            zone,
            sources,
            summary,
            rows,
            owner_addresses: result.owner_addresses,
        }
    }

    fn current(&self, day: &str, zone: chrono_tz::Tz) -> bool {
        self.day == day && self.zone == zone
    }
}

impl Session {
    fn active_preview(&self, day: &str, zone: chrono_tz::Tz) -> Option<&Preview> {
        let preview = self.people.as_ref()?.as_ref().ok()?;
        if self.pending.is_some()
            || !preview.current(day, zone)
            || (preview.sources.calendar && self.access(Source::Calendar).is_err())
            || (preview.sources.mail && self.access(Source::Gmail).is_err())
        {
            return None;
        }
        Some(preview)
    }

    pub(in crate::ui) fn interactions(&self, day: &str, zone: chrono_tz::Tz) -> &[Interaction] {
        self.active_preview(day, zone)
            .map_or(&[], |p| p.rows.as_slice())
    }

    pub(in crate::ui) fn owner_addresses(&self, day: &str, zone: chrono_tz::Tz) -> &[String] {
        self.active_preview(day, zone)
            .map_or(&[], |p| p.owner_addresses.as_slice())
    }
}

fn sources(s: &State) -> Option<PeopleSources> {
    if !available(s) || !s.enabled(Page::Knowledge) {
        return None;
    }
    let grant = s.google.grant.as_ref().filter(|g| !g.expired())?;
    let calendar = s.data.rhythm.calendar && grant.authorized(Source::Calendar);
    let mail = grant.authorized(Source::Gmail);
    (calendar || mail).then_some(PeopleSources { calendar, mail })
}

pub(super) fn expire(s: &mut State) -> bool {
    if let Some(Job::People(approved)) = s.google.pending.as_ref().map(|w| w.job)
        && sources(s) != Some(approved)
    {
        s.google.pending = None;
        s.google.status.clear();
        return true;
    }
    if let Some(Ok(preview)) = &s.google.people
        && (!preview.current(&s.day(), s.zone) || Some(preview.sources) != sources(s))
    {
        s.google.people = None;
        return true;
    }
    false
}

fn start(
    s: &mut State,
    tx: &mut Tx,
    approved: PeopleSources,
    grant: &std::sync::Weak<Grant>,
) -> Outcome {
    s.tick();
    if !matches!(s.page, Page::Welcome | Page::Knowledge)
        || sources(s) != Some(approved)
        || !s
            .google
            .grant
            .as_ref()
            .is_some_and(|g| grant.ptr_eq(&Arc::downgrade(g)))
        || s.google.pending.is_some()
        || !s.google.queue.is_empty()
    {
        return Err("Your connection changed. Review your Google choices again.".into());
    }
    let grant = grant.upgrade().ok_or("Reconnect Google first.")?;
    let (day, zone, now) = (s.day(), s.zone, s.now);
    s.google.people = None;
    run(
        s,
        tx,
        "Looking for people in the last 30 days…",
        Job::People(approved),
        move |active| {
            let result = grant.while_active(&active).people(approved, now, zone)?;
            Ok(Reply::People(Preview::new(day, zone, approved, result)))
        },
    )
}

pub(in crate::ui) fn people(s: &State, t: Theme) -> El {
    let Some(approved) = sources(s) else {
        return col();
    };
    let mut card = t
        .card()
        .key("google-people")
        .child(t.heading("People in your last 30 days"));
    if let Some(work) = &s.google.pending {
        return if matches!(work.job, Job::People(_)) {
            card.child(t.body("Checking Google for recent guests and recipients…"))
                .child(t.button("google-people-cancel", "Stop looking", cancel))
        } else {
            card.child(t.small("Waiting for your Google preview to finish…"))
        };
    }
    if approved.calendar {
        card = card.child(t.small(format!(
            "Check up to {EVENT_LIMIT} events on your primary calendar, with up to 12 attendees each."
        )));
    }
    if approved.mail {
        card = card.child(t.small(format!(
            "Check your address and up to {MAIL_LIMIT} Gmail Sent headers for direct recipients. Older headers may be checked for dates. This skips subjects and message text."
        )));
    }
    let mut label = "Find people with Google";
    match &s.google.people {
        Some(Ok(preview)) if preview.current(&s.day(), s.zone) && preview.sources == approved => {
            card = card.child(t.body(&preview.summary)).child(t.button(
                "google-people-clear",
                "Clear this preview",
                |s| {
                    s.google.people = None;
                    s.google.status.clear();
                    Ok(())
                },
            ));
            label = "Check again";
        }
        Some(Err(error)) => {
            card = card.child(t.small(error));
            label = "Try again";
        }
        _ => {}
    }
    let Some(grant) = s.google.grant.as_ref().map(Arc::downgrade) else {
        return col();
    };
    card.child(t.small("This preview stays in this session. You choose whom to save."))
        .child(t.action("google-people-start", label, move |s, tx| {
            start(s, tx, approved, &grant)
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: PeopleSources = PeopleSources {
        calendar: true,
        mail: true,
    };
    fn preview() -> Preview {
        let sample = People {
            interactions: vec![sakina_google::Interaction {
                address: "fixture@example.org".into(),
                name: "Fictional Guest".into(),
                day: "2026-01-01".parse().unwrap(),
                sent: false,
            }],
            owner_addresses: vec!["owner@example.org".into()],
            events_checked: 3,
            messages_checked: 4,
            limited: true,
        };
        Preview::new(
            "2026-01-01".into(),
            chrono_tz::UTC,
            PeopleSources {
                calendar: true,
                mail: true,
            },
            sample,
        )
    }
    fn pending(job: Job) -> Work {
        let (_, receiver) = mpsc::channel();
        Work {
            job,
            receiver,
            active: Arc::new(AtomicBool::new(true)),
        }
    }

    #[test]
    fn session_only_sample_cannot_surface_without_current_grant() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let p = preview();
        assert!(p.summary.contains("3 calendar events") && p.summary.contains("4 sent messages"));
        assert!(p.summary.contains("sample"));
        assert!(!p.current("2026-01-01", chrono_tz::Asia::Tokyo));
        assert!(!p.current("2026-01-02", chrono_tz::UTC));
        assert_eq!(p.owner_addresses, ["owner@example.org"]);
        s.google.apply(Ok(Reply::People(p)));
        assert!(
            s.google
                .owner_addresses("2026-01-01", chrono_tz::UTC)
                .is_empty()
        );
        assert!(
            s.google
                .interactions("2026-01-01", chrono_tz::UTC)
                .is_empty()
        );
        s.update(|_, _| Ok(())).unwrap();
        let bytes = std::fs::read_to_string(root.path().join("workspace.json")).unwrap();
        assert!(!bytes.contains("owner@example.org"));
        assert!(!bytes.contains("Fictional Guest") && !bytes.contains("fixture@example.org"));
        assert!(State::open(root.path()).unwrap().google.people.is_none());
        assert!(expire(&mut s));
        assert!(s.google.people.is_none());
    }

    #[test]
    fn errors_disconnection_and_revocation_withdraw_people() {
        let mut session = Session::default();
        for result in [Reply::Disconnected, Reply::Revoked] {
            session.apply(Ok(Reply::People(preview())));
            session.apply(Ok(result));
            assert!(session.people.is_none());
        }
        session.apply(Ok(Reply::People(preview())));
        session.pending = Some(pending(Job::People(BOTH)));
        session.apply(Err("Offline".into()));
        assert!(matches!(session.people, Some(Err(_))));
        session.apply(Ok(Reply::People(preview())));
        session.pending = Some(pending(Job::Read(Source::Gmail)));
        session.apply(Err("Busy".into()));
        assert!(session.people.is_none());
        session.apply(Ok(Reply::People(preview())));
        session.pending = Some(pending(Job::People(BOTH)));
        session.apply(Err("Google session expired. Connect again.".into()));
        assert!(session.people.is_none());
        assert!(session.failures.is_empty());
    }

    #[test]
    fn losing_the_grant_while_waiting_drops_even_a_queued_result() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let (send, receiver) = mpsc::channel();
        let active = Arc::new(AtomicBool::new(true));
        s.google.pending = Some(Work {
            job: Job::People(BOTH),
            active: active.clone(),
            receiver,
        });
        assert!(send.send(Ok(Reply::People(preview()))).is_ok());
        assert!(expire(&mut s));
        assert!(!active.load(Ordering::Acquire));
        assert!(s.google.pending.is_none() && s.google.people.is_none());
    }

    #[test]
    fn cancelling_an_active_sample_stops_the_worker_and_rejects_late_results() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let (send, receiver) = mpsc::channel();
        let active = Arc::new(AtomicBool::new(true));
        s.google.pending = Some(Work {
            job: Job::People(BOTH),
            active: active.clone(),
            receiver,
        });
        cancel(&mut s).unwrap();
        assert!(!active.load(Ordering::Acquire));
        assert!(send.send(Ok(Reply::People(preview()))).is_err());
        assert!(s.google.people.is_none());
    }
}
