//! Desktop private link. Sharing is opt-in for this process and vault only.
//! Each paired device starts with task access and no note or cloud access.
mod cloud;
use super::coach::Topic;
use super::*;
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
    #[cfg(target_os = "macos")]
    setup: Option<String>,
}
impl Session {
    pub(super) fn disable_cloud(&mut self) {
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
    }
}
// A grant covers the displayed lines only. A source refresh cannot
// extend it to new information or to a different vault.
#[derive(Clone, PartialEq)]
struct Summary {
    vault: PathBuf,
    topic: Topic,
    lines: Vec<String>,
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
        })
    }
    fn valid(&self, s: &State) -> bool {
        Self::read(s, self.topic).as_ref() == Some(self)
    }
}
fn sections(s: &State, device: Uuid) -> Vec<serde_json::Value> {
    let Some(rows) = s.phone.summaries.get(&device) else {
        return vec![];
    };
    if rows.is_empty() || s.storage.read("workspace.json").ok().as_ref() != Some(&s.raw) {
        return vec![];
    }
    rows.iter().filter(|copy| copy.valid(s)).map(|copy|
        json!({"title":copy.topic.name(),"source":"Reviewed summary","example":false,"lines":copy.lines})
    ).collect()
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
        if grant.as_deref() != Some(conversation_id.as_str()) {
            return Reply::denied();
        }
        // Return only an explicitly shared match. Never forward questions to
        // a provider or provide file paths, identifiers or whole documents.
        let Ok(notes) = s.fresh_notes() else {
            return Reply::unavailable();
        };
        let found = planner::search(&question, &notes);
        return if let Some(p) = found.first() {
            Reply::json(
                &json!({"version":1,"text":p.text,"credit":"Matching passage","sources":[p.title]}),
            )
        } else {
            Reply::json(
                &json!({"version":1,"text":"No matching passages.","credit":"Local search","sources":[]}),
            )
        };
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
    if let Some(id) = grant {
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

fn summary_controls(s: &State, t: Theme, mut card: El, id: Uuid) -> El {
    if let Some((device, copy)) = &s.phone.review
        && *device == id
    {
        card = card.child(t.heading(format!("Review · {}", copy.topic.name())));
        for line in &copy.lines {
            card = card.child(t.body(line));
        }
        return card.child(t.small("Only these lines will be shared with this device until they change or sharing stops."))
            .child(t.button(format!("summary-confirm-{id}"),"Share these lines", move |s| {
                let (selected,copy)=s.phone.review.take().ok_or("Review the summary again.")?;
                if selected!=id || !copy.valid(s) || !s.phone.server.as_ref().is_some_and(|host|host.gate().devices().iter().any(|d|d.id==id)) {
                    return Err("The source or phone changed. Review again.".into());
                }
                s.phone.summaries.entry(id).or_default().push(copy);
                Ok(())
            }))
            .child(t.button(format!("summary-cancel-{id}"),"Cancel",|s|{s.phone.review=None;Ok(())}));
    }
    for topic in [
        Topic::Day,
        Topic::News,
        Topic::Finance,
        Topic::Inbox,
        Topic::Health,
    ] {
        let active = s
            .phone
            .summaries
            .get(&id)
            .is_some_and(|items| items.iter().any(|c| c.topic == topic));
        if !active && Summary::read(s, topic).is_none() {
            continue;
        }
        let action = if active { "Stop sharing" } else { "Review" };
        card = card.child(t.button(
            format!("summary-{id}-{topic:?}"),
            format!("{action} · {}", topic.name()),
            move |s| {
                if active {
                    if let Some(host) = &mut s.phone.server {
                        host.disconnect_clients();
                    }
                    if let Some(items) = s.phone.summaries.get_mut(&id) {
                        items.retain(|c| c.topic != topic);
                    }
                } else {
                    let copy = Summary::read(s, topic).ok_or("Source unavailable.")?;
                    s.phone.review = Some((id, copy));
                }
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
                    s.phone.review = None;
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
        .child(text_input(&s.phone.origin,TextStyle::new(15.,450.)).key("phone-origin").label("Private HTTPS address").placeholder("https://device.example.ts.net",t.quiet).h(46.).px(12.).w_full().radius(10.).fill(t.bg).color(t.ink).on_edit(|s:&mut State|&mut s.phone.origin))
        .child(text_input(&s.phone.owner,TextStyle::new(15.,450.)).key("phone-owner").label("Tailscale login").placeholder("Tailscale login",t.quiet).h(46.).px(12.).w_full().radius(10.).fill(t.bg).color(t.ink).on_edit(|s:&mut State|&mut s.phone.owner))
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
}
