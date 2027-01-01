//! Compact navigation keeps the current page and draft intact while More is open.
use super::*;
use rune::{Icon, icon, rule};

const HAS_GRAPH: bool = cfg!(unix);
pub(super) const EXAMPLE: &str = if HAS_GRAPH {
    "Take a tour"
} else {
    "Try sample day"
};
pub(super) const EXIT: &str = if HAS_GRAPH {
    "Exit tour"
} else {
    "Exit sample"
};
type Item = (Page, &'static str);

use controls::symbol;

symbol!(
    TODAY,
    r#"<circle cx="12" cy="12" r="4.5"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5"/>"#
);
symbol!(
    SIDEBAR,
    r#"<rect x="2.5" y="4" width="19" height="16" rx="3"/><path d="M9 4v16M5.5 8h.2m-.2 4h.2"/>"#
);
symbol!(
    FILES,
    r#"<path d="M2 7V6a2 2 0 0 1 2-2h5l2.5 2.5H20a2 2 0 0 1 2 2V18a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7ZM2 10h20"/>"#
);
symbol!(
    SEARCH,
    r#"<circle cx="10" cy="10" r="7"/><path d="M15 15l6 6"/>"#
);
symbol!(
    CHAT,
    r#"<path d="M5.2 17.1C3.6 15.6 2.5 13.8 2.5 11.5a9.5 8.5 0 1 1 7 8.2L4 21zM8 10h8m-8 4h5"/>"#
);
#[cfg(unix)]
symbol!(
    GRAPH,
    r#"<circle cx="6" cy="6" r="2.5"/><circle cx="19" cy="6" r="2"/><circle cx="13" cy="13" r="3"/><circle cx="5" cy="19" r="2"/><path d="M8 8l3 3m4-0.5 2.5-3m-7 7.5-4 3"/>"#
);
symbol!(
    DAYBOOK,
    r#"<rect x="4" y="3" width="16" height="18" rx="3"/><path d="M8 3v18m4-14h4m-4 4h3"/>"#
);
symbol!(
    TASKS,
    r#"<circle cx="12" cy="12" r="9"/><path d="M8 12l3 3 5-6"/>"#
);
symbol!(
    NOTES,
    r#"<path d="M19 13v5a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V8a3 3 0 0 1 3-3h5m-2 7 9-9a2.1 2.1 0 0 1 3 3l-9 9-4 1z"/>"#
);
symbol!(
    FINANCE,
    r#"<rect x="2" y="5" width="20" height="14" rx="3"/><path d="M2 10h20M6 15h4"/>"#
);
symbol!(
    PRIVACY,
    r#"<path d="M12 2 4 5v6c0 5 3 8 8 11 5-3 8-6 8-11V5zM8.5 12l2.5 2.5 5-5"/>"#
);
symbol!(
    SETTINGS,
    r#"<circle cx="8" cy="7" r="2.5"/><circle cx="16" cy="17" r="2.5"/><path d="M3 7h2.5M11 7h10M3 17h10m5.5 0H21"/>"#
);
symbol!(
    MORE,
    r#"<path d="M5 12h.01M12 12h.01M19 12h.01" stroke-width="3.5"/>"#
);
symbol!(DOWN, r#"<path d="m5 9 7 7 7-7"/>"#);
symbol!(PREV, r#"<path d="M15 5l-7 7 7 7"/>"#);
symbol!(NEXT, r#"<path d="M9 5l7 7-7 7"/>"#);

symbol!(CLOSE, r#"<path d="M6 6l12 12M18 6L6 18"/>"#);
symbol!(
    PLUG,
    r#"<path d="M9 2v5m6-5v5M6 7h12v3a6 6 0 0 1-12 0zM12 16v6"/>"#
);
symbol!(
    DATA,
    r#"<ellipse cx="12" cy="5" rx="8" ry="3"/><path d="M4 5v14c0 4 16 4 16 0V5M4 12c0 4 16 4 16 0"/>"#
);
#[cfg(target_os = "macos")]
symbol!(
    MAC,
    r#"<rect x="2" y="4" width="20" height="14" rx="2"/><path d="M12 18v3m-4 0h8"/>"#
);
symbol!(
    CALENDAR,
    r#"<rect x="3" y="5" width="18" height="16" rx="3"/><path d="M7 3v4m10-4v4M3 10h18m-13 5h3"/>"#
);

pub(super) fn settings_icon(section: Settings, t: Theme, selected: bool) -> El {
    let glyph = match section {
        Settings::General => &SETTINGS,
        Settings::Notebook => &NOTES,
        Settings::Day => &TODAY,
        #[cfg(target_os = "macos")]
        Settings::Apple => &MAC,
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        Settings::Google => &PLUG,
        Settings::Sources => &FILES,
        Settings::Connections => &PLUG,
        Settings::Pages => &SIDEBAR,
        Settings::Privacy => &PRIVACY,
        Settings::Data => &DATA,
    };
    icon(glyph, 18.).color(if selected { t.accent } else { t.quiet })
}
pub(super) fn close_panel(t: Theme) -> El {
    t.button_row("settings-close", "Close settings")
        .center()
        .gap(6.)
        .px(12.)
        .min_h(controls::HEIGHT)
        .radius(10.)
        .fill(t.tint)
        .hover(t.line)
        .child(icon(&CLOSE, 16.).color(t.accent))
        .child(labelled("Done", 15., 600., t.accent))
        .on_press(close_settings)
}

controls::symbol!(HOME, r#"<path d="m3 10 9-7 9 7v11h-7v-7h-4v7H3z"/>"#);
pub(super) fn glyph(page: Page) -> &'static Icon {
    match page {
        Page::Home => &HOME,
        Page::Today => &TODAY,
        Page::Search => &SEARCH,
        Page::Ask => &CHAT,
        #[cfg(unix)]
        Page::Knowledge => &GRAPH,
        Page::Daybook => &DAYBOOK,
        Page::Tasks => &TASKS,
        Page::Notes => &NOTES,
        Page::Finance => &FINANCE,
        Page::Sources | Page::Settings => &SETTINGS,
        Page::Welcome => unreachable!(),
    }
}

fn link(t: Theme, key: &str, name: &'static str, action: fn(&mut State) -> Outcome) -> El {
    t.button_row(key, name)
        .min_h(if cfg!(target_os = "macos") {
            38.
        } else {
            controls::HEIGHT
        })
        .min_w(44.)
        .center()
        .press_scale(0.96)
        .child(capped(|| labelled(name, 14., 600., t.accent)))
        .large_content(name, None)
        .on_press(move |s: &mut State, tx: &mut Tx| {
            tx.blur();
            tx.instant();
            if let Err(error) = action(s) {
                s.notice = error;
            }
        })
}

pub(super) fn exit_sample(s: &mut State) -> Outcome {
    if !s.demo {
        return Ok(());
    }
    if s.scripted {
        // A scripted walkthrough can loop, but can never open personal storage.
        s.example();
        s.page = Page::Welcome;
        return Ok(());
    }
    reload(s)
}

const SIDEBAR_WIDTH: f32 = 216.;

// Large text needs the phone layout on a wider screen.
pub(super) fn narrow(width: f32) -> bool {
    width / text_scale() < 760.
}

pub(super) fn content_width(s: &State, width: f32) -> f32 {
    if narrow(width) {
        width - 32.
    } else if s.sidebar_hidden {
        width - 64.
    } else {
        width - 64. - SIDEBAR_WIDTH
    }
}

#[derive(Clone, Copy)]
pub(super) enum Destination {
    Page(Page),
    Mode(Look),
}

impl Destination {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Page(p) => page_name(p),
            Self::Mode(look) => look.label(),
        }
    }
}

pub(super) fn switch_mode(s: &mut State, tx: &mut Tx, look: Look) {
    s.more_open = false;
    if look == s.onboarding.look() {
        select(s, tx, Page::Home);
        return;
    }
    if s.preview.is_some() {
        s.notice = "Finish or cancel the import first.".into();
        return;
    } else if has_draft(s) {
        if s.page == Page::Notes && s.notebook.editing() {
            s.notebook.leaving_for = Some(Destination::Mode(look));
            tx.blur();
            s.notice = notes::request_close(s).err().unwrap_or_default();
        } else {
            s.notice = "Save or cancel your edit before switching modes.".into();
            return;
        }
    } else {
        tx.blur();
        s.tick();
        if let Err(error) = s.open_mode(look) {
            s.notice = error;
            return;
        }
    }
    tx.instant();
    tx.scroll_to_instant(scroll_key(s), 0., 0.);
}

fn side_link(t: Theme, page: Page, label: &'static str, selected: bool, nested: bool) -> El {
    let color = if selected { t.accent } else { t.quiet };
    let mut link = t
        .button_row(
            format!("nav-{}", page.key()),
            &if selected {
                format!("{label}, selected")
            } else {
                label.into()
            },
        )
        .w_full()
        .min_h(if cfg!(target_os = "macos") { 36. } else { 44. })
        .gap(10.)
        .px(12.)
        .center_y()
        .radius(10.)
        .fill(if selected { t.tint } else { t.bg })
        .hover(t.card);
    if nested {
        link = link.pl(42.);
    } else {
        link = link.child(icon(glyph(page), 19.).color(color));
    }
    link.child(
        labelled(
            label,
            if nested { 14. } else { 15. },
            if selected { 650. } else { 500. },
            color,
        )
        .w(0.)
        .grow(1.)
        .wrap(),
    )
    .on_press(move |s: &mut State, tx: &mut Tx| {
        if page == Page::Daybook && t.look == Look::Rhythm {
            select(s, tx, Page::Home);
        } else {
            select(s, tx, page);
        }
    })
}

pub(super) fn sidebar(s: &State, t: Theme, pages: &[Item]) -> El {
    let mut links = col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .gap(3.)
        .scroll(ScrollSpec::default());
    for look in Look::ALL {
        let active = look == t.look;
        let label = look.label();
        let ink = if active { t.accent } else { t.ink };
        let mut mode = t
            .button_row(
                format!("mode-{}", look.theme_name()),
                &if active {
                    format!("{label} mode, selected")
                } else {
                    format!("Switch to {label}")
                },
            )
            .w_full()
            .center_y()
            .min_h(if cfg!(target_os = "macos") { 40. } else { 44. })
            .px(12.)
            .gap(10.)
            .radius(10.)
            .hover(t.card)
            .press(t.tint)
            .child(icon(look.glyph(), 20.).color(look.palette(t.light).accent))
            .child(
                labelled(label, 16., if active { 690. } else { 540. }, ink)
                    .w(0.)
                    .grow(1.)
                    .wrap(),
            )
            .on_press(move |s: &mut State, tx: &mut Tx| switch_mode(s, tx, look));
        if active {
            mode = mode.child(icon(&DOWN, 16.).color(ink));
        }
        links = links.child(mode);
        if !active {
            continue;
        }
        let destinations: &[Item] = match look {
            Look::Still => &[(Page::Home, "Today"), (Page::Notes, "All notes")],
            Look::Pace => &[
                (Page::Home, "Focus"),
                (Page::Tasks, "All tasks"),
                (Page::Today, "Day plan"),
            ],
            Look::Folio => &[
                (Page::Home, "Study & practice"),
                (Page::Tasks, "All tasks"),
                (Page::Today, "Day plan"),
            ],
            Look::Rhythm => &[(Page::Daybook, "Daybook")],
            Look::Compass => &[(Page::Home, "Monthly plan"), (Page::Finance, "Ledger")],
        };
        for &(page, name) in destinations {
            if s.enabled(page) {
                let health = page == Page::Daybook && look == Look::Rhythm;
                links = links.child(side_link(
                    t,
                    page,
                    name,
                    current(s) == page || (health && current(s) == Page::Home),
                    true,
                ));
            }
        }
    }
    let mut divider = true;
    for &(page, name) in pages {
        if matches!(
            page,
            Page::Home
                | Page::Today
                | Page::Notes
                | Page::Tasks
                | Page::Daybook
                | Page::Finance
                | Page::Settings
        ) {
            continue;
        }
        if divider {
            links = links.child(el().w_full().h(1.).fill(t.line));
            divider = false;
        }
        links = links.child(side_link(t, page, name, current(s) == page, false));
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if google::available(s) {
        links = links.child(
            t.button_row("nav-google", "Google connections")
                .w_full()
                .min_h(40.)
                .center_y()
                .gap(10.)
                .px(12.)
                .radius(10.)
                .hover(t.card)
                .child(icon(&PLUG, 19.).color(t.quiet))
                .child(labelled("Google", 15., 500., t.quiet))
                .on_press(|s: &mut State, tx: &mut Tx| {
                    if let Err(e) = google::open_settings(s, tx) {
                        s.notice = e;
                    }
                }),
        );
    }
    col()
        .key("sidebar")
        .w(SIDEBAR_WIDTH)
        .h_full()
        .pl(18.)
        .pt(8.)
        .child(links)
        .child(
            col()
                .w_full()
                .py(6.)
                .border_sides([0.5, 0., 0., 0.], t.line)
                .child(side_link(
                    t,
                    Page::Settings,
                    "Settings",
                    current(s) == Page::Settings,
                    false,
                )),
        )
}

pub(super) fn tool(
    t: Theme,
    key: &'static str,
    name: &'static str,
    glyph: &'static Icon,
    active: bool,
    action: fn(&mut State, &mut Tx),
) -> El {
    t.icon_button(key, name, glyph, if active { t.accent } else { t.quiet })
        .fill(if active { t.tint } else { t.bg })
        .on_press(action)
}

pub(super) fn page_name(page: Page) -> &'static str {
    PAGES
        .iter()
        .find(|(p, _)| *p == page)
        .map_or("Search", |(_, n)| *n)
}
pub(super) fn revisit(s: &mut State, tx: &mut Tx, forward: bool) -> bool {
    if s.demo
        || s.panel.from.is_some()
        || s.preview.is_some()
        || s.map.is_some()
        || has_draft(s)
        || matches!(s.page, Page::Welcome | Page::Settings | Page::Sources)
        || (if forward {
            &s.navigation.forward
        } else {
            &s.navigation.back
        })
        .is_empty()
    {
        return false;
    }
    tx.instant();
    tx.blur();
    s.tick();
    let from_note = s.page == Page::Notes;
    s.revisit(forward);
    if from_note && s.navigation.guide.is_some() {
        tx.scroll_into_view("guide-event");
    } else {
        tx.scroll_to_instant(scroll_key(s), 0., 0.);
    }
    true
}

fn page_back(s: &mut State, tx: &mut Tx) {
    revisit(s, tx, false);
}
fn page_forward(s: &mut State, tx: &mut Tx) {
    revisit(s, tx, true);
}
pub(super) fn search(s: &mut State, tx: &mut Tx) {
    select(s, tx, Page::Search);
    if s.page == Page::Search {
        tx.focus("input", true);
        tx.scroll_to_instant(scroll_key(s), 0., 0.);
    }
}

pub(super) fn header(s: &State, t: Theme, compact: bool, width: f32) -> El {
    let height = if cfg!(target_os = "macos") {
        38.
    } else {
        controls::HEIGHT
    };
    let mut header = row().w_full().px(10.).min_h(height).center_y();
    if !compact {
        let label = if s.sidebar_hidden {
            "Show sidebar"
        } else {
            "Hide sidebar"
        };
        header = header.child(
            tool(t, "toggle-sidebar", label, &SIDEBAR, false, |s, tx| {
                tx.instant();
                s.sidebar_hidden = !s.sidebar_hidden;
            })
            .keyboard_focus_only()
            .preserve_focus_on_press(true),
        );
    }
    if s.enabled(Page::Search) {
        if s.enabled(Page::Notes)
            && (t.look != Look::Still || s.page != Page::Notes || has_draft(s))
        {
            header = header.child(tool(
                t,
                "files",
                "Browse library",
                &FILES,
                notes::files_open(s),
                notes::toggle_files,
            ));
        }
        let shortcut = if cfg!(target_os = "macos") {
            "⌘K"
        } else {
            "Ctrl+K"
        };
        let search_button = if width >= 940. {
            t.button_row("nav-search", "Search everything")
                .min_h(height - 4.)
                .px(11.)
                .gap(9.)
                .center_y()
                .radius(9.)
                .fill(t.card)
                .hover(t.tint)
                .child(icon(&SEARCH, 17.).color(t.quiet))
                .child(labelled("Search everything", 14., 520., t.ink))
                .child(labelled(shortcut, 12., 480., t.quiet).pl(16.))
                .on_press(search)
        } else {
            tool(
                t,
                "nav-search",
                "Search everything",
                &SEARCH,
                s.page == Page::Search,
                search,
            )
        };
        header = header.child(search_button);
    }
    if !s.demo
        && !(t.look == Look::Still && s.page == Page::Notes && notes::can_go_back(s))
        && !has_draft(s)
        && s.preview.is_none()
        && s.map.is_none()
        && !s.notebook.viewing_file()
        && !matches!(s.page, Page::Settings | Page::Sources)
        && !(s.navigation.back.is_empty() && s.navigation.forward.is_empty())
    {
        for (forward, key, glyph, stack) in [
            (false, "page-back", &PREV, &s.navigation.back),
            (true, "page-forward", &NEXT, &s.navigation.forward),
        ] {
            if let Some(visit) = stack.last() {
                let name = if forward { "Forward" } else { "Back" };
                let target = if visit.guide {
                    "Guide"
                } else {
                    if visit.page == Page::Home {
                        visit.look.label()
                    } else {
                        page_name(visit.page)
                    }
                };
                let hint = format!("{name} to {target}");
                header = header.child(
                    tool(
                        t,
                        key,
                        name,
                        glyph,
                        false,
                        if forward { page_forward } else { page_back },
                    )
                    .label(hint.clone())
                    .help(hint),
                );
            } else if !compact {
                header = header.child(el().w(controls::TOOL_SIZE));
            }
        }
    }
    if !compact && let Some(bar) = notes::toolbar(s, t) {
        header = header.child(bar);
    }
    header = header.child(el().grow(1.));
    if let Some(status) = notes::focus_status(s, t) {
        header = header.child(status);
    }
    if notes::can_capture(s)
        && (s.page != Page::Notes || s.selected.is_some())
        && !(s.page == Page::Home
            && t.look == Look::Still
            && s.enabled(Page::Notes)
            && s.vault_ready())
        && !s.demo
    {
        let hint = if cfg!(target_os = "macos") {
            "New note (⌘N)"
        } else if cfg!(target_os = "linux") {
            "New note (Ctrl+N)"
        } else {
            "New note"
        };
        header = header
            .child(tool(t, "quick-note", "New note", &NOTES, true, notes::capture).help(hint));
    }
    if s.demo && !compact {
        header = header.child(labelled("Sample · Edits reset on exit", 12., 480., t.quiet).px(12.));
    }
    if s.demo {
        header = header.child(link(t, "personal", EXIT, exit_sample));
    } else if s.page == Page::Today && !s.moment.has_draft() && s.preview.is_none() {
        header = header.child(link(t, "example", EXAMPLE, onboarding::take_tour));
    }
    header
}

pub(super) fn bar_height() -> f32 {
    capped(|| 45. + grown(11.))
}

pub(super) struct Tabs {
    primary: Vec<Item>,
    more: Vec<Item>,
}

impl Tabs {
    pub(super) fn new(pages: &[Item]) -> Self {
        let mut primary = pages.to_vec();
        // Reserve a place for the mode picker even in the smallest notebook.
        let mut more = primary.split_off(primary.len().min(4));
        more.sort_by_key(|(page, _)| *page != Page::Settings);
        Self { primary, more }
    }

    pub(super) fn open(&self, s: &State) -> bool {
        s.more_open
    }

    pub(super) fn bar(&self, s: &State, t: Theme) -> El {
        let open = self.open(s);
        let mut bar = row()
            .key("tabs")
            .w_full()
            .h(bar_height())
            .px(4.)
            .border_sides([0.5, 0., 0., 0.], t.line);
        for &(page, name) in &self.primary {
            #[cfg(unix)]
            let name = if page == Page::Knowledge {
                "Graph"
            } else {
                name
            };
            bar = bar.child(tab(t, Some(page), name, !open && current(s) == page));
        }
        bar.child(tab(
            t,
            None,
            "Modes",
            open || self.more.iter().any(|(p, _)| *p == current(s)),
        ))
    }

    pub(super) fn menu(&self, s: &State, t: Theme) -> El {
        let mut list = col()
            .key("nav-menu")
            .w_full()
            .grow(1.)
            .min_h(0.)
            .px(18.)
            .pt(6.)
            .pb(18.)
            .scroll(ScrollSpec::default())
            .on_escape(|s: &mut State, tx| {
                tx.instant();
                s.more_open = false;
            })
            .child(
                row()
                    .w_full()
                    .center_y()
                    .justify_between()
                    .child(labelled("Modes", 27., 640., t.ink))
                    .child(link(t, "nav-close", "Close", |s| {
                        s.more_open = false;
                        Ok(())
                    })),
            )
            .child(look::looks(t, false));
        for &(page, name) in &self.more {
            let active = page == current(s);
            list = list.child(rule(0.5, t.line).w_full()).child(
                t.button_row(format!("nav-{}", page.key()), name)
                    .w_full()
                    .min_h(56.)
                    .center_y()
                    .gap(14.)
                    .press(t.tint)
                    .child(icon(glyph(page), 22.).color(t.accent))
                    .child(
                        labelled(
                            name,
                            17.,
                            if active { 650. } else { 480. },
                            if active { t.accent } else { t.ink },
                        )
                        .grow(1.),
                    )
                    .child(icon(&NEXT, 16.).color(t.quiet))
                    .on_press(move |s: &mut State, tx: &mut Tx| select(s, tx, page)),
            );
        }
        if !s.demo {
            list = list.child(notes::experience::tools(s, t).pt(16.));
        }
        list
    }
}

pub(super) fn tab(t: Theme, page: Option<Page>, name: &'static str, active: bool) -> El {
    let ink = if active { t.accent } else { t.quiet };
    controls::pressable(
        col().key(format!("nav-{}", page.map_or("more", Page::key))),
        if active {
            format!("{name}, selected")
        } else {
            name.into()
        },
    )
    .w(0.)
    .grow(1.)
    .h_full()
    .center()
    .gap(3.)
    .press_scale(0.94)
    .child(icon(page.map_or(&MORE, glyph), 23.).color(ink))
    .child(capped(|| {
        labelled(name, 11., if active { 720. } else { 500. }, ink)
    }))
    .large_content(name, Some(page.map_or(&MORE, glyph).into()))
    .on_press(move |s: &mut State, tx: &mut Tx| {
        if let Some(page) = page {
            select(s, tx, page);
        } else {
            tx.blur();
            tx.instant();
            s.more_open = !s.more_open;
        }
    })
}

pub(super) fn current(s: &State) -> Page {
    if s.page == Page::Sources {
        return Page::Settings;
    }
    s.page
}

pub(super) fn select(s: &mut State, tx: &mut Tx, page: Page) {
    tx.blur();
    tx.instant();
    s.more_open = false;
    if page == Page::Settings
        && s.page != Page::Settings
        && (s.page != Page::Sources || s.demo)
        && s.preview.is_none()
    {
        s.panel.from = Some(s.page);
        s.panel.notice = std::mem::take(&mut s.notice);
        s.page = Page::Settings;
        s.settings = Settings::General;
        return;
    }
    if notes::blank(s) {
        if let Err(e) = notes::finish(s) {
            s.notice = e;
            return;
        }
    } else if s.page != page && has_draft(s) {
        if s.page == Page::Notes && s.notebook.editing() {
            s.notebook.leaving_for = Some(Destination::Page(page));
            s.notice = notes::request_close(s).err().unwrap_or_default();
            tx.scroll_to_instant(scroll_key(s), 0., 0.);
        } else {
            s.notice = if s.event_draft.is_some() {
                "Save or cancel the event before leaving Today."
            } else if s.moment.has_draft() {
                "Save your line or choose Discard draft before leaving Today."
            } else {
                "Save or discard your draft before leaving."
            }
            .into();
        }
        return;
    }
    if page == Page::Notes
        && s.page == page
        && s.onboarding.look() == Look::Still
        && !has_draft(s)
        && s.preview.is_none()
        && !s.library.saved.pending
    {
        s.enter(Page::Notes);
        return;
    }
    if page == Page::Today {
        s.onboarding.tour_step = 1;
    }
    #[cfg(unix)]
    if page == Page::Knowledge
        && s.demo
        && (!s.knowledge.attached() || (s.page == Page::Today && s.onboarding.tour_step == 2))
    {
        let guided = s.page == Page::Today && s.onboarding.tour_step == 2;
        if guided {
            s.notice = knowledge::start::sample_person(s).err().unwrap_or_default();
        } else {
            s.notice = sample::show_project(s).err().unwrap_or_default();
        }
        return;
    }
    if s.page != page {
        #[cfg(unix)]
        if page == Page::Knowledge {
            knowledge::leave_export(s);
        }
        s.tick();
        s.navigate(page);
        if page == Page::Notes && s.library.saved.pending {
            s.notice = notes::recovery::resume(s)
                .err()
                .unwrap_or_else(|| "Recovered a local draft. Review it before saving.".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_reserve_room_for_modes_even_without_a_graph() {
        let mut pages = PAGES.to_vec();
        pages.retain(|(page, _)| {
            page.key() != "knowledge"
                && !matches!(
                    page,
                    Page::Sources | Page::Daybook | Page::Finance | Page::Ask
                )
        });
        let tabs = Tabs::new(&pages);
        assert_eq!(tabs.more, [(Page::Settings, "Settings")]);
        assert_eq!(
            tabs.primary.iter().map(|p| p.0).collect::<Vec<_>>(),
            [Page::Home, Page::Notes, Page::Today, Page::Tasks]
        );
        let only_settings = Tabs::new(&[(Page::Settings, "Settings")]);
        assert_eq!(only_settings.primary, [(Page::Settings, "Settings")]);
        assert!(only_settings.more.is_empty());
    }
}
