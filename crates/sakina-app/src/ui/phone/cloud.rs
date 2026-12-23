//! A phone can request a one-use preview only while its own note and
//! subscription grants are active. The UI thread rechecks the source just
//! before publication. Model discovery and inference stay off that thread.
use super::*;
use sakina_assistant::camel::{agent::note_privacy, classify, permits_cloud};
use sakina_assistant::{self as ai, Access, Consent, Review};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Instant,
};

pub(super) struct Permit {
    access: Access,
    draft: Option<Draft>,
    pending: Option<Pending>,
}
struct Draft {
    id: Uuid,
    expires: Instant,
    review: Review,
    question: String,
    excerpt: String,
    source: planner::Passage,
}
struct Pending {
    active: Arc<AtomicBool>,
    checks: mpsc::Receiver<mpsc::Sender<bool>>,
    question: String,
    source: planner::Passage,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}

fn access(s: &State) -> Option<Access> {
    if !ask_enabled(s) {
        return None;
    }
    if s.chatgpt.busy() {
        return None;
    }
    if s.data.chatgpt.is_some() {
        return chatgpt::access(s, s.data.ai.route);
    }
    let access = assistant::current_access(s.data.ai.route, s.data.ai_revision)?;
    let token = std::env::var("SAKINA_CHATGPT_PLAN_TOKEN").ok()?;
    ai::ChatGpt::validate_session(&access.account, &token).ok()?;
    Some(access)
}
fn source(s: &State, q: &str) -> Option<planner::Passage> {
    if s.demo || s.blocked || s.storage.read("workspace.json").ok().as_ref() != Some(&s.raw) {
        return None;
    }
    let notes = s.fresh_notes().ok()?;
    let passage = planner::search(q, &notes).into_iter().next()?;
    let note = notes.iter().find(|n| n.path == passage.path)?;
    // A shortened passage inherits the classification of the full note,
    // even when the folder or another paragraph supplies the only signal.
    let privacy = note_privacy(&note.path, &note.body).max(classify(q));
    permits_cloud(s.data.ai.route.policy(), privacy, true).then_some(passage)
}
fn permit(s: &State, device: Uuid) -> Option<&Permit> {
    let grant = s.phone.grants.get(&device)?;
    let permit = grant.cloud.as_ref()?;
    (grant.vault == s.vault()
        && permit.access.route == s.data.ai.route
        && permit.access.revision == s.data.ai_revision
        && ask_enabled(s))
    .then_some(permit)
}
pub(super) fn allowed(s: &State, device: Uuid) -> bool {
    permit(s, device).is_some_and(|p| access(s).as_ref() == Some(&p.access))
}
pub(super) fn controls(s: &State, t: Theme, card: El, id: Uuid) -> El {
    if !s.enabled(Page::Ask) {
        return card;
    }
    let enabled = permit(s, id).is_some();
    if !enabled && access(s).is_none() {
        return card;
    }
    let target = access(s);
    let label = if enabled {
        "Stop phone requests to ChatGPT"
    } else {
        "Allow reviewed ChatGPT requests"
    };
    card.child(t.small("This phone can send a reviewed question and note excerpt to your ChatGPT account. Sensitive requests stay off ChatGPT. Sakina saves the request and response in local activity."))
        .child(t.button(format!("phone-cloud-{id}"), label, move |s| {
            let next = if enabled {
                None
            } else {
                if target != access(s) {
                    return Err("The ChatGPT account changed. Check it and try again.".into());
                }
                Some(Permit {
                    access: target.clone().ok_or("Connect a ChatGPT plan first.")?,
                    draft: None,
                    pending: None,
                })
            };
            let server = s.phone.server.as_mut().ok_or("Start sharing first.")?;
            let grant = s.phone.grants.get_mut(&id).ok_or("Grant note access first.")?;
            server.set_cloud_review(id, next.is_some());
            grant.cloud = next;
            Ok(())
        }))
}
impl Draft {
    fn create(
        access: Access,
        question: String,
        source: planner::Passage,
        excerpt: Option<String>,
    ) -> ai::Result<Self> {
        let evidence = ai::evidence(&source.title, &source.text);
        let excerpt = excerpt.unwrap_or_else(|| evidence.clone());
        let privacy = note_privacy(&source.path, &source.text).max(classify(&source.title));
        let review = Review::scoped(
            access,
            Consent::Reviewed,
            &question,
            &evidence,
            &excerpt,
            privacy,
        )?;
        Ok(Self {
            id: Uuid::new_v4(),
            expires: Instant::now() + Duration::from_secs(300),
            review,
            question,
            excerpt,
            source,
        })
    }
    fn reply(&self) -> Reply {
        Reply::json(
            &json!({"version":1,"id":self.id,"question":self.question,"excerpt":self.excerpt,
            "recipient":assistant::routing::recipient_name(self.review.recipient()),"message":self.review.prompt()}),
        )
    }
}
fn editable(s: &mut State, id: Uuid) -> Option<&mut Permit> {
    s.phone.grants.get_mut(&id)?.cloud.as_mut()
}
pub(super) fn preview(
    s: &mut State,
    device: Uuid,
    scope: &str,
    question: String,
    excerpt: Option<String>,
) -> Reply {
    let Some(p) = editable(s, device) else {
        return Reply::cloud_off();
    };
    p.draft = None;
    if !allowed(s, device)
        || !s
            .phone
            .grants
            .get(&device)
            .is_some_and(|g| g.conversation == scope)
    {
        return Reply::denied();
    }
    let Some(passage) = source(s, &question) else {
        return Reply::missing();
    };
    let p = editable(s, device).unwrap();
    let Ok(draft) = Draft::create(p.access.clone(), question, passage, excerpt) else {
        return Reply::invalid();
    };
    let result = draft.reply();
    p.draft = Some(draft);
    result
}
fn take(s: &mut State, device: Uuid, id: Uuid, current: Option<Access>) -> Option<(Draft, Access)> {
    let grant = permit(s, device)?;
    if grant.draft.as_ref()?.id != id
        || grant
            .pending
            .as_ref()
            .is_some_and(|pending| pending.active.load(Ordering::Acquire))
    {
        return None;
    }
    let p = editable(s, device)?;
    let draft = p.draft.take()?;
    let access = p.access.clone();
    if draft.expires <= Instant::now()
        || current.as_ref() != Some(&access)
        || source(s, &draft.question).as_ref() != Some(&draft.source)
    {
        return None;
    }
    Some((draft, access))
}

pub(super) fn send(s: &mut State, device: Uuid, id: Uuid) -> Reply {
    let ticket = chatgpt::Ticket::capture(s);
    let Some((draft, access)) = take(s, device, id, access(s)) else {
        return Reply::denied();
    };
    let (verify, checks) = mpsc::channel::<mpsc::Sender<bool>>();
    let (send, receive) = mpsc::channel();
    let active = Arc::new(AtomicBool::new(true));
    let live = active.clone();
    editable(s, device).unwrap().pending = Some(Pending {
        active: active.clone(),
        checks,
        question: draft.question,
        source: draft.source.clone(),
    });
    let storage = s.history.clone();
    let result = std::thread::Builder::new()
        .name("phone-reviewed-answer".into())
        .spawn(move || {
            let current = || {
                live.load(Ordering::Acquire)
                    && (ticket.is_some()
                        || assistant::current_access(access.route, access.revision).as_ref()
                            == Some(&access))
            };
            let check_source = || {
                let (tx, rx) = mpsc::channel();
                current()
                    && verify.send(tx).is_ok()
                    && rx.recv_timeout(Duration::from_secs(5)) == Ok(true)
                    && current()
            };
            let audit = |activity: &ai::Activity| {
                let mut receipt = activity.clone();
                receipt.instructions = Some(format!(
                    "Reviewed on paired device {device} for {}",
                    if ticket.is_some() {
                        "ChatGPT plan".to_owned()
                    } else {
                        assistant::routing::recipient(&access)
                    }
                ));
                assistant::record(storage.as_ref(), &receipt)
            };
            let approved = || current().then(|| access.clone());
            let answer = (|| {
                if let Some(plan) = &ticket {
                    return plan.send(draft.review, approved, check_source, audit);
                }
                let token = std::env::var("SAKINA_CHATGPT_PLAN_TOKEN")
                    .map_err(|_| ai::Error::Unauthorized)?;
                let mut provider = ai::ChatGpt::new(&access.account, &token)?;
                draft.review.send_checked(
                    &mut provider,
                    approved,
                    || {
                        check_source()
                            && std::env::var("SAKINA_CHATGPT_PLAN_TOKEN").as_ref() == Ok(&token)
                    },
                    audit,
                )
            })();
            let reply = match answer {
                Ok(value) if check_source() => Reply::json(&json!({
                    "version": 1, "text": value.text,
                    "credit": format!("OpenAI · {}", value.model),
                    "sources": [draft.source.title],
                })),
                _ => Reply::unavailable(),
            };
            let _ = send.send(reply);
        });
    if result.is_err() {
        editable(s, device).unwrap().pending = None;
        return Reply::unavailable();
    }
    Reply::deferred_cancellable(receive, active)
}
pub(super) fn poll(s: &State) {
    for (id, grant) in &s.phone.grants {
        if let Some(pending) = grant.cloud.as_ref().and_then(|c| c.pending.as_ref())
            && let Ok(reply) = pending.checks.try_recv()
        {
            let still_valid =
                allowed(s, *id) && source(s, &pending.question).as_ref() == Some(&pending.source);
            let _ = reply.send(still_valid);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_phone_review_rejects_a_sensitive_question_or_shortened_source() {
        let access = Access {
            route: ai::Route::Smart,
            account: "fixture".into(),
            revision: 1,
        };
        let mut passage = planner::Passage {
            path: "Harbor.md".into(),
            title: "Harbor".into(),
            line: 1,
            text: "See the meeting notes.".into(),
        };
        assert!(Draft::create(access.clone(), "Harbor".into(), passage.clone(), None).is_ok());
        assert!(
            Draft::create(
                access.clone(),
                "My blood pressure".into(),
                passage.clone(),
                None
            )
            .is_err()
        );
        passage.text.push_str(" My blood pressure is high.");
        assert!(
            Draft::create(
                access,
                "Harbor".into(),
                passage,
                Some("meeting notes".into())
            )
            .is_err()
        );
    }

    #[test]
    fn phone_review_inherits_full_note_and_folder_sensitivity() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.data.ai.route = ai::Route::Smart;
        let path = s.vault().join("Harbor.md");
        std::fs::write(&path, "Harbor boat timetable").unwrap();
        assert!(source(&s, "Harbor").is_some());
        std::fs::write(
            &path,
            "Harbor boat timetable\n\nMy blood pressure was high.",
        )
        .unwrap();
        assert!(source(&s, "Harbor").is_none());
        std::fs::create_dir_all(s.vault().join("Health")).unwrap();
        std::fs::write(s.vault().join("Health/Ferry.md"), "Ferry boat timetable").unwrap();
        assert!(source(&s, "Ferry").is_none());
    }

    #[test]
    fn revoking_chat_drops_the_phone_grant_and_cancels_pending_work() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.data.ai.route = ai::Route::Smart;
        let id = Uuid::new_v4();
        let mut grant = Grant::new(&s);
        let active = Arc::new(AtomicBool::new(true));
        grant.cloud = Some(Permit {
            access: Access {
                route: s.data.ai.route,
                account: "fixture".into(),
                revision: s.data.ai_revision,
            },
            draft: None,
            pending: Some(Pending {
                active: active.clone(),
                checks: mpsc::channel().1,
                question: "Harbor".into(),
                source: planner::Passage {
                    path: "Harbor.md".into(),
                    title: "Harbor".into(),
                    text: "Meeting".into(),
                    line: 1,
                },
            }),
        });
        s.phone.grants.insert(id, grant);
        assert!(permit(&s, id).is_some());
        let mut other = State::open(root.path()).unwrap();
        other.set_plugin("notes", false).unwrap();
        assert!(permit(&s, id).is_none());
        other.set_plugin("notes", true).unwrap();
        s.refresh().unwrap();
        s.data.ai_revision += 1;
        assert!(permit(&s, id).is_none());
        s.set_plugin("ask", false).unwrap();
        assert!(s.phone.grants[&id].cloud.is_none());
        assert!(!active.load(Ordering::Acquire));
        s.set_plugin("ask", true).unwrap();
        assert!(s.phone.grants[&id].cloud.is_none());
    }

    #[test]
    fn review_binds_source_device_account_deadline_and_one_use() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.data.ai.route = ai::Route::LocalFirst;
        let access = Access {
            route: s.data.ai.route,
            account: "synthetic".into(),
            revision: 0,
        };
        let path = s.vault().join("Harbor.md");
        std::fs::write(&path, "Harbor at noon").unwrap();
        let passage = source(&s, "Harbor").unwrap();
        let id = Uuid::new_v4();
        let mut grant = Grant::new(&s);
        grant.cloud = Some(Permit {
            access: access.clone(),
            draft: None,
            pending: None,
        });
        s.phone.grants.insert(id, grant);
        let issue = |s: &mut State| {
            let draft = Draft::create(
                access.clone(),
                "Harbor".into(),
                passage.clone(),
                Some("at noon".into()),
            )
            .unwrap();
            assert_eq!(
                draft.review.prompt(),
                ai::reviewed_input("Harbor", "at noon")
            );
            let key = draft.id;
            editable(s, id).unwrap().draft = Some(draft);
            key
        };
        let key = issue(&mut s);
        assert!(take(&mut s, Uuid::new_v4(), key, Some(access.clone())).is_none());
        assert!(take(&mut s, id, key, Some(access.clone())).is_some());
        assert!(take(&mut s, id, key, Some(access.clone())).is_none());
        let key = issue(&mut s);
        editable(&mut s, id)
            .unwrap()
            .draft
            .as_mut()
            .unwrap()
            .expires = Instant::now();
        assert!(take(&mut s, id, key, Some(access.clone())).is_none());
        let key = issue(&mut s);
        assert!(
            take(
                &mut s,
                id,
                key,
                Some(Access {
                    account: "other".into(),
                    ..access.clone()
                })
            )
            .is_none()
        );
        let key = issue(&mut s);
        std::fs::write(path, "Harbor at noon changed").unwrap();
        assert!(take(&mut s, id, key, Some(access)).is_none());
    }
}
