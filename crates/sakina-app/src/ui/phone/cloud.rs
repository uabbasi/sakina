//! A phone can request a one-use preview only while its own note and
//! subscription grants are active. The UI thread rechecks the source just
//! before publication. Model discovery and inference stay off that thread.
use super::*;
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
    let access = assistant::current_access(s.data.ai.route)?;
    let token = std::env::var("SAKINA_CHATGPT_PLAN_TOKEN").ok()?;
    ai::ChatGpt::new(&access.account, &token).ok()?;
    Some(access)
}
fn source(s: &State, q: &str) -> Option<planner::Passage> {
    if s.demo || s.blocked || s.storage.read("workspace.json").ok().as_ref() != Some(&s.raw) {
        return None;
    }
    planner::search(q, &s.fresh_notes().ok()?)
        .into_iter()
        .next()
}
fn permit(s: &State, device: Uuid) -> Option<&Permit> {
    let grant = s.phone.grants.get(&device)?;
    let permit = grant.cloud.as_ref()?;
    (grant.vault == s.vault() && permit.access.route == s.data.ai.route).then_some(permit)
}
pub(super) fn allowed(s: &State, device: Uuid) -> bool {
    permit(s, device)
        .is_some_and(|p| assistant::current_access(s.data.ai.route).as_ref() == Some(&p.access))
}
pub(super) fn controls(s: &State, t: Theme, card: El, id: Uuid) -> El {
    let enabled = permit(s, id).is_some();
    if !enabled && assistant::current_access(s.data.ai.route).is_none() {
        return card;
    }
    card.child(t.small("This phone can review and send a question and a matching note excerpt to your ChatGPT account. Sakina saves the request and response in local activity."))
        .child(t.button(format!("phone-cloud-{id}"),if enabled{"Stop phone requests to ChatGPT"}else{"Allow reviewed ChatGPT requests"},move|s|{
            let next=if enabled{None}else{Some(Permit{access:access(s).ok_or("Connect a ChatGPT plan first.")?,draft:None,pending:None})};
            let server=s.phone.server.as_mut().ok_or("Start sharing first.")?;
            let grant=s.phone.grants.get_mut(&id).ok_or("Grant note access first.")?;
            server.set_cloud_review(id,next.is_some());
            grant.cloud=next;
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
        let review = Review::new(access, Consent::Reviewed, &question, &evidence, &excerpt)?;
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
            "recipient":format!("{} at OpenAI",self.review.recipient()),"message":self.review.prompt()}),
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
    let Some((draft, access)) = take(s, device, id, assistant::current_access(s.data.ai.route))
    else {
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
    let result=std::thread::Builder::new().name("phone-reviewed-answer".into()).spawn(move||{
        let current=||live.load(Ordering::Acquire) && assistant::current_access(access.route).as_ref()==Some(&access);
        let check_source=||{
            let (tx,rx)=mpsc::channel();
            current() && verify.send(tx).is_ok() && rx.recv_timeout(Duration::from_secs(5))==Ok(true) && current()
        };
        let answer=(||{
            let token=std::env::var("SAKINA_CHATGPT_PLAN_TOKEN").map_err(|_|ai::Error::Unauthorized)?;
            let mut provider=ai::ChatGpt::new(&access.account,&token)?;
            draft.review.send(&mut provider,||current().then(||access.clone()),|activity|{
                if activity.outcome==ai::Outcome::Unconfirmed && !check_source(){return Err(ai::Error::Denied);}
                let mut receipt=activity.clone();
                receipt.instructions=Some(format!("Reviewed on paired device {device} for {}",access.account));
                assistant::record(storage.as_ref(),&receipt)
            })
        })();
        let reply=match answer{
            Ok(value) if check_source()=>Reply::json(&json!({"version":1,"text":value.text,"credit":format!("OpenAI · {}",value.model),"sources":[draft.source.title]})),
            _=>Reply::unavailable()
        };
        let _=send.send(reply);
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
