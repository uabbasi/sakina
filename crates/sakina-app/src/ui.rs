use super::*;
use rune::{
    Color, Cx, El, FileDialogOptions, Pixels, ScrollSpec, SurfaceFit, TextEdit, TextStyle, Tx, col,
    el, row,
};
use rune_kit_core::{ScrollBar, ScrollBarStyle};
use sakina_planner::meeting_passages;
use std::sync::LazyLock;

#[cfg(any(target_os = "android", test))]
pub(crate) mod android;
#[cfg(any(target_os = "macos", target_os = "ios", all(test, target_os = "linux")))]
pub(crate) mod apple;
pub(crate) mod assistant;
pub(crate) mod backup;
pub(crate) mod calendar;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) mod chatgpt;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) mod coach;
mod controls;
#[cfg(unix)]
pub(crate) mod conversations;
pub(crate) mod daybook;
mod destinations;
#[cfg(any(target_os = "android", test))]
mod drive;
#[cfg(unix)]
pub(crate) mod familiar;
pub(crate) mod finance;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) mod google;
pub(crate) mod guide;
#[cfg(unix)]
pub(crate) mod knowledge;
pub(crate) mod look;
pub(crate) mod markdown;
pub(crate) mod markdown_editor;
pub(crate) mod modules;
pub(crate) mod moment;
mod nav;
pub(crate) mod notes;
use sakina_ui_core::{palette, symbols};
mod privacy;
#[cfg(any(target_os = "macos", test))]
pub(crate) mod quick;
pub(crate) mod sample;
use look::Look;
pub(crate) mod network;
pub(crate) mod onboarding;
#[cfg(any(target_os = "ios", target_os = "android"))]
pub(crate) mod paired;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) mod phone;
pub(crate) mod pilot;
pub(crate) mod plugins;
pub(crate) mod sources;
#[cfg(any(target_os = "macos", target_os = "ios", test))]
pub(crate) mod timer;

fn landscape(bytes: &[u8]) -> Pixels {
    let image = image::load_from_memory(bytes)
        .expect("bundled landscape")
        .into_rgba8();
    Pixels::from_rgba(image.width(), image.height(), image.into_raw())
}
static DARK: LazyLock<Pixels> = LazyLock::new(|| landscape(include_bytes!("../art/moonlake.jpg")));
static LIGHT: LazyLock<Pixels> =
    LazyLock::new(|| landscape(include_bytes!("../art/dawn-meadow.jpg")));

#[derive(Clone, Copy)]
struct Theme {
    light: bool,
    look: Look,
    bg: Color,
    card: Color,
    ink: Color,
    quiet: Color,
    accent: Color,
    tint: Color,
    line: Color,
    error: Color,
}
impl Theme {
    fn scrollbar(self) -> ScrollBarStyle {
        ScrollBarStyle::native(self.quiet.alpha(0.48), self.quiet)
            .inside()
            .always_visible()
    }

    #[cfg(test)]
    fn new(light: bool) -> Self {
        Look::Still.theme(light)
    }
    fn card(self) -> El {
        col()
            .selection_group(true)
            .w_full()
            .padding(18.)
            .gap(12.)
            .radius(self.look.rounding())
            .fill(self.card)
            .border(1., self.line)
    }
    fn day_card(self) -> El {
        self.card().py(10.).gap(6.)
    }
    fn card_header(self, glyph: &'static rune::Icon, title: &str) -> El {
        let heading = row()
            .w_full()
            .gap(8.)
            .min_h(controls::HEIGHT)
            .center_y()
            .child(rune::icon(glyph, 19.).color(self.accent))
            .child(self.look.display(title, 18., self.ink).w(0.).grow(1.));
        if text_scale() > 1.3 {
            col().w_full().items_start().child(heading)
        } else {
            heading
        }
    }
    fn card_footer(self) -> El {
        row()
            .w_full()
            .center_y()
            .flex_wrap()
            .gap(8.)
            .pt(4.)
            .border_sides([1., 0., 0., 0.], self.line)
    }
    fn heading(self, label: impl Into<String>) -> El {
        self.look.heading(label, self.ink)
    }
    fn body(self, label: impl Into<String>) -> El {
        flowing(labelled(label, 15., 450., self.ink)).w_full()
    }
    fn small(self, label: impl Into<String>) -> El {
        flowing(labelled(label, 13., 450., self.quiet)).w_full()
    }
    fn files(self, kind: FileKind, key: &str) -> El {
        row()
            .gap(8.)
            .child(
                self.action(format!("import-{key}"), "Import", move |s, tx| {
                    s.pick(tx, kind);
                    Ok(())
                }),
            )
            .child(
                self.action(format!("export-{key}"), "Export", move |s, tx| {
                    s.export(tx, kind)
                }),
            )
    }
}
// Readable text is selectable by default. Editable fields own their clipboard handling.
fn text(words: impl Into<String>) -> El {
    rune::text(words.into()).selectable(true)
}

thread_local! {
    // The system text size. The view refreshes it before building anything.
    static TEXT_SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.) };
}
fn text_scale() -> f32 {
    TEXT_SCALE.get()
}
// Body text follows the setting. Titles gain the same number of points, so they stay larger
// than the body without filling a phone.
fn grown(size: f32) -> f32 {
    size + size.min(17.) * (text_scale() - 1.)
}
fn leading(size: f32, line: f32) -> f32 {
    line * grown(size) / size
}
// A height that holds one line of text.
fn room(height: f32) -> f32 {
    height + 22. * (text_scale() - 1.)
}
fn font(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(grown(size), weight)
}
// Tab bars, week strips and graph nodes have a fixed width. Their labels grow by at most 30%.
fn capped<T>(build: impl FnOnce() -> T) -> T {
    let scale = text_scale();
    TEXT_SCALE.set(scale.min(1.3));
    let built = build();
    TEXT_SCALE.set(scale);
    built
}

// Words that share a wrapping row with a button. Large text gives them the whole line.
fn beside(words: El) -> El {
    if text_scale() > 1.3 {
        words.w_full()
    } else {
        words.w(0.).grow(1.)
    }
}

// A long word can be wider than the screen at the largest sizes.
fn flowing(words: El) -> El {
    if text_scale() > 1.3 {
        words.wrap_anywhere()
    } else {
        words.wrap()
    }
}

fn labelled(label: impl Into<String>, size: f32, weight: f32, ink: Color) -> El {
    text(label).font(font(size, weight)).color(ink)
}
fn reload(s: &mut State) -> Outcome {
    s.reload()
}
const PAGES: &[(Page, &str)] = &[
    (Page::Home, "Home"),
    (Page::Notes, "Notes"),
    (Page::Today, "Day plan"),
    (Page::Tasks, "Tasks"),
    (Page::Ask, "Chat"),
    (Page::Daybook, "Daybook"),
    (Page::Finance, "Finance"),
    (Page::Sources, "Sources"),
    #[cfg(unix)]
    (Page::Knowledge, "Knowledge graph"),
    (Page::Settings, "Settings"),
];
pub(crate) fn invalidate_graph(_s: &mut State) {
    #[cfg(unix)]
    if let Some(index) = _s.note_index.get() {
        index.graph.lock().unwrap().take();
    }
}
pub(crate) fn has_draft(s: &State) -> bool {
    let page = s.panel.from.unwrap_or(s.page);
    let writing = s.event_draft.is_some()
        || (page == Page::Notes && s.notebook.editing())
        || s.moment.has_draft();
    #[cfg(target_os = "macos")]
    let writing = writing || apple::mac::editing(s);
    #[cfg(unix)]
    let writing = writing || (page == Page::Knowledge && s.knowledge.writing_note());
    writing
}

fn scroll_key(s: &State) -> String {
    page_scroll(s, s.page)
}
fn showing_daybook(s: &State, page: Page) -> bool {
    s.preview.is_none()
        && (page == Page::Daybook
            || (page == Page::Home
                && s.onboarding.look() == Look::Rhythm
                && s.enabled(Page::Daybook)))
}
fn page_scroll(s: &State, page: Page) -> String {
    if showing_daybook(s, page) {
        daybook::scroll(s)
    } else if page == Page::Notes {
        format!(
            "scroll-notes-{:?}-{}-{}",
            s.selected,
            s.notebook.editing(),
            s.notebook.list_key()
        )
    } else if page == Page::Today && s.onboarding.tour_step == 2 && s.panel.from.is_none() {
        "scroll-sample-people".to_owned()
    } else {
        format!("scroll-{page:?}")
    }
}

#[cfg(target_os = "macos")]
const MAC_TITLE_INSET: f32 = 96.;

// Android only registers its system Back callback while a handler is mounted.
// Leave the top-level list to the OS and never navigate on a cancelled swipe.
fn android_back(panel: El) -> El {
    if !cfg!(any(target_os = "android", test)) {
        return panel;
    }
    panel.on_back_gesture(|s: &mut State, event, tx| {
        if matches!(event, rune::BackGestureEvent::Committed) {
            notes::shortcut(s, &rune::Key::Escape.into(), tx)
        } else {
            false
        }
    })
}

fn edge_back(panel: El, back: fn(&mut State, &mut Tx)) -> El {
    let panel = android_back(panel);
    if !cfg!(any(target_os = "ios", test)) {
        return panel;
    }
    panel.on_edge_drag(
        rune::SwipeEdge::Left,
        20.,
        move |s: &mut State, d: &mut rune::Drag, tx| {
            if d.phase == rune::Phase::Up && !d.cancelled() && d.dx > 60. {
                back(s, tx);
            }
        },
    )
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    TEXT_SCALE.set(cx.system_text_scale().clamp(1., 3.2));
    let look = s.onboarding.look();
    let t = if showing_daybook(s, s.page) {
        Theme {
            look,
            ..Look::Rhythm.palette(true)
        }
    } else {
        look.palette(if s.data.match_device {
            !cx.system_dark()
        } else {
            look.light(s.data.light)
        })
    };
    let (width, height) = cx.window_size();
    let compact = nav::narrow(width)
        || (cfg!(any(target_os = "ios", target_os = "android")) && height < 500.);
    let [top, right, bottom, left] = cx.safe_area();
    let mut root = col()
        .w_full()
        .h_full()
        .fill(t.bg)
        .pt(top + 12.)
        .pb(bottom.max(cx.keyboard_inset()) + 8.)
        .pl(left)
        .pr(right);
    if s.blocked {
        return root
            .px(32.)
            .pt(top + 32.)
            .child(t.heading("Sakina"))
            .child(t.body(&s.notice))
            .child(t.button("retry", "Retry", reload));
    }
    let pad = if compact { 16. } else { 32. };
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if s.chatgpt.welcome && !s.demo {
        return root.px(pad).child(
            col()
                .key("chatgpt-welcome")
                .grow(1.)
                .min_h(0.)
                .scroll(ScrollSpec::default())
                .child(chatgpt::welcome(t)),
        );
    }
    if s.page == Page::Welcome {
        return root.child(onboarding::view(s, t, compact, cx.window_size().1));
    }
    if compact && s.more_open {
        root = edge_back(root, |s, _| s.more_open = false);
    } else if notes::can_go_back(s) {
        root = edge_back(root, notes::go_back);
    } else if s.page == Page::Today
        && s.library.reader.is_none()
        && (s.navigation.guide.is_some()
            || s.event_draft.is_some()
            || s.opened_prep.is_some()
            || s.agenda_open)
    {
        root = android_back(root);
    }
    if let Some(reader) = &s.library.reader
        && !reader.from_editor
    {
        return root
            .pt(top
                + if cfg!(target_os = "macos") && compact {
                    36.
                } else {
                    4.
                })
            .child(reader.view(s, t, width - left - right, height - top - bottom));
    }
    if s.page == Page::Today
        && let Some(g) = &s.navigation.guide
    {
        let inset = top + if cfg!(target_os = "macos") { 30. } else { 6. };
        return root
            .pt(inset)
            .pb(bottom + 8.)
            .items_center()
            .child(guide::view(
                s,
                g,
                t,
                width - left - right,
                height - inset - bottom - 8.,
            ));
    }
    let pages = plugins::pages(s);
    let focused = s.page == Page::Notes && s.notebook.editing() && s.markdown_editor.focus;
    let tabs = (compact && !focused).then(|| nav::Tabs::new(&pages));
    // Leave the top-left corner free for the Mac window buttons.
    let header = if focused {
        el().h(if cfg!(target_os = "macos") { 26. } else { 0. })
    } else {
        nav::header(s, t, compact, width)
    };
    #[cfg(target_os = "macos")]
    let header = header.pl(82.);
    let (mut layout, content) = if compact {
        root = root
            .pt(top + 2.)
            .pb(bottom.max(cx.keyboard_inset()).max(4.))
            .child(header);
        (
            col().w_full().grow(1.).min_h(0.),
            col().w_full().min_h(0.).grow(1.),
        )
    } else {
        root = root.pt(top).child(header.pr(20.));
        let mut row = row().w_full().grow(1.).min_h(0.);
        if !focused && !s.sidebar_hidden {
            row = row.child(nav::sidebar(s, t, &pages));
        }
        (row, col().key("workspace").min_w(0.).grow(1.).h_full())
    };
    // Import review replaces Settings. Give it a fresh scroll position even
    // when the file picker was opened far down the settings list.
    let behind = s.panel.from.unwrap_or(s.page);
    let scroll = page_scroll(s, behind);
    let mut content = content
        .key(scroll)
        .scroll(ScrollSpec::default())
        .gap(16.)
        .px(pad)
        .pt(if compact { 8. } else { 18. })
        .pb(if behind == Page::Notes && s.notebook.editing() {
            8.
        } else {
            42.
        });
    let daybook_open = showing_daybook(s, behind);
    if daybook_open {
        content = content.px(0.).pt(0.).pb(4.).gap(0.);
    }
    let notice = if s.panel.from.is_some() {
        &s.panel.notice
    } else {
        &s.notice
    };
    #[cfg(target_os = "macos")]
    if let Some(receipt) = apple::mac::receipt(s, t) {
        content = content.child(receipt);
    }
    if s.preview.is_some() && s.panel.from.is_none() {
        content = content.child(import_review(s, t));
    } else {
        let page = match behind {
            Page::Home => notes::experience::home(s, t, !compact, nav::content_width(s, width)),
            Page::Welcome => unreachable!(),
            Page::Today => today(s, t, compact || nav::content_width(s, width) < 640.),
            Page::Tasks => tasks(s, t),
            Page::Notes => notes::page(
                s,
                t,
                if compact {
                    (width - left - right).min(759.)
                } else {
                    width - left - right
                },
                if s.notebook.editing() {
                    height - top - bottom.max(cx.keyboard_inset())
                } else {
                    height
                },
            ),
            Page::Search => assistant::local_search(s, t),
            Page::Ask => {
                let page = assistant::ask(s, t, s.onboarding.name());
                #[cfg(any(target_os = "macos", target_os = "linux"))]
                let page = if s.demo || assistant::search_only(s) {
                    page
                } else {
                    col().gap(14.).w_full().child(page).child(coach::room(s, t))
                };
                page
            }
            Page::Daybook => daybook::journal(s, t, compact || nav::content_width(s, width) < 780.),
            Page::Finance => finance::overview(s, t),
            #[cfg(unix)]
            Page::Knowledge => knowledge::page(s, t, cx.window_size().0),
            Page::Sources if s.demo && s.panel.from.is_none() => sample::sources(s, t),
            Page::Settings | Page::Sources => settings(s, t),
        };
        content = content.child(page);
    }
    let content = content.scroll_bar_styled(t.scrollbar());
    let content = if daybook_open {
        col()
            .grow(1.)
            .min_w(0.)
            .min_h(0.)
            .child(content)
            .child(daybook::navigation(s, t, tabs.is_some()))
    } else {
        content
    };
    let content = if let Some(bar) = sample::navigation(s, t, compact) {
        col().min_h(0.).min_w(0.).grow(1.).child(bar).child(content)
    } else {
        content
    };
    // Keep the message in view when the page below is scrolled. The column stays when the
    // message goes, so the page isn't mounted again.
    let mut area = col().min_h(0.).min_w(0.).grow(1.);
    if !notice.is_empty() {
        area = area.child(
            t.body(notice)
                .key("notice")
                .live_region(rune::LiveRegion::Polite)
                .px(pad)
                .py(6.),
        );
    }
    let content = area.child(content);
    layout = layout.child(content);
    root = root.child(layout);
    if let Some(tabs) = tabs {
        if tabs.open(s) {
            // Leave the document in layout so its internal scroll views survive More.
            root = root.child(el().h(nav::bar_height())).child(
                col()
                    .absolute(0., 0.)
                    .size(width, height)
                    .key("more-overlay")
                    .modal(false, |s: &mut State| s.more_open = false)
                    .label("Modes")
                    .fill(t.bg)
                    .pt(top + if cfg!(target_os = "macos") { 38. } else { 2. })
                    .pb(bottom.max(cx.keyboard_inset()).max(4.))
                    .pl(left)
                    .pr(right)
                    .child(tabs.menu(s, t))
                    .child(tabs.bar(s, t)),
            );
        } else if !daybook_open {
            root = root.child(tabs.bar(s, t));
        }
    }
    if s.panel.from.is_some() {
        let inset = if compact { 0. } else { 32. };
        let overlay = col()
            .absolute(0., 0.)
            .size(width, height)
            .fill(Color::srgb(0).alpha(0.54))
            .center()
            .pt(top + inset)
            .pb(bottom.max(cx.keyboard_inset()) + inset)
            .pl(left + inset)
            .pr(right + inset)
            .child(settings_panel(s, t, compact));
        root = root.child(overlay);
    }
    // Keep the editor mounted so linked notes don't replace its draft or scroll position.
    if let Some(reader) = &s.library.reader
        && reader.from_editor
    {
        root = root.child(
            col()
                .absolute(0., 0.)
                .size(width, height)
                .fill(t.bg)
                .pt(top
                    + if cfg!(target_os = "macos") && compact {
                        36.
                    } else {
                        4.
                    })
                .pb(bottom)
                .pl(left)
                .pr(right)
                .child(reader.view(s, t, width - left - right, height - top - bottom)),
        );
    }
    root
}
fn reserve(s: &mut State, step: &sakina_planner::Step) -> Outcome {
    s.tick();
    if s.plan.step.as_ref() != Some(step) {
        return Err("Your schedule changed. Check the latest suggestion.".into());
    }
    s.update(|d, now| {
        if step.start >= now && d.choices.add(step) {
            Ok(())
        } else {
            Err("Refresh to check availability.".into())
        }
    })?;
    s.measure(crate::study::Event::FirstUse);
    Ok(())
}

// Only compare visits within this session. Do not persist note titles or appointments.
#[derive(Default)]
pub(crate) struct VisitSummary {
    pub(crate) day: String,
    events: std::collections::HashMap<u64, u64>,
    tasks: std::collections::HashMap<u64, u64>,
    notes: std::collections::HashMap<u64, u64>,
    pub(crate) changes: Vec<String>,
}
impl VisitSummary {
    pub(crate) fn capture(s: &State) -> Self {
        use std::hash::{DefaultHasher, Hash, Hasher};
        fn fingerprint(v: impl Hash) -> u64 {
            let mut h = DefaultHasher::new();
            v.hash(&mut h);
            h.finish()
        }
        let mut visit = Self {
            day: s.day(),
            ..Self::default()
        };
        let (events, tasks, _) = s.planning_inputs();
        if s.data.rhythm.calendar {
            visit.events = events
                .iter()
                .filter(|e| s.display(e.start, "%F") == visit.day)
                .map(|e| {
                    (
                        fingerprint((&e.source, &e.id)),
                        fingerprint((&e.title, e.start, e.end)),
                    )
                })
                .collect();
        }
        if s.data.rhythm.tasks && s.enabled(Page::Tasks) {
            visit.tasks = tasks
                .iter()
                .filter(|t| !t.done)
                .map(|t| {
                    (
                        fingerprint((&t.source, &t.id)),
                        fingerprint((&t.title, t.due)),
                    )
                })
                .collect();
        }
        if s.enabled(Page::Notes) {
            visit.notes = s
                .visible_notes()
                .map(|n| {
                    (
                        fingerprint(&n.path),
                        fingerprint((n.modified, n.body.len())),
                    )
                })
                .collect();
        }
        visit
    }
    pub(crate) fn compare(&mut self, previous: &Self) {
        if self.day != previous.day {
            return;
        }
        for (name, after, before) in [
            ("Notes", &self.notes, &previous.notes),
            ("Open tasks", &self.tasks, &previous.tasks),
            ("Today’s events", &self.events, &previous.events),
        ] {
            let added = after.keys().filter(|id| !before.contains_key(*id)).count();
            let removed = before.keys().filter(|id| !after.contains_key(*id)).count();
            let changed = after
                .iter()
                .filter(|(id, rev)| before.get(*id).is_some_and(|old| old != *rev))
                .count();
            let mut terms = Vec::new();
            for (n, label) in [
                (added, "new"),
                (changed, "updated"),
                (removed, "no longer listed"),
            ] {
                if n > 0 {
                    terms.push(format!("{n} {label}"));
                }
            }
            if !terms.is_empty() {
                self.changes.push(format!("{name} · {}", terms.join(", ")))
            }
        }
    }
}

fn today(s: &State, t: Theme, compact: bool) -> El {
    if s.event_draft.is_some() {
        return t.card().max_w(520.).child(calendar::view(s, t));
    }
    if s.demo && s.onboarding.tour_step == 2 {
        return sample::checklist(s, t);
    }
    let rhythm = &s.data.rhythm;
    let show_tasks = rhythm.tasks && s.enabled(Page::Tasks);
    let list = show_tasks.then(|| TaskList::new(s, false));
    let items = list.as_ref().map_or(&[][..], |list| list.items.as_slice());
    let open = items.iter().filter(|t| !t.done).count();
    let mut plan = col().w_full().gap(8.);
    plan = plan.instant_changes().key(format!(
        "day-plan-{}-{}-{}",
        s.plan.accepted.len(),
        s.data.choices.dismissed.len(),
        s.plan.step.is_some()
    ));
    for (i, step) in s.plan.accepted.iter().enumerate() {
        let task = step.task.clone();
        if i == 0 {
            plan = plan.child(t.card_header(&nav::TODAY, "Reserved time"));
        }
        plan = plan
            .child(
                labelled(
                    format!("{} – {}", s.time(step.start), s.time(step.end)),
                    16.,
                    600.,
                    t.accent,
                )
                .wrap(),
            )
            .child(t.body(&task.title))
            .child(t.small("Time reserved in Sakina. The task stays open."))
            .child(
                row().child(
                    t.button(format!("unsave-{i}"), "Remove time block", move |s| {
                        s.update(|d, _| {
                            d.choices.remove(&task);
                            Ok(())
                        })
                    })
                    .fill(t.card)
                    .px(0.),
                ),
            );
    }
    if let Some(step) = &s.plan.step {
        plan = plan
            .child(t.card_header(&nav::TODAY, "Suggested time"))
            .child(t.body(&step.task.title).wrap_anywhere())
            .child(
                labelled(
                    format!("{} – {}", s.time(step.start), s.time(step.end)),
                    16.,
                    600.,
                    t.accent,
                )
                .wrap(),
            )
            .child(t.small("Reserve this time in Sakina only. Your calendar won’t change."));
        let step = step.clone();
        plan = plan.child(
            row()
                .gap(8.)
                .flex_wrap()
                .child(t.button("accept", "Reserve 15 min", move |s| reserve(s, &step)))
                .child(
                    t.button("dismiss", "Skip today", |s| {
                        let task = s.plan.step.clone().ok_or("Suggestion expired")?.task;
                        s.update(|d, _| {
                            d.choices.dismiss(&task);
                            Ok(())
                        })
                    })
                    .fill(t.card),
                ),
        );
    }
    let mut timed = !s.plan.accepted.is_empty() || s.plan.step.is_some();
    if rhythm.tasks {
        for (i, task) in items.iter().enumerate().filter(|(_, t)| !t.done) {
            let key = (task.source.clone(), task.id.clone());
            if s.data.choices.untimed.contains(&key) {
                timed = true;
                plan = plan
                    .child(t.body(&task.title))
                    .child(t.small("Planned without a time"))
                    .child(t.button(
                        format!("remove-untimed-{i}"),
                        "Remove from plan",
                        move |s| {
                            s.update(|d, _| {
                                d.choices.untimed.remove(&key);
                                Ok(())
                            })
                        },
                    ));
            }
        }
        if policy() == sakina_planner::Policy::Android
            && rhythm.suggest
            && s.plan.step.is_none()
            && let Some(task) = s.plan.ahead.clone()
        {
            timed = true;
            plan = plan.child(t.body(&task.title)).child(t.button(
                "untimed",
                "Add without a time",
                move |s| {
                    s.update(|d, _| {
                        d.choices
                            .untimed
                            .insert((task.source.clone(), task.id.clone()));
                        Ok(())
                    })
                },
            ));
        }
    }
    let dismissed = &s.data.choices.dismissed;
    if !dismissed.is_empty() {
        let count = dismissed.len();
        let message = if count == 1 {
            items
                .iter()
                .find(|task| {
                    rhythm.tasks && dismissed.contains(&(task.source.clone(), task.id.clone()))
                })
                .map_or_else(
                    || "Suggestion set aside for today.".to_owned(),
                    |task| format!("Set aside for today · {}", task.title),
                )
        } else {
            format!("{count} suggestions set aside for today.")
        };
        plan = plan.child(
            row()
                .key("dismissed-today")
                .w_full()
                .gap(10.)
                .center_y()
                .child(t.body(message).w(0.).grow(1.).wrap_anywhere())
                .child(t.button(
                    "restore",
                    if count == 1 { "Undo" } else { "Restore all" },
                    |s| {
                        s.update(|d, _| {
                            d.choices.restore();
                            Ok(())
                        })
                    },
                )),
        );
    }
    let calendar_visible = !s.demo && rhythm.calendar;
    let mut agenda = t.day_card().key("today-calendar");
    if calendar_visible {
        agenda = agenda.child(calendar::header(s, t));
    }
    if let Some(event) = &s.plan.next {
        let next = if calendar_visible {
            t.small("Next event")
        } else {
            t.card_header(&nav::CALENDAR, "Next event")
        };
        agenda = agenda.child(next).child(
            (if text_scale() > 1.3 {
                col()
            } else {
                row().center_y()
            })
            .w_full()
            .gap(12.)
            .child(labelled(s.time(event.start), 16., 600., t.accent))
            .child(beside(t.body(&event.title).wrap_anywhere())),
        );
        if !s.demo && event.source != "Calendar" {
            agenda = agenda.child(t.small(&event.source).wrap_anywhere());
        }
        let id = event.id.clone();
        let show = plugins::prep_enabled(s)
            && !s.data.hidden_prep.contains(&id)
            && (s.demo
                || s.opened_prep.as_ref() == Some(&id)
                || event.start.saturating_sub(s.now) <= 30 * 60_000);
        if show {
            let mut actions = row().w_full().gap(12.).flex_wrap();
            if s.library.saved.pending || has_draft(s) {
                agenda = agenda.child(t.small("Finish your draft to start a prep note."));
            } else {
                let (hint, label) = match (s.demo, t.look) {
                    (true, Look::Still) => (
                        "Check the ingredients and plan what to do before dinner.",
                        "Start shopping list",
                    ),
                    (true, Look::Folio) => (
                        "Pack your field kit and make space for observations.",
                        "Start lab notes",
                    ),
                    _ => (
                        "Plan what to ask, capture decisions and track follow-ups.",
                        "Start prep note",
                    ),
                };
                agenda = agenda.child(t.small(hint));
                actions = actions.child(t.action("prep-template", label, notes::prepare_event));
            }
            for p in notes::index(s).prep(s, &event.title) {
                if !s.demo {
                    agenda = agenda.child(
                        t.small(format!("{}  ·  Line {}", p.path, p.line))
                            .wrap_anywhere(),
                    );
                }
                agenda = agenda.child(markdown::render(t, &p.text));
            }
            agenda = agenda.child(
                actions.child(
                    t.button("hide-prep", "Hide prep", move |s| {
                        s.update(|d, _| {
                            d.hidden_prep.insert(id.clone());
                            Ok(())
                        })?;
                        s.opened_prep = None;
                        Ok(())
                    })
                    .fill(t.card)
                    .px(0.),
                ),
            );
        } else if plugins::prep_enabled(s) {
            agenda =
                agenda.child(
                    row().child(t.button("show-prep", "Prepare for event", move |s| {
                        s.update(|d, _| {
                            d.hidden_prep.remove(&id);
                            Ok(())
                        })?;
                        s.opened_prep = Some(id.clone());
                        Ok(())
                    })),
                );
        }
    }
    if calendar_visible {
        agenda = agenda.child(calendar::view(s, t).grow(1.));
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    let agenda = google::today(s, t, agenda);
    let has_plan = show_tasks && (timed || !dismissed.is_empty());
    let has_calendar = calendar_visible || s.plan.next.is_some();
    let mut schedule = col().w_full().gap(16.);
    if has_plan {
        schedule = schedule.child(t.day_card().child(plan));
    }
    if has_calendar {
        schedule = schedule.child(agenda.grow(1.));
    }
    let hero = look::today(s, t, compact);
    // Expanding the focus field must move the hit targets below it in the same frame.
    let mut day = col()
        .key("today-content")
        .instant_changes()
        .w_full()
        .max_w(1000.)
        .gap(16.)
        .child(hero);
    if !s.demo {
        if s.last_today.day == s.day() && !s.last_today.changes.is_empty() {
            day = day.child(
                t.day_card()
                    .child(t.card_header(&nav::TODAY, "Since your last visit"))
                    .child(t.body(s.last_today.changes.join("\n"))),
            );
        }
        let can_write = !s.moment.has_draft() && s.enabled(Page::Notes) && s.vault_ready();
        #[cfg(unix)]
        let export =
            (!s.moment.has_draft() && !s.onboarding.damaged() && knowledge::start::available(s))
                .then(|| {
                    t.button("today-graph", "Export to Markdown", onboarding::build)
                        .fill(t.card)
                        .px(0.)
                        .help("Export today to Markdown")
                });
        #[cfg(not(unix))]
        let export: Option<El> = None;
        if can_write || export.is_some() {
            let mut notes = t.day_card().key("today-notes");
            if can_write {
                notes = notes.child(notes::today(s, t, compact, export));
            } else if let Some(action) = export {
                notes = notes.child(t.card_header(&nav::NOTES, "Notes").child(action));
            }
            day = day.child(notes);
        }
        if s.moment.has_draft() || (can_write && s.library.saved.pending) {
            day = day.child(row().w_full().child(moment::today(s, t)));
        }
    }
    let schedule_visible = has_plan || has_calendar;
    let mut body = col().w_full().gap(16.);
    if let Some(tasks) = list {
        let list = today_tasks(s, t, open, &tasks);
        if !schedule_visible {
            body = body.child(list);
        } else if !compact {
            let pair = if s.agenda_open || has_plan {
                row().items_start()
            } else {
                row().items_stretch()
            };
            body = body.child(
                pair.w_full()
                    .gap(16.)
                    .child(list.w(0.).grow(1.))
                    .child(schedule.w(0.).grow(1.)),
            );
        } else if has_plan || s.plan.next.is_some() {
            body = body.child(schedule).child(list);
        } else {
            body = body.child(list).child(schedule);
        }
    } else if schedule_visible {
        body = body.child(schedule);
    }
    if !s.demo && !s.brief_ready() && !assistant::search_only(s) && s.enabled(Page::Ask) {
        body = body.child(
            row().child(
                t.button(
                    "refresh-brief",
                    "Make today’s brief available in Chat",
                    |s| {
                        s.update(|d, now| {
                            d.prepared_at = Some(now);
                            Ok(())
                        })?;
                        s.notice = "You can now ask about today in Chat.".into();
                        Ok(())
                    },
                )
                .fill(t.bg)
                .px(0.),
            ),
        );
    }
    if !s.demo
        && s.enabled(Page::Daybook)
        && let Some(goals) = daybook::today_goals(s, t)
    {
        body = body.child(goals);
    }
    if !s.demo && s.enabled(Page::Notes) && !s.moment.has_draft() {
        body = body.child(row().child(t.action(
            "today-done",
            "Enough for now · Back to Notes",
            |s, tx| {
                nav::select(s, tx, Page::Notes);
                Ok(())
            },
        )));
    }
    modules::today(s, t, day.child(body)).child(sources::today(s, t))
}

fn today_tasks(s: &State, t: Theme, open: usize, tasks: &TaskList) -> El {
    let add = || {
        t.action("plan-add-task", "+ Add task", |s, tx| {
            nav::select(s, tx, Page::Tasks);
            if s.page == Page::Tasks {
                tx.focus("input", false);
            }
            Ok(())
        })
        .fill(t.card)
        .px(0.)
    };
    let mut head = t.card_header(&nav::TASKS, "Tasks");
    if s.tasks.is_empty() && !s.tasks_unavailable {
        head = head.child(add());
    } else if open > 0 || !s.tasks.is_empty() {
        head = head.child(
            t.action("tasks", "All tasks", |s, tx| {
                nav::select(s, tx, Page::Tasks);
                Ok(())
            })
            .fill(t.card)
            .px(0.),
        );
    }
    let mut list = t.day_card().key("today-tasks").gap(0.).child(head);
    if s.tasks_unavailable {
        list = list.child(t.small("Couldn’t read your tasks. Check the folder in Settings."));
    } else if open == 0 && s.navigation.completed.is_none() {
        list = list.child(t.small(if s.tasks.is_empty() {
            "You can also use checklists in notes."
        } else {
            "No open tasks on this list."
        }));
    }
    for i in ordered_tasks(s, &tasks.items).into_iter().take(5) {
        list = list.child(task_row(t, tasks, i));
    }
    list = with_undo(list, s, t);
    if !s.tasks_unavailable && !s.tasks.is_empty() {
        list = list
            .child(el().grow(1.))
            .child(t.card_footer().child(add()));
    }
    list
}

fn with_undo(mut list: El, s: &State, t: Theme) -> El {
    if let Some(id) = &s.navigation.completed
        && let Some((i, task)) = s
            .tasks
            .iter()
            .enumerate()
            .find(|(_, task)| task.done && &task.id == id)
    {
        let expected = task.clone();
        list = list.child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .child(
                    t.small(format!("Completed · {}", task.title))
                        .w(0.)
                        .grow(1.)
                        .wrap_anywhere(),
                )
                .child(t.button("undo-complete", "Undo", move |s| {
                    if s.tasks.get(i) != Some(&expected) {
                        return Err("Tasks changed. Open Tasks to review them.".into());
                    }
                    s.edit_task(Some(i))?;
                    s.navigation.completed = None;
                    Ok(())
                })),
        );
    }
    list
}
fn task_date(s: &State, task: &sakina_planner::Task) -> Option<chrono::NaiveDate> {
    if let Some(ms) = task.due {
        return Some(
            chrono::DateTime::from_timestamp_millis(ms)?
                .with_timezone(&s.zone)
                .date_naive(),
        );
    }
    sakina_planner::parse_deadline(&task.title).map(|(_, date)| date)
}

struct TaskList<'a> {
    items: Vec<sakina_planner::Task>,
    #[cfg(target_os = "macos")]
    originals: std::collections::HashMap<&'a str, &'a sakina_apple::vault::Item>,
    state: &'a State,
}

impl<'a> TaskList<'a> {
    fn new(s: &'a State, _completed: bool) -> Self {
        let mut items = s.tasks.clone();
        items.extend(sources::upcoming(s));
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        items.extend(s.apple.reminder_tasks());
        #[cfg(target_os = "macos")]
        if _completed {
            let open: std::collections::HashSet<_> = s
                .apple
                .selected_reminders()
                .map(|r| r.id.as_str())
                .collect();
            items.extend(
                apple::mac::reminder_items(s)
                    .filter(|v| v.completed && !open.contains(v.id.as_str()))
                    .map(|v| sakina_planner::Task {
                        id: v.id.clone(),
                        title: v.title.clone(),
                        done: true,
                        source: "Apple Reminders".into(),
                        due: v.start,
                        all_day: false,
                    }),
            );
        }
        Self {
            items,
            state: s,
            #[cfg(target_os = "macos")]
            originals: apple::mac::reminder_items(s)
                .map(|v| (v.id.as_str(), v))
                .collect(),
        }
    }
}

fn ordered_tasks(s: &State, tasks: &[sakina_planner::Task]) -> Vec<usize> {
    let mut rows: Vec<_> = (0..tasks.len()).filter(|&i| !tasks[i].done).collect();
    rows.sort_by_cached_key(|&i| {
        let task = &tasks[i];
        let date = task_date(s, task);
        (date.is_none(), date, task.due)
    });
    rows
}

fn task_row(t: Theme, list: &TaskList, i: usize) -> El {
    let s = list.state;
    let task = &list.items[i];
    let done = task.done;
    let displayed = task.clone();
    let title = if task.due.is_none()
        && let Some((label, _)) = sakina_planner::parse_deadline(&task.title)
    {
        label
    } else {
        task.title.clone()
    };
    let due = task_date(s, task).map(|date| {
        let today = chrono::DateTime::from_timestamp_millis(s.now)
            .unwrap_or_default()
            .with_timezone(&s.zone)
            .date_naive();
        let mut label = if date == today {
            "Due today".to_owned()
        } else if date < today {
            format!("Overdue · {}", date.format("%b %-d, %Y"))
        } else {
            format!("Due {}", date.format("%b %-d, %Y"))
        };
        if let Some(ms) = task.due.filter(|_| !task.all_day) {
            label.push_str(&format!(" · {}", s.time(ms)));
        }
        label
    });
    let (title, due) = if s.page == Page::Home && t.look == look::Look::Folio {
        let label = title.trim_start_matches(sakina_modules::experience::SCHOOL);
        let (course, name) = label.split_once(" · ").unwrap_or(("", label));
        let subtitle = match (course, due) {
            ("", d) => d,
            (course, Some(date)) => Some(format!("{course} · {date}")),
            (course, None) => Some(course.into()),
        };
        (name.to_owned(), subtitle)
    } else {
        (title, due)
    };
    let mut name = text(title.clone())
        .font(font(16., 460.).lh(leading(16., 23.)))
        .wrap_anywhere()
        .color(if done { t.quiet } else { t.ink })
        .w_full();
    if done {
        name = name.text_decorations(vec![rune::TextDecoration::strikethrough(0..title.len())]);
    }
    let action = if done {
        "Mark incomplete"
    } else {
        "Mark complete"
    };
    let line = row().w_full().center_y().gap(4.);
    let check = row()
        .w(controls::HEIGHT)
        .h(controls::HEIGHT)
        .center()
        .child(markdown::checkmark(t, done));
    let mut info = col().w(0.).min_w(0.).grow(1.).gap(3.).py(6.).child(name);
    if let Some(date) = &due
        && !done
    {
        info = info.child(t.small(date));
    }
    let deadline = due.map(|d| format!(" · {d}")).unwrap_or_default();
    if i >= s.tasks.len() {
        if task.source != "Apple Reminders" {
            return info
                .w_full()
                .grow(0.)
                .child(t.small(format!("{} · Imported deadline", task.source)))
                .py(7.);
        }
        #[cfg(target_os = "macos")]
        if let Some(&item) = list
            .originals
            .get(task.id.as_str())
            .filter(|v| v.writable && v.title == task.title && v.completed == done)
        {
            let item = item.clone();
            info = info.child(t.small(format!("Reminders · {}", item.detail)));
            let toggle = controls::pressable(
                check.key(format!("reminder-{i}")),
                format!("{action} in Reminders · {title}{deadline}"),
            )
            .radius(7.)
            .hover(t.tint)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.notice = apple::mac::toggle_reminder(s, &item)
                    .err()
                    .unwrap_or_default();
                tx.wake_after(std::time::Duration::from_millis(100));
            });
            return line.child(toggle).child(info);
        }
        return info
            .w_full()
            .grow(0.)
            .child(t.small("Edit in Apple Reminders"))
            .py(7.);
    }
    let toggle = controls::pressable(
        check.key(format!("toggle-{i}")),
        format!("{action} · {title}{deadline}"),
    )
    .radius(7.)
    .hover(t.tint)
    .press(t.line)
    .on_press(move |s: &mut State, _: &mut Tx| {
        s.notice = if s.tasks.get(i) != Some(&displayed) {
            "Tasks changed. Review the list again.".into()
        } else {
            let result = s.edit_task(Some(i));
            if result.is_ok() && matches!(s.page, Page::Today | Page::Home) {
                s.navigation.completed = Some(displayed.id.clone());
            }
            result.err().unwrap_or_default()
        };
    });
    line.child(toggle).child(info)
}
fn capture_task(s: &mut State) -> Outcome {
    destinations::save(s, sakina_model::Kind::Task)
}
fn task_copy(s: &State) -> Option<&str> {
    s.notes
        .iter()
        .find(|n| {
            n.path != sakina_storage::TASKS
                && n.path.starts_with("Sakina Tasks")
                && !n.path.contains('/')
                && n.body.contains("<!-- sakina-task:")
                && Some(n.body.as_bytes()) != s.task_bytes.as_deref()
        })
        .map(|n| n.path.as_str())
}
fn tasks(s: &State, t: Theme) -> El {
    let mut tasks = TaskList::new(s, true);
    if let Some(key) = &s.navigation.record {
        let mut detail = t
            .card()
            .max_w(620.)
            .key("task-detail")
            .child(row().child(t.action("back-to-graph", "‹ Back", |s, tx| {
                nav::revisit(s, tx, false);
                Ok(())
            })))
            .child(t.heading("Task"));
        let mut found = s
            .tasks
            .iter()
            .position(|v| key.strip_prefix("task:") == Some(&v.id));
        if found.is_none()
            && let Some(task) =
                sources::deadlines(s).find(|v| format!("feed:{}:{}", v.source, v.id) == *key)
        {
            found = Some(tasks.items.len());
            tasks.items.push(task);
        }
        if let Some(i) = found {
            let task = &tasks.items[i];
            detail = detail.child(task_row(t, &tasks, i));
            if i < s.tasks.len() {
                detail = detail.child(t.small(if task.done { "Completed" } else { "To do" }));
            } else if task.source == "Canvas"
                && let Some(a) = s
                    .data
                    .sources
                    .assignments
                    .iter()
                    .find(|a| format!("{}/{}", a.course_id, a.id) == task.id)
            {
                detail = detail.child(sources::link(
                    t,
                    "task-assignment".into(),
                    "Open in Canvas",
                    &a.url,
                ));
            }
        } else {
            detail = detail.child(t.small("This task is no longer available."));
        }
        return detail.child(
            t.card_footer()
                .child(t.button("task-list", "View all tasks", |s| {
                    s.navigation.record = None;
                    Ok(())
                })),
        );
    }
    let mut page = col()
        .w_full()
        .max_w(860.)
        .gap(18.)
        .child(t.look.display("Tasks", 30., t.ink));
    let mut c = t.card().child(controls::field_action(
        t.input(s, "What needs doing?")
            .on_submit(|s: &mut State, _| {
                s.notice = capture_task(s).err().unwrap_or_default();
            }),
        t.button("capture", "Add task", capture_task),
    ));
    if !s.demo
        && let Some(label) = destinations::hint(s, sakina_model::Kind::Task)
    {
        c = c.child(t.small(label));
    }
    if !s.tasks_unavailable && (s.tasks.is_empty() || !s.input.text.is_empty()) {
        c = c.child(t.small(format!("For a deadline, end with “due {}”.", s.day())));
    }
    if s.tasks_unavailable {
        c = c.child(
            t.body("The task file is unreadable. Check the folder, then reload local data."),
        );
    }
    if s.enabled(Page::Notes)
        && let Some(path) = task_copy(s)
    {
        let path = path.to_owned();
        c=c.child(t.small(format!("A second task file differs from Sakina Tasks.md. Review {path} before combining changes.")).wrap_anywhere())
          .child(row().child(t.button("review-task-copy","Review other file",move|s| {
              let i=s.notes.iter().position(|n| n.path==path).ok_or("That file changed. Check Tasks again.")?;
              notes::jump(s,i)
          })));
    }
    page = page.child(c);
    for (done, label) in [(false, "To do"), (true, "Completed")] {
        let count = tasks.items.iter().filter(|task| task.done == done).count();
        if count == 0 {
            continue;
        }
        let mut list = t.day_card().key(label).gap(0.).child(
            t.card_header(&nav::TASKS, label).child(labelled(
                count.to_string(),
                14.,
                500.,
                t.quiet,
            )),
        );
        let indices: Vec<usize> = if done {
            (0..tasks.items.len())
                .filter(|&i| tasks.items[i].done)
                .collect()
        } else {
            ordered_tasks(s, &tasks.items)
        };
        let limit = s.navigation.task_limit.max(60);
        for i in indices.into_iter().take(limit) {
            list = list.child(task_row(t, &tasks, i));
        }
        if count > limit {
            list = list.child(
                t.button(format!("more-tasks-{done}"), "Show more", move |s| {
                    s.navigation.task_limit = limit + 60;
                    Ok(())
                }),
            );
        }
        page = page.child(list);
    }
    if s.enabled(Page::Notes)
        && let Some(agenda) = notes::agenda::view(s, t)
    {
        page = page.child(agenda);
    }
    if !s.demo {
        page = page.child(
            t.card()
                .gap(6.)
                .child(t.small("Task file · Sakina Tasks.md"))
                .child(t.files(FileKind::Tasks, "tasks")),
        );
    }
    page
}
#[cfg(not(target_os = "android"))]
fn choose_notebook(t: Theme, key: &'static str, label: &'static str, inbox: bool) -> El {
    t.action(key, label, move |s, tx| {
        let ticket = uuid::Uuid::new_v4();
        let page = s.page;
        s.onboarding.selection = Some(ticket);
        tx.open_folder(
            FileDialogOptions::default(),
            move |s: &mut State, result, _| {
                if s.page != page
                    || s.onboarding.selection != Some(ticket)
                    || s.demo
                    || s.blocked
                    || s.scripted
                {
                    return;
                }
                s.onboarding.selection = None;
                match result {
                    Ok(Some(path)) => {
                        if let Err(e) = s.switch_notebook(Some(path), inbox) {
                            s.notice = e;
                        }
                    }
                    Err(e) => s.notice = message(e),
                    _ => {}
                }
            },
        );
        Ok(())
    })
}

fn notes_folder(s: &State, t: Theme) -> El {
    #[cfg(target_os = "android")]
    let folder = android::folder_settings(s, t);
    #[cfg(not(target_os = "android"))]
    let folder = {
        let mut folder = t
            .card()
            .child(t.heading("Notes folder"))
            .child(t.small(match &s.data.vault {
                Some(path) => path.display().to_string().replace("/", "/\u{200b}"),
                None => "App folder · Notes".into(),
            }))
            .child(t.small(
                "Search and edit Markdown in place. New notes and Sakina Tasks.md use this folder.",
            ))
            .child(choose_notebook(
                t,
                "choose-folder",
                "Choose Markdown folder",
                false,
            ));
        if s.data.vault_inbox.is_some() && !s.vault_plugin_enabled() {
            folder = folder.child(t.small("Vault paused. Turn on Notes and your Markdown plugin in Settings → Plugins to resume, or choose another folder."));
        }
        if s.data.vault.is_some() {
            folder = folder.child(t.button("default-folder", "Use app folder", |s| {
                s.switch_folder(None)
            }));
        }
        folder
    };
    folder
}

fn import_review(s: &State, t: Theme) -> El {
    let p = s.preview.as_ref().unwrap();
    let mut card = t
        .card()
        .child(t.heading("Review import"))
        .child(t.body(p.summary()));
    if let Preview::Finance(sakina_finance::Import::Transactions(rows), review) = p {
        use crate::transfer::Payment;
        if !s.data.finance.transactions.is_empty() {
            card=card.child(t.small(format!("This replaces all {} existing transactions, including manual expenses. Export your current ledger first if you need a copy.",s.data.finance.transactions.len())));
        }
        for (i, item) in review.iter().enumerate() {
            card = card
                .child(t.heading(format!(
                    "{} · {} reserved",
                    item.bill.name, item.bill.amount
                )))
                .child(
                    t.small("Which charge paid this bill? Matching removes only the reservation."),
                );
            let option = |key: String, label: String, value: Payment| {
                let selected = item.payment == value;
                t.button(
                    key,
                    if selected {
                        format!("✓ {label}")
                    } else {
                        label
                    },
                    move |s| {
                        let Some(Preview::Finance(_, items)) = &mut s.preview else {
                            return Err("Reopen the statement.".into());
                        };
                        if let Some(item) = items.get_mut(i) {
                            item.payment = value;
                        }
                        s.notice.clear();
                        Ok(())
                    },
                )
                .fill(if selected { t.tint } else { t.bg })
            };
            for &j in &item.candidates {
                let row = &rows[j];
                card = card.child(option(
                    format!("match-{i}-{j}"),
                    format!("{} · {} · {}", row.date, row.description, row.account),
                    Payment::Paid(j),
                ));
            }
            card = card.child(option(
                format!("still-due-{i}"),
                "Still due · keep reserved".into(),
                Payment::StillDue,
            ));
        }
    }
    card.child(
        row()
            .gap(8.)
            .child(t.button("confirm", "Save import", State::commit_import))
            .child(t.button("cancel", "Cancel", |s| {
                s.preview = None;
                Ok(())
            })),
    )
}

#[derive(Default)]
pub(crate) struct Panel {
    pub(super) from: Option<Page>,
    detail: bool,
    notices: bool,
    notice: String,
    brief_time: TextEdit,
    feed: TextEdit,
    school: TextEdit,
    #[cfg(target_os = "macos")]
    notes_error: String,
}

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub(crate) enum Settings {
    #[default]
    General,
    Notebook,
    Day,
    #[cfg(target_os = "macos")]
    Apple,
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    Google,
    Sources,
    Connections,
    Pages,
    Privacy,
    Data,
}

fn settings(s: &State, t: Theme) -> El {
    use Settings::*;
    // Keep the Sources page boundary for import reviews and pending requests.
    let active = if s.page == Page::Sources {
        Sources
    } else {
        s.settings
    };
    let mut head = row()
        .w_full()
        .center_y()
        .justify_between()
        .child(t.look.display("Settings", 31., t.ink).w(0.).grow(1.));
    if !s.demo && active != General && active != Sources {
        head = head.child(
            t.button("example", nav::EXAMPLE, onboarding::take_tour)
                .fill(t.bg),
        );
    }
    let mut tabs = row().gap(4.).w_full().flex_wrap();
    for (section, label) in sections(s) {
        tabs = tabs.child(
            t.action(format!("settings-{label}"), label, move |s, tx| {
                tx.blur();
                s.onboarding.selection = None;
                if section == Sources {
                    nav::select(s, tx, Page::Sources);
                } else {
                    if s.page == Page::Sources {
                        nav::select(s, tx, Page::Settings);
                    }
                    s.backup.clear_file();
                    s.settings = section;
                }
                tx.scroll_to_instant(scroll_key(s), 0., 0.);
                Ok(())
            })
            .fill(if active == section { t.tint } else { t.bg })
            .px(10.),
        );
    }
    let c = col()
        .instant_changes()
        .max_w(760.)
        .w_full()
        .gap(18.)
        .child(head)
        .child(tabs)
        .child(el().h(1.).w_full().fill(t.line));
    settings_body(s, t, c, active)
}
fn sections(s: &State) -> impl Iterator<Item = (Settings, &'static str)> + '_ {
    use Settings::*;
    [
        (General, "General"),
        (Notebook, "Notes"),
        (Day, "Today"),
        #[cfg(target_os = "macos")]
        (Apple, "Apple"),
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        (Google, "Google"),
        (Sources, "Sources"),
        (Connections, "Connections"),
        (Pages, "Plugins"),
        (Privacy, "Privacy"),
        (Data, "Data"),
    ]
    .into_iter()
    .filter(move |&(section, _)| {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if section == Google {
            return google::available(s);
        }
        !((s.demo && !matches!(section, General | Day | Sources))
            || (section == Sources && !s.enabled(Page::Sources)))
    })
}

fn close_settings(s: &mut State, tx: &mut Tx) {
    let Some(page) = s.panel.from else { return };
    tx.blur();
    tx.instant();
    s.module_draft = None;
    s.plugin_browser = Default::default();
    s.source_draft = None;
    s.preview = None;
    s.backup.leave_settings();
    s.onboarding.choosing = false;
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    s.phone.cancel_review();
    #[cfg(any(target_os = "ios", target_os = "android"))]
    s.paired.dismiss_review();
    s.notice = std::mem::take(&mut s.panel.notice);
    s.panel = Panel::default();
    if s.enabled(page) {
        s.page = page;
    } else {
        s.navigate(Page::Today);
    }
}

fn settings_panel(s: &State, t: Theme, compact: bool) -> El {
    use Settings::*;
    let active = s.settings;
    let list = compact && !s.panel.detail;
    let title = if list {
        "Settings"
    } else {
        sections(s)
            .find(|(section, _)| *section == active)
            .map_or("Settings", |(_, name)| name)
    };
    let mut panel = col()
        .key("settings-panel")
        .label("Settings")
        .modal_tx(false, close_settings)
        .w_full()
        .h_full()
        .max_w(1030.)
        .max_h(if compact { f32::MAX } else { 820. })
        .fill(t.bg)
        .radius(if compact { 0. } else { 18. })
        .border(1., t.line);
    let mut menu = col()
        .key("settings-list")
        .gap(4.)
        .px(12.)
        .py(16.)
        .scroll(ScrollSpec::default());
    if !compact {
        menu = menu
            .w(202.)
            .h_full()
            .fill(t.card)
            .border_sides([0., 1., 0., 0.], t.line)
            .child(t.look.display("Settings", 23., t.ink).px(12.).py(10.));
    } else {
        menu = menu.w_full().min_h(0.).grow(1.);
    }
    for (section, label) in sections(s) {
        let selected = section == active && !compact;
        let mut item = t
            .button_row(format!("settings-{label}"), label)
            .min_h(if compact { 54. } else { 44. })
            .w_full()
            .center_y()
            .px(12.)
            .gap(10.)
            .child(nav::settings_icon(section, t, selected))
            .radius(9.)
            .fill(if selected { t.tint } else { t.card })
            .hover(t.accent.alpha(0.11))
            .press(t.tint)
            .child(
                labelled(
                    label,
                    if compact { 16. } else { 15. },
                    if selected { 640. } else { 480. },
                    if selected { t.accent } else { t.ink },
                )
                .grow(1.),
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                tx.instant();
                tx.blur();
                if s.preview.is_some() {
                    s.notice = "Finish or cancel the import review first.".into();
                    return;
                }
                s.source_draft = None;
                s.module_draft = None;
                s.plugin_browser = Default::default();
                s.panel.feed = TextEdit::default();
                s.panel.school = TextEdit::default();
                s.backup.clear_file();
                s.settings = section;
                s.panel.detail = true;
                s.page = if section == Sources {
                    Page::Sources
                } else {
                    Page::Settings
                };
                s.notice.clear();
            });
        if compact {
            item = item.child(rune::icon(&nav::NEXT, 16.).color(t.quiet));
        }
        menu = menu.child(item);
    }
    let mut head = row()
        .w_full()
        .center_y()
        .gap(8.)
        .px(if list {
            18.
        } else if compact {
            8.
        } else {
            24.
        })
        .py(6.);
    if compact && !list {
        head = head.child(
            t.icon_button("settings-back", "Back to settings", &nav::PREV, t.quiet)
                .size(controls::HEIGHT, controls::HEIGHT)
                .on_press(|s: &mut State, tx: &mut Tx| {
                    tx.blur();
                    tx.instant();
                    s.backup.clear_file();
                    s.panel.detail = false;
                }),
        );
    }
    head = head
        .child(
            t.look
                .display(
                    title,
                    if list {
                        24.
                    } else if compact {
                        20.
                    } else {
                        26.
                    },
                    t.ink,
                )
                .min_w(0.)
                .grow(1.),
        )
        .child(nav::close_panel(t));
    if list {
        return panel
            .child(head)
            .child(menu.scroll_bar_styled(t.scrollbar()));
    }
    let mut c = col()
        .key(format!("preferences-{active:?}"))
        .w_full()
        .min_h(0.)
        .grow(1.)
        .gap(16.)
        .px(if compact { 16. } else { 26. })
        .pt(10.)
        .pb(32.)
        .scroll(ScrollSpec::default());
    if !s.notice.is_empty() {
        c = c.child(t.body(&s.notice));
    }
    c = if s.preview.is_some() {
        c.child(import_review(s, t))
    } else {
        settings_body(s, t, c, active)
    };
    let detail = col()
        .min_w(0.)
        .grow(1.)
        .h_full()
        .child(head)
        .child(c.scroll_bar_styled(t.scrollbar()));
    if compact {
        panel.child(detail)
    } else {
        panel = panel.child(
            row()
                .w_full()
                .h_full()
                .child(menu.scroll_bar_styled(t.scrollbar()))
                .child(detail),
        );
        panel
    }
}

fn settings_body(s: &State, t: Theme, mut c: El, active: Settings) -> El {
    use Settings::*;
    let editing = has_draft(s) && !notes::blank(s);
    if active == Notebook {
        c = c
            .child(preference(
                t,
                "strict-breaks".into(),
                "Strict line breaks",
                s.data.strict_breaks,
                |s| {
                    s.update(|d, _| {
                        d.strict_breaks = !d.strict_breaks;
                        Ok(())
                    })
                },
            ))
            .child(t.small("Join lines within paragraphs unless they end in two spaces."))
            .child(notes::reader::settings(s, t));
        #[cfg(not(target_os = "android"))]
        if !s.demo && !s.scripted {
            c = plugins::notebook_settings(c, s, t);
        }
    }
    if editing && !matches!(active, General | Day) && !(s.demo && active == Sources) {
        return c.child(t.body("Save your draft to change these settings."));
    }
    match active {
        Sources => c = c.child(sources::sources(s, t)),
        General => {
            let mut actions = row().flex_wrap().gap(8.).child(t.button(
                "appearance",
                if t.light {
                    "Use dark theme"
                } else {
                    "Use light theme"
                },
                move |s| {
                    s.update(|d, _| {
                        d.match_device = false;
                        d.light = t.look.light(!t.light);
                        Ok(())
                    })
                },
            ));
            if !s.data.match_device {
                actions = actions.child(t.button("match-device", "Match device theme", |s| {
                    s.update(|d, _| {
                        d.match_device = true;
                        Ok(())
                    })
                }));
            }
            if !s.demo && !s.onboarding.damaged() {
                actions = actions.child(t.button(
                    "looks",
                    if s.onboarding.choosing {
                        "Done"
                    } else {
                        "Change mode"
                    },
                    |s| {
                        s.onboarding.choosing = !s.onboarding.choosing;
                        Ok(())
                    },
                ));
            }

            let mut look = t.card().child(t.heading("Mode")).child(
                row()
                    .w_full()
                    .center_y()
                    .gap(14.)
                    .flex_wrap()
                    .child(
                        col()
                            .w(0.)
                            .min_w(136.)
                            .grow(1.)
                            .gap(4.)
                            .child(t.look.display(t.look.label(), 27., t.ink))
                            .child(t.small(t.look.purpose())),
                    )
                    .child(actions),
            );
            if s.onboarding.choosing {
                look = look
                    .child(look::looks(t, false))
                    .child(notes::experience::tools(s, t));
            }
            c = c.child(look);
            #[cfg(target_os = "macos")]
            {
                let mut browser=t.card().child(t.heading("Browser")).child(t.small("Open this workspace, including connected Apple Notes, in a trusted browser on this Mac. You can quit Sakina after the tab opens."));
                let mut buttons = row().flex_wrap().gap(8.);
                if s.browser.is_some() {
                    browser = browser.child(t.body("Browser access is on."));
                    buttons = buttons.child(t.button(
                        "browser-stop",
                        "Stop browser access",
                        crate::browser::stop,
                    ));
                } else {
                    buttons = buttons.child(t.action(
                        "browser-open",
                        "Open in browser",
                        crate::browser::open,
                    ));
                }
                c = c.child(browser.child(buttons));
            }
            if s.demo {
                let story = sample::story(t.look);
                c=c.child(t.heading(story.owner)).child(t.body(story.role))
                    .child(t.small("Tour changes are temporary. Exit the tour to choose a notes folder or connect your own accounts."));
            } else if !editing {
                c = c.child(onboarding::revisit(s, t));
            }
            if !s.demo
                && let Some(choices) = destinations::settings(s, t)
            {
                c = c.child(choices);
            }
            c = c.child(t.small(format!("Time zone  ·  {}", s.zone)));
        }
        Notebook => {
            #[cfg(any(target_os = "macos", test))]
            {
                c = c.child(quick::settings(s, t));
            }
            c=c.child(notes_folder(s,t))
              .child(t.small("Markdown changes refresh automatically. Drafts, bookmarks and earlier versions stay in local app storage."))
              .child(row().child(t.button("refresh","Reload local data",reload)));
        }
        Day => {
            c = c.child(today_settings(s, t));
        }
        Pages => {
            c = c
                .child(modules::settings(s, t))
                .child(plugins::settings(s, t));
        }
        #[cfg(target_os = "macos")]
        Apple => c = c.child(apple::setup(s, t)),
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        Google => c = c.child(google::settings(s, t)),
        Connections => {
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            {
                c = c.child(apple::settings(s, t));
            }
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            {
                if google::available(s) {
                    c = c.child(row().child(t.action(
                        "google-connections",
                        "Open Google settings ›",
                        google::open_settings,
                    )));
                }
            }
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            {
                c = c.child(timer::settings(s, t));
            }
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            {
                c = c.child(phone::settings(s, t)).child(coach::settings(s, t));
            }
            #[cfg(unix)]
            {
                c = c.child(knowledge::contact_entry(s, t));
            }
            #[cfg(any(target_os = "ios", target_os = "android"))]
            {
                c = c.child(paired::settings(s, t));
            }
            #[cfg(target_os = "android")]
            {
                c = c.child(android::settings(s, t));
            }
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if s.enabled(Page::Ask) || s.data.chatgpt.is_some() {
                c = c.child(chatgpt::settings(s, t));
            }
        }
        Privacy => c = c.child(privacy::view(s, t)),
        Data => {
            c = c
                .child(backup::settings(s, t))
                .child(pilot::settings(s, t))
                .child(
                    t.button("markdown-notices", "Math and diagram licenses", |s| {
                        s.panel.notices = !s.panel.notices;
                        Ok(())
                    }),
                );
            if s.panel.notices {
                c = c.child(
                    t.small(include_str!("../assets/markdown-notices.txt"))
                        .wrap_anywhere()
                        .selectable(true),
                );
            }
        }
    }
    c
}

fn preference(
    t: Theme,
    key: String,
    label: &str,
    on: bool,
    action: impl Fn(&mut State) -> Outcome + 'static,
) -> El {
    t.button_row(key, &format!("{label} · {}", if on { "On" } else { "Off" }))
        .center_y()
        .w_full()
        .min_h(46.)
        .px(5.)
        .gap(12.)
        .radius(7.)
        .hover(t.tint)
        .child(
            labelled(label, 16., 500., t.ink)
                .w(0.)
                .grow(1.)
                .wrap_anywhere(),
        )
        .child(labelled(if on { "On" } else { "Off" }, 13., 500., t.quiet))
        .child(
            row()
                .w(42.)
                .h(25.)
                .center_y()
                .pl(if on { 20. } else { 3. })
                .radius(13.)
                .fill(if on { t.accent } else { t.line })
                .child(
                    el().size(19., 19.)
                        .radius(10.)
                        .fill(if on { t.bg } else { t.quiet }),
                ),
        )
        .on_press(move |s: &mut State| {
            s.notice = action(s).err().unwrap_or_default();
        })
}

fn today_settings(s: &State, t: Theme) -> El {
    let r = &s.data.rhythm;
    let mut c = t.card();
    for (key, label, on) in [
        ("calendar", "Calendar", r.calendar),
        ("tasks", "Tasks", r.tasks),
        ("suggest", "Suggestions", r.suggest),
        ("prep", "Meeting preparation", r.prep),
    ] {
        c = c.child(preference(t, format!("today-{key}"), label, on, move |s| {
            s.update(|d, _| {
                let setting = match key {
                    "calendar" => &mut d.rhythm.calendar,
                    "tasks" => &mut d.rhythm.tasks,
                    "suggest" => &mut d.rhythm.suggest,
                    _ => &mut d.rhythm.prep,
                };
                *setting = !*setting;
                Ok(())
            })
        }));
    }
    c.child(
        row()
            .w_full()
            .flex_wrap()
            .gap(12.)
            .center_y()
            .px(5.)
            .pt(12.)
            .border_sides([1., 0., 0., 0.], t.line)
            .child(
                col()
                    .min_w(150.)
                    .grow(1.)
                    .gap(4.)
                    .child(labelled("Morning brief", 16., 500., t.ink))
                    .child(t.small(format!(
                        "{:02}:{:02} local time",
                        r.brief_minute / 60,
                        r.brief_minute % 60
                    ))),
            )
            .child(
                controls::field_action(
                    t.field(
                        &s.panel.brief_time,
                        "brief-time-input",
                        "Morning brief time",
                    )
                    .placeholder("HH:MM", t.quiet)
                    .on_edit(|s: &mut State| &mut s.panel.brief_time)
                    .on_submit(|s: &mut State, tx| {
                        s.notice = set_brief_time(s).err().unwrap_or_default();
                        if s.notice.is_empty() {
                            tx.blur();
                        }
                    }),
                    t.button("brief-time", "Set time", set_brief_time),
                )
                .w(190.),
            ),
    )
}

fn set_brief_time(s: &mut State) -> Outcome {
    use chrono::Timelike;
    let time = chrono::NaiveTime::parse_from_str(s.panel.brief_time.text.trim(), "%H:%M")
        .map_err(|_| "Enter a 24-hour time such as 07:30.")?;
    s.update(|d, _| {
        d.rhythm.brief_minute = (time.hour() * 60 + time.minute()) as i32;
        d.prepared_at = None;
        Ok(())
    })?;
    s.panel.brief_time = TextEdit::default();
    Ok(())
}
