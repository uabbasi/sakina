//! The phone never imports the computer's data into its own workspace.
//! Only explicit actions contact the private endpoint, always off the UI thread.
use super::*;
use sakina_assistant::camel::{
    Privacy,
    agent::{Registry, Tool},
    classify, permits_cloud,
};
use sakina_phone::client::{
    self, Answer, Change, CloudReview, Connection, Failure, Section, Snapshot,
};
use std::{
    sync::{Arc, mpsc},
    time::Duration,
};
use uuid::Uuid;

enum Update {
    #[cfg(target_os = "ios")]
    Forgotten,
    Paired(Arc<Connection>),
    Snapshot(Snapshot, bool),
    Answer(String, String, Answer),
    Review(Box<CloudReview>),
}

pub(crate) struct Session {
    origin: TextEdit,
    code: TextEdit,
    title: TextEdit,
    draft: Option<(String, Uuid)>,
    question: TextEdit,
    review: Option<CloudReview>,
    reviewing: bool,
    review_revision: u64,
    excerpt: Option<TextEdit>,
    pair: Option<Arc<Connection>>,
    snapshot: Option<Snapshot>,
    answer: Option<(String, String, Answer)>,
    job: Option<mpsc::Receiver<client::Result<Update>>>,
    error: Option<Failure>,
}
impl Default for Session {
    fn default() -> Self {
        Self {
            origin: TextEdit::default(),
            code: TextEdit::default().secure(),
            title: TextEdit::default(),
            draft: None,
            question: TextEdit::default(),
            review: None,
            reviewing: false,
            review_revision: 0,
            excerpt: None,
            pair: None,
            snapshot: None,
            answer: None,
            job: None,
            error: None,
        }
    }
}
impl Session {
    fn capture(&mut self) -> Outcome<Change> {
        let title = self.title.text.trim();
        if title.is_empty() || title.chars().any(char::is_control) {
            return Err(message(Failure::Input));
        }
        // Retain the UUID across a lost reply, so a retry is idempotent.
        let id = match &self.draft {
            Some((old, id)) if old == title => *id,
            _ => Uuid::new_v4(),
        };
        self.draft = Some((title.to_owned(), id));
        Ok(Change::Capture {
            id,
            title: title.to_owned(),
        })
    }

    pub(crate) fn dismiss_review(&mut self) {
        self.review = None;
        self.excerpt = None;
        // Keep the receiver until the worker exits. A canceled review cannot
        // overwrite a newer one on the computer or hide a revoked pairing.
        self.reviewing = false;
    }

    fn current(&self, review: &CloudReview) -> bool {
        // Also protect against older paired desktops offering an unsafe preview.
        classify(review.excerpt()) <= Privacy::Personal
            && classify(review.question()) <= Privacy::Personal
            && self
                .snapshot
                .as_ref()
                .is_some_and(|data| review.valid_for(data, &self.question.text))
    }

    fn take_review(&mut self, id: Uuid) -> Outcome<CloudReview> {
        if !self
            .review
            .as_ref()
            .is_some_and(|r| r.id() == id && self.current(r))
        {
            self.dismiss_review();
            return Err("This review changed or expired. Review again.".into());
        }
        self.review.take().ok_or_else(|| "Review again.".into())
    }

    fn apply(&mut self, result: client::Result<Update>) {
        let reviewing = self.reviewing;
        self.dismiss_review();
        self.job = None;
        self.answer = None;
        self.error = None;
        match result {
            #[cfg(target_os = "ios")]
            Ok(Update::Forgotten) => *self = Session::default(),
            Ok(Update::Paired(pair)) => {
                *self = Session {
                    pair: Some(pair),
                    ..Default::default()
                }
            }
            Ok(Update::Snapshot(data, captured)) => {
                self.snapshot = Some(data);
                if captured {
                    self.title = TextEdit::default();
                    self.draft = None;
                }
            }
            Ok(Update::Review(review)) => {
                if reviewing {
                    if self.current(&review)
                        && review.message()
                            == sakina_assistant::reviewed_input(review.question(), review.excerpt())
                    {
                        self.review = Some(*review);
                    } else {
                        self.error = Some(Failure::Conflict);
                    }
                }
            }
            Ok(Update::Answer(section, question, answer)) => {
                self.answer = Some((section, question, answer))
            }
            Err(error) => {
                if matches!(error, Failure::Expired | Failure::AlreadyPaired) {
                    *self = Session::default()
                }
                if error == Failure::Denied {
                    self.question = TextEdit::default();
                }
                self.snapshot = None;
                self.error = Some(error);
            }
        }
    }
}

const INTERVAL: Duration = Duration::from_millis(100);
fn begin(
    s: &mut State,
    tx: &mut Tx,
    task: impl FnOnce() -> client::Result<Update> + Send + 'static,
) -> Outcome {
    if s.page != Page::Settings || s.blocked || s.demo || s.paired.job.is_some() {
        return Err("A new request cannot start right now.".into());
    }
    let (send, recv) = mpsc::channel();
    std::thread::Builder::new()
        .name("sakina-paired".into())
        .spawn(move || {
            let _ = send.send(task());
        })
        .map_err(message)?;
    s.paired.dismiss_review();
    s.paired.job = Some(recv);
    s.paired.error = None;
    s.paired.answer = None;
    tx.wake_after(INTERVAL);
    Ok(())
}

fn connect(s: &mut State, tx: &mut Tx) -> Outcome {
    if s.paired.pair.is_some() {
        return Err("Forget this connection before pairing again.".into());
    }
    let origin = s.paired.origin.text.clone();
    let code = std::mem::replace(&mut s.paired.code, TextEdit::default().secure());
    begin(s, tx, move || {
        Connection::connect(&origin, &code.text).map(|pair| Update::Paired(Arc::new(pair)))
    })
}

#[cfg(target_os = "ios")]
fn restore(s: &mut State, tx: &mut Tx) -> Outcome {
    begin(s, tx, || {
        let pair = Connection::saved()?.ok_or(Failure::NoSavedPair)?;
        Ok(Update::Paired(Arc::new(pair)))
    })
}

#[cfg(target_os = "ios")]
fn forget(s: &mut State, tx: &mut Tx) -> Outcome {
    let pair = s
        .paired
        .pair
        .clone()
        .ok_or("Reconnect the saved computer first.")?;
    begin(s, tx, move || {
        pair.forget()?;
        Ok(Update::Forgotten)
    })
}

#[cfg(not(target_os = "ios"))]
fn forget(s: &mut State, _: &mut Tx) -> Outcome {
    s.paired = Session::default();
    Ok(())
}

fn update(s: &mut State, tx: &mut Tx, change: Change) -> Outcome {
    let pair = s.paired.pair.clone().ok_or("Pair your computer again.")?;
    let captured = matches!(change, Change::Capture { .. });
    begin(s, tx, move || {
        pair.update(change)
            .map(|data| Update::Snapshot(data, captured))
    })
}

fn can_ask(s: &State) -> bool {
    !s.demo && Registry::enabled(s, Tool::Notes)
}

fn review_policy(s: &State) -> bool {
    permits_cloud(
        s.data.ai.route.policy(),
        classify(&s.paired.question.text).max(Privacy::Personal),
        true,
    )
}

fn can_review(s: &State) -> bool {
    review_policy(s) && can_ask(s)
}

fn check_review(s: &mut State) -> Outcome {
    if s.paired.review_revision != s.data.ai_revision || !can_review(s) {
        s.paired.dismiss_review();
        return Err("This request can’t be shared with ChatGPT.".into());
    }
    Ok(())
}

fn ask(s: &mut State, tx: &mut Tx, section: &str) -> Outcome {
    if !can_ask(s) || classify(&s.paired.question.text) == Privacy::Restricted {
        return Err("This question can’t be sent to your computer.".into());
    }
    let pair = s.paired.pair.clone().ok_or("Pair your computer again.")?;
    if !s.paired.snapshot.as_ref().is_some_and(|d| {
        d.sections
            .iter()
            .any(|source| source.conversation_id.as_deref() == Some(section))
    }) {
        return Err("Refresh the shared sources first.".into());
    }
    let question = s.paired.question.text.trim().to_owned();
    if question.is_empty() || question.len() > 800 {
        return Err("Enter a question of up to 800 bytes.".into());
    }
    let section = section.to_owned();
    begin(s, tx, move || {
        pair.ask(&section, &question)
            .map(|answer| Update::Answer(section, question, answer))
    })
}

fn prepare(s: &mut State, tx: &mut Tx, section: &Section) -> Outcome {
    if !can_review(s) {
        return Err("This request can’t be shared with ChatGPT.".into());
    }
    let p = &s.paired;
    let pair = p.pair.clone().ok_or("Pair your computer again.")?;
    if !section.reviewable()
        || !p
            .snapshot
            .as_ref()
            .is_some_and(|data| data.sections.contains(section))
    {
        return Err("Refresh the shared sources first.".into());
    }
    let question = p.question.text.trim().to_owned();
    if question.is_empty() || question.len() > 800 {
        return Err("Enter a question of up to 800 bytes.".into());
    }
    let section = section.clone();
    begin(s, tx, move || {
        pair.review(&section, &question)
            .map(Box::new)
            .map(Update::Review)
    })?;
    s.paired.review_revision = s.data.ai_revision;
    s.paired.reviewing = true;
    Ok(())
}

fn revise(s: &mut State, tx: &mut Tx, id: Uuid) -> Outcome {
    check_review(s)?;
    let p = &mut s.paired;
    let pair = p.pair.clone().ok_or("Pair your computer again.")?;
    let excerpt = p
        .excerpt
        .as_ref()
        .ok_or("Choose a shorter excerpt.")?
        .text
        .clone();
    if classify(&excerpt) > Privacy::Personal
        || !p.review.as_ref().is_some_and(|r| r.can_shorten(&excerpt))
    {
        return Err("Keep one shorter, continuous part of the original excerpt.".into());
    }
    let review = p.take_review(id)?;
    begin(s, tx, move || {
        pair.shorten(review, &excerpt)
            .map(Box::new)
            .map(Update::Review)
    })?;
    s.paired.review_revision = s.data.ai_revision;
    s.paired.reviewing = true;
    Ok(())
}

fn send(s: &mut State, tx: &mut Tx, id: Uuid) -> Outcome {
    check_review(s)?;
    let p = &mut s.paired;
    let pair = p.pair.clone().ok_or("Pair your computer again.")?;
    if p.excerpt.is_some() {
        return Err("Review your edited excerpt first.".into());
    }
    let review = p.take_review(id)?;
    let section = review
        .section()
        .conversation_id
        .clone()
        .ok_or("Refresh this source.")?;
    let question = review.question().to_owned();
    begin(s, tx, move || {
        pair.send_reviewed(review)
            .map(|answer| Update::Answer(section, question, answer))
    })
}

fn cancel(s: &mut State, _: &mut Tx) -> Outcome {
    s.paired.dismiss_review();
    Ok(())
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    if s.page != Page::Settings
        || s.blocked
        || s.demo
        || ((s.paired.reviewing || s.paired.review.is_some())
            && (s.paired.review_revision != s.data.ai_revision || !can_review(s)))
    {
        s.paired.dismiss_review();
    } else if let Some(review) = &s.paired.review {
        if !s.paired.current(review) {
            s.paired.dismiss_review();
            s.paired.error = Some(Failure::Conflict);
            return true;
        }
        tx.wake_after(review.remaining());
    }
    let Some(job) = &s.paired.job else {
        return false;
    };
    let result = match job.try_recv() {
        Ok(value) => value,
        Err(mpsc::TryRecvError::Empty) => {
            tx.wake_after(INTERVAL);
            return false;
        }
        Err(mpsc::TryRecvError::Disconnected) => Err(Failure::Connection),
    };
    let connected = matches!(result, Ok(Update::Paired(_)));
    s.paired.apply(result);
    if let Some(review) = &s.paired.review {
        tx.wake_after(review.remaining());
    }
    if connected && let Err(e) = update(s, tx, Change::Refresh) {
        s.notice = e;
    }
    true
}

fn input(
    t: Theme,
    session: &Session,
    key: &'static str,
    label: &'static str,
    model: fn(&Session) -> &TextEdit,
    edit: fn(&mut Session) -> &mut TextEdit,
) -> El {
    text_input(model(session), TextStyle::new(15., 450.))
        .key(key)
        .label(label)
        .placeholder(label, t.quiet)
        .h(46.)
        .w_full()
        .px(12.)
        .fill(t.bg)
        .color(t.ink)
        .radius(10.)
        .on_edit(move |s: &mut State| edit(&mut s.paired))
}

pub(super) fn settings(s: &State, t: Theme) -> El {
    let p = &s.paired;
    let mut c = t.card().child(t.heading("Paired computer"));
    if let Some(error) = &p.error {
        c = c.child(t.body(message(error)))
    }
    if p.reviewing {
        return c
            .child(t.small("Preparing a review on your computer…"))
            .child(t.action("paired-cancel", "Cancel", cancel));
    }
    if let Some(review) = &p.review {
        let id = review.id();
        c = c
            .child(t.heading("Review before sending"))
            .child(t.body(format!("Recipient · {}", review.recipient())))
            .child(t.small(&review.section().title))
            .child(t.action("paired-cancel", "Cancel", cancel));
        if let Some(edit) = &p.excerpt {
            return c
                .child(t.body("Keep one shorter, continuous part of this excerpt."))
                .child(
                    text_input(edit, TextStyle::new(15., 450.))
                        .key("paired-excerpt")
                        .label("Shorter excerpt")
                        .w_full()
                        .h(150.)
                        .px(10.)
                        .py(10.)
                        .radius(10.)
                        .fill(t.bg)
                        .color(t.ink)
                        .return_inserts_newline(true)
                        .on_edit(|s: &mut State| s.paired.excerpt.get_or_insert_default()),
                )
                .child(
                    t.action("paired-revise", "Review updated message", move |s, tx| {
                        revise(s, tx, id)
                    }),
                );
        }
        return c
            .child(t.body(review.message()))
            .child(
                t.action("paired-shorten", "Share a shorter excerpt", move |s, _| {
                    let p = &mut s.paired;
                    let review = p
                        .review
                        .as_ref()
                        .filter(|r| r.id() == id && p.current(r))
                        .ok_or("Review again.")?;
                    p.excerpt = Some(TextEdit::new(review.excerpt()));
                    Ok(())
                }),
            )
            .child(t.action(
                "paired-send",
                "Send this message to ChatGPT",
                move |s, tx| send(s, tx, id),
            ));
    }
    if p.job.is_some() {
        return c.child(t.small("Contacting the computer…"));
    }
    let Some(pair) = &p.pair else {
        #[cfg(target_os = "ios")]
        let c = c
            .child(t.action("paired-restore", "Reconnect saved computer", restore))
            .child(t.small(
                "Pairing saves this private link in Keychain on this device. Forget removes it.",
            ));
        #[cfg(not(target_os = "ios"))]
        let c = c.child(t.small("This session ends when you quit."));
        return c.child(t.small("Connect both devices to Tailscale. On your computer, open Settings and start a private phone link."))
        .child(input(t,p,"paired-origin","Private HTTPS address",|p|&p.origin,|p|&mut p.origin))
        .child(input(t,p,"paired-code","One-time code",|p|&p.code,|p|&mut p.code))
        .child(t.action("pair", "Pair with computer",connect));
    };
    c = c.child(t.body(pair.origin())).child(
        row()
            .gap(8.)
            .child(t.action("paired-refresh", "Refresh", |s, tx| {
                update(s, tx, Change::Refresh)
            }))
            .child(t.action("paired-forget", "Forget", forget)),
    );
    let Some(data) = &p.snapshot else { return c };
    if s.enabled(Page::Ask)
        && data
            .sections
            .iter()
            .any(|section| section.conversation_id.is_some())
    {
        c = c.child(input(
            t,
            p,
            "paired-question",
            "Question for this computer",
            |p| &p.question,
            |p| &mut p.question,
        ));
    }
    for (index, section) in data.sections.iter().enumerate() {
        c = c
            .child(t.heading(&section.title))
            .child(t.small(if section.example {
                format!("Example · {}", section.source)
            } else {
                section.source.clone()
            }));
        for line in &section.lines {
            c = c.child(t.body(line))
        }
        if s.enabled(Page::Ask)
            && let Some(id) = section.conversation_id.clone()
        {
            if let Some((source, question, answer)) = &p.answer
                && source == &id
                && question == p.question.text.trim()
            {
                c = c.child(t.body(&answer.text)).child(t.small(&answer.credit));
                for source in &answer.sources {
                    c = c.child(t.small(source))
                }
            }
            c = c.child(t.action(
                format!("paired-ask-{index}"),
                "Ask this source",
                move |s, tx| ask(s, tx, &id),
            ));
            if section.reviewable() && !review_policy(s) {
                c = c.child(t.small("Reviews need cloud access on both devices. Sensitive requests stay off ChatGPT."));
            } else if section.reviewable() {
                let source = section.clone();
                c=c.child(t.small("Your computer prepares a preview. Only Send shares the reviewed message with ChatGPT."))
                    .child(t.action(format!("paired-review-{index}"),"Review for ChatGPT",move |s,tx|prepare(s,tx,&source)));
            }
        }
    }
    c = c.child(t.heading("Computer tasks"));
    if !data.vault_ready {
        return c.child(t.small("Choose a folder on the computer to share tasks."));
    }
    c = c
        .child(input(
            t,
            p,
            "paired-title",
            "New computer task",
            |p| &p.title,
            |p| &mut p.title,
        ))
        .child(t.action("paired-capture", "Add to computer", |s, tx| {
            let change = s.paired.capture()?;
            update(s, tx, change)
        }));
    for task in &data.tasks {
        let id = task.id;
        let completed = !task.completed;
        c = c.child(t.body(&task.title)).child(t.action(
            format!("paired-task-{id}"),
            if completed {
                "Complete on computer"
            } else {
                "Reopen on computer"
            },
            move |s, tx| update(s, tx, Change::Complete { id, completed }),
        ));
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_review_stops_after_another_window_disables_ask_or_pauses_ai() {
        let root = tempfile::tempdir().unwrap();
        let mut phone = State::open(root.path()).unwrap();
        assistant::route(&mut phone, sakina_assistant::Route::LocalFirst).unwrap();
        phone.paired.question = TextEdit::new("Harbor timetable");
        phone.paired.review_revision = phone.data.ai_revision;
        assert!(can_review(&phone));
        let mut other = State::open(root.path()).unwrap();
        other.set_plugin("ask", false).unwrap();
        assert!(!can_ask(&phone));
        assert!(!can_review(&phone));
        other.set_plugin("ask", true).unwrap();
        assistant::route(&mut other, sakina_assistant::Route::Paused).unwrap();
        assert!(!can_review(&phone));
        assert!(check_review(&mut phone).is_err());
        assert!(can_ask(&other));
        assert!(!can_review(&other));
    }

    #[test]
    fn cancel_discards_excerpt_and_keeps_worker_to_observe_revocation() {
        let (send, recv) = mpsc::channel();
        let mut session = Session {
            job: Some(recv),
            reviewing: true,
            question: TextEdit::new("Private question"),
            excerpt: Some(TextEdit::new("Private text")),
            ..Default::default()
        };
        session.dismiss_review();
        assert!(!session.reviewing);
        assert!(session.excerpt.is_none());
        assert!(session.review.is_none());
        assert!(session.take_review(Uuid::new_v4()).is_err());
        send.send(Err(Failure::Denied)).ok().unwrap();
        let result = session.job.as_ref().unwrap().try_recv().unwrap();
        session.apply(result);
        assert!(session.question.text.is_empty());
        assert!(session.job.is_none());
        assert_eq!(session.error, Some(Failure::Denied));
    }

    #[test]
    fn code_stays_masked_and_expiry_drops_all_transient_inputs() {
        let mut session = Session::default();
        assert!(session.code.is_masked());
        session.title = TextEdit::new("Private task");
        session.question = TextEdit::new("Private question");
        session.apply(Err(Failure::Expired));
        assert!(session.code.is_masked());
        assert!(session.question.text.is_empty());
        assert!(session.title.text.is_empty());
        assert!(session.pair.is_none());
    }
    #[test]
    fn retry_uses_original_id_until_user_changes_the_task() {
        let mut session = Session {
            title: TextEdit::new("Bring handouts"),
            ..Default::default()
        };
        let id = |session: &mut Session| match session.capture().unwrap() {
            Change::Capture { id, .. } => id,
            _ => panic!(),
        };
        let original = id(&mut session);
        session.apply(Err(Failure::Connection));
        assert_eq!(id(&mut session), original);
        session.title = TextEdit::new("New task");
        assert_ne!(id(&mut session), original);
    }
}
