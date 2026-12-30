//! Desktop private link. Sharing is opt-in for this process and vault only.
//! Each paired device starts with task access and no note or cloud access.
mod cloud;
use super::coach::Topic;
use super::*;
use sakina_assistant::camel::agent::{Registry, Tool};
use sakina_phone::{Command, Gate, Reply, Server};
use sakina_planner as planner;
use serde_json::json;
use std::{collections::HashMap, path::PathBuf, time::Duration};
use uuid::Uuid;

#[derive(Default)]
pub(crate) struct Session {
    server: Option<Server>,
    origin: TextEdit,
    owner: TextEdit,
    grants: HashMap<Uuid, Grant>,
    summaries: HashMap<Uuid, Vec<Summary>>,
    review: Option<(Uuid, Summary)>,
    reflection_picker: Option<Uuid>,
    #[cfg(target_os = "macos")]
    setup: Option<String>,
}
impl Session {
    pub(super) fn sharing(&self) -> bool {
        self.server.is_some()
    }

    pub(crate) fn disable_cloud(&mut self) {
        for (id, grant) in &mut self.grants {
            if grant.cloud.take().is_some()
                && let Some(host) = &mut self.server
            {
                host.set_cloud_review(*id, false);
            }
        }
    }
    pub(crate) fn cancel_review(&mut self) {
        self.review = None;
        self.reflection_picker = None;
    }
}
// A grant covers the displayed lines only. A source refresh cannot
// extend it to new information or to a different vault.
#[derive(Clone, PartialEq)]
struct Summary {
    vault: PathBuf,
    topic: Topic,
    lines: Vec<String>,
    reflection: Option<(Uuid, coach::memory::Revision)>,
}
impl Summary {
    fn read(s: &State, topic: Topic) -> Option<Self> {
        if !s.vault_ready() || s.demo || s.blocked {
            return None;
        }
        #[cfg(target_os = "macos")]
        if topic == Topic::Day && !s.apple.permitted() {
            return None;
        }
        let lines: Vec<String> = coach::lines(s, topic)
            .into_iter()
            .take(8)
            .map(|line| line.chars().take(850).collect())
            .collect();
        (!lines.is_empty()).then(|| Self {
            vault: s.vault(),
            topic,
            lines,
            reflection: None,
        })
    }
    fn reflections(s: &State, topic: Topic) -> Outcome<Self> {
        let (revision, lines) = coach::memory::recent(s, topic)?;
        Ok(Self {
            vault: s.vault(),
            topic,
            lines,
            reflection: Some((Uuid::new_v4(), revision)),
        })
    }
    fn label(&self) -> String {
        if self.reflection.is_some() {
            format!("{} reflections", self.topic.name())
        } else {
            self.topic.name().to_owned()
        }
    }
    fn valid(&self, s: &State) -> bool {
        if let Some((_, revision)) = &self.reflection {
            return self.vault == s.vault()
                && coach::memory::recent(s, self.topic)
                    .is_ok_and(|(current, lines)| &current == revision && lines == self.lines);
        }
        Self::read(s, self.topic).as_ref() == Some(self)
    }
    fn section(&self) -> serde_json::Value {
        if let Some((id, _)) = &self.reflection {
            json!({"title":self.label(),"source":"Reviewed coach reflections","example":false,"lines":self.lines,"conversationID":id,"allowsCloudReview":false})
        } else {
            json!({"title":self.label(),"source":"Reviewed summary","example":false,"lines":self.lines})
        }
    }
}
fn sections(s: &State, device: Uuid) -> Vec<serde_json::Value> {
    let Some(rows) = s.phone.summaries.get(&device) else {
        return vec![];
    };
    if rows.is_empty() || s.storage.read("workspace.json").ok().as_ref() != Some(&s.raw) {
        return vec![];
    }
    rows.iter()
        .filter(|copy| copy.valid(s))
        .map(Summary::section)
        .collect()
}
struct Grant {
    cloud: Option<cloud::Permit>,
    conversation: String,
    vault: PathBuf,
}
impl Grant {
    fn new(s: &State) -> Self {
        Self {
            cloud: None,
            conversation: Uuid::new_v4().to_string(),
            vault: s.vault(),
        }
    }
}

// Use the same live workspace and plugin checks as desktop chat.
fn ask_enabled(s: &State) -> bool {
    !s.demo && Registry::enabled(s, Tool::Notes)
}

fn dispatch(s: &mut State, device: Uuid, command: Command) -> Reply {
    if s.demo || s.blocked || !s.vault_ready() {
        return Reply::unavailable();
    }
    match command {
        Command::CloudReview {
            conversation_id,
            question,
            excerpt,
        } => return cloud::preview(s, device, &conversation_id, question, excerpt),
        Command::CloudSend { review_id } => return cloud::send(s, device, review_id),
        _ => (),
    }
    let grant = s
        .phone
        .grants
        .get(&device)
        .filter(|grant| grant.vault == s.vault())
        .map(|grant| grant.conversation.clone());
    if let Command::Ask {
        conversation_id,
        question,
    } = command
    {
        if !ask_enabled(s) {
            return Reply::denied();
        }
        // A reflection scope never falls through to note search or to a provider.
        if let Some(copy) = s
            .phone
            .summaries
            .get(&device)
            .into_iter()
            .flatten()
            .find(|copy| {
                copy.reflection
                    .as_ref()
                    .is_some_and(|(id, _)| id.to_string() == conversation_id)
            })
        {
            if !copy.valid(s) {
                return Reply::denied();
            }
            let text = if sakina_coach::memory::requested(&question) {
                copy.lines.join("\n")
            } else {
                "Ask “What do you remember?” to read the reflections shared with this phone."
                    .to_owned()
            };
            return Reply::json(
                &json!({"version":1,"text":text,"credit":"Reviewed coach reflections","sources":[copy.label()]}),
            );
        }
        if grant.as_deref() != Some(conversation_id.as_str()) {
            return Reply::denied();
        }
        // Return only an explicitly shared match. Never forward questions to
        // a provider or provide file paths, identifiers or whole documents.
        let Ok(notes) = s.fresh_notes() else {
            return Reply::unavailable();
        };
        let answer = planner::grounded::answer(&question, &notes, s.now, s.zone, None);
        // Keep the existing single-passage grant. A conflict needs review on the host.
        let mut text = answer.summary;
        let mut sources = vec![];
        if let Some(hit) = answer.sources.first() {
            text.push('\n');
            text.push_str(&hit.text);
            let label = hit.label.rsplit('/').next().unwrap_or_default();
            sources.push(label);
        }
        return Reply::json(
            &json!({"version":1,"text":text,"credit":"Shared Mac notes only","sources":sources}),
        );
    }
    if s.fresh_tasks().is_err() {
        return Reply::unavailable();
    }
    if command != Command::Today {
        let Ok(previous) = std::str::from_utf8(s.task_bytes.as_deref().unwrap_or_default()) else {
            return Reply::unavailable();
        };
        let changed = match command {
            Command::Capture { id, title } => planner::capture(previous, &id.to_string(), &title),
            Command::Complete { id, completed } => {
                planner::complete(previous, &id.to_string(), completed)
            }
            _ => return Reply::invalid(),
        };
        match changed {
            Err(planner::Error::InvalidId | planner::Error::InvalidTitle) => {
                return Reply::invalid();
            }
            Err(planner::Error::Missing) => return Reply::missing(),
            Err(_) => return Reply::conflict(),
            Ok(text) if text != previous => {
                if s.save_tasks(text).is_err() {
                    return Reply::conflict();
                }
            }
            Ok(_) => {}
        }
    }
    let tasks: Vec<_> = s
        .tasks
        .iter()
        .map(|task| json!({"id":task.id,"title":task.title,"completed":task.done}))
        .collect();
    let mut snapshot = json!({"version":1,"student":false,"vaultReady":true,"tasks":tasks});
    let mut shared = sections(s, device);
    if let Some(id) = grant
        && ask_enabled(s)
    {
        shared.push(json!({"title":"My notes","source":"Shared notes folder","example":false,"lines":[],"conversationID":id,"allowsCloudReview":cloud::allowed(s,device)}));
    }
    if !shared.is_empty() {
        snapshot["sharedSections"] = shared.into();
    }
    Reply::json(&snapshot)
}

const INTERVAL: Duration = Duration::from_millis(100);

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let Some(mut server) = s.phone.server.take() else {
        return false;
    };
    if s.demo || s.blocked || !s.vault_ready() {
        s.phone = Session::default();
        return true;
    }
    cloud::poll(s);
    match server.poll(|device, command| dispatch(s, device, command)) {
        Ok(changed) => {
            s.phone.server = Some(server);
            tx.wake_after(INTERVAL);
            changed
        }
        Err(_) => {
            s.phone = Session::default();
            s.notice = "Phone sharing stopped. Check the private link and start again.".into();
            true
        }
    }
}

fn start(s: &mut State, tx: &mut Tx, gate: Gate) -> Outcome {
    if s.demo
        || s.blocked
        || !s.vault_ready()
        || s.page != Page::Settings
        || s.phone.server.is_some()
    {
        return Err("Check the shared folder and phone settings.".into());
    }
    let server =
        Server::start(gate).map_err(|_| "Could not open the private connection on port 47832.")?;
    s.phone = Session {
        server: Some(server),
        ..Session::default()
    };
    tx.wake_after(INTERVAL);
    Ok(())
}

#[cfg(target_os = "macos")]
fn setup(s: &State, t: Theme, mut card: El) -> El {
    const CLIENT: &str = "/Applications/Tailscale.app/Contents/MacOS/Tailscale";
    const SCRIPT: &str = include_str!("../../../../Sources/SakinaCore/PhoneConnection.sh");
    if std::path::Path::new(CLIENT).is_file() {
        card=card.child(t.small("Run the setup command in Terminal and leave it open. When it says the details are ready, use them here within two minutes."))
            .child(t.action("phone-setup","Copy setup command",|s,tx|{
                let id=Uuid::new_v4().to_string();
                // Embed the bundled helper in a quoted here-document. No
                // text from an editable field is evaluated in the shell.
                tx.copy(format!("/bin/bash -s -- connect '{CLIENT}' {} '{id}' <<'SAKINA_PRIVATE_SETUP'\n{SCRIPT}\nSAKINA_PRIVATE_SETUP\n",std::process::id()));
                s.phone.setup=Some(id);
                Ok(())
            }));
        if let Some(expected) = &s.phone.setup {
            let expected = expected.clone();
            card = card.child(
                t.action("phone-details", "Use copied details", move |_, tx| {
                    let expected = expected.clone();
                    tx.read_clipboard(move |s: &mut State, content, tx| {
                        if s.phone.setup.as_ref() != Some(&expected) || s.page != Page::Settings {
                            return;
                        }
                        let gate = Gate::handoff(
                            content.text(),
                            &expected,
                            chrono::Utc::now().timestamp(),
                        )
                        .map_err(message);
                        if let Err(e) = gate.and_then(|g| start(s, tx, g)) {
                            s.notice = e;
                        }
                    });
                    Ok(())
                }),
            );
        }
    }
    card
}

const TOPICS: [Topic; 5] = [
    Topic::Day,
    Topic::News,
    Topic::Finance,
    Topic::Inbox,
    Topic::Health,
];

fn stop_summary(s: &mut State, id: Uuid, topic: Topic, reflections: bool) -> Outcome {
    if let Some(host) = &mut s.phone.server {
        host.disconnect_clients();
    }
    if let Some(items) = s.phone.summaries.get_mut(&id) {
        items.retain(|c| c.topic != topic || c.reflection.is_some() != reflections);
    }
    Ok(())
}

fn confirm(s: &mut State, id: Uuid, displayed: &Summary, connected: bool) -> Outcome {
    let (selected, copy) = s.phone.review.take().ok_or("Review the summary again.")?;
    if !connected
        || selected != id
        || s.page != Page::Settings
        || &copy != displayed
        || !copy.valid(s)
    {
        return Err("The source or phone changed. Review again.".into());
    }
    let items = s.phone.summaries.entry(id).or_default();
    items.retain(|c| c.topic != copy.topic || c.reflection.is_some() != copy.reflection.is_some());
    items.push(copy);
    Ok(())
}

fn summary_controls(s: &State, t: Theme, mut card: El, id: Uuid) -> El {
    if let Some((device, copy)) = &s.phone.review
        && *device == id
    {
        card = card.child(t.heading(format!("Review · {}", copy.label())));
        let displayed = copy.clone();
        for line in &copy.lines {
            card = card.child(t.body(line));
        }
        return card.child(t.small("Only these lines will be shared with this device until they change or sharing stops."))
            .child(t.button(format!("summary-confirm-{id}"),"Share these lines", move |s| {
                let connected=s.phone.server.as_ref().is_some_and(|host|host.gate().devices().iter().any(|d|d.id==id));
                confirm(s,id,&displayed,connected)
            }))
            .child(t.button(format!("summary-cancel-{id}"),"Cancel",|s|{s.phone.review=None;Ok(())}));
    }
    for topic in TOPICS {
        let active = s.phone.summaries.get(&id).is_some_and(|items| {
            items
                .iter()
                .any(|c| c.topic == topic && c.reflection.is_none())
        });
        if !active && Summary::read(s, topic).is_none() {
            continue;
        }
        let action = if active { "Stop sharing" } else { "Review" };
        card = card.child(t.button(
            format!("summary-{id}-{topic:?}"),
            format!("{action} · {}", topic.name()),
            move |s| {
                if active {
                    return stop_summary(s, id, topic, false);
                } else {
                    let copy = Summary::read(s, topic).ok_or("Source unavailable.")?;
                    s.phone.review = Some((id, copy));
                }
                Ok(())
            },
        ));
    }
    let picking = s.phone.reflection_picker == Some(id);
    card = card.child(t.button(
        format!("reflections-{id}"),
        if picking {
            "Close reflections"
        } else {
            "Review saved reflections…"
        },
        move |s| {
            s.phone.reflection_picker = (!picking).then_some(id);
            Ok(())
        },
    ));
    if picking {
        card=card.child(t.small("Choose one conversation to review its six most recent lines. A separate grant shares those exact lines with this phone."));
    }
    for topic in TOPICS {
        let active = s.phone.summaries.get(&id).is_some_and(|items| {
            items
                .iter()
                .any(|c| c.topic == topic && c.reflection.is_some())
        });
        if !active && !picking {
            continue;
        }
        let action = if active { "Stop sharing" } else { "Review" };
        card = card.child(t.button(
            format!("reflection-{id}-{topic:?}"),
            format!("{action} · {} reflections", topic.name()),
            move |s| {
                if active {
                    return stop_summary(s, id, topic, true);
                }
                if s.phone.reflection_picker != Some(id) || s.page != Page::Settings {
                    return Err("Choose the phone again.".into());
                }
                let copy = Summary::reflections(s, topic)?;
                s.phone.reflection_picker = None;
                s.phone.review = Some((id, copy));
                Ok(())
            },
        ));
    }
    card
}

pub(super) fn settings(s: &State, t: Theme) -> El {
    let mut card = t.card().child(t.heading("Private phone link"));
    if let Some(server) = &s.phone.server {
        let gate = server.gate();
        card =
            card.child(t.body(gate.origin()))
                .child(t.button("phone-stop", "Stop sharing", |s| {
                    s.phone = Session::default();
                    Ok(())
                }));
        if let Some(code) = gate.code() {
            card=card.child(t.small("Open the link from your Tailscale account. Enter this single-use code within ten minutes.")).child(t.heading(code));
        }
        card = card.child(t.button("phone-renew", "Get a new code", |s| {
            if let Some(server) = &mut s.phone.server {
                server.renew()
            }
            Ok(())
        }));
        for device in gate.devices() {
            let id = device.id;
            let allowed = s.phone.grants.contains_key(&id);
            card = card
                .child(t.body(format!("{}  ·  {}", device.label, &id.to_string()[..8])))
                .child(t.button(
                    format!("grant-{id}"),
                    if allowed {
                        "Stop sharing notes"
                    } else {
                        "Allow note questions"
                    },
                    move |s| {
                        if !allowed && !ask_enabled(s) {
                            return Err("Enable Chat to share notes.".into());
                        }
                        let grant = Grant::new(s);
                        if let Some(server) = &mut s.phone.server
                            && server.gate().devices().iter().any(|d| d.id == id)
                        {
                            server.disconnect_clients();
                            if allowed {
                                server.set_cloud_review(id, false);
                                s.phone.grants.remove(&id);
                            } else {
                                s.phone.grants.insert(id, grant);
                            }
                        }
                        Ok(())
                    },
                ))
                .child(t.button(format!("revoke-{id}"), "Remove device", move |s| {
                    if let Some(server) = &mut s.phone.server {
                        server.revoke(id)
                    }
                    s.phone.grants.remove(&id);
                    s.phone.summaries.remove(&id);
                    s.phone.cancel_review();
                    Ok(())
                }));
            if allowed {
                card = cloud::controls(s, t, card, id);
            }
            card = summary_controls(s, t, card, id);
        }
        return card.child(t.small("Allowing note questions shares matching passages and titles with that device. Refresh the browser to see changes."));
    }
    if !s.vault_ready() {
        return card.child(t.small("Choose a notes folder to share tasks."));
    }
    card=card.child(t.small("Paired phones can read tasks, add them and mark them complete. Note access requires separate permission for each phone. Sharing ends when you stop, switch folders or quit."));
    #[cfg(target_os = "macos")]
    let card = setup(s, t, card);
    card.child(t.small("For an existing private Tailscale Serve link to 127.0.0.1:47832, enter the HTTPS address and your exact account login."))
        .child(t.field(&s.phone.origin,"phone-origin","Private HTTPS address").placeholder("https://device.example.ts.net",t.quiet).on_edit(|s:&mut State|&mut s.phone.origin))
        .child(t.field(&s.phone.owner,"phone-owner","Tailscale login").on_edit(|s:&mut State|&mut s.phone.owner))
        .child(t.action("phone-start","Start sharing tasks",|s,tx|{
            let gate=Gate::new(s.phone.origin.text.trim(),s.phone.owner.text.trim()).map_err(message)?;
            start(s,tx,gate)
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;
    use tempfile::tempdir;

    struct Browser {
        gate: Gate,
        cookie: String,
    }
    impl Browser {
        fn request(path: &str, body: &str, cookie: &str) -> String {
            let method = if body.is_empty() { "GET" } else { "POST" };
            format!(
                "{method} {path} HTTP/1.1\r\nTailscale-User-Login: fixture\r\nX-Forwarded-Proto: https\r\nX-Forwarded-Host: app.ts.net\r\nOrigin: https://app.ts.net\r\nCookie: {cookie}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
        }
        fn new() -> Self {
            let mut gate = Gate::new("https://app.ts.net", "fixture").unwrap();
            let body = json!({"code":gate.code().unwrap()}).to_string();
            let raw = Self::request("/api/v1/pair", &body, "");
            let reply = gate
                .dispatch(raw.as_bytes(), Instant::now(), |_, _| panic!())
                .unwrap()
                .unwrap();
            let cookie = String::from_utf8(reply)
                .unwrap()
                .lines()
                .find_map(|s| s.strip_prefix("Set-Cookie: "))
                .unwrap()
                .split(';')
                .next()
                .unwrap()
                .to_owned();
            Self { gate, cookie }
        }
        fn call(&mut self, s: &mut State, path: &str, body: &str) -> String {
            let raw = Self::request(path, body, &self.cookie);
            String::from_utf8(
                self.gate
                    .dispatch(raw.as_bytes(), Instant::now(), |device, cmd| {
                        dispatch(s, device, cmd)
                    })
                    .unwrap()
                    .unwrap(),
            )
            .unwrap()
        }
    }

    #[test]
    fn browser_capture_and_completion_are_idempotent_and_durable() {
        let dir = tempdir().unwrap();
        let mut state = State::open(dir.path()).unwrap();
        let mut browser = Browser::new();
        let id = Uuid::new_v4();
        for (path, body) in [
            ("/api/v1/tasks", json!({"id":id,"title":"Print cards"})),
            ("/api/v1/tasks/complete", json!({"id":id,"completed":true})),
        ] {
            for _ in 0..2 {
                let response = browser.call(&mut state, path, &body.to_string());
                assert!(response.starts_with("HTTP/1.1 200"), "{response}");
                assert!(!response.contains("workspace.json"));
                assert!(!response.contains("sharedSections"));
            }
        }
        let restored = State::open(dir.path()).unwrap();
        assert_eq!(restored.tasks.len(), 1);
        assert!(restored.tasks[0].done);
    }
    #[test]
    fn summaries_bind_to_reviewed_lines_device_and_vault() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        let mut browser = Browser::new();
        let device = browser.gate.devices()[0].id;
        s.data.finance = crate::ui::finance::example();
        let copy = Summary::read(&s, Topic::Finance).unwrap();
        let read = |s: &mut State, b: &mut Browser| b.call(s, "/api/v1/today", "");
        assert!(!read(&mut s, &mut browser).contains("sharedSections"));
        s.phone.summaries.insert(device, vec![copy]);
        assert!(read(&mut s, &mut browser).contains("Reviewed summary"));
        assert!(!read(&mut s, &mut Browser::new()).contains("Reviewed summary"));
        s.data.finance = Default::default();
        assert!(!read(&mut s, &mut browser).contains("Reviewed summary"));
        s.data.finance = crate::ui::finance::example();
        s.data.vault = Some(dir.path().join("new"));
        assert!(!read(&mut s, &mut browser).contains("Reviewed summary"));
    }
    #[test]
    fn host_rechecks_persisted_access_before_sharing_a_passage() {
        let root = tempdir().unwrap();
        let mut host = State::open(root.path()).unwrap();
        std::fs::write(host.vault().join("Harbor.md"), "Harbor timetable").unwrap();
        let mut browser = Browser::new();
        let device = browser.gate.devices()[0].id;
        let grant = Grant::new(&host);
        let body = json!({"conversationID":grant.conversation,"question":"Harbor"}).to_string();
        host.phone.grants.insert(device, grant);
        let ask = |s: &mut State, b: &mut Browser| b.call(s, "/api/v1/ask", &body);
        assert!(ask(&mut host, &mut browser).contains("Harbor timetable"));
        let mut other = State::open(root.path()).unwrap();
        other.set_plugin("ask", false).unwrap();
        assert!(ask(&mut host, &mut browser).starts_with("HTTP/1.1 403"));
        other.set_plugin("ask", true).unwrap();
        assistant::route(&mut other, sakina_assistant::Route::Paused).unwrap();
        assert!(ask(&mut host, &mut browser).starts_with("HTTP/1.1 403"));
        // Once the current workspace is loaded, pause still allows local lookup.
        assert!(ask_enabled(&other));
    }
    #[test]
    fn explicit_device_and_folder_grant_required_for_note_access() {
        let dir = tempdir().unwrap();
        let mut state = State::open(dir.path()).unwrap();
        let source = state.vault().join("Harbor.md");
        std::fs::write(&source, "Harbor team meets at noon.").unwrap();
        state.reload().unwrap();
        let mut browser = Browser::new();
        let device = browser.gate.devices()[0].id;
        let grant = Grant::new(&state);
        let body = json!({"conversationID":grant.conversation,"question":"Harbor"}).to_string();
        let denied = |s: &mut State, b: &mut Browser| {
            assert!(b.call(s, "/api/v1/ask", &body).starts_with("HTTP/1.1 403"))
        };
        denied(&mut state, &mut browser);
        state.phone.grants.insert(device, grant);
        let result = browser.call(&mut state, "/api/v1/ask", &body);
        assert!(result.contains("team meets at noon."));
        assert!(!result.contains("Private/"));
        std::fs::create_dir(state.vault().join("private")).unwrap();
        std::fs::rename(&source, state.vault().join("private/Harbor.md")).unwrap();
        assert!(
            !browser
                .call(&mut state, "/api/v1/ask", &body)
                .contains("team meets at noon.")
        );
        denied(&mut state, &mut Browser::new());
        state.data.vault = Some(dir.path().join("different"));
        denied(&mut state, &mut browser);
    }
    #[test]
    fn reflection_access_requires_its_own_grant_and_never_extends_to_new_lines() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Settings);
        let mut phone = Browser::new();
        let id = phone.gate.devices()[0].id;
        let path = s.vault().join("Sakina Coach - finance.md");
        std::fs::write(
            &path,
            "# Sakina Coach - finance\n\nOlder hidden\nA\nB\nC\nD\nE\nRecent secret",
        )
        .unwrap();
        s.data.finance = crate::ui::finance::example();
        let ordinary = Summary::read(&s, Topic::Finance).unwrap();
        s.phone.summaries.insert(id, vec![ordinary]);
        let grant = Grant::new(&s);
        let query =
            json!({"conversationID":grant.conversation,"question":"Recent secret"}).to_string();
        s.phone.grants.insert(id, grant);
        assert!(
            !phone
                .call(&mut s, "/api/v1/ask", &query)
                .contains("Recent secret")
        );
        let copy = Summary::reflections(&s, Topic::Finance).unwrap();
        let scope = copy.reflection.as_ref().unwrap().0;
        let ask = json!({"conversationID":scope,"question":"What do you remember?"}).to_string();
        let today = |s: &mut State, b: &mut Browser| b.call(s, "/api/v1/today", "");
        s.phone.review = Some((id, copy.clone()));
        assert!(!today(&mut s, &mut phone).contains("Recent secret"));
        assert!(
            phone
                .call(&mut s, "/api/v1/ask", &ask)
                .starts_with("HTTP/1.1 403")
        );
        assert!(confirm(&mut s, Uuid::new_v4(), &copy, true).is_err());
        s.phone.review = Some((id, copy.clone()));
        confirm(&mut s, id, &copy, true).unwrap();
        let reply = today(&mut s, &mut phone);
        assert!(reply.contains("Recent secret") && !reply.contains("Older hidden"));
        assert!(reply.contains("Reviewed summary") && reply.contains("Reviewed coach reflections"));
        assert!(!today(&mut s, &mut Browser::new()).contains("Recent secret"));
        assert!(
            phone
                .call(&mut s, "/api/v1/ask", &ask)
                .contains("Recent secret")
        );
        assert!(
            Browser::new()
                .call(&mut s, "/api/v1/ask", &ask)
                .starts_with("HTTP/1.1 403")
        );
        stop_summary(&mut s, id, Topic::Finance, false).unwrap();
        s.phone.grants.remove(&id);
        let remaining = today(&mut s, &mut phone);
        assert!(remaining.contains("Recent secret") && !remaining.contains("Reviewed summary"));
        assert!(remaining.contains("\"allowsCloudReview\":false"));
        stop_summary(&mut s, id, Topic::Finance, true).unwrap();
        assert!(!today(&mut s, &mut phone).contains("Recent secret"));
        assert!(
            phone
                .call(&mut s, "/api/v1/ask", &ask)
                .starts_with("HTTP/1.1 403")
        );
        s.phone.review = Some((id, copy.clone()));
        confirm(&mut s, id, &copy, true).unwrap();
        std::fs::write(&path, "Unreviewed").unwrap();
        let changed = today(&mut s, &mut phone);
        assert!(!changed.contains("Unreviewed") && !changed.contains("Recent secret"));
        assert!(
            phone
                .call(&mut s, "/api/v1/ask", &ask)
                .starts_with("HTTP/1.1 403")
        );
        s.phone.review = Some((id, copy.clone()));
        assert!(confirm(&mut s, id, &copy, true).is_err());
        std::fs::rename(&path, root.path().join("moved.md")).unwrap();
        assert!(!today(&mut s, &mut phone).contains("Reviewed coach reflections"));
    }
}
