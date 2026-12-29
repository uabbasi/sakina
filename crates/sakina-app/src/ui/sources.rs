use super::*;
use chrono::Datelike;
use sakina_sources::{self as inputs, Assignment, Card, Headline, Quote};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io::Read};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Store {
    pub(super) assignments: Vec<Assignment>,
    course: Option<i64>,
    cards: Vec<Card>,
    pub(super) news: Vec<Headline>,
    pub(super) published: std::collections::HashMap<String, Vec<Headline>>,
    quotes: Vec<Quote>,
    quote_offset: i64,
    mix_quotes: bool,
    module: Option<Reading>,
    // The last approved private feed stays only in memory. Restored workspaces
    // always require a new link before any remote access.
    #[serde(skip)]
    canvas_link: Option<String>,
    #[serde(skip)]
    board_link: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Reading {
    name: String,
    presets: Vec<Quote>,
    presentation: inputs::Presentation,
}
impl From<inputs::QuoteModule> for Reading {
    fn from(module: inputs::QuoteModule) -> Self {
        Self {
            name: module.name,
            presets: module.presets,
            presentation: module.presentation,
        }
    }
}
fn publisher(name: &str) -> Outcome<&'static str> {
    inputs::PUBLISHERS
        .iter()
        .find(|p| p.name == name)
        .map(|p| p.id)
        .ok_or_else(|| "The transfer names an unsupported news publication.".into())
}
impl Store {
    pub(super) fn check_android(&self, extras: &sakina_android_transfer::Extras) -> Outcome {
        if !self.quotes.is_empty() || self.module.is_some() || !self.published.is_empty() {
            return Err("This workspace already has personal quotes or news subscriptions. Choose an empty destination.".into());
        }
        for name in &extras.news_sources {
            publisher(name)?;
        }
        if let Some(module) = &extras.reading_module
            && (module.name.trim().is_empty()
                || module.name.chars().count() > 52
                || module.name.chars().any(char::is_control)
                || !(1..=160).contains(&module.quotes.len()))
        {
            return Err("Check the transferred quote collection.".into());
        }
        for q in extras
            .quotes
            .iter()
            .chain(extras.reading_module.iter().flat_map(|m| m.quotes.iter()))
        {
            if q.text.trim().is_empty()
                || q.text.contains('\0')
                || q.credit.chars().any(char::is_control)
                || !matches!(
                    q.landscape.as_deref(),
                    None | Some("DawnMeadow" | "Moonlake" | "Tideland")
                )
            {
                return Err("Check the transferred quotes and landscape names.".into());
            }
        }
        Ok(())
    }
    // Transfer only the data that Android exported. A subscription selects a
    // known publication. Reading it still requires an explicit network action.
    pub(super) fn restore_android(
        &mut self,
        extras: &mut sakina_android_transfer::Extras,
    ) -> Outcome {
        self.check_android(extras)?;
        let convert = |q: sakina_android_transfer::Quote| Quote {
            text: q.text,
            attribution: (!q.credit.is_empty()).then_some(q.credit),
            landscape: q.landscape,
            source: None,
            work: None,
        };
        for name in extras.news_sources.drain(..) {
            self.published
                .entry(publisher(&name)?.to_string())
                .or_default();
        }
        self.quotes = extras.quotes.drain(..).map(convert).collect();
        self.mix_quotes = std::mem::take(&mut extras.mix_quotes);
        self.module = extras.reading_module.take().map(|m| Reading {
            name: m.name,
            presets: m.quotes.into_iter().map(convert).collect(),
            presentation: if m.reading_page {
                inputs::Presentation::ReadingPage
            } else {
                inputs::Presentation::Landscape
            },
        });
        self.quote_offset = 0;
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Calendar,
    Canvas,
    Trello,
    News,
    Quotes,
    LegacyQuotes,
}

pub(crate) enum Draft {
    Pending(std::sync::mpsc::Receiver<Outcome<Draft>>),
    Picker(uuid::Uuid),
    ClearCourse,
    ClearBoard,
    ClearQuotes,
    ClearModule,
    Unsubscribe(&'static str),
    Module(Reading),
    Publisher(&'static str, Vec<Headline>),
    Calendar(Vec<sakina_planner::Event>),
    Canvas(Vec<Assignment>, Option<String>),
    Trello(Vec<Card>, Option<String>),
    News(Vec<Headline>),
    Quotes(Vec<Quote>),
}

fn stage(s: &mut State, kind: Source, bytes: &[u8]) -> Outcome {
    s.source_draft = None;
    if s.demo {
        return Err("Leave the example day before importing personal sources.".into());
    }
    let zone = s.zone.name();
    let draft = match kind {
        Source::Calendar => Draft::Calendar(
            inputs::parse_calendar(bytes, zone)?
                .into_iter()
                .map(|e| sakina_planner::Event {
                    id: e.id,
                    title: e.title,
                    source: e.source,
                    start: e.start,
                    end: e.end,
                    busy: e.busy,
                    all_day: e.all_day,
                })
                .collect(),
        ),
        Source::Canvas => Draft::Canvas(
            inputs::parse_canvas(bytes, zone, s.panel.school.text.trim())?,
            None,
        ),
        Source::Trello => Draft::Trello(inputs::parse_trello(bytes, zone)?, None),
        Source::News => Draft::News(inputs::parse_news(bytes)?),
        Source::LegacyQuotes => Draft::Quotes(inputs::markdown_quotes(bytes, true)?),
        Source::Quotes
            if std::str::from_utf8(bytes).is_ok_and(|s| {
                s.trim_start_matches('\u{feff}')
                    .trim_start()
                    .starts_with('{')
            }) =>
        {
            Draft::Module(inputs::QuoteModule::parse(bytes)?.into())
        }
        Source::Quotes => Draft::Quotes(inputs::parse_quotes(bytes)?),
    };
    if draft.summary().1 == 0 {
        return Err("No matching records. The saved source is unchanged.".into());
    }
    s.source_draft = Some(draft);
    Ok(())
}

impl Draft {
    fn summary(&self) -> (&'static str, usize) {
        match self {
            Self::Calendar(v) => ("Calendar events", v.len()),
            Self::Canvas(v, _) => ("Canvas assignments", v.len()),
            Self::Trello(v, _) => ("Trello cards", v.len()),
            Self::News(v) => ("Headlines", v.len()),
            Self::Publisher(id, v) => (id, v.len()),
            Self::Pending(_) | Self::Picker(_) => ("Request", 0),
            Self::ClearBoard => ("Trello cards", 0),
            Self::ClearCourse => ("Canvas assignments", 0),
            Self::Quotes(v) => ("Quotes", v.len()),
            Self::ClearQuotes => ("Quote collection", 0),
            Self::ClearModule => ("Custom quote module", 0),
            Self::Unsubscribe(id) => (id, 0),
            Self::Module(m) => ("Quote collection", m.presets.len()),
        }
    }
}

fn commit(s: &mut State) -> Outcome {
    if s.demo {
        return Err("Return to your workspace to import.".into());
    }
    let zone = s.zone.name().to_owned();
    let day = s.day();
    let draft = s.source_draft.take().ok_or("Choose a file to review.")?;
    // A historical export alone says nothing about free time today.
    let file_covers_today =
        matches!(&draft, Draft::Calendar(rows) if rows.iter().any(|e| occurs_on(s, e, &day)));
    let clearing = matches!(
        draft,
        Draft::ClearBoard
            | Draft::ClearCourse
            | Draft::ClearQuotes
            | Draft::ClearModule
            | Draft::Unsubscribe(_)
    );
    s.update(|d, _| {
        match draft {
            Draft::Calendar(rows) => {
                d.events.retain(|e| e.source == "Google Calendar");
                d.events.extend(rows);
                d.calendar_zone = Some(zone);
                // A file cannot refresh an expired Google snapshot.
                if d.google_calendar_zone.is_none() {
                    d.covered_day = file_covers_today.then_some(day);
                }
            }
            Draft::Canvas(rows, link) => {
                let same_course = d.sources.course.filter(|id| {
                    let old = d.sources.assignments.iter().find(|a| a.course_id == *id);
                    old.is_some_and(|old| {
                        rows.iter().any(|a| {
                            a.course_id == *id
                                && old.url.split('/').nth(2) == a.url.split('/').nth(2)
                        })
                    })
                });
                d.sources.course = same_course.or_else(|| rows.first().map(|r| r.course_id));
                d.sources.assignments = rows;
                d.sources.canvas_link = link;
            }
            Draft::Trello(rows, link) => {
                d.sources.cards = rows;
                d.sources.board_link = link;
            }
            Draft::ClearCourse => {
                d.sources.course = None;
                d.sources.assignments.clear();
                d.sources.canvas_link = None;
            }
            Draft::Module(m) => {
                d.sources.module = Some(m);
                d.sources.quote_offset = 0;
            }
            Draft::ClearModule => {
                d.sources.module = None;
                d.sources.quote_offset = 0;
            }
            Draft::ClearQuotes => {
                d.sources.quotes.clear();
                d.sources.quote_offset = 0;
                d.sources.mix_quotes = false;
            }
            Draft::Unsubscribe(id) => {
                d.sources.published.remove(id);
            }
            Draft::ClearBoard => {
                d.sources.cards.clear();
                d.sources.board_link = None;
            }
            Draft::News(rows) => d.sources.news = rows,
            Draft::Publisher(id, rows) => {
                d.sources.published.insert(id.into(), rows);
            }
            Draft::Pending(_) | Draft::Picker(_) => return Err("Wait for the preview.".into()),
            Draft::Quotes(rows) => {
                d.sources.quotes = rows;
                d.sources.quote_offset = 0;
                d.sources.mix_quotes = false;
            }
        }
        Ok(())
    })?;
    invalidate_graph(s);
    s.panel.school = TextEdit::default();
    s.notice = if clearing {
        "Removed the local copy."
    } else {
        "Source saved locally."
    }
    .into();
    Ok(())
}

fn pick(t: Theme, kind: Source, key: &'static str, label: &'static str) -> El {
    t.action(key, label, move |s, tx| {
        if s.demo {
            return Err("Exit the example to import.".into());
        }
        if kind == Source::Canvas && s.panel.school.text.trim().is_empty() {
            return Err("Enter the Canvas school host first.".into());
        }
        let ticket = uuid::Uuid::new_v4();
        s.source_draft = Some(Draft::Picker(ticket));
        tx.pick_file(
            FileDialogOptions::default(),
            move |s: &mut State, result, _| {
                if !(s.page == Page::Sources || (s.page == Page::Welcome && kind == Source::Trello))
                    || !s.enabled(Page::Sources)
                    || s.demo
                    || !matches!(s.source_draft, Some(Draft::Picker(id)) if id==ticket)
                {
                    return;
                }
                s.source_draft = None;
                let res = (|| {
                    let Some(file) = result.map_err(message)? else {
                        return Ok(());
                    };
                    let kind = if kind == Source::Quotes
                        && file.name().eq_ignore_ascii_case("Final Quotes.md")
                    {
                        Source::LegacyQuotes
                    } else {
                        kind
                    };
                    let mut bytes = vec![];
                    let limit = match kind {
                        Source::Quotes | Source::LegacyQuotes => 256 * 1024,
                        Source::News => 2_000_000,
                        _ => 4 * 1024 * 1024,
                    };
                    file.reader()
                        .map_err(message)?
                        .take(limit + 1)
                        .read_to_end(&mut bytes)
                        .map_err(message)?;
                    stage(s, kind, &bytes)
                })();
                if let Err(e) = res {
                    s.notice = e;
                }
            },
        );
        Ok(())
    })
}

fn task_title(s: &State, title: &str, due: i64) -> String {
    format!("{} due {}", title, s.display(due, "%F"))
}

fn capture(s: &mut State, title: &str) -> Outcome {
    if !s.enabled(Page::Tasks) {
        return Err("Turn on Tasks in Settings before adding a task.".into());
    }
    if s.tasks.iter().any(|task| task.title == title) {
        return Err("This task is already in your list.".into());
    }
    let previous = std::mem::replace(&mut s.input, TextEdit::new(title));
    // A new local task only. Never toggle an existing task or update the provider.
    let result = s.edit_task(None);
    s.input = previous;
    result?;
    s.notice = "Local task saved. The original deadline is unchanged.".into();
    Ok(())
}

fn when(s: &State, ms: i64, all_day: bool) -> String {
    s.display(
        ms,
        if all_day {
            "%b %-d, %Y"
        } else {
            "%b %-d, %Y  ·  %-I:%M %p"
        },
    )
}

fn link(t: Theme, key: String, label: &str, url: &str) -> El {
    let url = url.to_owned();
    t.action(key, label, move |_, tx| {
        if !url.starts_with("https://") {
            return Err("Only HTTPS links can be opened.".into());
        }
        tx.open_url(&url).map_err(message)
    })
}

fn review(s: &State, t: Theme, draft: &Draft) -> El {
    let (label, n) = draft.summary();
    let mut card = t
        .card()
        .child(t.heading(format!("Review import · {label}")))
        .child(t.small(format!(
            "Save {n} records on this device. This replaces the previous {label} import."
        )));
    let preview: Vec<String> = match draft {
        Draft::Calendar(v) => v
            .iter()
            .take(6)
            .map(|e| format!("{} · {}", when(s, e.start, e.all_day), e.title))
            .collect(),
        Draft::Canvas(v, _) => v
            .iter()
            .take(6)
            .map(|a| format!("{} · {} · {}", a.course, a.title, when(s, a.due, a.all_day)))
            .collect(),
        Draft::Trello(v, _) => v
            .iter()
            .take(6)
            .map(|c| format!("{} · {}", c.title, when(s, c.due, c.all_day)))
            .collect(),
        Draft::Module(m) => m.presets.iter().take(6).map(|q| q.text.clone()).collect(),
        Draft::Unsubscribe(_) | Draft::ClearQuotes | Draft::ClearModule => {
            return t.card().child(t.heading(format!("Remove {label}?")))
            .child(t.small("This removes the saved copy from this workspace. Original files stay unchanged."))
            .child(t.button("confirm-remove","Remove local copy",commit))
            .child(t.button("cancel-remove","Cancel",|s|{s.source_draft=None;Ok(())}));
        }
        Draft::ClearBoard | Draft::ClearCourse => {
            return t.card().child(t.heading(format!("Disconnect {label}?")))
              .child(t.small("This removes this device’s saved copy and forgets the feed link. Previously captured tasks stay in your vault. The provider keeps the originals."))
              .child(t.button("remove-source","Disconnect and remove local copy",commit))
              .child(t.button("keep-source","Cancel",|s|{s.source_draft=None;Ok(())}));
        }
        Draft::Pending(_) | Draft::Picker(_) => {
            return t
                .card()
                .child(t.heading("Reading source…"))
                .child(t.small("Leave this preview to discard the response."))
                .child(t.button("stop-review", "Discard", |s| {
                    s.source_draft = None;
                    Ok(())
                }));
        }
        Draft::News(v) | Draft::Publisher(_, v) => v
            .iter()
            .take(6)
            .map(|h| format!("{} · {}", h.title, h.url))
            .collect(),
        Draft::Quotes(v) => v.iter().take(6).map(|q| q.text.clone()).collect(),
    };
    if matches!(draft, Draft::Canvas(_, Some(_)) | Draft::Trello(_, Some(_))) {
        card = card.child(
            t.small("Saving keeps the feed link in memory for manual refresh during this session."),
        );
    }
    if let Draft::Module(m) = draft {
        card = card.child(t.small(format!(
            "{} replaces the preset quotes. Your personal quote collection stays separate.",
            m.name
        )));
    }
    for item in preview {
        card = card.child(t.body(item));
    }
    if n > 6 {
        card = card.child(t.small(format!("And {} more", n - 6)));
    }
    card.child(
        row()
            .gap(8.)
            .child(t.button("source-save", "Save import", commit))
            .child(t.button("source-cancel", "Cancel", |s| {
                s.source_draft = None;
                Ok(())
            })),
    )
}

fn occurs_on(s: &State, e: &sakina_planner::Event, day: &str) -> bool {
    s.display(e.start, "%F").as_str() <= day
        && s.display(e.end.map_or(e.start, |end| end.saturating_sub(1)), "%F")
            .as_str()
            >= day
}

fn calendar(s: &State, t: Theme) -> El {
    let mut c = t.card().child(t.heading("Calendar"));
    #[cfg(target_os = "macos")]
    if let Some(status) = apple::calendar_status(s) {
        c = c.child(
            t.body(format!("Apple Calendar · {status}"))
                .key("source-apple-status")
                .wrap_anywhere(),
        );
    }
    if !s.data.events.is_empty() {
        c = c.child(t.small(format!(
            "Saved events · {} · {}",
            s.data.events.len(),
            s.zone
        )));
    }
    let date = s.day();
    for event in s
        .data
        .events
        .iter()
        .filter(|e| occurs_on(s, e, &date))
        .take(20)
    {
        c = c.child(t.body(&event.title)).child(t.small(format!(
            "{} · {}",
            when(s, event.start, event.all_day),
            if event.busy { "Busy" } else { "Available" }
        )));
    }
    c.child(pick(
        t,
        Source::Calendar,
        "calendar-import",
        "Choose calendar (.ics)",
    ))
}

fn study(
    s: &State,
    rows: &[&Assignment],
) -> (
    bool,
    Option<sakina_planner::Event>,
    Option<sakina_planner::Step>,
) {
    let today = s.day();
    let (mut events, _, covered) = s.planning_inputs();
    if !s.data.rhythm.calendar || !covered || rows.is_empty() {
        return (false, None, None);
    }
    let next = events
        .iter()
        .filter(|e| {
            e.busy
                && !e.all_day
                && e.start >= s.now
                && today == s.display(e.start, "%F")
                && inputs::matches_course(&rows[0].course, &e.title)
        })
        .min_by_key(|e| e.start)
        .cloned();
    if !s.data.rhythm.suggest {
        return (true, next, None);
    }
    let tasks = rows
        .iter()
        .take(20)
        .map(|a| sakina_planner::Task {
            id: a.id.to_string(),
            title: a.title.clone(),
            source: a.course.clone(),
            due: Some(a.due),
            all_day: a.all_day,
            done: false,
        })
        .collect::<Vec<_>>();
    events.extend(s.plan.accepted.iter().map(|b| sakina_planner::Event {
        id: b.task.id.clone(),
        title: "Your day plan".into(),
        source: "Sakina".into(),
        start: b.start,
        end: Some(b.end),
        busy: true,
        all_day: false,
    }));
    let step = sakina_planner::plan(
        policy(),
        s.now,
        s.zone.name(),
        &events,
        &tasks,
        true,
        &Default::default(),
    )
    .ok()
    .and_then(|plan| plan.step)
    .filter(|b| b.task.all_day || b.task.due.is_none_or(|t| t >= b.end));
    (true, next, step)
}

fn course_brief(s: &State, t: Theme, rows: &[&Assignment]) -> El {
    let mut c = col().w_full().gap(8.).child(t.heading("Course brief"));
    let Some(first) = rows.first() else { return c };
    c = c.child(t.body(format!(
        "Due next · {} · {}",
        first.title,
        when(s, first.due, first.all_day)
    )));
    let (covered, next, step) = study(s, rows);
    if let Some(step) = step {
        c = c.child(t.body(format!(
            "Time to start · {} – {} · {}",
            s.time(step.start),
            s.time(step.end),
            step.task.title
        )));
    } else if !covered {
        c = c.child(t.small("Connect or refresh your calendar to find time to study."));
    } else if s.data.rhythm.suggest {
        c = c.child(t.small("No verified 15-minute study slot today."));
    }
    if let Some(event) = next {
        c = c.child(t.body(format!(
            "Before class · {} at {}",
            event.title,
            s.time(event.start)
        )));
        if let Ok(Some(reading)) = inputs::reading(rows, event.start, s.zone.name()) {
            c = c.child(link(
                t,
                "course-reading".into(),
                &reading.title,
                &reading.url,
            ));
        }
    }
    c
}

fn canvas(s: &State, t: Theme) -> El {
    let store = &s.data.sources;
    let mut c=t.card().child(t.heading("Courses")).child(t.small("Enter the school host and choose its Canvas calendar export. Sakina checks assignment links against this host."))
        .child(t.field(&s.panel.school, "canvas-host", "Canvas school host").placeholder("school.instructure.com",t.quiet)
              .on_edit(|s:&mut State| &mut s.panel.school))
        .child(pick(t,Source::Canvas,"canvas-import","Choose Canvas (.ics)"));
    let courses: BTreeMap<_, _> = store
        .assignments
        .iter()
        .map(|a| (a.course_id, &a.course))
        .collect();
    if courses.is_empty() {
        return c;
    }
    if let Some(url) = &store.canvas_link {
        let url = url.clone();
        c = c.child(t.action("refresh-course", "Refresh Canvas", move |s, tx| {
            fetch_link(s, tx, url.clone())
        }));
    }
    c = c.child(t.button("remove-course", "Disconnect Canvas…", |s| {
        s.source_draft = Some(Draft::ClearCourse);
        Ok(())
    }));
    for (id, name) in courses {
        let selected = Some(id) == store.course;
        c = c.child(t.button(
            format!("course-{id}"),
            if selected {
                format!("✓ {name}")
            } else {
                name.clone()
            },
            move |s| {
                s.update(|d, _| {
                    d.sources.course = Some(id);
                    Ok(())
                })
            },
        ));
    }
    let Some(course) = store.course else {
        return c;
    };
    let rows = match inputs::upcoming(&store.assignments, course, s.now, s.zone.name()) {
        Ok(v) => v,
        Err(e) => return c.child(t.small(e)),
    };
    if rows.is_empty() {
        return c.child(t.small("No upcoming assignments in this export."));
    }
    c = c.child(course_brief(s, t, &rows));
    if s.enabled(Page::Tasks) {
        c = c.child(t.small(
            "A study task uses the local due date. Finishing it does not submit your assignment.",
        ));
    }
    for a in rows {
        c = c
            .child(t.body(&a.title))
            .child(t.small(when(s, a.due, a.all_day)));
        if s.enabled(Page::Tasks) {
            let title = task_title(s, &format!("Study for {}", a.title), a.due);
            c = c.child(
                t.button(format!("study-{}", a.id), "Add study task", move |s| {
                    capture(s, &title)
                }),
            );
        }
        c = c.child(link(
            t,
            format!("assignment-{}", a.id),
            "Open in Canvas",
            &a.url,
        ));
    }
    c
}

pub(super) fn onboard_trello(s: &State, t: Theme) -> El {
    if let Some(draft) = &s.source_draft {
        return review(s, t, draft);
    }
    trello(s, t)
}

fn trello(s: &State, t: Theme) -> El {
    let mut c = t.card().child(t.heading("Trello")).child(pick(
        t,
        Source::Trello,
        "trello-import",
        "Choose board calendar (.ics)",
    ));
    if s.page == Page::Sources
        && let Some(url) = &s.data.sources.board_link
    {
        let url = url.clone();
        c = c.child(t.action("refresh-board", "Refresh board", move |s, tx| {
            fetch_link(s, tx, url.clone())
        }));
    }
    if !s.data.sources.cards.is_empty() {
        c = c.child(t.button("remove-trello", "Disconnect board…", |s| {
            s.source_draft = Some(Draft::ClearBoard);
            Ok(())
        }));
    }
    for (i, card) in s.data.sources.cards.iter().enumerate() {
        c = c
            .child(t.body(&card.title))
            .child(t.small(when(s, card.due, card.all_day)));
        if s.enabled(Page::Tasks) {
            let title = task_title(s, &card.title, card.due);
            c = c.child(t.button(format!("card-{i}"), "Add local task", move |s| {
                capture(s, &title)
            }));
        }
    }
    c
}

static BUILTIN: LazyLock<Vec<Quote>> = LazyLock::new(|| {
    inputs::built_in_quotes()
        .expect("validated included quote module")
        .presets
});
fn selection(s: &State) -> Option<&Quote> {
    let data = &s.data.sources;
    let presets = data
        .module
        .as_ref()
        .map(|m| m.presets.as_slice())
        .unwrap_or(&BUILTIN);
    let base = if data.mix_quotes || data.quotes.is_empty() {
        presets.len()
    } else {
        0
    };
    let count = base + data.quotes.len();
    if count == 0 {
        return None;
    }
    let day = chrono::NaiveDate::parse_from_str(&s.day(), "%Y-%m-%d").ok()?;
    // The native apps use a one-based Gregorian day of era.
    let days = i64::from(day.num_days_from_ce());
    let index = (days.rem_euclid(count as i64) + data.quote_offset.rem_euclid(count as i64))
        .rem_euclid(count as i64) as usize;
    if index < base {
        presets.get(index)
    } else {
        data.quotes.get(index - base)
    }
}

static TIDELAND: LazyLock<Pixels> = LazyLock::new(|| {
    landscape(include_bytes!(
        "../../../../Native/Assets.xcassets/Tideland.imageset/landscape.jpg"
    ))
});
controls::symbol!(
    BOOK,
    r#"<path d="M12 6Q7 3 2 5v14q5-2 10 1 5-3 10-1V5q-5-2-10 1v14"/>"#
);
fn reading(s: &State, t: Theme, controls: bool) -> El {
    let mut header = t.card_header(&BOOK, "Quote of the day");
    let module = s.data.sources.module.as_ref();
    let mut c = t.day_card().pb(18.);
    if let Some(q) = selection(s) {
        let plain = module.is_none_or(|m| m.presentation == inputs::Presentation::ReadingPage);
        let words = if plain {
            format!("“{}”", q.text)
        } else {
            q.text.clone()
        };
        let credit = [q.attribution.as_deref(), q.work.as_deref()]
            .into_iter()
            .flatten()
            .filter(|value| !value.trim().is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let mut body = col()
            .key("quote-content")
            .selection_group(true)
            .gap(6.)
            .w_full();
        let mut copy = words.clone();
        if plain {
            body = body.child(Look::Folio.display(words, 23., t.ink).wrap_anywhere());
        } else {
            let asset: &Pixels = match q.landscape.as_deref() {
                Some("Tideland") => &TIDELAND,
                Some("Moonlake") => &DARK,
                _ => &LIGHT,
            };
            body = body
                .child(
                    el().w_full()
                        .h(100.)
                        .radius(12.)
                        .pixels_fit(asset, SurfaceFit::Fill),
                )
                .child(t.body(words).wrap_anywhere());
        }
        if !credit.is_empty() {
            copy.push('\n');
            copy.push_str(&credit);
            body = body.child(t.small(credit).wrap_anywhere());
        }
        header = header.child(
            t.action("quote-copy", "Copy", move |_, tx| {
                tx.copy_then(copy.clone(), |s: &mut State, result, tx| {
                    if result.is_ok() {
                        tx.select_all_text("quote-content");
                    } else {
                        s.notice =
                            "Couldn’t copy the quote. Select the text and try Copy again.".into();
                    }
                });
                Ok(())
            })
            .help("Copy quote and attribution")
            .fill(t.card)
            .px(6.),
        );
        c = c.child(header).child(body);
        if let Some(url) = q.source.as_deref() {
            c = c.child(
                row().child(
                    link(t, "reading-link".into(), "Read original", url)
                        .fill(t.card)
                        .px(0.),
                ),
            );
        }
    } else {
        c = c.child(header);
    }
    if controls {
        c = c
            .child(t.button("quote-next", "Next quote", |s| {
                s.update(|d, _| {
                    d.sources.quote_offset = d.sources.quote_offset.wrapping_add(1);
                    Ok(())
                })
            }))
            .child(pick(
                t,
                Source::Quotes,
                "quotes-import",
                "Choose quotes (.md or .json)",
            ));
        if let Some(m) = module {
            c = c
                .child(t.small(format!("Quotes · {}", m.name)))
                .child(
                    t.button("restore-presets", "Restore Sakina’s quotes…", |s| {
                        s.source_draft = Some(Draft::ClearModule);
                        Ok(())
                    }),
                );
        }
        if !s.data.sources.quotes.is_empty() {
            c = c.child(
                t.button("clear-personal", "Remove personal collection…", |s| {
                    s.source_draft = Some(Draft::ClearQuotes);
                    Ok(())
                }),
            );
            c = c.child(t.button(
                "quote-mix",
                if s.data.sources.mix_quotes {
                    "Use my collection only"
                } else {
                    "Mix with included quotes"
                },
                |s| {
                    s.update(|d, _| {
                        d.sources.mix_quotes = !d.sources.mix_quotes;
                        d.sources.quote_offset = 0;
                        Ok(())
                    })
                },
            ));
        }
    }
    c
}

fn news(s: &State, t: Theme, controls: bool) -> El {
    let mut c = t
        .day_card()
        .pb(18.)
        .child(t.card_header(&nav::DAYBOOK, "Headlines"));
    if controls {
        c = c.child(pick(
            t,
            Source::News,
            "news-import",
            "Choose RSS or Atom file",
        ));
    }
    let headlines = inputs::brief(&s.data.sources.published);
    if headlines.is_empty() && !s.data.sources.published.is_empty() {
        c = c.child(
            t.small("Refresh your selected publishers in Sources to read the latest headlines."),
        );
    }
    if controls {
        c=c.child(t.small("Choose a publisher to request its latest headlines. Save the preview to include them in Today."));
        for p in inputs::PUBLISHERS {
            let selected = s.data.sources.published.contains_key(p.id);
            let label = if selected {
                format!("✓ Refresh {}", p.name)
            } else {
                p.name.to_owned()
            };
            let id = p.id;
            c = c.child(t.action(format!("fetch-{id}"), label, move |s, tx| {
                fetch(s, tx, move || {
                    inputs::fetch_news(id).map(|rows| Draft::Publisher(id, rows))
                })
            }));
            if selected {
                c = c.child(t.button(
                    format!("remove-{id}"),
                    format!("Unsubscribe from {}…", p.name),
                    move |s| {
                        s.source_draft = Some(Draft::Unsubscribe(id));
                        Ok(())
                    },
                ));
            }
        }
    }
    for (i, h) in headlines
        .iter()
        .map(|(_, h)| h)
        .chain(&s.data.sources.news)
        .take(if controls { 16 } else { 3 })
        .enumerate()
    {
        c = c.child(t.body(&h.title));
        if !h.description.is_empty() {
            c = c.child(t.small(&h.description));
        }
        c = c.child(link(t, format!("story-{i}"), "Read article", &h.url));
    }
    c
}

// Feeds describe deadlines, not completion. Keep the source ID and never
// invent checkboxes or copy the records to the user's task file.
pub(crate) fn deadlines(s: &State) -> impl Iterator<Item = sakina_planner::Task> + '_ {
    let store = &s.data.sources;
    let visible = !s.demo && s.enabled(Page::Tasks) && s.enabled(Page::Sources);
    let cards = store
        .cards
        .iter()
        .map(|c| ("Trello", c.id.clone(), &c.title, c.due, c.all_day));
    let assignments = store.assignments.iter().map(|a| {
        (
            "Canvas",
            format!("{}/{}", a.course_id, a.id),
            &a.title,
            a.due,
            a.all_day,
        )
    });
    visible
        .then_some(cards.chain(assignments))
        .into_iter()
        .flatten()
        .map(|(source, id, title, due, all_day)| sakina_planner::Task {
            id,
            title: title.clone(),
            source: source.into(),
            done: false,
            due: Some(due),
            all_day,
        })
}

pub(crate) fn upcoming(s: &State) -> impl Iterator<Item = sakina_planner::Task> + '_ {
    let today = chrono::DateTime::from_timestamp_millis(s.now)
        .map(|v| v.with_timezone(&s.zone).date_naive());
    deadlines(s).filter(move |t| {
        if t.all_day {
            task_date(s, t) >= today
        } else {
            t.due >= Some(s.now)
        }
    })
}

pub(super) fn destinations(s: &State, list: &mut Vec<destinations::Source>) {
    use destinations::Source as Entry;
    use sakina_model::Kind::{CalendarEvent, Task};
    if s.data.google_calendar_zone.is_some() {
        list.push(Entry::reader(CalendarEvent, "Google Calendar"));
    }
    if s.data.calendar_zone.is_some() {
        list.push(Entry::reader(CalendarEvent, "Imported calendar"));
    }
    if !s.data.sources.assignments.is_empty() {
        list.push(Entry::reader(Task, "Canvas"));
    }
    if !s.data.sources.cards.is_empty() {
        list.push(Entry::reader(Task, "Trello"));
    }
}

pub(super) fn sources(s: &State, t: Theme) -> El {
    if s.demo {
        return sample::sources(s, t);
    }
    if let Some(draft) = &s.source_draft {
        return review(s, t, draft);
    }
    col()
        .w_full()
        .gap(16.)
        .child(t.small(
            "Preview files before saving a local copy. Imported files don’t refresh automatically.",
        ))
        .child(calendar(s, t))
        .child(live(s, t))
        .child(canvas(s, t))
        .child(trello(s, t))
        .child(reading(s, t, true))
        .child(news(s, t, true))
}

pub(super) fn open_settings(s: &mut State, tx: &mut Tx) -> Outcome {
    nav::select(s, tx, Page::Settings);
    if s.page == Page::Settings {
        s.settings = Settings::Sources;
        s.panel.detail = true;
        s.page = Page::Sources;
    }
    Ok(())
}
pub(super) fn today(s: &State, t: Theme) -> El {
    let mut c = col().w_full().gap(14.);
    if let Some(course) = s.data.sources.course
        && let Ok(rows) =
            inputs::upcoming(&s.data.sources.assignments, course, s.now, s.zone.name())
        && let Some(a) = rows.first()
    {
        c = c.child(
            t.day_card()
                .pb(18.)
                .child(t.card_header(&BOOK, &a.course))
                .child(t.body(&a.title))
                .child(t.small(when(s, a.due, a.all_day)))
                .child(t.action("study-options", "View assignments", open_settings)),
        );
    }
    c = c.child(reading(s, t, false));
    if !s.data.sources.news.is_empty() || !s.data.sources.published.is_empty() {
        c = c.child(news(s, t, false));
    }
    c
}

fn live(s: &State, t: Theme) -> El {
    let mut c=t.card().child(t.heading("Canvas and Trello"))
        .child(t.small("Paste a Canvas Calendar Feed link, a Trello calendar link or a public Trello board URL. Sakina requests one preview. After approval you can refresh the feed until you close the app. Keep personal calendar links private."))
        .child(t.field(&s.panel.feed, "source-address", "Private feed link").placeholder("Paste a link",t.quiet).secure()
            .on_edit(|s:&mut State|&mut s.panel.feed));
    if !s.panel.feed.text.is_empty() {
        match inputs::feed_host(s.panel.feed.text.trim()) {
            Ok(host) => {
                let target = if inputs::trello_board_link(s.panel.feed.text.trim()).is_ok() {
                    "api.trello.com"
                } else {
                    &host
                };
                c = c
                    .child(t.small(format!("Request goes to {target}.")))
                    .child(t.action("source-fetch", "Request preview", |s, tx| {
                        let url = s.panel.feed.text.clone();
                        s.panel.feed = TextEdit::default();
                        fetch_link(s, tx, url.trim().to_owned())
                    }));
            }
            Err(err) => c = c.child(t.small(err)),
        }
    }
    c
}

fn fetch_link(s: &mut State, tx: &mut Tx, url: String) -> Outcome {
    let zone = s.zone.name();
    let link = inputs::canvas_link(&url)
        .or_else(|_| inputs::trello_calendar_link(&url))
        .or_else(|_| inputs::trello_board_link(&url))?;
    fetch(s, tx, move || match inputs::fetch_calendar(&link, zone)? {
        inputs::Feed::Canvas(rows) => Ok(Draft::Canvas(rows, Some(link))),
        inputs::Feed::Trello(rows) => Ok(Draft::Trello(rows, Some(link))),
    })
}

fn fetch(
    s: &mut State,
    tx: &mut Tx,
    read: impl FnOnce() -> Outcome<Draft> + Send + 'static,
) -> Outcome {
    if s.demo || s.page != Page::Sources || s.source_draft.is_some() {
        return Err("Return to Sources first.".into());
    }
    let (send, recv) = std::sync::mpsc::channel();
    rune::task::spawn("Sakina feed", move || {
        let _ = send.send(read());
    })
    .map_err(message)?;
    s.source_draft = Some(Draft::Pending(recv));
    tx.wake_after(std::time::Duration::from_millis(120));
    Ok(())
}

// Navigating away drops the receiver. A late response cannot replace an
// unrelated draft, a new request, or a different workspace.
pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let Some(Draft::Pending(recv)) = &s.source_draft else {
        return false;
    };
    let result = match recv.try_recv() {
        Ok(r) => r,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
            Err("The source request stopped.".into())
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => {
            tx.wake_after(std::time::Duration::from_millis(120));
            return false;
        }
    };
    settle(s, result);
    true
}

fn settle(s: &mut State, result: Outcome<Draft>) {
    s.source_draft = None;
    if s.demo || s.page != Page::Sources {
        return;
    }
    match result {
        Ok(draft) if draft.summary().1 > 0 => s.source_draft = Some(draft),
        Ok(_) => s.notice = "No matching records. The saved source is unchanged.".into(),
        Err(err) => s.notice = err,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn disabled_tasks_cannot_be_created_from_sources() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.set_plugin("tasks", false).unwrap();
        assert!(capture(&mut s, "Study botany").is_err());
        assert!(s.tasks.is_empty());
        assert!(s.task_bytes.is_none());
    }

    #[test]
    fn approved_import_supplies_only_today_without_a_second_confirmation() {
        let folder = tempdir().unwrap();
        let mut state = State::open(folder.path()).unwrap();
        let export = |date: &str| {
            format!(
                "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:1\nSUMMARY:Meeting\nDTSTART:{date}T123000\nEND:VEVENT\nEND:VCALENDAR"
            )
        };
        stage(&mut state, Source::Calendar, export("20000101").as_bytes()).unwrap();
        commit(&mut state).unwrap();
        assert!(!state.planning_inputs().2);
        let today = export(&state.display(state.now, "%Y%m%d"));
        let ics = today.as_bytes();
        stage(&mut state, Source::Calendar, ics).unwrap();
        assert!(!state.planning_inputs().2);
        commit(&mut state).unwrap();
        assert_eq!(state.data.events.len(), 1);
        assert!(state.planning_inputs().2);
        assert_eq!(
            state.data.covered_day.as_deref(),
            Some(state.day().as_str())
        );
        assert!(stage(&mut state, Source::Calendar, b"bad").is_err());
        assert!(state.source_draft.is_none());
        stage(&mut state, Source::Calendar, ics).unwrap();
        commit(&mut state).unwrap();
        let mut saved = State::open(folder.path()).unwrap();
        assert!(saved.planning_inputs().2);
        saved.now += 86_400_000;
        assert!(!saved.planning_inputs().2);
        assert_eq!(saved.data.events[0].title, "Meeting");
    }

    #[test]
    fn missing_phone_rows_never_enable_suggestions() {
        let folder = tempfile::tempdir().unwrap();
        let mut s = State::open(folder.path()).unwrap();
        let day = s.day();
        s.update(move |d, _| {
            d.covered_day = Some(day);
            d.android_calendar_required = true;
            Ok(())
        })
        .unwrap();
        let reopened = State::open(folder.path()).unwrap();
        assert!(!reopened.planning_inputs().2);
        assert!(!reopened.imported_calendar_covered());
    }

    #[test]
    fn course_capture_preserves_unrelated_task_and_never_submits() {
        let folder = tempdir().unwrap();
        let mut state = State::open(folder.path()).unwrap();
        state.input = TextEdit::new("Leave this open");
        state.edit_task(None).unwrap();
        let ics=b"BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VEVENT\nUID:event-assignment-123\nSUMMARY:Field report [Botany]\nDTSTART;VALUE=DATE:20991215\nDESCRIPTION:Secret memo\nURL:https://canvas.example.edu/calendar?include_contexts=course_5&month=12&year=2099#assignment_123\nEND:VEVENT\nEND:VCALENDAR";
        state.panel.school = TextEdit::new("canvas.example.edu");
        stage(&mut state, Source::Canvas, ics).unwrap();
        assert!(state.data.sources.assignments.is_empty());
        commit(&mut state).unwrap();
        let title = task_title(
            &state,
            "Field report",
            state.data.sources.assignments[0].due,
        );
        capture(&mut state, &title).unwrap();
        assert!(capture(&mut state, &title).is_err());
        let saved = State::open(folder.path()).unwrap();
        assert_eq!(saved.tasks.len(), 2);
        assert!(saved.tasks.iter().all(|t| !t.done));
        assert!(saved.tasks.iter().any(|t| t.title == "Leave this open"));
        assert_eq!(saved.data.sources.assignments.len(), 1);
        assert!(
            !std::fs::read_to_string(folder.path().join("workspace.json"))
                .unwrap()
                .contains("Secret memo")
        );
    }

    #[test]
    fn copy_quote_keeps_the_credit_and_skips_controls() {
        let folder = tempdir().unwrap();
        let mut s = State::open(folder.path()).unwrap();
        s.data.sources.quotes = vec![Quote {
            text: "A quiet morning.".into(),
            attribution: Some("River".into()),
            work: Some("Field notes".into()),
            source: Some("https://example.org".into()),
            landscape: None,
        }];
        for w in [320., 840.] {
            let mut rt = rune::Runtime::new(
                s,
                |s, _| reading(s, Theme::new(false), false),
                (w, 480.),
                rune::Env::new(true, 1.),
            );
            let clipboard = rune::clipboard::memory();
            rt.use_clipboard(&clipboard);
            rt.frame(0.);
            rt.click("quote-copy");
            rt.frame(0.1);
            rt.frame(0.2);
            let expected = "“A quiet morning.”\nRiver · Field notes";
            assert_eq!(
                clipboard.text().as_deref().map(String::as_str),
                Some(expected)
            );
            assert_eq!(rt.selected_text().as_deref(), Some(expected));
            s = rt.state;
        }
    }

    #[test]
    fn reading_and_trello_previews_never_cross_the_example_boundary() {
        let folder = tempdir().unwrap();
        let mut state = State::open(folder.path()).unwrap();
        stage(&mut state, Source::Quotes, b"> A synthetic quote").unwrap();
        commit(&mut state).unwrap();
        assert_eq!(selection(&state).unwrap().text, "A synthetic quote");
        let news=b"<rss><channel><item><title>Local</title><link>https://example.org/story</link></item></channel></rss>";
        stage(&mut state, Source::News, news).unwrap();
        commit(&mut state).unwrap();
        let cards=b"BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:c1\nSUMMARY:Review\nDTSTART:20990101T120000Z\nEND:VEVENT\nEND:VCALENDAR";
        stage(&mut state, Source::Trello, cards).unwrap();
        assert!(upcoming(&state).next().is_none());
        commit(&mut state).unwrap();
        let rows = TaskList::new(&state, true);
        assert_eq!(rows.items.len(), 1);
        assert_eq!(rows.items[0].source, "Trello");
        assert_eq!(state.planning_inputs().1, rows.items);
        assert!(state.task_bytes.is_none());
        assert!(destinations::settings(&state, Theme::new(false)).is_some());
        state.example();
        assert!(stage(&mut state, Source::News, news).is_err());
        assert!(state.data.sources.cards.is_empty());
        let mut saved = State::open(folder.path()).unwrap();
        assert_eq!(saved.data.sources.cards[0].title, "Review");
        assert_eq!(saved.data.sources.news[0].title, "Local");
        saved.source_draft = Some(Draft::ClearBoard);
        commit(&mut saved).unwrap();
        assert!(TaskList::new(&saved, true).items.is_empty());
        assert!(saved.planning_inputs().1.is_empty());
    }

    #[test]
    fn live_preview_does_not_save_until_reviewed_or_after_navigation() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Sources);
        let rows = vec![Headline {
            title: "One".into(),
            url: "https://example.com/".into(),
            description: "Example".into(),
        }];
        settle(&mut s, Ok(Draft::Publisher("nasa", rows.clone())));
        assert!(s.data.sources.published.is_empty());
        commit(&mut s).unwrap();
        assert_eq!(s.data.sources.published["nasa"].len(), 1);
        s.navigate(Page::Today);
        settle(&mut s, Ok(Draft::Publisher("bls", rows)));
        assert!(s.source_draft.is_none());
        assert_eq!(
            State::open(dir.path())
                .unwrap()
                .data
                .sources
                .published
                .len(),
            1
        );
    }

    #[test]
    fn study_slot_needs_current_data_and_a_real_open_window() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.zone = chrono_tz::UTC;
        s.now = chrono::DateTime::parse_from_rfc3339("2026-11-24T09:30:00Z")
            .unwrap()
            .timestamp_millis();
        let start = s.now + 30 * 60_000;
        let a = Assignment {
            id: 1,
            course_id: 7,
            course: "BIO101".into(),
            title: "Read chapter 3".into(),
            due: start,
            all_day: false,
            url: "https://school.example/courses/7/assignments/1".into(),
        };
        s.data.events.push(sakina_planner::Event {
            id: "lab".into(),
            title: "BIO 101 seminar".into(),
            source: "Calendar".into(),
            start,
            end: Some(start + 3_600_000),
            busy: true,
            all_day: false,
        });
        assert_eq!(study(&s, &[&a]), (false, None, None));
        s.data.calendar_zone = Some(s.zone.name().into());
        s.data.covered_day = Some(s.day());
        let (covered, event, step) = study(&s, &[&a]);
        assert!(covered);
        assert_eq!(event.unwrap().id, "lab");
        let step = step.unwrap();
        assert_eq!(step.start, s.now);
        assert_eq!(step.end, s.now + 15 * 60_000);
        s.data.events[0].start = s.now + 5 * 60_000;
        assert!(study(&s, &[&a]).2.is_none());
        s.data.rhythm.calendar = false;
        assert_eq!(study(&s, &[&a]), (false, None, None));
    }

    #[test]
    fn approved_feed_links_are_session_only_and_disconnect_is_scoped() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let secret = "https://school.example/feeds/calendars/user_SECRET.ics";
        let a = Assignment {
            id: 1,
            course_id: 7,
            course: "BIO101".into(),
            title: "Read chapter 3".into(),
            due: s.now,
            all_day: false,
            url: "https://school.example/courses/7/assignments/1".into(),
        };
        s.navigate(Page::Sources);
        settle(&mut s, Ok(Draft::Canvas(vec![a], Some(secret.into()))));
        assert!(s.data.sources.canvas_link.is_none());
        commit(&mut s).unwrap();
        let card = Card {
            id: "x".into(),
            title: "Read".into(),
            due: s.now,
            all_day: false,
        };
        settle(
            &mut s,
            Ok(Draft::Trello(
                vec![card],
                Some("https://trello.com/calendar/SECRET".into()),
            )),
        );
        commit(&mut s).unwrap();
        assert!(s.data.sources.board_link.is_some());
        assert_eq!(s.data.sources.canvas_link.as_deref(), Some(secret));
        let reopened = State::open(root.path()).unwrap();
        assert_eq!(reopened.data.sources.cards.len(), 1);
        assert!(
            reopened.data.sources.board_link.is_none()
                && reopened.data.sources.canvas_link.is_none()
        );
        assert!(!serde_json::to_string(&s.data).unwrap().contains("SECRET"));
        s.source_draft = Some(Draft::ClearCourse);
        commit(&mut s).unwrap();
        assert!(s.data.sources.assignments.is_empty());
        assert!(s.data.sources.canvas_link.is_none());
        assert_eq!(s.data.sources.cards.len(), 1);
    }

    #[test]
    fn imported_readings_follow_the_android_day_and_switch_sources_without_reimport() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let mut extras=serde_json::from_value(serde_json::json!({
           "newsSources":["Hacker News"], "mixQuotes":true,
           "quotes":[{"text":"Personal","credit":"Notebook"}],
           "readingModule":{"name":"Collection","readingPage":true,"quotes":[{"text":"Selected","credit":"Example author"}]}
        })).unwrap();
        s.data.sources.restore_android(&mut extras).unwrap();
        s.zone = chrono_tz::UTC;
        s.now = 0;
        // Android uses floorMod(epochDay + 719163, count), presets first.
        assert_eq!(selection(&s).unwrap().text, "Personal");
        s.now = 86_400_000;
        assert_eq!(selection(&s).unwrap().text, "Selected");
        s.data.sources.mix_quotes = false;
        assert_eq!(selection(&s).unwrap().text, "Personal");
        assert!(s.data.sources.check_android(&extras).is_err());
        s.source_draft = Some(Draft::ClearQuotes);
        commit(&mut s).unwrap();
        assert_eq!(selection(&s).unwrap().text, "Selected");
        s.source_draft = Some(Draft::Unsubscribe("hacker-news"));
        commit(&mut s).unwrap();
        let restored = State::open(root.path()).unwrap();
        assert!(restored.data.sources.published.is_empty());
        assert_eq!(selection(&restored).unwrap().text, "Selected");
    }

    #[test]
    fn module_picker_preserves_the_personal_collection() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        stage(&mut s, Source::Quotes, b"> Personal").unwrap();
        commit(&mut s).unwrap();
        stage(&mut s,Source::Quotes,br#"{"version":1,"id":"test.readings","name":"Selected","presentation":"readingPage","presets":[{"text":"Test"}]}"#).unwrap();
        assert!(s.data.sources.module.is_none());
        commit(&mut s).unwrap();
        assert_eq!(s.data.sources.module.as_ref().unwrap().name, "Selected");
        assert_eq!(selection(&s).unwrap().text, "Personal");
        s.source_draft = Some(Draft::ClearModule);
        commit(&mut s).unwrap();
        assert!(s.data.sources.module.is_none());
        assert_eq!(selection(&s).unwrap().text, "Personal");
    }
}
