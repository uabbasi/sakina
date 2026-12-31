//! First run and Settings use the same provider sessions and import review.
//! Local setup, experience and shortcuts. No plugin permissions are stored here.
use super::*;
use crate::study::Event as Milestone;
use sakina_assistant::Route;
use sakina_storage::Storage;
use serde::{Deserialize, Serialize};

pub(in crate::ui) mod files;
#[cfg(test)]
mod tests;

const KEY: &str = "welcome.json";

#[derive(Default, Copy, Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
enum Step {
    #[default]
    Name,
    Moment,
    Connect,
    Build,
    Apple,
    Conversations,
    Google,
    Notes,
    Tasks,
    Trello,
    Ready,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    #[serde(default)]
    look: Look,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    extensions: Vec<(Look, notes::Extension)>,
    name: String,
    step: Step,
    complete: bool,
}

#[derive(Default)]
pub(crate) struct Session {
    profile: Profile,
    pub(super) week_day: u64,
    pub(super) tour_step: usize,
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    pub(super) selected_person: usize,
    pub(super) choosing: bool,
    pub(super) first_note: bool,
    options: bool,
    naming: bool,
    original: Option<Vec<u8>>,
    damaged: bool,
    pub(super) selection: Option<uuid::Uuid>,
    import: Option<files::Import>,
}

fn name(input: &str) -> Outcome<String> {
    let value = input.trim();
    if value.chars().count() > 32 || value.chars().any(char::is_control) {
        return Err("Choose a name up to 32 characters on one line.".into());
    }
    Ok(value.to_owned())
}

impl Session {
    pub(crate) fn load(storage: &dyn Storage) -> Self {
        match storage.read(KEY) {
            Ok(None) => return Self::default(),
            Ok(Some(bytes)) => {
                if let Ok(profile) = serde_json::from_slice::<Profile>(&bytes)
                    && name(&profile.name).is_ok()
                {
                    return Self {
                        profile,
                        original: Some(bytes),
                        ..Self::default()
                    };
                }
            }
            Err(_) => {}
        }
        Self {
            damaged: true,
            ..Self::default()
        }
    }
    pub(super) fn damaged(&self) -> bool {
        self.damaged
    }
    pub(crate) fn look(&self) -> Look {
        self.profile.look
    }
    pub(super) fn flipped(&self, extension: notes::Extension) -> bool {
        self.profile.extensions.contains(&(self.look(), extension))
    }

    pub(crate) fn show_look(&mut self, look: Look) {
        self.profile.look = look;
        self.week_day = 0;
    }
    pub(crate) fn name(&self) -> &str {
        if self.profile.name.is_empty() {
            "Your assistant"
        } else {
            &self.profile.name
        }
    }
    pub(crate) fn leave(&mut self) {
        self.first_note = false;
        self.options = false;
        self.choosing = false;
        self.naming = false;
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
        {
            self.selected_person = 0;
        }
        self.selection = None;
        self.import = None;
    }
}

pub(crate) fn first_run(s: &mut State) {
    if !s.onboarding.profile.complete
        && !s.onboarding.damaged
        && !s.demo
        && !s.blocked
        && s.features.is_ok()
    {
        s.page = Page::Welcome;
        measure_step(s, s.onboarding.profile.step);
        if s.onboarding.profile.step == Step::Name {
            s.onboarding.naming = !s.onboarding.profile.name.is_empty();
        }
        s.input = TextEdit::new(s.onboarding.profile.name.clone());
    } else if s.onboarding.profile.complete && !s.demo && !s.blocked && s.enabled(Page::Home) {
        s.page = Page::Home;
    }
}

fn demo(s: &mut State, look: Look, welcome: bool) {
    s.onboarding.show_look(look);
    s.example();
    if welcome {
        s.page = Page::Welcome;
    }
}
pub(crate) fn scene(s: &mut State) {
    demo(s, Look::Still, true)
}
pub(crate) fn pace(s: &mut State) {
    demo(s, Look::Pace, true)
}
pub(crate) fn folio(s: &mut State) {
    demo(s, Look::Folio, true)
}
pub(crate) fn launch_day(s: &mut State) {
    demo(s, Look::Pace, false)
}
pub(crate) fn campus(s: &mut State) {
    demo(s, Look::Folio, false)
}

pub(super) fn choose(s: &mut State, look: Look) -> Outcome {
    if s.demo || s.blocked || s.scripted || s.onboarding.damaged || s.onboarding.look() == look {
        return Ok(());
    }
    match s.page {
        Page::Welcome if s.onboarding.profile.step == Step::Name => {
            // Just preview. No setup file until the user continues.
            s.measure(Milestone::LookPreview);
        }
        Page::Home
            if s.moment.has_draft()
                || !s.school.course.text.trim().is_empty()
                || !s.input.text.trim().is_empty()
                || !s.body.text.trim().is_empty() =>
        {
            return Err("Save or clear your entry before switching modes.".into());
        }
        Page::Settings | Page::Notes | Page::Home => {
            let mut profile = s.onboarding.profile.clone();
            profile.look = look;
            persist(s, profile)?;
        }
        _ => return Err("Choose a look in Settings.".into()),
    }
    s.onboarding.show_look(look);
    Ok(())
}

pub(super) fn toggle_extension(s: &mut State, extension: notes::Extension) -> Outcome {
    if s.demo
        || s.scripted
        || s.blocked
        || s.onboarding.damaged
        || !matches!(s.page, Page::Notes | Page::Settings | Page::Home)
        || !extension.available(s)
    {
        return Err("This tool is unavailable in this experience.".into());
    }
    let mut next = s.onboarding.profile.clone();
    let key = (next.look, extension);
    if s.onboarding.flipped(extension) {
        next.extensions.retain(|v| *v != key);
    } else {
        next.extensions.push(key);
    }
    persist(s, next)
}

fn save(s: &mut State, step: Step, complete: bool) -> Outcome {
    if s.demo || s.scripted || s.blocked || s.page != Page::Welcome || s.onboarding.damaged {
        return Err("Return to setup in your own workspace.".into());
    }
    let mut next = s.onboarding.profile.clone();
    if next.step == Step::Name {
        next.name = name(&s.input.text)?;
    }
    next.step = step;
    next.complete |= complete;
    persist(s, next)?;
    s.onboarding.leave();
    s.moment.leave();
    s.pilot.leave();
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    {
        s.knowledge.cancel_edit();
        s.conversations.leave();
    }
    s.source_draft = None;
    s.input = if step == Step::Name {
        s.onboarding.options = true;
        s.onboarding.naming = !s.onboarding.profile.name.is_empty();
        TextEdit::new(s.onboarding.profile.name.clone())
    } else {
        TextEdit::default()
    };
    Ok(())
}

fn measure_step(s: &mut State, step: Step) {
    s.measure(match step {
        Step::Name => Milestone::Welcome,
        Step::Moment => Milestone::QuickStart,
        Step::Connect => Milestone::Connect,
        Step::Ready => Milestone::Ready,
        Step::Build => Milestone::GraphReview,
        Step::Apple
        | Step::Conversations
        | Step::Google
        | Step::Trello
        | Step::Tasks
        | Step::Notes => Milestone::SourceReview,
    });
}

fn go(s: &mut State, step: Step) -> Outcome {
    save(s, step, false)?;
    measure_step(s, step);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if step != Step::Ready {
        s.chatgpt.leave();
    }
    Ok(())
}

pub(super) fn finish(s: &mut State, page: Page) -> Outcome {
    save(s, Step::Connect, true)?;
    s.measure(Milestone::SetupComplete);
    s.navigate(page);
    Ok(())
}

fn next(t: Theme, key: &str, label: &str, step: Step) -> El {
    t.button(key, label, move |s| go(s, step))
}

// Only in-memory welcome controls travel across the sample. Keep the profile
// and its revision from the freshly reopened personal workspace.
pub(crate) fn resume_name(s: &mut State, look: Look, draft: String) {
    if s.blocked || s.demo || s.onboarding.damaged || s.features.is_err() {
        return;
    }
    s.navigate(Page::Welcome);
    s.onboarding.profile.step = Step::Name;
    s.onboarding.options = true;
    s.onboarding.show_look(look);
    s.onboarding.naming = !draft.is_empty() || !s.onboarding.profile.name.is_empty();
    s.input = TextEdit::new(draft);
}

pub(super) fn take_tour(s: &mut State) -> Outcome {
    if has_draft(s) || s.preview.is_some() || (s.page == Page::Welcome && !s.body.text.is_empty()) {
        return Err("Finish or discard the current draft before opening the sample.".into());
    }
    s.measure(Milestone::SampleOpened);
    s.example();
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    knowledge::start::prepare_tour(s);
    Ok(())
}

pub(super) fn revisit(s: &State, t: Theme) -> El {
    let paused = assistant::search_only(s);
    let mut card = t.card().child(t.heading(if paused {
        "Using Sakina without AI"
    } else {
        s.onboarding.name()
    }));
    if s.enabled(Page::Ask) {
        card = if paused {
            card.child(t.small(
                "Chat answers questions about your day and notes on this device. No language model runs.",
            ))
            .child(t.button("resume-ai", "Turn on device AI", |s| {
                assistant::route(s, Route::Local)
            }))
            .child(assistant::activity_button(t))
        } else {
            card.child(t.button("settings-pause-ai", "Use without AI", |s| {
                assistant::route(s, Route::Paused)
            }))
        };
    }
    let tour = t.button("example", nav::EXAMPLE, take_tour);
    if s.onboarding.damaged {
        return card.child(tour).child(t.small("Couldn’t read welcome.json. Check the file before changing setup. Your connections are still available below."));
    }
    let edit = t.button("welcome-revisit", "Revisit welcome", |s| {
        resume_name(s, s.onboarding.look(), s.onboarding.profile.name.clone());
        Ok(())
    });
    card.child(row().w_full().gap(8.).child(tour).child(edit))
        .child(t.button("welcome-manage", "Manage connections", |s| {
            s.navigate(Page::Welcome);
            s.onboarding.profile.step = Step::Connect;
            Ok(())
        }))
}

pub(crate) fn can_join(s: &State) -> bool {
    s.page == Page::Welcome
        && s.onboarding.profile.step == Step::Name
        && !s.onboarding.damaged
        && s.onboarding.original.is_none()
}

fn submit_name(s: &mut State, tx: &mut Tx) {
    if s.page != Page::Welcome || s.onboarding.profile.step != Step::Name {
        return;
    }
    s.notice.clear();
    match go(s, Step::Connect) {
        Ok(()) => tx.blur(),
        Err(error) => {
            s.notice = error;
            if s.onboarding.naming {
                tx.focus("input", tx.by_keys());
            }
        }
    }
}

fn without_ai(s: &mut State, page: Page) -> Outcome {
    if s.page != Page::Welcome
        || s.onboarding.profile.step != Step::Name
        || s.scripted
        || s.demo
        || s.onboarding.damaged
        || s.blocked
    {
        return Err("Open your own workspace to change this setting.".into());
    }
    // Validate before touching either file. Save the route first so that an
    // interrupted setup can never finish with model requests still enabled.
    name(&s.input.text)?;
    if s.storage.read(KEY).map_err(message)? != s.onboarding.original {
        return Err("Setup changed. Reopen Sakina before continuing.".into());
    }
    assistant::route(s, Route::Paused)?;
    finish(s, page)
}

fn persist(s: &mut State, next: Profile) -> Outcome {
    let bytes = serde_json::to_vec(&next).map_err(message)?;
    s.storage
        .replace(KEY, s.onboarding.original.as_deref(), &bytes)
        .map_err(|_| "Setup couldn’t be saved. Reopen Sakina to check for changes.")?;
    s.onboarding.original = Some(bytes);
    s.onboarding.profile = next;
    Ok(())
}

pub(super) fn begin(s: &mut State, tx: &mut Tx) {
    if s.onboarding.look() != Look::Still && s.enabled(Page::Home) && !s.demo && !s.scripted {
        s.notice = if s.raw.is_none() && s.onboarding.original.is_none() {
            without_ai(s, Page::Home)
        } else {
            finish(s, Page::Home)
        }
        .err()
        .unwrap_or_default();
        return;
    }
    if !s.enabled(Page::Notes) || (!s.demo && !s.vault_ready()) {
        s.onboarding.options = true;
        return;
    }
    s.notice = open_editor(s, tx).err().unwrap_or_default();
}

fn open_editor(s: &mut State, tx: &mut Tx) -> Outcome {
    if s.library.saved.pending {
        if s.raw.is_none() && s.onboarding.original.is_none() {
            without_ai(s, Page::Notes)?;
        } else {
            finish(s, Page::Notes)?;
        }
        notes::recovery::resume(s)?;
    } else {
        s.onboarding.profile.name = name(&s.input.text)?;
        notes::compose(s, "", "")?;
        s.onboarding.first_note = !s.demo && !s.scripted;
    }
    tx.focus("body", true);
    Ok(())
}

// Opening an empty editor must still allow a sample tour without committing
// a profile. Persist only on Save or when leaving for the user's workspace.
pub(super) fn accept_notebook(s: &mut State) -> Outcome {
    if !s.onboarding.first_note {
        return Ok(());
    }
    if s.blocked
        || s.onboarding.damaged
        || s.storage.read(KEY).map_err(message)? != s.onboarding.original
    {
        return Err("Setup changed. Copy your draft before reopening Sakina.".into());
    }
    if s.raw.is_none() && s.onboarding.original.is_none() {
        assistant::route(s, Route::Paused)?;
    }
    let mut profile = s.onboarding.profile.clone();
    profile.step = Step::Connect;
    profile.complete = true;
    persist(s, profile)?;
    s.onboarding.first_note = false;
    s.measure(Milestone::SetupComplete);
    Ok(())
}

pub(super) fn setup_options(s: &mut State) -> Outcome {
    if !s.onboarding.first_note || !notes::blank(s) {
        return Err("Save your note before opening setup.".into());
    }
    notes::recovery::clear(s)?;
    resume_name(s, s.onboarding.look(), s.onboarding.profile.name.clone());
    Ok(())
}

fn local_start(s: &State) -> Page {
    [Page::Home, Page::Today, Page::Notes, Page::Tasks]
        .into_iter()
        .find(|page| s.enabled(*page))
        .unwrap_or(Page::Settings)
}

fn options(s: &State, t: Theme) -> El {
    let mut panel = col()
        .instant_changes()
        .w_full()
        .gap(12.)
        .child(t.look.display("Setup options", 26., t.ink))
        .child(
            t.button("welcome-example", "Explore a sample notebook", take_tour)
                .w_full(),
        )
        .child(
            t.button(
                "welcome-look",
                format!("Experience   ·   {}", t.look.label()),
                |s| {
                    s.onboarding.choosing = !s.onboarding.choosing;
                    Ok(())
                },
            )
            .w_full()
            .fill(t.card),
        );
    if s.onboarding.choosing {
        let description = match t.look {
            Look::Rhythm | Look::Compass => t.look.purpose(),
            Look::Still => {
                "Calm makes room for reflection in today’s note. The sample follows a neighborhood dinner."
            }
            Look::Pace => {
                "Pace pairs tasks with timed focus sessions. The sample follows a product launch."
            }
            Look::Folio => {
                "Folio pairs class notes with upcoming assignments. The sample follows a biology student."
            }
        };
        panel = panel
            .child(look::looks(t, true))
            .child(t.small(description));
    }
    if s.onboarding.naming {
        panel = panel.child(t.small("An assistant can answer questions about your notes. You can choose a name or keep using local search.")).child(
            t.input(s, "Assistant name · optional")
                .on_submit(submit_name),
        );
    } else {
        panel = panel.child(
            t.action("welcome-name", "Personal assistant", |s, tx| {
                s.onboarding.naming = true;
                tx.focus("input", tx.by_keys());
                Ok(())
            })
            .w_full()
            .fill(t.card),
        );
    }
    panel = panel.child(
        t.action(
            "welcome-next",
            if s.onboarding.naming {
                "Save and continue"
            } else {
                "Set up connections"
            },
            |s, tx| {
                submit_name(s, tx);
                Ok(())
            },
        )
        .w_full(),
    );
    if s.onboarding.naming {
        panel = panel.child(
            t.button("welcome-without-ai", "Use without AI", |s| {
                without_ai(s, local_start(s))
            })
            .fill(t.bg),
        );
    }
    if !s.demo && !s.scripted && can_join(s) {
        panel = panel.child(pilot::invite(s, t).fill(t.bg));
    }
    panel
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
pub(super) fn reviewing_activity(s: &State) -> bool {
    s.page == Page::Welcome && s.onboarding.profile.step == Step::Conversations
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
pub(super) fn building(s: &State) -> bool {
    s.page == Page::Welcome && s.onboarding.profile.step == Step::Build
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
pub(super) fn build(s: &mut State) -> Outcome {
    if !s.enabled(Page::Knowledge) || s.demo || s.blocked || s.scripted {
        return Err("Open your own workspace to start your graph.".into());
    }
    if s.moment.has_draft() {
        return Err("Save or discard your draft before reviewing your day.".into());
    }
    if !matches!(s.page, Page::Welcome | Page::Today) {
        return Err("Open Today to review your day.".into());
    }
    if s.page != Page::Welcome {
        s.navigate(Page::Welcome);
        s.onboarding.profile.step = Step::Connect;
    }
    go(s, Step::Build)
}

fn next_stage(s: &State, t: Theme) -> El {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    if knowledge::start::available(s) {
        return t
            .button("welcome-build", "Review my day and people", build)
            .w_full();
    }
    let _ = s;
    next(t, "welcome-ready", "Continue", Step::Ready).w_full()
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(super) fn google_options(s: &mut State) {
    if s.onboarding.damaged {
        s.navigate(Page::Settings);
        s.settings = Settings::Connections;
        return;
    }
    s.navigate(Page::Welcome);
    s.onboarding.profile.step = Step::Google;
}

#[cfg(target_os = "macos")]
pub(super) fn apple_open(s: &State) -> bool {
    s.page == Page::Welcome && s.onboarding.profile.step == Step::Apple
}

fn connect(s: &State, t: Theme) -> El {
    let title = if s.data.ai.route == Route::Paused || s.onboarding.profile.name.is_empty() {
        "What belongs in your day?".into()
    } else {
        format!("What can {} help with?", s.onboarding.name())
    };
    let mut body=col().w_full().gap(12.)
        .child(t.heading(title))
        .child(t.small("Start with a calendar or choose just the things you use. You can always come back from Settings."));
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    if knowledge::start::available(s) {
        body = body.child(next_stage(s, t));
    }
    if s.enabled(Page::Notes) && s.vault_ready() && !s.demo {
        body = body.child(next(
            t,
            "welcome-moment",
            "Start with a local note",
            Step::Moment,
        ));
    }
    if s.enabled(Page::Sources) {
        #[cfg(target_os = "macos")]
        {
            body=body.child(t.card().child(t.heading("Apple"))
                .child(t.small("Search unlocked notes, calendars, reminders and contacts together. Your Mac asks for each permission."))
                .child(row().child(t.action("welcome-apple","Connect Apple",|s,tx|{
                    go(s,Step::Apple)?;
                    apple::connect_all(s,tx)
                }))));
        }
        #[cfg(target_os = "ios")]
        {
            let card=t.card().child(t.heading("Apple"))
                .child(t.small("See today’s events. You can also check 30 days of invitations for familiar names. Apple asks for full access. Sakina only reads events."));
            let card = if s.apple.connected() {
                card.child(t.small("Calendar connected"))
            } else {
                card.child(
                    t.action("welcome-apple", "Connect Apple Calendar", |s, tx| {
                        go(s, Step::Apple)?;
                        apple::connect(s, tx)
                    }),
                )
            };
            body = body.child(card.child(next(
                t,
                "apple-options",
                "Calendars, Contacts and Reminders",
                Step::Apple,
            )));
        }
        #[cfg(any(target_os = "macos", target_os = "ios", all(test, target_os = "linux")))]
        if s.enabled(Page::Knowledge) {
            body = body.child(next(
                t,
                "welcome-conversations",
                "Mail and Messages",
                Step::Conversations,
            ));
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            let card=t.card().child(t.heading("Google"))
                .child(t.small("See today’s primary calendar in Today. Choose Gmail or Contacts separately. Google will ask you to sign in and approve access."));
            let card = if s.google.connected() {
                card.child(t.small("Google connected"))
            } else if !google::configured(s) {
                let card=card.child(t.small("Direct sign-in needs a Google Desktop client in this build. Choose your own in Advanced."));
                #[cfg(target_os="macos")]
                let card=card.child(t.small("Already syncing Google events to your Mac? Use Apple Calendar above without a separate Google sign-in."));
                card
            } else if !google::quick_available(s) {
                card.child(
                    t.small("Review your selected services and sign-in options before continuing."),
                )
            } else {
                card.child(t.action("welcome-google", "Sign in with Google", |s, tx| {
                    go(s, Step::Google)?;
                    google::quick_connect(s, tx)
                }))
            };
            body = body.child(card.child(next(
                t,
                "google-options",
                "Google services and Advanced setup",
                Step::Google,
            )));
        }
        #[cfg(target_os = "ios")]
        {
            body=body.child(t.small("For Google Calendar, add your Google account in iPhone Settings and choose its calendar under Apple."));
        }
        #[cfg(target_os = "android")]
        {
            body = body.child(android::calendar_settings(s, t));
        }
    } else {
        body = body.child(t.small("Sources is off. Enable it in Settings to connect accounts."));
    }
    if s.enabled(Page::Notes) {
        body = body.child(next(
            t,
            "welcome-notes",
            "Bring in notes or mail",
            Step::Notes,
        ));
    }
    if s.enabled(Page::Tasks) || s.enabled(Page::Today) {
        body = body.child(next(
            t,
            "welcome-tasks",
            "Choose how to handle to-dos",
            Step::Tasks,
        ));
    }
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    if knowledge::start::available(s) {
        return body.child(next(t, "welcome-ready", "Continue", Step::Ready));
    }
    body.child(next_stage(s, t))
}

fn service(s: &State, t: Theme, step: Step) -> El {
    if !s.enabled(Page::Sources) {
        return t.body("Turn on Sources in Settings to connect accounts.");
    }
    match step {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        Step::Apple => col()
            .w_full()
            .gap(10.)
            .child(if s.enabled(Page::Knowledge) && s.enabled(Page::Sources) {
                next(
                    t,
                    "apple-conversations",
                    "Mail and Messages",
                    Step::Conversations,
                )
            } else {
                col()
            })
            .child(apple::connections(s, t)),
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
        Step::Conversations => conversations::view(s, t),
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        Step::Google => google::settings(s, t),
        Step::Trello => sources::onboard_trello(s, t),
        _ => t.body("Use the connections available on this device."),
    }
}

fn tasks(s: &State, t: Theme) -> El {
    let mut body = t
        .card()
        .child(t.heading("To-dos"))
        .child(t.body(if s.data.rhythm.tasks {
            "Tasks are included in Today."
        } else {
            "Tasks are hidden from Today. Your saved tasks stay in place."
        }))
        .child(t.button(
            "welcome-tasks-toggle",
            if s.data.rhythm.tasks {
                "Use Today without tasks"
            } else {
                "Include my tasks in Today"
            },
            |s| {
                s.update(|d, _| {
                    d.rhythm.tasks = !d.rhythm.tasks;
                    Ok(())
                })
            },
        ))
        .child(t.small("Use Tasks for a local Markdown list. You don’t need another account."));
    if s.enabled(Page::Sources) {
        body=body.child(t.small("You can also review dated cards from an exported Trello board calendar. Select individual cards to copy into Tasks."))
            .child(next(t,"welcome-trello","Import Trello calendar",Step::Trello));
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            body = body.child(next(
                t,
                "welcome-reminders",
                if cfg!(target_os = "macos") {
                    "Apple Notes, Calendar and Reminders"
                } else {
                    "Choose an Apple Reminders list"
                },
                Step::Apple,
            ));
        }
    }
    body
}

pub(super) fn model_choice(s: &State, t: Theme) -> El {
    let mut card = t
        .card()
        .child(t.heading("Where should answers come from?"))
        .child(t.small(
            "You can change this in Chat. AI activity saves requests and replies on this device.",
        ));
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        card = chatgpt::setup(s, t, card);
    }
    for (key, mode, label) in [
        ("device", Route::Local, "On this device"),
        ("review", Route::LocalFirst, "Ask before each cloud request"),
        ("smart", Route::Smart, "Smart routing"),
        ("pause", Route::Paused, "Use search without AI"),
    ] {
        if mode == Route::Smart {
            card = card.child(t.small(assistant::smart_description(s)));
        }
        let active = s.data.ai.route == mode
            || (mode == Route::LocalFirst && s.data.ai.route == Route::Subscription);
        let mark = if active { "✓ " } else { "" };
        card = card.child(assistant::route_button(
            s,
            t,
            &format!("welcome-ai-{key}"),
            &format!("{mark}{label}"),
            mode,
        ));
    }

    card
}

fn ready(s: &State, t: Theme) -> El {
    let paused = assistant::search_only(s);
    let mut card = if paused {
        t.card()
            .child(t.heading("Your workspace is ready"))
            .child(t.small("AI is off. You can change this in Settings."))
    } else {
        t.card()
            .child(t.heading(if s.onboarding.profile.name.is_empty() {
                "Meet your assistant".to_string()
            } else {
                format!("Meet {}", s.onboarding.name())
            }))
            .child(t.small("Connecting a calendar or notes doesn’t share them with a cloud model."))
    };
    if s.enabled(Page::Notes) {
        card = card.child(t.body(format!(
            "{} local notes available",
            s.visible_notes().count()
        )));
    }
    if s.enabled(Page::Today)
        && let Some(event) = &s.plan.next
    {
        card = card.child(t.body(format!(
            "Up next · {} · {}",
            s.time(event.start),
            event.title
        )));
    }
    if s.enabled(Page::Home) {
        card = card.child(
            t.button("welcome-home", format!("Open {}", t.look.label()), |s| {
                finish(s, Page::Home)
            }),
        );
    }
    if s.enabled(Page::Today) && t.look != Look::Still {
        card = card.child(t.button(
            "welcome-today",
            if t.look == Look::Folio {
                "Open my planner"
            } else {
                "Open Today"
            },
            |s| finish(s, Page::Today),
        ));
    }
    if s.enabled(Page::Ask) {
        if !paused {
            card = card.child(model_choice(s, t));
        }
        card = card.child(t.button("welcome-chat", "Open Chat", |s| finish(s, Page::Ask)));
    }
    if s.enabled(Page::Today) && t.look == Look::Still {
        card = card.child(t.button("welcome-today", "Open Today", |s| finish(s, Page::Today)));
    }
    card.child(t.button("welcome-settings", "Open Settings", |s| {
        finish(s, Page::Settings)
    }))
}

pub(super) fn view(s: &State, t: Theme, compact: bool, height: f32) -> El {
    let step = s.onboarding.profile.step;
    let mut header = row()
        .w_full()
        .min_h(controls::HEIGHT)
        .center_y()
        .justify_between()
        .child(
            t.look
                .display("Sakina", 23., t.ink)
                .key("welcome-title")
                .w(leading(23., 104.)),
        );
    #[cfg(target_os = "macos")]
    {
        header = if compact && (step != Step::Name || s.onboarding.options) {
            header.pt(16.)
        } else {
            header.pl(MAC_TITLE_INSET - if compact { 16. } else { 30. })
        };
    }
    let landing = step == Step::Name && !s.onboarding.options;
    if step == Step::Name && !landing && s.enabled(Page::Notes) && (s.demo || s.vault_ready()) {
        header = header.child(
            t.action("welcome-back", "‹  Notes", |s, tx| {
                tx.blur();
                open_editor(s, tx)
            })
            .fill(t.bg)
            .min_h(controls::HEIGHT),
        );
    }
    let composing = step == Step::Moment && s.moment.has_draft();
    if step != Step::Name && !composing {
        let prev = match step {
            Step::Moment | Step::Connect => Step::Name,
            Step::Trello => Step::Tasks,
            _ => Step::Connect,
        };
        header = header.child(next(t, "welcome-back", "Back", prev));
    }
    if !landing && step != Step::Ready && !composing {
        let skip = t.button(
            "welcome-skip",
            if step == Step::Name {
                "Skip setup"
            } else {
                "Finish"
            },
            |s| {
                let dest = local_start(s);
                if s.onboarding.profile.step == Step::Name {
                    save(s, Step::Connect, true)?;
                    s.measure(Milestone::Skip);
                    s.navigate(dest);
                    Ok(())
                } else {
                    finish(s, dest)
                }
            },
        );
        header = header.child(if step == Step::Name {
            skip.fill(t.bg).min_h(controls::HEIGHT)
        } else {
            skip
        });
    }
    let mut body = col()
        .w_full()
        .max_w(match (step, compact) {
            (Step::Name, false) if landing => 1010.,
            (Step::Name, false) => 500.,
            (Step::Name, true) => 490.,
            _ => 680.,
        })
        .gap(16.);
    if step != Step::Name || landing {
        body = body.child(pilot::stop_sharing(s, t));
    }
    if !s.notice.is_empty() {
        body = body.child(t.body(&s.notice)).child(t.button(
            "welcome-exit",
            "Leave setup without saving this step",
            |s| {
                s.navigate(Page::Settings);
                Ok(())
            },
        ));
    }
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    if matches!(step, Step::Apple | Step::Conversations | Step::Google)
        && s.enabled(Page::Knowledge)
        && s.enabled(Page::Sources)
    {
        let people = familiar::people(s);
        if !people.is_empty() {
            body = body.child(familiar::highlights(s, &people, t));
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            {
                let handles = people.iter().map(|p| p.address.clone()).collect();
                body = body.child(apple::match_names(s, t, handles));
            }
            body = body.child(next_stage(s, t));
        } else if familiar::has_activity(s) {
            body = body.child(t.body("No repeat contacts stood out in these 30 days. You can still add a contact or start with a note."));
        }
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        if step == Step::Apple && s.data.rhythm.calendar {
            body = body.child(apple::people(s, t));
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if step == Step::Google {
            body = body.child(google::people(s, t));
        }
        if people.is_empty() && knowledge::start::available(s) {
            body = body.child(next_stage(s, t));
        }
    }
    body = body.child(match step {
        Step::Moment if composing => moment::welcome(s, t),
        Step::Moment if s.enabled(Page::Notes) => {
            let mut moment = moment::welcome(s, t);
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
            if knowledge::start::available(s) {
                moment = moment.child(next_stage(s, t));
            }
            moment = moment.child(next(
                t,
                "moment-continue",
                "Connect my calendar and more",
                Step::Connect,
            ));
            moment
        }
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
        Step::Build if s.enabled(Page::Knowledge) => {
            knowledge::start::page(s, t).child(next(t, "welcome-ready", "Continue", Step::Ready))
        }
        Step::Build | Step::Moment => t
            .card()
            .child(t.body("This step isn’t available here. You can keep going."))
            .child(next(t, "welcome-ready", "Continue", Step::Ready)),
        Step::Name if landing => look::welcome(s, t, compact, height),
        Step::Name => options(s, t),
        Step::Connect => connect(s, t),
        Step::Notes if s.enabled(Page::Notes) => files::page(s, t),
        Step::Tasks => tasks(s, t),
        Step::Ready => ready(s, t),
        _ => service(s, t, step),
    });
    if !matches!(
        step,
        Step::Name | Step::Moment | Step::Build | Step::Connect | Step::Ready
    ) {
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
        if matches!(step, Step::Apple | Step::Conversations | Step::Google)
            && s.enabled(Page::Knowledge)
            && s.enabled(Page::Sources)
        {
            body = body.child(knowledge::contact_entry(s, t));
        }
        body = body
            .child(next(t, "welcome-more", "More connections", Step::Connect))
            .child(next(t, "welcome-ready", "Continue", Step::Ready));
    }
    col()
        .grow(1.)
        .min_h(0.)
        .w_full()
        .px(if compact { 16. } else { 30. })
        .child(header)
        .child(
            col()
                .key(if landing {
                    "welcome".to_owned()
                } else {
                    format!("setup-{step:?}")
                })
                .scroll(ScrollSpec::default())
                .w_full()
                .grow(1.)
                .min_h(0.)
                .items_center()
                .pt(if landing && !compact {
                    ((height - 650.) * 0.36).max(12.)
                } else {
                    12.
                })
                .pb(36.)
                .child(body),
        )
}
