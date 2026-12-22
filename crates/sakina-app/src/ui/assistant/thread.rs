//! Session-only chat. Selecting a source again rechecks its grant and content.
//! A prior answer is never itself treated as evidence.
use super::*;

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
    pub text: String,
}

impl Origin {
    fn read(self, s: &State) -> Option<Evidence> {
        if !s.enabled(Page::Ask) || s.blocked {
            return None;
        }
        let text = match &self {
            Self::Notes(query) if s.enabled(Page::Notes) => {
                let fresh;
                let notes = if s.demo {
                    &s.notes
                } else {
                    fresh = s.fresh_notes().unwrap_or_default();
                    &fresh
                };
                let matches = search(query, notes);
                #[cfg(target_os = "android")]
                let matches = matches
                    .into_iter()
                    .chain(search(query, s.android_folder.notes()))
                    .collect::<Vec<_>>();
                let p = matches.first()?;
                ai::evidence(&p.title, &p.text)
            }
            Self::Today if s.enabled(Page::Today) => {
                let mut lines = vec![format!("Today · {}", s.day())];
                if s.enabled(Page::Sources) && s.data.rhythm.calendar {
                    lines.push(match &s.plan.next {
                        Some(next) => format!(
                            "Next · {} · {} · {}",
                            s.time(next.start),
                            next.title,
                            next.source
                        ),
                        None => "No upcoming appointment visible.".into(),
                    });
                }
                if s.enabled(Page::Tasks) && s.data.rhythm.tasks && !s.tasks_unavailable {
                    lines.push(format!("Tasks due in Today · {}", s.plan.due.len()));
                    for task in s.plan.due.iter().take(8) {
                        lines.push(format!("{} · {}", task.title, task.source));
                    }
                }
                if lines.len() == 1 {
                    return None;
                }
                lines.join("\n").chars().take(1200).collect()
            }
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            Self::Graph(query) if s.enabled(Page::Knowledge) && !s.demo => {
                s.knowledge.search_for_chat(query)?
            }
            _ => return None,
        };
        Some(Evidence { origin: self, text })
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
    pub question: String,
    pub evidence: Option<Evidence>,
    pub answers: Replies,
}

impl Session {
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
    let answer = Answer {
        model: "Local lookup".into(),
        text: evidence.text.clone(),
    };
    s.assistant.append(Turn {
        question: question.into(),
        evidence: Some(evidence),
        answers: answer.into(),
    });
    s.input = TextEdit::default();
    Ok(())
}
fn follow(s: &mut State, index: usize, include_reply: bool) -> Outcome {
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
        format!(
            "You: {}\nReply: {}",
            turn.question.chars().take(100).collect::<String>(),
            reply.text.chars().take(240).collect::<String>()
        )
    });
    s.input = TextEdit::default();
    Ok(())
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
                    .child(t.body(previous));
            }
            controls = controls.child(t.button("chat-unpin", "Return to note search", |s| {
                s.assistant.focus = Focus::Search;
                s.assistant.prior = None;
                Ok(())
            }));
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
    for (index, turn) in s.assistant.turns.iter().enumerate() {
        let mut card = t
            .card()
            .child(t.small("You"))
            .child(t.body(&turn.question))
            .child(t.heading(name));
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
        assert!(s.history.read(HISTORY).unwrap().is_none());
        s.navigate(Page::Today);
        s.navigate(Page::Ask);
        follow(&mut s, 0, false).unwrap();
        s.input = TextEdit::new("For how many tables?");
        assert!(context(&s).unwrap().unwrap().text.contains("twelve"));
        std::fs::write(&file, "Harbor needs six maps.").unwrap();
        assert!(context(&s).is_err());
        assert!(follow(&mut s, 0, false).is_err());
        assert!(State::open(root.path()).unwrap().assistant.turns.is_empty());
    }

    #[test]
    fn prior_reply_requires_an_explicit_choice() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Ask);
        s.assistant.append(Turn {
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

    #[test]
    fn example_day_is_useful_without_model_or_accounts_and_honors_hidden_inputs() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.example();
        s.navigate(Page::Ask);
        assert!(
            Origin::Notes("Harbor".into())
                .read(&s)
                .unwrap()
                .text
                .contains("Harbor")
        );
        let today = Origin::Today.read(&s).unwrap();
        assert!(today.text.contains("Harbor workshop"));
        assert!(today.text.contains("handouts"));
        s.data.rhythm.calendar = false;
        let text = Origin::Today.read(&s).unwrap().text;
        assert!(!text.contains("Example calendar"));
        assert!(text.contains("handouts"));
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
