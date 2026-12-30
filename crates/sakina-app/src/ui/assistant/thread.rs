//! Session-only chat. Selecting a source again rechecks its grant and content.
//! A prior answer is never itself treated as evidence.
use super::*;
use ai::camel::{
    Privacy,
    agent::{Plan, Read as ToolRead, Registry, SelectedNote, Tool},
    classify,
};
use sakina_modules::features::Features;

#[derive(Clone, PartialEq)]
pub(super) enum Origin {
    Notes(String),
    Today,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    Graph(String),
}

#[derive(Clone, PartialEq)]
pub(super) struct Evidence {
    origin: Origin,
    note_key: Option<String>,
    pub text: String,
    pub(super) privacy: Privacy,
}

impl Evidence {
    // Registry::notes keys include the root, revision, line and relative path.
    fn citation(&self) -> Option<(&str, i64, usize, &str)> {
        if !matches!(self.origin, Origin::Notes(_)) {
            return None;
        }
        let mut key = self.note_key.as_deref()?.splitn(4, ':');
        Some((
            key.next()?,
            key.next()?.parse().ok()?,
            key.next()?.parse().ok()?,
            key.next()?,
        ))
    }
}

impl Origin {
    fn step(&self) -> ToolRead<'_> {
        match self {
            Self::Notes(query) => ToolRead::Notes(query),
            Self::Today => ToolRead::Today,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            Self::Graph(query) => ToolRead::Graph(query),
        }
    }

    fn read(self, s: &State) -> Option<Evidence> {
        let result = self.step().execute(s)?;
        Some(Evidence {
            origin: self,
            note_key: result.note_key().map(str::to_owned),
            privacy: result.privacy(),
            text: result.into_text(),
        })
    }
}

// A second window can disable a plugin while this chat remains open.
// Check both the view's grants and the persisted ones before reusing data.
fn grants(s: &State) -> Option<Features> {
    if s.blocked || !s.enabled(Page::Ask) {
        return None;
    }
    if s.demo {
        return s.features.as_ref().ok().cloned();
    }
    Features::load(s.storage.as_ref())
        .ok()
        .filter(|f| f.enabled(Page::Ask.key()))
}

fn granted(s: &State, live: &Features, tool: Tool) -> bool {
    let page = match tool {
        Tool::Notes => Page::Notes,
        Tool::Today => Page::Today,
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        Tool::Graph if !s.demo => Page::Knowledge,
        Tool::Graph => return false,
    };
    live.enabled(page.key()) && s.enabled(page)
}

impl Registry for State {
    fn enabled(&self, tool: Tool) -> bool {
        grants(self).is_some_and(|live| granted(self, &live, tool))
            && (self.demo || self.storage.read("workspace.json").ok().as_ref() == Some(&self.raw))
    }

    fn notes(&self, query: &str) -> Option<SelectedNote> {
        let fresh;
        let notes = if self.demo {
            &self.notes
        } else {
            fresh = self.fresh_notes().unwrap_or_default();
            &fresh
        };
        let select = |root: &str, notes: &[sakina_planner::Note], minimum: Privacy| {
            let passage = search(query, notes).into_iter().next()?;
            let note = notes.iter().find(|note| note.path == passage.path)?;
            Some(SelectedNote::new(
                format!("{root}:{}:{}:{}", note.modified, passage.line, note.path),
                &note.path,
                &note.body,
                ai::evidence(&passage.title, &passage.text),
                minimum,
            ))
        };
        let selected = select("vault", notes, Privacy::Personal);
        // Phone notes folders grant on-device use only, including follow-ups.
        #[cfg(target_os = "android")]
        let selected =
            selected.or_else(|| select("android", self.android_folder.notes(), Privacy::Sensitive));
        selected
    }

    fn today(&self) -> Option<String> {
        let mut lines = vec![format!("Today · {}", self.day())];
        if self.enabled(Page::Sources) && self.data.rhythm.calendar {
            lines.push(match &self.plan.next {
                Some(next) => format!(
                    "Next · {} · {} · {}",
                    self.time(next.start),
                    next.title,
                    next.source
                ),
                None => "No upcoming appointment visible.".into(),
            });
        }
        if self.enabled(Page::Tasks) && self.data.rhythm.tasks && !self.tasks_unavailable {
            lines.push(format!("Tasks due in Today · {}", self.plan.due.len()));
            for task in self.plan.due.iter().take(8) {
                lines.push(format!("{} · {}", task.title, task.source));
            }
        }
        (lines.len() > 1).then(|| lines.join("\n"))
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn graph(&self, query: &str) -> Option<SelectedNote> {
        self.knowledge.search_for_chat(query)
    }
}

pub(super) struct Prior {
    pub(super) text: String,
    pub(super) privacy: Privacy,
}

/// Compute the label from the exact selected evidence before dispatch. An
/// unavailable pin must not silently turn into a general question.
pub(super) fn privacy_for(s: &State, evidence: Option<&Evidence>) -> Privacy {
    let Some(live) = grants(s) else {
        return Privacy::Restricted;
    };
    if evidence.is_some_and(|e| !granted(s, &live, e.origin.step().tool())) {
        return Privacy::Restricted;
    }
    let mut plan = Plan::model(classify(&s.input.text));
    if let Some(prior) = &s.assistant.prior {
        plan = plan.include(prior.privacy);
    }
    match (&s.assistant.focus, evidence) {
        (Focus::Pinned(saved), current) if current != Some(saved) => Privacy::Restricted,
        (_, Some(observed)) => plan.include(observed.privacy).privacy(),
        (Focus::Message, None) => plan.privacy(),
        _ => plan.include(Privacy::Personal).privacy(),
    }
}

#[derive(Default)]
pub(super) enum Focus {
    #[default]
    Search,
    Message,
    Pinned(Evidence),
}

impl Focus {
    pub fn resolve(&self, s: &State) -> Option<Evidence> {
        match self {
            Self::Message => None,
            Self::Search => Origin::Notes(s.input.text.clone()).read(s),
            Self::Pinned(saved) => saved.origin.clone().read(s).filter(|e| e == saved),
        }
    }
    pub fn use_passage(&self) -> bool {
        !matches!(self, Self::Message)
    }
}

pub(super) struct Replies {
    pub(super) first: Answer,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    second: Option<Answer>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    revealed: bool,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    preference: Option<usize>,
}
impl From<Answer> for Replies {
    fn from(first: Answer) -> Self {
        Self {
            first,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            second: None,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            revealed: false,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            preference: None,
        }
    }
}
#[cfg(any(target_os = "linux", target_os = "macos"))]
impl Replies {
    pub fn pair(mut first: Answer, mut second: Answer) -> Self {
        if uuid::Uuid::new_v4().as_bytes()[0] & 1 == 1 {
            std::mem::swap(&mut first, &mut second);
        }
        Self {
            second: Some(second),
            ..Self::from(first)
        }
    }
}

pub(super) struct Turn {
    pub(super) privacy: Privacy,
    pub(super) destination: Option<&'static str>,
    pub question: String,
    pub evidence: Option<Evidence>,
    pub answers: Replies,
}

impl Session {
    // Changing routes or accounts invalidates approvals, but a follow-up
    // or pinned source must keep its privacy level until explicitly cleared.
    pub(crate) fn invalidate_approvals(&mut self) {
        let focus = std::mem::take(&mut self.focus);
        let prior = self.prior.take();
        self.leave();
        self.focus = focus;
        self.prior = prior;
    }

    pub(crate) fn leave(&mut self) {
        let turns = std::mem::take(&mut self.turns);
        *self = Self {
            turns,
            ..Self::default()
        };
    }

    pub(super) fn append(&mut self, turn: Turn) {
        self.turns.insert(0, turn);
        self.turns.truncate(12);
        self.focus = Focus::Search;
        self.prior = None;
    }
}

fn read(s: &mut State, origin: Origin, question: &str) -> Outcome {
    let evidence = origin
        .read(s)
        .ok_or("No matching source available. Check your connections or try another search.")?;
    let privacy = evidence.privacy.max(classify(question));
    if privacy == Privacy::Restricted {
        return Err(message(Error::Restricted));
    }
    let answer = Answer {
        model: "Local lookup".into(),
        text: evidence.text.clone(),
    };
    s.assistant.append(Turn {
        privacy,
        destination: None,
        question: question.into(),
        evidence: Some(evidence),
        answers: answer.into(),
    });
    s.input = TextEdit::default();
    Ok(())
}
fn follow(s: &mut State, index: usize, include_reply: bool) -> Outcome {
    if grants(s).is_none() {
        return Err(message(Error::Denied));
    }
    let turn = s
        .assistant
        .turns
        .get(index)
        .ok_or("Choose a current reply.")?;
    s.assistant.focus = if let Some(evidence) = &turn.evidence {
        if evidence.origin.clone().read(s).as_ref() != Some(evidence) {
            return Err("This source changed. Look it up again.".into());
        }
        Focus::Pinned(evidence.clone())
    } else {
        Focus::Message
    };
    s.assistant.prior = include_reply.then(|| {
        let reply = &turn.answers.first;
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        let reply = turn
            .answers
            .second
            .as_ref()
            .filter(|_| turn.answers.preference == Some(1))
            .unwrap_or(reply);
        Prior {
            // Use both complete texts before clipping the visible excerpt. The
            // previous turn may itself have used an earlier private exchange.
            privacy: Plan::model(Privacy::Personal)
                .include(turn.privacy)
                .include(classify(&turn.question))
                .include(classify(&reply.text))
                .privacy(),
            text: format!(
                "You: {}\nReply: {}",
                turn.question.chars().take(100).collect::<String>(),
                reply.text.chars().take(240).collect::<String>()
            ),
        }
    });
    s.input = TextEdit::default();
    Ok(())
}

fn unpin(s: &mut State) -> Outcome {
    s.assistant.focus = Focus::Search;
    s.assistant.prior = None;
    Ok(())
}

// Reuse the same grant checks as Chat. These direct lookups never create
// a conversation, record AI activity or consult a model.
pub(super) fn local_tools(s: &State, t: Theme, mut page: El) -> El {
    let query = s.input.text.trim();
    if query.is_empty() && s.enabled(Page::Today) && s.enabled(Page::Ask) && !answers::active(s) {
        page = page.child(t.button("chat-today", "What’s next today?", answers::today));
    }
    if answers::active(s) {
        return page;
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    if !query.is_empty() && s.enabled(Page::Knowledge) && s.knowledge.attached() {
        page = page.child(
            t.button("chat-graph", "Search my open knowledge graph", |s| {
                s.assistant.lookup = None;
                s.assistant.lookup = Some(
                    Origin::Graph(s.input.text.trim().to_owned())
                        .read(s)
                        .ok_or("No current match. Open your graph or try another search.")?,
                );
                Ok(())
            }),
        );
    }
    if let Some(hit) = &s.assistant.lookup
        && match &hit.origin {
            Origin::Today => query.is_empty(),
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            Origin::Graph(q) => q == query,
            Origin::Notes(_) => false,
        }
        && Registry::enabled(s, hit.origin.step().tool())
    {
        page = page.child(
            t.card()
                .key("local-lookup")
                .child(t.body(&hit.text).wrap_anywhere()),
        );
    }
    page
}

pub(super) fn tools(s: &State, t: Theme, has_result: bool) -> El {
    let mut controls = col().w_full().gap(8.);
    match &s.assistant.focus {
        Focus::Search => {
            if has_result {
                controls = controls.child(t.button("chat-find", "Show first match in chat", |s| {
                    let q = s.input.text.clone();
                    read(s, Origin::Notes(q.clone()), &q)
                }));
            }
            if s.enabled(Page::Today) {
                controls = controls.child(t.button("chat-today", "What’s next today?", |s| {
                    read(s, Origin::Today, "What’s next today?")
                }));
            }
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            if !s.demo && s.enabled(Page::Knowledge) && !s.input.text.trim().is_empty() {
                controls =
                    controls.child(
                        t.button("chat-graph", "Search my open knowledge graph", |s| {
                            let q = s.input.text.clone();
                            read(s, Origin::Graph(q.clone()), &q).map_err(|_| "No current match. Open your graph, check for issues or try another search.".into())
                        }),
                    );
            }
            if !s.demo {
                controls = controls.child(t.button("chat-message", "Use my message alone", |s| {
                    s.assistant.focus = Focus::Message;
                    Ok(())
                }));
            }
        }
        other => {
            if !grants(s).is_some_and(|live| match other {
                Focus::Pinned(source) => granted(s, &live, source.origin.step().tool()),
                _ => true,
            }) {
                return controls
                    .child(t.small("This source is no longer available."))
                    .child(t.button("chat-unpin", "Return to note search", unpin));
            }
            if let Focus::Pinned(source) = other {
                controls = controls
                    .child(t.small("Follow-up · Using this source"))
                    .child(t.body(&source.text));
            } else if s.assistant.prior.is_none() {
                controls = controls.child(t.small("No notes or conversation history included."));
            }
            if let Some(previous) = &s.assistant.prior {
                controls = controls
                    .child(t.small("Include this previous exchange"))
                    .child(t.body(&previous.text));
            }
            controls = controls.child(t.button("chat-unpin", "Return to note search", unpin));
        }
    }
    controls
}

pub(super) fn transcript(s: &State, t: Theme, name: &str, mut page: El) -> El {
    if s.assistant.turns.is_empty() {
        return page;
    }
    page = page.child(t.button("new-chat", "New conversation", |s| {
        s.assistant = Session::default();
        s.input = TextEdit::default();
        s.body = TextEdit::default();
        s.notice = "Conversation cleared. Saved AI activity is separate.".into();
        Ok(())
    }));
    let Some(live) = grants(s) else { return page };
    for (index, turn) in s.assistant.turns.iter().enumerate() {
        if turn
            .evidence
            .as_ref()
            .is_some_and(|e| !granted(s, &live, e.origin.step().tool()))
        {
            continue;
        }
        let mut card = t
            .card()
            .child(t.small("You"))
            .child(t.body(&turn.question))
            .child(t.heading(name));
        if let Some(destination) = turn.destination {
            card = card.child(t.small(destination));
        }
        let reply = &turn.answers;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let pair = reply.second.is_some();
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let pair = false;
        if !pair {
            card = card
                .child(t.small(&reply.first.model))
                .child(t.body(&reply.first.text));
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if let Some(second) = &reply.second {
            for (i, answer) in [&reply.first, second].into_iter().enumerate() {
                let choice = if i == 0 { "A" } else { "B" };
                let heading = if reply.revealed {
                    format!(
                        "{}{}",
                        answer.model,
                        if reply.preference == Some(i) {
                            " · Your pick"
                        } else {
                            ""
                        }
                    )
                } else {
                    format!("Answer {choice}")
                };
                card = card.child(t.small(heading)).child(t.body(&answer.text));
                if !reply.revealed {
                    card = card.child(t.button(
                        format!("pick-{index}-{i}"),
                        format!("I prefer {choice}"),
                        move |s| reveal(s, index, Some(i)),
                    ));
                }
            }
            if !reply.revealed {
                card = card.child(t.button(
                    format!("reveal-{index}"),
                    "Reveal both models",
                    move |s| reveal(s, index, None),
                ));
            }
        }
        if let Some(evidence) = &turn.evidence {
            // The citation stays in the UI. Model requests keep the approved excerpt only.
            if let Some((root, modified, line, path)) = evidence.citation() {
                card = card.child(
                    t.small(sakina_planner::grounded::note_label(
                        path, line, modified, s.now, s.zone,
                    ))
                    .wrap_anywhere(),
                );
                let saved = evidence.clone();
                let (path, root) = (path.to_owned(), root.to_owned());
                card = card.child(t.button(
                    format!("chat-source-{index}"),
                    "Open cited note",
                    move |s| {
                        if saved.origin.clone().read(s).as_ref() != Some(&saved) {
                            return Err(
                                "This source changed. Ask again to see the latest version.".into(),
                            );
                        }
                        let index = s
                            .visible_notes()
                            .enumerate()
                            .position(|(i, n)| {
                                n.path == path
                                    && (root == "vault") == (i < s.notes.len())
                                    && n.modified == modified
                            })
                            .ok_or("This source changed. Ask again.")?;
                        notes::open(s, index)
                    },
                ));
            }
            if reply.first.model != "Local lookup" {
                card = card.child(t.small(&evidence.text));
            }
            if !s.demo {
                card = card.child(t.button(
                    format!("follow-{index}"),
                    "Ask about this source",
                    move |s| follow(s, index, false),
                ));
            }
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        let can_continue = !pair || reply.preference.is_some();
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        let can_continue = true;
        if can_continue && !s.demo && reply.first.model != "Local lookup" {
            card = card.child(t.button(
                format!("continue-{index}"),
                "Continue this answer",
                move |s| follow(s, index, true),
            ));
        }
        page = page.child(card);
    }
    page
}
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn reveal(s: &mut State, index: usize, pick: Option<usize>) -> Outcome {
    let turn = s
        .assistant
        .turns
        .get_mut(index)
        .ok_or("Choose a current comparison.")?;
    turn.answers.revealed = true;
    turn.answers.preference = pick;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn direct_lookup_stays_local_and_rechecks_the_note_on_follow_up() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Ask);
        let file = s.vault().join("Harbor.md");
        std::fs::write(&file, "Harbor needs twelve maps.").unwrap();
        read(&mut s, Origin::Notes("Harbor".into()), "Harbor").unwrap();
        assert!(s.assistant.turns[0].answers.first.text.contains("twelve"));
        let (root_name, _, line, path) = s.assistant.turns[0]
            .evidence
            .as_ref()
            .unwrap()
            .citation()
            .unwrap();
        assert_eq!((root_name, line, path), ("vault", 1, "Harbor.md"));
        assert!(s.history.read(HISTORY).unwrap().is_none());
        s.navigate(Page::Today);
        s.navigate(Page::Ask);
        follow(&mut s, 0, false).unwrap();
        s.input = TextEdit::new("For how many tables?");
        assert!(context(&s).unwrap().unwrap().text.contains("twelve"));
        std::fs::write(&file, "Harbor needs six maps.").unwrap();
        assert!(context(&s).is_err());
        assert_eq!(privacy_for(&s, None), Privacy::Restricted);
        assert!(follow(&mut s, 0, false).is_err());
        assert!(State::open(root.path()).unwrap().assistant.turns.is_empty());
    }

    #[test]
    fn equal_text_in_a_different_note_cannot_reuse_a_pin() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Ask);
        let first = s.vault().join("Harbor.md");
        let folder = s.vault().join("Other");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(&first, "Harbor needs twelve maps.").unwrap();
        read(&mut s, Origin::Notes("Harbor".into()), "Harbor").unwrap();
        follow(&mut s, 0, false).unwrap();
        std::fs::rename(&first, folder.join("Harbor.md")).unwrap();
        let changed = Origin::Notes("Harbor".into()).read(&s).unwrap();
        let saved = s.assistant.turns[0].evidence.as_ref().unwrap();
        assert_eq!(changed.text, saved.text);
        assert_ne!(changed.note_key, saved.note_key);
        assert!(s.assistant.focus.resolve(&s).is_none());
        assert!(follow(&mut s, 0, true).is_err());
    }

    #[test]
    fn another_window_revoking_notes_blocks_the_pin_and_prior_reply() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Ask);
        std::fs::write(s.vault().join("Harbor.md"), "Harbor needs maps.").unwrap();
        read(&mut s, Origin::Notes("Harbor".into()), "Harbor").unwrap();
        follow(&mut s, 0, true).unwrap();
        s.input = TextEdit::new("Explain quantum computing");
        assert!(context(&s).is_ok());
        let mut other = State::open(root.path()).unwrap();
        other.set_plugin(Page::Notes.key(), false).unwrap();
        assert!(s.enabled(Page::Notes));
        assert!(grants(&s).is_none());
        assert!(context(&s).is_err());
        assert_eq!(privacy_for(&s, None), Privacy::Restricted);
        assert!(follow(&mut s, 0, true).is_err());
        assert!(read(&mut s, Origin::Notes("Harbor".into()), "Harbor").is_err());
    }

    #[test]
    fn revoking_a_today_dependency_blocks_its_turn_while_ask_remains_available() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Ask);
        s.data.rhythm.calendar = true;
        read(&mut s, Origin::Today, "What’s next?").unwrap();
        follow(&mut s, 0, true).unwrap();
        s.input = TextEdit::new("Explain quantum computing");
        let before = context(&s).unwrap();
        let mut other = State::open(root.path()).unwrap();
        other.set_plugin(Page::Sources.key(), false).unwrap();
        assert!(grants(&s).is_some());
        assert_eq!(privacy_for(&s, before.as_ref()), Privacy::Restricted);
        assert!(context(&s).is_err());
        assert!(follow(&mut s, 0, true).is_err());
        unpin(&mut s).unwrap();
        assert!(s.assistant.prior.is_none());
        assert_eq!(privacy_for(&s, None), Privacy::Personal);
    }

    #[test]
    fn credentials_do_not_enter_a_lookup_turn() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Ask);
        let path = s.vault().join("Harbor.md");
        std::fs::write(&path, "Harbor needs maps.").unwrap();
        assert!(read(&mut s, Origin::Notes("Harbor".into()), "Password: example").is_err());
        std::fs::write(&path, "Harbor needs maps.\n#NoAI").unwrap();
        assert!(read(&mut s, Origin::Notes("Harbor".into()), "Harbor").is_err());
        std::fs::write(&path, "Harbor needs maps.\nPassword: example").unwrap();
        assert!(read(&mut s, Origin::Notes("Harbor".into()), "Harbor").is_err());
        assert!(s.assistant.turns.is_empty());
        assert!(s.history.read(HISTORY).unwrap().is_none());
    }

    #[test]
    fn prior_reply_requires_an_explicit_choice() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Ask);
        s.assistant.append(Turn {
            privacy: Privacy::Personal,
            destination: Some("On this device"),
            question: "Choose a color".into(),
            evidence: None,
            answers: Answer {
                model: "fixture".into(),
                text: "green".into(),
            }
            .into(),
        });
        s.input = TextEdit::new("Why?");
        assert!(!question(&s).contains("green"));
        follow(&mut s, 0, true).unwrap();
        s.input = TextEdit::new("Why?");
        assert!(question(&s).contains("green"));
        s.assistant.leave();
        assert_eq!(question(&s), "Why?");
        assert_eq!(s.assistant.turns.len(), 1);
    }

    fn continue_reply(s: &mut State, privacy: Privacy, reply: &str) {
        s.assistant.append(Turn {
            privacy,
            destination: Some("On this device"),
            question: "Why do seasons change?".into(),
            evidence: None,
            answers: Answer {
                model: "fixture".into(),
                text: reply.into(),
            }
            .into(),
        });
        follow(s, 0, true).unwrap();
        s.input = TextEdit::new("Explain quantum computing");
    }

    #[test]
    fn continuing_an_answer_preserves_private_inputs_across_multiple_rewrites() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Ask);
        s.input = TextEdit::new("Explain quantum computing");
        assert_eq!(privacy_for(&s, None), Privacy::Personal);
        s.assistant.focus = Focus::Message;
        assert_eq!(privacy_for(&s, None), Privacy::Public);
        continue_reply(&mut s, Privacy::Public, "Why is the sky blue?");
        assert_eq!(privacy_for(&s, None), Privacy::Personal);
        continue_reply(&mut s, Privacy::Sensitive, "First draft");
        for _ in 0..13 {
            let inherited = privacy_for(&s, None);
            assert_eq!(inherited, Privacy::Sensitive);
            continue_reply(&mut s, inherited, "Shorter draft");
        }
        assert_eq!(s.assistant.turns.len(), 12);
        assert_eq!(privacy_for(&s, None), Privacy::Sensitive);
        s.assistant.leave();
        s.assistant.focus = Focus::Message;
        assert_eq!(privacy_for(&s, None), Privacy::Public);
    }

    #[test]
    fn clipped_reply_still_protects_a_credential_outside_the_excerpt() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Ask);
        let reply = format!("{} password: sample", "a".repeat(250));
        continue_reply(&mut s, Privacy::Personal, &reply);
        assert!(!question(&s).contains("password"));
        assert_eq!(privacy_for(&s, None), Privacy::Restricted);
    }

    #[test]
    fn note_selection_raises_a_public_question_to_the_sources_privacy() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Ask);
        let path = s.vault().join("Harbor.md");
        std::fs::write(path, "Harbor has a new map.\n\n# Health\nReview symptoms.").unwrap();
        read(&mut s, Origin::Notes("Harbor".into()), "Harbor").unwrap();
        follow(&mut s, 0, false).unwrap();
        s.input = TextEdit::new("Explain quantum computing");
        let evidence = context(&s).unwrap();
        assert_eq!(privacy_for(&s, evidence.as_ref()), Privacy::Sensitive);
        s.blocked = true;
        assert!(s.assistant.focus.resolve(&s).is_none());
        assert_eq!(privacy_for(&s, None), Privacy::Restricted);
    }

    #[test]
    fn example_day_is_useful_without_model_or_accounts_and_honors_hidden_inputs() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.example();
        s.navigate(Page::Ask);
        assert!(
            Origin::Notes("Nadia".into())
                .read(&s)
                .unwrap()
                .text
                .contains("Nadia")
        );
        let today = Origin::Today.read(&s).unwrap();
        assert!(today.text.contains("Market closes"));
        assert!(today.text.contains("last ingredients"));
        s.data.rhythm.calendar = false;
        let text = Origin::Today.read(&s).unwrap().text;
        assert!(!text.contains("Example calendar"));
        assert!(text.contains("last ingredients"));
        s.data.rhythm.tasks = false;
        assert!(Origin::Today.read(&s).is_none());
        assert!(s.history.read(HISTORY).unwrap().is_none());
    }

    #[test]
    fn sample_chat_on_a_phone_never_shows_provider_or_write_controls() {
        use rune::{Env, Runtime};
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.example();
        s.navigate(Page::Ask);
        // The notebook tour defaults to Search. Exercise the separate chat preview here.
        s.data.ai.route = sakina_assistant::Route::Smart;
        // Exercise Rune with just the chat panel so this test also works during onboarding.
        let mut rt = Runtime::new(
            s,
            |s, _| ask(s, Theme::new(false), "Your assistant"),
            (393., 852.),
            Env::new(true, 2.),
        );
        rt.frame(0.);
        for (i, key) in ["sample-question", "chat-find", "chat-today", "new-chat"]
            .into_iter()
            .enumerate()
        {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("Missing {key}"));
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame((i + 1) as f64 * 0.02);
            assert!(rt.find("advanced-models").is_none());
            assert!(rt.find("activity").is_none());
            if key == "chat-today" {
                assert_eq!(rt.state.assistant.turns.len(), 2)
            }
        }
        assert!(rt.state.assistant.turns.is_empty());
    }
}
