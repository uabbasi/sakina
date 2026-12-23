//! Native desktop sign-in. Only the worker touches credentials or Keychain.
//! The view holds a public account snapshot and an opaque selection.
use super::*;
use sakina_assistant::{self as ai, Access, Route};
use sakina_chatgpt::{Accounts, Error, Profile, Snapshot};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::Duration;

const POLL: Duration = Duration::from_millis(100);
const USAGE: &str = "https://chatgpt.com/settings/usage";
const CHANGED: &str = "The connection changed. Reload your accounts and try again.";

#[derive(Default)]
pub(crate) struct Session {
    accounts: Option<Accounts>,
    view: Option<Snapshot>,
    work: Option<Work>,
    checked: bool,
    pub(super) welcome: bool,
    pub(super) expanded: bool,
    status: String,
    models: Vec<ai::PlanModel>,
}

enum Action {
    Restore,
    SignIn { add: bool },
    Select(String),
    SignOut,
    Restart(sakina_chatgpt::Pending),
    List(Ticket),
}

struct Work {
    active: Arc<AtomicBool>,
    result: mpsc::Receiver<Event>,
    text: &'static str,
    cancel: bool,
}
impl Drop for Work {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}

enum Event {
    Browser(String, mpsc::Sender<bool>),
    Done(Result<Update, String>),
}
struct Update {
    accounts: Accounts,
    snapshot: Snapshot,
    result: Result<Change, String>,
}
enum Change {
    Restore,
    Connected { welcome: bool },
    SignedOut { revoked: bool },
    Listed(Vec<ai::PlanModel>),
}

impl Session {
    pub(super) fn busy(&self) -> bool {
        self.work.is_some() || self.welcome
    }
    pub(crate) fn leave(&mut self) {
        self.expanded = false;
        self.models.clear();
        if self.work.as_ref().is_some_and(|w| w.cancel) {
            self.cancel();
        }
    }
    fn cancel(&mut self) {
        if let Some(w) = &self.work {
            w.active.store(false, Ordering::Release);
            self.status = "Canceling…".into();
        }
    }
    fn selected(&self) -> Option<&Profile> {
        let view = self.view.as_ref()?;
        view.profiles
            .iter()
            .find(|p| Some(&p.id) == view.selected.as_ref())
    }
}

fn selected_plan(s: &State) -> Option<(&Profile, &PlanChoice)> {
    let p = s.chatgpt.selected()?;
    let choice = s.data.chatgpt.as_ref()?;
    (p.id == choice.profile
        && p.can_use_plan
        && p.signed_in
        && s.chatgpt.view.as_ref()?.revision == choice.revision)
        .then_some((p, choice))
}

pub(super) fn access(s: &State, route: Route) -> Option<Access> {
    if !route.allows_cloud() || s.chatgpt.busy() || s.demo || s.blocked || s.scripted {
        return None;
    }
    let (profile, choice) = selected_plan(s)?;
    let model = choice.model.as_deref().unwrap_or("Recommended model");
    Some(Access {
        route,
        revision: s.data.ai_revision,
        account: format!(
            "ChatGPT plan · {} · {model} · {}:{}",
            profile.label, profile.id, choice.revision
        ),
    })
}

/// Bind the prompt to a single registration and revision. A token rotation
/// can renew that registration, but can never switch accounts or providers.
pub(super) struct Ticket {
    accounts: Accounts,
    choice: PlanChoice,
}
impl Ticket {
    pub(super) fn capture(s: &State) -> Option<Self> {
        if s.chatgpt.busy() {
            return None;
        }
        Some(Self {
            accounts: s.chatgpt.accounts.clone()?,
            choice: selected_plan(s)?.1.clone(),
        })
    }
    fn current(&self) -> bool {
        self.accounts
            .current(&self.choice.profile, self.choice.revision)
    }
    fn token(&self, rejected: Option<&str>) -> ai::Result<String> {
        self.accounts
            .token(&self.choice.profile, self.choice.revision, rejected)
            .map_err(|e| match e {
                Error::Unavailable | Error::Storage => ai::Error::Unavailable,
                _ => ai::Error::Unauthorized,
            })
    }
    pub(super) fn send(
        &self,
        review: ai::Review,
        current: impl Fn() -> Option<Access>,
        validate: impl Fn() -> bool,
        audit: impl FnMut(&ai::Activity) -> ai::Result<()>,
    ) -> ai::Result<ai::Answer> {
        let mut provider = ai::ChatGptPlan::new(
            review.recipient(),
            |old| self.token(old),
            || self.current() && validate(),
        )?;
        if let Some(model) = &self.choice.model {
            provider = provider.with_model(model)?;
        }
        let answer = review.send_checked(&mut provider, current, &validate, audit)?;
        if !self.current() {
            return Err(ai::Error::Denied);
        }
        Ok(answer)
    }
}

fn browser(tx: &mpsc::Sender<Event>, url: &str, active: &AtomicBool) -> Result<(), Error> {
    let (send, rx) = mpsc::channel();
    tx.send(Event::Browser(url.into(), send))
        .map_err(|_| Error::Cancelled)?;
    for _ in 0..300 {
        if !active.load(Ordering::Acquire) {
            return Err(Error::Cancelled);
        }
        match rx.recv_timeout(POLL) {
            Ok(true) => return Ok(()),
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            _ => return Err(Error::Browser),
        }
    }
    Err(Error::Browser)
}

fn execute(
    accounts: &Accounts,
    action: Action,
    tx: &mpsc::Sender<Event>,
    active: &AtomicBool,
) -> Result<Change, String> {
    let live = || active.load(Ordering::Acquire);
    if !live() {
        return Err(message(Error::Cancelled));
    }
    match action {
        Action::Restore => Ok(Change::Restore),
        Action::Select(id) => {
            accounts.select(&id).map_err(message)?;
            Ok(Change::Connected { welcome: false })
        }
        Action::SignIn { add } => {
            let welcome = accounts
                .sign_in(add, |url| browser(tx, url, active), live)
                .map_err(message)?;
            Ok(Change::Connected { welcome })
        }
        Action::Restart(pending) => {
            accounts.reset_unfinished(&pending).map_err(message)?;
            execute(accounts, Action::SignIn { add: true }, tx, active)
        }
        Action::SignOut => accounts
            .sign_out()
            .map(|revoked| Change::SignedOut { revoked })
            .map_err(message),
        Action::List(ticket) => ai::ChatGptPlan::new(
            &ticket.choice.profile,
            |old| ticket.token(old),
            || live() && ticket.current(),
        )
        .and_then(|mut provider| provider.list_models())
        .map(Change::Listed)
        .map_err(message),
    }
}

fn stop_pending(s: &mut State) {
    s.assistant.invalidate_approvals();
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    s.phone.disable_cloud();
}

fn start(s: &mut State, tx: &mut Tx, action: Action) -> Outcome {
    if s.demo
        || s.scripted
        || s.blocked
        || s.chatgpt.work.is_some()
        || (!s.enabled(Page::Ask) && !matches!(action, Action::Restore | Action::SignOut))
    {
        return Err(CHANGED.into());
    }
    let (text, cancel) = match &action {
        Action::Restore => ("Opening accounts…", false),
        Action::Select(_) => ("Changing accounts…", false),
        Action::SignIn { .. } | Action::Restart(_) => {
            ("Finish signing in with OpenAI in your browser.", true)
        }
        Action::SignOut => ("Signing out…", false),
        Action::List(_) => ("Checking available models…", true),
    };
    let accounts = s.chatgpt.accounts.clone();
    let root = s.root.clone();
    let active = Arc::new(AtomicBool::new(true));
    let worker = active.clone();
    let (sender, result) = mpsc::channel();
    let changes_account = !matches!(action, Action::Restore | Action::List(_));
    std::thread::Builder::new()
        .name("chatgpt-connection".into())
        .spawn(move || {
            let update = (|| {
                let accounts = match accounts {
                    Some(existing) => existing,
                    None => Accounts::open(&root).map_err(message)?,
                };
                let result = execute(&accounts, action, &sender, &worker);
                let revision = accounts.revision();
                let snapshot = accounts.snapshot().map_err(message)?;
                let result =
                    if revision != snapshot.revision && !matches!(result, Ok(Change::Restore)) {
                        Err(CHANGED.into())
                    } else {
                        result
                    };
                Ok(Update {
                    accounts,
                    snapshot,
                    result,
                })
            })();
            let _ = sender.send(Event::Done(update));
        })
        .map_err(|_| "Couldn’t start the connection. Try again.".to_owned())?;
    if changes_account {
        stop_pending(s);
    }
    s.chatgpt.checked = true;
    s.chatgpt.status.clear();
    s.chatgpt.models.clear();
    s.chatgpt.work = Some(Work {
        active,
        result,
        text,
        cancel,
    });
    tx.wake_after(POLL);
    Ok(())
}

pub(super) fn reload(s: &mut State, tx: &mut Tx) {
    if let Err(err) = start(s, tx, Action::Restore) {
        s.chatgpt.status = err;
    }
}

fn choose(s: &mut State, choice: Option<PlanChoice>) -> Outcome {
    stop_pending(s);
    s.update(|d, _| {
        d.chatgpt = choice;
        d.smart_recipient = None;
        Ok(())
    })?;
    s.chatgpt.models.clear();
    Ok(())
}
fn select_plan(s: &mut State) -> Outcome {
    let profile = s.chatgpt.selected().ok_or(CHANGED)?.id.clone();
    let revision = s.chatgpt.view.as_ref().ok_or(CHANGED)?.revision;
    let model = s
        .data
        .chatgpt
        .as_ref()
        .filter(|c| c.profile == profile)
        .and_then(|c| c.model.clone());
    choose(
        s,
        Some(PlanChoice {
            profile,
            revision,
            model,
        }),
    )
}

fn apply(s: &mut State, update: Update) -> Outcome {
    let prev = s.chatgpt.view.replace(update.snapshot);
    s.chatgpt.accounts = Some(update.accounts);
    if prev
        .as_ref()
        .is_some_and(|p| Some(p) != s.chatgpt.view.as_ref())
    {
        stop_pending(s);
    }
    match update.result? {
        Change::Restore => {}
        Change::Connected { welcome } => {
            select_plan(s)?;
            s.chatgpt.welcome = welcome;
            if !welcome {
                s.chatgpt.status = if selected_plan(s).is_some() {
                    "Account selected. Your privacy settings still apply."
                } else {
                    "Sign in and allow plan usage to use ChatGPT here."
                }
                .into();
            }
        }
        Change::SignedOut { revoked } => {
            s.chatgpt.welcome = false;
            s.chatgpt.status = if revoked {
                "Signed out on this device."
            } else {
                "Signed out here. OpenAI didn’t confirm disconnection. Check ChatGPT settings."
            }
            .into();
        }
        Change::Listed(models) => s.chatgpt.models = models,
    }
    Ok(())
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    if !s.chatgpt.checked
        && s.data.chatgpt.is_some()
        && !s.demo
        && !s.scripted
        && !s.blocked
        && matches!(s.page, Page::Settings | Page::Ask | Page::Welcome)
    {
        reload(s, tx);
        return true;
    }
    let Some(work) = &s.chatgpt.work else {
        return false;
    };
    if work.cancel && !s.enabled(Page::Ask) {
        work.active.store(false, Ordering::Release);
    }
    tx.wake_after(POLL);
    let event = match work.result.try_recv() {
        Ok(event) => event,
        Err(mpsc::TryRecvError::Empty) => return false,
        Err(_) => Event::Done(Err(CHANGED.into())),
    };
    match event {
        Event::Browser(url, send) => {
            if !work.active.load(Ordering::Acquire)
                || !url.starts_with("https://auth.openai.com/api/accounts/authorize?")
            {
                let _ = send.send(false);
            } else {
                // Rune suppresses the entire URL, including any ID token hint.
                let ack = send.clone();
                if tx
                    .open_url_redacted_then(&url, move |_: &mut State, opened, _| {
                        let _ = ack.send(opened.is_ok());
                    })
                    .is_err()
                {
                    let _ = send.send(false);
                }
            }
        }
        Event::Done(update) => {
            s.chatgpt.work = None;
            s.chatgpt.status.clear();
            if let Err(e) = update.and_then(|change| apply(s, change)) {
                s.chatgpt.status = e;
            }
        }
    }
    true
}

fn usage(t: Theme) -> El {
    t.action("chatgpt-usage", "Manage usage", |_, tx| {
        tx.open_url(USAGE)
            .map_err(|_| "Open ChatGPT settings to check your usage.".into())
    })
}

fn sign_in(t: Theme, add: bool, label: &str) -> El {
    t.action(
        if add {
            "chatgpt-add"
        } else {
            "chatgpt-connect"
        },
        label,
        move |s, tx| start(s, tx, Action::SignIn { add }),
    )
}

fn pending(s: &State, t: Theme, work: &Work) -> El {
    let mut card = t.card().key("chatgpt-pending").child(t.body(work.text));
    if work.cancel && work.active.load(Ordering::Acquire) {
        card = card.child(t.button("chatgpt-cancel", "Cancel", |s| {
            s.chatgpt.cancel();
            Ok(())
        }));
    }
    if !s.chatgpt.status.is_empty() {
        card = card.child(t.small(&s.chatgpt.status));
    }
    card
}

pub(super) fn welcome(t: Theme) -> El {
    t.card()
        .child(t.heading("Your ChatGPT plan is connected"))
        .child(t.body("Eligible requests you choose to send to ChatGPT use your plan allowance or available credits. You can set a limit for Sakina in ChatGPT settings."))
        .child(t.small("Your privacy settings are unchanged. Choose Smart routing or review each cloud request to use your plan."))
        .child(usage(t))
        .child(t.button("chatgpt-done", "Got it", |s| {
            s.chatgpt.welcome = false;
            Ok(())
        }))
}

/// Lightweight entry points in setup and Chat. Detailed account controls
/// stay in Settings and can also be expanded from the composer.
pub(super) fn setup(s: &State, t: Theme, card: El) -> El {
    if let Some(work) = &s.chatgpt.work {
        return card.child(pending(s, t, work));
    }
    if let Some((p, _)) = selected_plan(s) {
        return card
            .child(t.small(format!("ChatGPT connected · {}", p.label)))
            .child(usage(t));
    }
    let card = if s.chatgpt.status.is_empty() {
        card
    } else {
        card.child(t.small(&s.chatgpt.status))
    };
    card.child(sign_in(t, false, "Continue with ChatGPT"))
}

pub(super) fn manage(s: &State, t: Theme) -> El {
    col()
        .key("chatgpt-manage")
        .gap(12.)
        .w_full()
        .child(t.button("chatgpt-close", "Back to Chat", |s| {
            s.chatgpt.leave();
            Ok(())
        }))
        .child(settings(s, t))
}

pub(super) fn composer(s: &State, t: Theme, mut page: El) -> El {
    if let Some(work) = &s.chatgpt.work {
        return page.child(pending(s, t, work));
    }
    if !s.chatgpt.status.is_empty() {
        page = page.child(t.small(&s.chatgpt.status).key("chatgpt-status"));
    }
    if let Some((profile, choice)) = selected_plan(s) {
        let label = if s.data.ai.route.allows_cloud() {
            "Using ChatGPT plan for cloud requests"
        } else {
            "ChatGPT connected · cloud off"
        };
        page = page
            .child(
                t.small(format!(
                    "{label} · {} · {}",
                    profile.label,
                    choice.model.as_deref().unwrap_or("Recommended model")
                ))
                .key("chatgpt-active"),
            )
            .child(usage(t));
    } else if s.data.chatgpt.is_some()
        || (s.input.text.is_empty() && s.data.ai.route != Route::Paused)
    {
        page = page.child(sign_in(t, false, "Continue with ChatGPT"));
    }
    if s.chatgpt.selected().is_some() || s.data.chatgpt.is_some() || !s.chatgpt.status.is_empty() {
        page = page.child(
            t.button("chatgpt-more", "ChatGPT accounts and models", |s| {
                s.chatgpt.expanded = true;
                Ok(())
            }),
        );
    }
    page
}

pub(super) fn settings(s: &State, t: Theme) -> El {
    if let Some(work) = &s.chatgpt.work {
        return pending(s, t, work);
    }
    let mut card = t
        .card()
        .key("chatgpt-plan")
        .child(t.heading("ChatGPT plan"));
    let connected = s.chatgpt.selected();
    if !s.chatgpt.status.is_empty() {
        card = card.child(t.body(&s.chatgpt.status));
    }
    if s.enabled(Page::Ask) {
        card = card.child(t.small(
            "OpenAI handles sign-in. Approve plan usage separately to use your allowance here. Sakina can’t read your ChatGPT conversations.",
        ));
        #[cfg(target_os = "macos")]
        {
            card = card.child(t.small("Your connection is saved in Keychain on this Mac."));
        }
        #[cfg(not(target_os = "macos"))]
        {
            card = card.child(t.small("Your sign-in lasts for this session."));
        }
    }
    if let Some(snapshot) = &s.chatgpt.view {
        for profile in &snapshot.profiles {
            let id = profile.id.clone();
            if Some(&id) == snapshot.selected.as_ref() {
                card = card.child(t.body(format!("Selected · {}", profile.label)));
            } else if s.enabled(Page::Ask) {
                card = card.child(t.action(
                    format!("chatgpt-select-{id}"),
                    format!("Use {}", profile.label),
                    move |s, tx| start(s, tx, Action::Select(id.clone())),
                ));
            }
        }
    }
    if s.enabled(Page::Ask) {
        if let Some((_, choice)) = selected_plan(s) {
            card = card
                .child(t.small(format!(
                    "Using ChatGPT plan · {}",
                    choice.model.as_deref().unwrap_or("Recommended model")
                )))
                .child(t.action("chatgpt-models", "Choose model", |s, tx| {
                    let ticket = Ticket::capture(s).ok_or(CHANGED)?;
                    start(s, tx, Action::List(ticket))
                }));
            if !s.chatgpt.models.is_empty() {
                for (index, (title, model)) in std::iter::once(("Recommended model", None))
                    .chain(
                        s.chatgpt
                            .models
                            .iter()
                            .map(|m| (m.display_name.as_str(), Some(m.slug.clone()))),
                    )
                    .enumerate()
                {
                    let old = choice.clone();
                    card =
                        card.child(t.button(format!("chatgpt-model-{index}"), title, move |s| {
                            if selected_plan(s).map(|(_, c)| c) != Some(&old) {
                                return Err(CHANGED.into());
                            }
                            choose(
                                s,
                                Some(PlanChoice {
                                    model: model.clone(),
                                    ..old.clone()
                                }),
                            )
                        }));
                }
            }
        } else if connected.is_some_and(|p| p.can_use_plan) {
            card = card.child(t.button("chatgpt-use", "Use this ChatGPT plan", select_plan));
        } else if connected.is_some_and(|p| p.signed_in) {
            card = card
                .child(t.small("Signed in. Plan usage is off."))
                .child(sign_in(t, false, "Allow ChatGPT plan usage"));
        }
        if s.data.chatgpt.is_some() && assistant::routing::api_configured() {
            card = card
                .child(t.small("Using your API key instead can incur separate charges."))
                .child(t.button("chatgpt-api", "Use my OpenAI API key", |s| choose(s, None)));
        }
        if connected.is_none_or(|p| !p.signed_in || p.can_use_plan) {
            card = card.child(sign_in(
                t,
                false,
                if connected.is_some_and(|p| p.signed_in) {
                    "Reconnect"
                } else {
                    "Continue with ChatGPT"
                },
            ));
        }
        if connected.is_some() {
            card = card.child(sign_in(t, true, "Add another account"));
        }
        if let Some(pending) = s.chatgpt.view.as_ref().and_then(|v| v.pending.clone()) {
            card = card
                .child(t.small("An earlier sign-in didn’t finish. If retrying fails, start over with a new connection. Your saved accounts will stay available."))
                .child(t.action("chatgpt-restart", "Start a new connection", move |s,tx| {
                    start(s,tx,Action::Restart(pending.clone()))
                }));
        }
    }
    if connected.is_some_and(|p| p.signed_in) {
        card = card.child(t.action("chatgpt-signout", "Sign out", |s, tx| {
            start(s, tx, Action::SignOut)
        }));
    }
    if connected.is_some() || s.data.chatgpt.is_some() || !s.chatgpt.status.is_empty() {
        card = card.child(usage(t));
    }
    if s.enabled(Page::Ask) || s.data.chatgpt.is_some() {
        card = card.child(
            t.action("chatgpt-reload", "Reload saved accounts", |s, tx| {
                start(s, tx, Action::Restore)
            }),
        );
    }
    card
}

#[cfg(test)]
mod tests;
