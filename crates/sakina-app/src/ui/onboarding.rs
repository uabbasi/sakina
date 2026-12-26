//! First run and Settings use the same provider sessions and import review.
//! Only the user's display name for the assistant and progress go in this file.
use super::*;
use crate::study::Event as Milestone;
use sakina_assistant::Route;
use sakina_storage::Storage;
use serde::{Deserialize, Serialize};

mod files;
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
    name: String,
    step: Step,
    complete: bool,
}

#[derive(Default)]
pub(crate) struct Session {
    profile: Profile,
    pub(super) week_day: u64,
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    pub(super) preview_people: bool,
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    pub(super) selected_person: usize,
    pub(super) choosing: bool,
    begun: bool,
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
        self.begun = false;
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
        Page::Settings => {
            let mut profile = s.onboarding.profile.clone();
            profile.look = look;
            let raw = serde_json::to_vec(&profile).map_err(message)?;
            s.storage
                .replace(KEY, s.onboarding.original.as_deref(), &raw)
                .map_err(|_| "Setup changed. Reload before choosing a look.")?;
            s.onboarding.original = Some(raw);
        }
        _ => return Err("Choose a look in Settings.".into()),
    }
    s.onboarding.show_look(look);
    Ok(())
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
    let bytes = serde_json::to_vec(&next).map_err(message)?;
    s.storage
        .replace(KEY, s.onboarding.original.as_deref(), &bytes)
        .map_err(|_| "Setup couldn’t be saved. Reopen Sakina to check for changes.")?;
    s.onboarding.original = Some(bytes);
    s.onboarding.profile = next;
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
        s.onboarding.begun = true;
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
    s.onboarding.begun = true;
    s.onboarding.show_look(look);
    s.onboarding.naming = !draft.is_empty() || !s.onboarding.profile.name.is_empty();
    s.input = TextEdit::new(draft);
}

pub(super) fn take_tour(s: &mut State) -> Outcome {
    if s.moment.has_draft()
        || s.preview.is_some()
        || s.upgrade_draft.is_some()
        || (s.page == Page::Welcome && !s.body.text.is_empty())
    {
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
                "Search matches words and related ideas on this device. No language model runs.",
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

pub(super) fn begin(s: &mut State, tx: &mut Tx) {
    if !s.enabled(Page::Notes) || (!s.demo && !s.vault_ready()) {
        s.onboarding.begun = true;
        s.onboarding.options = true;
    } else if s.library.saved.pending {
        open_note(s, tx);
    } else {
        s.onboarding.begun = true;
        tx.focus("first-title", true);
    }
}

fn open_note(s: &mut State, tx: &mut Tx) {
    s.notice = write_note(s, tx).err().unwrap_or_default();
}

fn write_note(s: &mut State, tx: &mut Tx) -> Outcome {
    let title = s.body.text.trim().to_owned();
    // Only a fresh workspace gets the offline default. Reopening Welcome
    // must never replace someone's existing assistant settings.
    if s.raw.is_none() && s.onboarding.original.is_none() {
        without_ai(s, Page::Notes)?;
    } else {
        finish(s, Page::Notes)?;
    }
    if s.library.saved.pending {
        return notes::recovery::resume(s);
    }
    notes::compose(s, &title, "")?;
    tx.focus(if title.is_empty() { "input" } else { "body" }, true);
    Ok(())
}

fn local_start(s: &State) -> Page {
    [Page::Today, Page::Notes, Page::Tasks, Page::Daybook]
        .into_iter()
        .find(|page| s.enabled(*page))
        .unwrap_or(Page::Settings)
}

pub(super) fn first_note(s: &State, t: Theme) -> El {
    // The assistant name uses input. Keep the title separate until the editor opens.
    col()
        .w_full()
        .gap(16.)
        .child(
            t.look
                .display("What would you like to remember?", 29., t.ink),
        )
        .child(
            text_input(&s.body, TextStyle::new(18., 480.))
                .key("first-title")
                .single_line()
                .label("Note title")
                .placeholder("Note title", t.quiet)
                .w_full()
                .h(52.)
                .px(14.)
                .py(13.)
                .radius(t.look.rounding())
                .fill(t.card)
                .border(1., t.line)
                .color(t.ink)
                .on_edit(|s: &mut State| &mut s.body)
                .on_submit(open_note),
        )
        .child(
            t.action("welcome-write", "Start writing", write_note)
                .min_h(48.)
                .w_full(),
        )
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
                format!("Appearance   ·   {}", t.look.label()),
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
            Look::Still => {
                "Still uses soft colors and open space. The sample follows a neighborhood dinner."
            }
            Look::Pace => {
                "Pace uses bold headings and compact lists. The sample follows a product launch."
            }
            Look::Folio => {
                "Folio uses book-style type and a weekly view. The sample follows a biology student."
            }
        };
        panel = panel
            .child(look::looks(t, true))
            .child(t.small(description));
    }
    if s.onboarding.naming {
        panel = panel.child(t.small("An assistant can answer questions about your notes. You can choose a name or keep using local search.")).child(
            t.input(s, "Assistant name · optional")
                .single_line()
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
        #[cfg(any(target_os = "macos", target_os = "ios"))]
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
                "Choose an Apple Reminders list",
                Step::Apple,
            ));
        }
    }
    body
}

fn model_choice(s: &State, t: Theme) -> El {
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
        card = card.child(t.button(
            "welcome-chat",
            if paused {
                "Search my notes"
            } else {
                "Open Chat"
            },
            |s| finish(s, Page::Ask),
        ));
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
        .min_h(44.)
        .center_y()
        .justify_between()
        .child(
            t.look
                .display("Sakina", 23., t.ink)
                .key("welcome-title")
                .w(104.),
        );
    #[cfg(target_os = "macos")]
    {
        header = if compact && (step != Step::Name || s.onboarding.options) {
            header.pt(16.)
        } else {
            header.pl(MAC_TITLE_INSET - if compact { 16. } else { 30. })
        };
    }
    let landing = step == Step::Name && !s.onboarding.begun;
    let can_write =
        step == Step::Name && !landing && s.enabled(Page::Notes) && (s.demo || s.vault_ready());
    let writing = can_write && !s.onboarding.options;
    if can_write && s.body.text.is_empty() {
        header = header.child(
            t.action(
                "welcome-options",
                if writing {
                    "Setup options"
                } else {
                    "‹  Back"
                },
                |s, tx| {
                    tx.blur();
                    s.pilot.leave();
                    s.onboarding.options = !s.onboarding.options;
                    Ok(())
                },
            )
            .fill(t.bg)
            .px(6.)
            .min_h(44.),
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
    if !landing && !writing && step != Step::Ready && !composing {
        let skip = t.button(
            "welcome-skip",
            if step == Step::Name {
                "Skip setup"
            } else {
                "Finish"
            },
            |s| {
                let dest = if s.data.ai.route == Route::Paused {
                    local_start(s)
                } else if s.onboarding.look() != Look::Still && s.enabled(Page::Today) {
                    Page::Today
                } else if s.enabled(Page::Ask) {
                    Page::Ask
                } else if s.enabled(Page::Today) {
                    Page::Today
                } else {
                    Page::Settings
                };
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
            skip.fill(t.bg).min_h(44.)
        } else {
            skip
        });
    }
    let mut body = col()
        .w_full()
        .max_w(match (step, compact) {
            (Step::Name, false) if landing || writing => 1010.,
            (Step::Name, false) => 500.,
            (Step::Name, true) => 490.,
            _ => 680.,
        })
        .gap(16.);
    if step != Step::Name || landing || writing {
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
        Step::Name if landing || writing => look::welcome(s, t, compact, height, writing),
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
                .key(if writing {
                    "first-note".to_owned()
                } else if landing {
                    "welcome".to_owned()
                } else {
                    format!("setup-{step:?}")
                })
                .scroll(ScrollSpec::default())
                .w_full()
                .grow(1.)
                .min_h(0.)
                .items_center()
                .pt(if (landing || writing) && !compact {
                    ((height - 650.) * 0.36).max(12.)
                } else {
                    12.
                })
                .pb(36.)
                .child(body),
        )
}
