//! The phone never imports the computer's data into its own workspace.
//! Only explicit actions contact the private endpoint, always off the UI thread.
use super::*;
use sakina_phone::client::{self, Answer, Change, Connection, Failure, Snapshot};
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
}

pub(crate) struct Session {
    origin: TextEdit,
    code: TextEdit,
    title: TextEdit,
    draft: Option<(String, Uuid)>,
    question: TextEdit,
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

    fn apply(&mut self, result: client::Result<Update>) {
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
            Ok(Update::Answer(section, question, answer)) => {
                self.answer = Some((section, question, answer))
            }
            Err(error) => {
                if matches!(error, Failure::Expired | Failure::AlreadyPaired) {
                    *self = Session::default()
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
    if s.blocked || s.demo || s.paired.job.is_some() {
        return Err("A new request cannot start right now.".into());
    }
    let (send, recv) = mpsc::channel();
    std::thread::Builder::new()
        .name("sakina-paired".into())
        .spawn(move || {
            let _ = send.send(task());
        })
        .map_err(message)?;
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

fn ask(s: &mut State, tx: &mut Tx, section: &str) -> Outcome {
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

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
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
    if data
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
        if let Some(id) = section.conversation_id.clone() {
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
