use super::*;
use sakina_sources::{self as inputs, Assignment, Card, Headline, Quote};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io::Read};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Store {
    assignments: Vec<Assignment>,
    course: Option<i64>,
    cards: Vec<Card>,
    pub(super) news: Vec<Headline>,
    pub(super) published: std::collections::HashMap<String, Vec<Headline>>,
    quotes: Vec<Quote>,
    quote_offset: i64,
    mix_quotes: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Calendar,
    Canvas,
    Trello,
    News,
    Quotes,
}

pub(crate) enum Draft {
    Pending(std::sync::mpsc::Receiver<Outcome<Draft>>),
    Publisher(&'static str, Vec<Headline>),
    Calendar(Vec<sakina_planner::Event>),
    Canvas(Vec<Assignment>),
    Trello(Vec<Card>),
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
        Source::Canvas => Draft::Canvas(inputs::parse_canvas(bytes, zone, s.input.text.trim())?),
        Source::Trello => Draft::Trello(inputs::parse_trello(bytes, zone)?),
        Source::News => Draft::News(inputs::parse_news(bytes)?),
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
            Self::Canvas(v) => ("Canvas assignments", v.len()),
            Self::Trello(v) => ("Trello cards", v.len()),
            Self::News(v) => ("Headlines", v.len()),
            Self::Publisher(id, v) => (id, v.len()),
            Self::Pending(_) => ("Request", 0),
            Self::Quotes(v) => ("Quotes", v.len()),
        }
    }
}

fn commit(s: &mut State) -> Outcome {
    if s.demo {
        return Err("Return to your workspace to import.".into());
    }
    let zone = s.zone.name().to_owned();
    let draft = s.source_draft.take().ok_or("Choose a file to review.")?;
    s.update(|d, _| {
        match draft {
            Draft::Calendar(rows) => {
                d.events.retain(|e| e.source == "Google Calendar");
                d.events.extend(rows);
                d.calendar_zone = Some(zone);
                d.covered_day = None;
            }
            Draft::Canvas(rows) => {
                d.sources.course = rows.first().map(|r| r.course_id);
                d.sources.assignments = rows;
            }
            Draft::Trello(rows) => d.sources.cards = rows,
            Draft::News(rows) => d.sources.news = rows,
            Draft::Publisher(id, rows) => {
                d.sources.published.insert(id.into(), rows);
            }
            Draft::Pending(_) => return Err("Wait for the preview.".into()),
            Draft::Quotes(rows) => {
                d.sources.quotes = rows;
                d.sources.quote_offset = 0;
                d.sources.mix_quotes = false;
            }
        }
        Ok(())
    })?;
    s.input = TextEdit::default();
    s.notice = "Source saved locally.".into();
    Ok(())
}

fn pick(t: Theme, kind: Source, key: &'static str, label: &'static str) -> El {
    t.action(key, label, move |s, tx| {
        if s.demo {
            return Err("Exit the example to import.".into());
        }
        if kind == Source::Canvas && s.input.text.trim().is_empty() {
            return Err("Enter the Canvas school host first.".into());
        }
        s.source_draft = None;
        tx.pick_file(
            FileDialogOptions::default(),
            move |s: &mut State, result, _| {
                if s.page != Page::Sources || s.demo {
                    return;
                }
                let res = (|| {
                    let Some(file) = result.map_err(message)? else {
                        return Ok(());
                    };
                    let mut bytes = vec![];
                    let limit = match kind {
                        Source::Quotes => 256 * 1024,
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

fn coverage(s: &mut State, confirm: bool) -> Outcome {
    s.tick();
    let day = s.day();
    s.update(move |d, _| {
        d.covered_day = confirm.then_some(day);
        Ok(())
    })
}

fn task_title(s: &State, title: &str, due: i64) -> String {
    format!("{} due {}", title, s.display(due, "%F"))
}

fn capture(s: &mut State, title: &str) -> Outcome {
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
        Draft::Canvas(v) => v
            .iter()
            .take(6)
            .map(|a| format!("{} · {} · {}", a.course, a.title, when(s, a.due, a.all_day)))
            .collect(),
        Draft::Trello(v) => v
            .iter()
            .take(6)
            .map(|c| format!("{} · {}", c.title, when(s, c.due, c.all_day)))
            .collect(),
        Draft::Pending(_) => {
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

fn calendar(s: &State, t: Theme) -> El {
    let confirmed = s.data.covered_day.as_deref() == Some(s.day().as_str());
    let mut c = t.card().child(t.heading("Calendar")).child(t.small(format!(
        "{} imported events · {}",
        s.data.events.len(),
        s.zone
    )));
    let date = s.day();
    for event in s
        .data
        .events
        .iter()
        .filter(|e| {
            s.display(e.start, "%F") <= date
                && s.display(e.end.unwrap_or(e.start).saturating_sub(1), "%F") >= date
        })
        .take(20)
    {
        c = c.child(t.body(&event.title)).child(t.small(format!(
            "{} · {}",
            when(s, event.start, event.all_day),
            if event.busy { "Busy" } else { "Available" }
        )));
    }
    c.child(pick(t,Source::Calendar,"calendar-import","Choose calendar (.ics)"))
        .child(t.small(if confirmed{"You confirmed all of today’s commitments. Availability expires at midnight or when you replace the calendar."}
            else{"Confirm only if all your commitments for today are included. If the calendar is empty, confirming means you have no commitments."}))
        .child(t.button("coverage",if confirmed{"Stop using availability"}else{"Confirm coverage for today"},move |s|coverage(s,!confirmed)))
}

fn canvas(s: &State, t: Theme) -> El {
    let store = &s.data.sources;
    let mut c=t.card().child(t.heading("Courses")).child(t.small("Enter the school host and choose its Canvas calendar export. Sakina checks assignment links against this host."))
        .child(t.input(s,"school.instructure.com"))
        .child(pick(t,Source::Canvas,"canvas-import","Choose Canvas (.ics)"));
    let courses: BTreeMap<_, _> = store
        .assignments
        .iter()
        .map(|a| (a.course_id, &a.course))
        .collect();
    if courses.is_empty() {
        return c;
    }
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
    c = c.child(t.small(
        "A study task uses the local due date. Finishing it does not submit your assignment.",
    ));
    for a in rows {
        let title = task_title(s, &format!("Study for {}", a.title), a.due);
        c = c
            .child(t.body(&a.title))
            .child(t.small(when(s, a.due, a.all_day)))
            .child(
                t.button(format!("study-{}", a.id), "Add study task", move |s| {
                    capture(s, &title)
                }),
            )
            .child(link(
                t,
                format!("assignment-{}", a.id),
                "Open in Canvas",
                &a.url,
            ));
    }
    c
}

fn trello(s: &State, t: Theme) -> El {
    let mut c = t.card().child(t.heading("Trello")).child(pick(
        t,
        Source::Trello,
        "trello-import",
        "Choose board calendar (.ics)",
    ));
    for (i, card) in s.data.sources.cards.iter().enumerate() {
        let title = task_title(s, &card.title, card.due);
        c = c
            .child(t.body(&card.title))
            .child(t.small(when(s, card.due, card.all_day)))
            .child(t.button(format!("card-{i}"), "Add local task", move |s| {
                capture(s, &title)
            }));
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
    let base = if data.mix_quotes || data.quotes.is_empty() {
        BUILTIN.len()
    } else {
        0
    };
    let count = base + data.quotes.len();
    if count == 0 {
        return None;
    }
    let day = chrono::NaiveDate::parse_from_str(&s.day(), "%Y-%m-%d").ok()?;
    let days = day
        .signed_duration_since(chrono::NaiveDate::default())
        .num_days();
    let index = (days.rem_euclid(count as i64) + data.quote_offset.rem_euclid(count as i64))
        .rem_euclid(count as i64) as usize;
    if index < base {
        BUILTIN.get(index)
    } else {
        data.quotes.get(index - base)
    }
}

fn reading(s: &State, t: Theme, controls: bool) -> El {
    let mut c = t.card().child(t.heading("Daily reading"));
    if let Some(q) = selection(s) {
        c = c.child(t.body(&q.text));
        let credit = [q.attribution.as_deref(), q.work.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
        if !credit.is_empty() {
            c = c.child(t.small(credit));
        }
        if let Some(url) = &q.source {
            c = c.child(link(t, "reading-link".into(), "Open source", url));
        }
    }
    if controls {
        c = c
            .child(t.button("quote-next", "Next reading", |s| {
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
        if !s.data.sources.quotes.is_empty() {
            c = c.child(t.button(
                "quote-mix",
                if s.data.sources.mix_quotes {
                    "Use my collection only"
                } else {
                    "Mix with included readings"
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
    let mut c = t.card().child(t.heading("Headlines"));
    if controls {
        c = c.child(pick(
            t,
            Source::News,
            "news-import",
            "Choose RSS or Atom file",
        ));
    }
    let headlines = inputs::brief(&s.data.sources.published);
    if controls {
        c=c.child(t.small("Choose a publisher to request its latest headlines. Save the preview to include them in Today."));
        for p in inputs::PUBLISHERS {
            let label = if s.data.sources.published.contains_key(p.id) {
                format!("Refresh {}", p.name)
            } else {
                p.name.to_owned()
            };
            let id = p.id;
            c = c.child(t.action(format!("fetch-{id}"), label, move |s, tx| {
                fetch(s, tx, move || {
                    inputs::fetch_news(id).map(|rows| Draft::Publisher(id, rows))
                })
            }));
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

pub(super) fn sources(s: &State, t: Theme) -> El {
    if s.demo {
        return t
            .card()
            .child(t.heading("Sources"))
            .child(t.small("Exit the example before importing files."));
    }
    if let Some(draft) = &s.source_draft {
        return review(s, t, draft);
    }
    col()
        .w_full()
        .gap(16.)
        .child(t.heading("Sources"))
        .child(t.small("Review a local copy before saving it. Files do not refresh automatically."))
        .child(calendar(s, t))
        .child(live(s, t))
        .child(canvas(s, t))
        .child(trello(s, t))
        .child(reading(s, t, true))
        .child(news(s, t, true))
}

pub(super) fn today(s: &State, t: Theme) -> El {
    let mut c = col().w_full().gap(14.);
    if let Some(course) = s.data.sources.course
        && let Ok(rows) =
            inputs::upcoming(&s.data.sources.assignments, course, s.now, s.zone.name())
        && let Some(a) = rows.first()
    {
        c = c.child(
            t.card()
                .child(t.heading(&a.course))
                .child(t.body(&a.title))
                .child(t.small(when(s, a.due, a.all_day)))
                .child(t.button("study-options", "View assignments", |s| {
                    s.navigate(Page::Sources);
                    Ok(())
                })),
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
        .child(t.small("Paste a Canvas Calendar Feed link, a Trello calendar link or a public Trello board URL. The app requests one preview and does not save the feed link."))
        .child(text_input(&s.body,TextStyle::new(16.,450.)).secure().key("source-address").label("Private feed link")
            .placeholder("Paste a link",t.quiet).h(46.).w_full().px(12.).radius(10.).fill(t.bg).border(1.,t.line)
            .color(t.ink).on_edit(|s:&mut State|&mut s.body));
    if !s.body.text.is_empty() {
        match inputs::feed_host(s.body.text.trim()) {
            Ok(host) => {
                let target = if inputs::trello_board_link(s.body.text.trim()).is_ok() {
                    "api.trello.com"
                } else {
                    &host
                };
                c = c
                    .child(t.small(format!("Request goes to {target}.")))
                    .child(t.action("source-fetch", "Request preview", |s, tx| {
                        let url = s.body.text.clone();
                        s.body = TextEdit::default();
                        let zone = s.zone.name();
                        fetch(s, tx, move || {
                            match inputs::fetch_calendar(url.trim(), zone)? {
                                inputs::Feed::Canvas(rows) => Ok(Draft::Canvas(rows)),
                                inputs::Feed::Trello(rows) => Ok(Draft::Trello(rows)),
                            }
                        })
                    }));
            }
            Err(err) => c = c.child(t.small(err)),
        }
    }
    c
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
    fn calendar_needs_review_and_separate_daily_coverage() {
        let folder = tempdir().unwrap();
        let mut state = State::open(folder.path()).unwrap();
        let ics=b"BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:1\nSUMMARY:Meeting\nDTSTART:20261210T123000Z\nEND:VEVENT\nEND:VCALENDAR";
        stage(&mut state, Source::Calendar, ics).unwrap();
        assert!(state.data.events.is_empty());
        commit(&mut state).unwrap();
        assert_eq!(state.data.events.len(), 1);
        assert_eq!(state.data.covered_day, None);
        coverage(&mut state, true).unwrap();
        assert_eq!(
            state.data.covered_day.as_deref(),
            Some(state.day().as_str())
        );
        assert!(stage(&mut state, Source::Calendar, b"bad").is_err());
        assert!(state.source_draft.is_none());
        stage(&mut state, Source::Calendar, ics).unwrap();
        commit(&mut state).unwrap();
        let saved = State::open(folder.path()).unwrap();
        assert!(saved.data.covered_day.is_none());
        assert_eq!(saved.data.events[0].title, "Meeting");
    }

    #[test]
    fn course_capture_preserves_unrelated_task_and_never_submits() {
        let folder = tempdir().unwrap();
        let mut state = State::open(folder.path()).unwrap();
        state.input = TextEdit::new("Leave this open");
        state.edit_task(None).unwrap();
        let ics=b"BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VEVENT\nUID:event-assignment-123\nSUMMARY:Field report [Botany]\nDTSTART;VALUE=DATE:20991215\nDESCRIPTION:Secret memo\nURL:https://canvas.example.edu/calendar?include_contexts=course_5&month=12&year=2099#assignment_123\nEND:VEVENT\nEND:VCALENDAR";
        state.input = TextEdit::new("canvas.example.edu");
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
        commit(&mut state).unwrap();
        state.example();
        assert!(stage(&mut state, Source::News, news).is_err());
        assert!(state.data.sources.cards.is_empty());
        let saved = State::open(folder.path()).unwrap();
        assert_eq!(saved.data.sources.cards[0].title, "Review");
        assert_eq!(saved.data.sources.news[0].title, "Local");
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
}
