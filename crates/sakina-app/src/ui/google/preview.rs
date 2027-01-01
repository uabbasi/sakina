//! Session previews share one row in Google, Search and the five home screens.
use super::*;

controls::symbol!(REFRESH, r#"<path d="M20 11a8 8 0 1 0-2 6M20 4v7h-7"/>"#);
controls::symbol!(EXTERNAL, r#"<path d="M6 18 18 6M7 6h11v11"/>"#);
controls::symbol!(
    MAIL,
    r#"<rect x="3" y="5" width="18" height="14" rx="2"/><path d="m4 7 8 6 8-6"/>"#
);
controls::symbol!(
    PERSON,
    r#"<circle cx="12" cy="7" r="4"/><path d="M4 21a8 7 0 0 1 16 0"/>"#
);
controls::symbol!(
    SHEET,
    r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 10h18M3 15h18M10 10v10"/>"#
);
controls::symbol!(
    COPY,
    r#"<rect x="8" y="8" width="12" height="13" rx="2"/><path d="M15 5V3H3v13h2"/>"#
);

fn glyph(source: Source) -> &'static rune::Icon {
    match source {
        Source::Tasks => nav::glyph(Page::Tasks),
        Source::Drive => &nav::FILES,
        Source::Contacts => &PERSON,
        Source::Gmail => &MAIL,
        Source::Calendar => &nav::CALENDAR,
        Source::Tiller => &SHEET,
        Source::Fitbit => nav::glyph(Page::Daybook),
    }
}

fn stamp(s: &State, ms: i64) -> String {
    let date = s.display(ms, "%F");
    if date == s.day() {
        format!("Today, {}", s.time(ms))
    } else if s.display(ms, "%Y") == s.display(s.now, "%Y") {
        s.display(ms, "%b %-d, %-I:%M %p")
    } else {
        s.display(ms, "%b %-d, %Y")
    }
}

fn opaque(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default();
    stem.len() >= 32 && stem.bytes().all(|b| b.is_ascii_hexdigit())
}

fn line(t: Theme, title: &str, detail: &str) -> El {
    let mut text = col()
        .w(0.)
        .grow(1.)
        .gap(2.)
        .child(t.body(title).wrap_anywhere());
    if !detail.is_empty() {
        text = text.child(t.small(detail).wrap_anywhere());
    }
    row()
        .w_full()
        .center_y()
        .min_h(controls::HEIGHT)
        .gap(8.)
        .py(6.)
        .px(4.)
        .border_sides([1., 0., 0., 0.], t.line)
        .child(text)
}

fn linked(t: Theme, key: String, title: &str, detail: &str, link: Option<&str>) -> El {
    let item = line(t, title, detail);
    let Some(url) = link else { return item };
    let url = url.to_owned();
    controls::pressable(
        item.key(key)
            .hover(t.tint)
            .press(t.tint)
            .child(rune::icon(&EXTERNAL, 16.).color(t.accent)),
        format!("Open in browser · {title} · {detail}"),
    )
    .on_press(move |s: &mut State, tx: &mut Tx| {
        if let Err(e) = tx.open_url(&url) {
            s.notice = message(e);
        }
    })
}

pub(super) fn item(s: &State, t: Theme, source: Source, i: usize, r: &Row) -> El {
    let mut detail = r.detail.clone();
    if matches!(source, Source::Drive | Source::Gmail)
        && let Some(ms) = r.timestamp
    {
        detail.push_str(" · ");
        detail.push_str(&stamp(s, ms));
    }
    if source == Source::Fitbit {
        detail = "Today".into();
    }
    let title = if source == Source::Drive && opaque(&r.title) {
        format!("{} · {}…", r.detail, &r.title[..8])
    } else {
        r.title.clone()
    };
    linked(
        t,
        format!("open-google-{source:?}-{i}"),
        &title,
        &detail,
        r.link.as_deref(),
    )
}

pub(super) fn event(s: &State, t: Theme, i: usize, e: &sakina_planner::Event) -> El {
    let time = if e.all_day {
        "All day".into()
    } else if let Some(end) = e.end {
        format!("{} – {}", s.time(e.start), s.time(end))
    } else {
        s.time(e.start)
    };
    linked(
        t,
        format!("open-google-event-{i}"),
        &e.title,
        &time,
        s.google.links.get(&e.id).map(String::as_str),
    )
}

pub(super) fn contact(t: Theme, i: usize, c: &Contact) -> El {
    let detail = [c.organization.as_deref(), c.email.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    let mut item = line(t, &c.name, &detail);
    if let Some(email) = c.email.clone() {
        item = item.child(
            t.icon_button(
                format!("google-copy-{i}"),
                &format!("Copy email for {}", c.name),
                &COPY,
                t.accent,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                tx.copy(email.clone());
                s.notice = "Email address copied.".into();
            }),
        );
    }
    item
}

fn refresh_button(t: Theme, source: Source) -> El {
    t.icon_button(
        format!("refresh-{source:?}"),
        &format!("Refresh {}", source.name()),
        &REFRESH,
        t.accent,
    )
    .on_press(move |s: &mut State, tx: &mut Tx| {
        if let Err(err) = refresh(s, tx, source) {
            s.notice = err;
        }
    })
}

pub(in crate::ui) fn related(s: &State, t: Theme) -> Option<El> {
    let g = &s.google;
    if !available(s)
        || matches!(
            g.pending.as_ref().map(|w| w.job),
            Some(Job::Disconnect | Job::SignIn)
        )
    {
        return None;
    }
    let source = match t.look {
        Look::Pace => Source::Tasks,
        Look::Folio | Look::Still => Source::Drive,
        Look::Rhythm => Source::Fitbit,
        Look::Compass => Source::Tiller,
    };
    g.access(source).ok()?;
    let mut header = t.card_header(glyph(source), source.name());
    let mut card = t.day_card();
    if source == Source::Tiller {
        if let Some(book) = &g.current {
            return Some(
                card.child(header)
                    .child(t.body(&book.title).wrap_anywhere())
                    .child(row().child(t.action("home-sheets", "View workbook", open_sheets))),
            );
        }
        return Some(
            card.child(header)
                .child(t.small("Choose a Tiller workbook to see your spending and balances."))
                .child(row().child(t.action("home-sheets", "Choose workbook", open_sheets))),
        );
    }
    if g.pending.is_none() {
        header = header.child(refresh_button(t, source));
    }
    card = card.child(header);
    if g.failures.contains_key(&source) {
        return Some(
            card.child(
                t.small("Refresh failed. Check your connection in Google settings.")
                    .color(t.error),
            )
            .child(row().child(t.action(
                "google-help",
                "Review connection",
                open_settings,
            ))),
        );
    }
    if matches!(g.pending.as_ref().map(|w| w.job),Some(Job::Read(v)) if v==source) {
        card = card.child(t.small("Refreshing…"));
    }
    let entries = rows(s, source);
    let mut visible = 0;
    for (i, r) in entries
        .iter()
        .enumerate()
        .filter(|(_, r)| source != Source::Drive || !opaque(&r.title))
        .take(3)
    {
        card = card.child(item(s, t, source, i, r));
        visible += 1;
    }
    if entries.len() > visible && g.pending.is_none() {
        card = card.child(row().child(t.action(
            "google-more",
            if source == Source::Drive {
                "View recent files"
            } else {
                "View open tasks"
            },
            move |s, tx| {
                open_settings(s, tx)?;
                if s.page == Page::Settings {
                    expand(s, tx, source);
                }
                Ok(())
            },
        )));
    }
    if entries.is_empty() {
        if source != Source::Fitbit {
            return None;
        }
        if g.pending.is_none() {
            card = card.child(t.small("No step count for today. Refresh after your device syncs."));
        }
    }
    Some(card)
}

pub(super) fn expand(s: &mut State, tx: &mut Tx, source: Source) {
    s.google.expanded = Some(source);
    s.google.limit = 10;
    tx.scroll_into_view(format!("google-section-{source:?}"));
}

fn summary(s: &State, source: Source) -> String {
    let g = &s.google;
    if matches!(g.pending.as_ref().map(|w|w.job),Some(Job::Read(v)) if v==source) {
        return "Refreshing…".into();
    }
    if g.queue.contains(&source) {
        return "Waiting to refresh".into();
    }
    if let Some(error) = g.failures.get(&source) {
        return error.clone();
    }
    if source == Source::Tiller {
        return g.current.as_ref().map_or_else(
            || "Choose a workbook in Money".into(),
            |book| book.title.clone(),
        );
    }
    let Some(ms) = g.updated.get(&source) else {
        return "Ready to refresh".into();
    };
    let n = rows(s, source).len();
    let text = match source {
        Source::Calendar => {
            let Some((day, zone, events)) = g.events.as_ref().or(g.for_graph.as_ref()) else {
                return "Refresh today’s calendar".into();
            };
            if *zone != s.zone || day != &s.day() {
                return "Refresh for today’s schedule".into();
            }
            format!("{} today", events.len())
        }
        Source::Contacts => format!(
            "{} loaded",
            g.contacts.as_ref().map_or(0, |p| p.contacts.len())
        ),
        Source::Gmail if n == 1 => "1 recent message".into(),
        Source::Gmail => format!("{n} recent messages"),
        Source::Tasks => format!("{n} open in preview"),
        Source::Drive if n == 1 => "1 recent file".into(),
        Source::Drive => format!("{n} recent files"),
        Source::Fitbit => rows(s, source)
            .first()
            .map_or_else(|| "No steps available today".into(), |r| r.title.clone()),
        Source::Tiller => unreachable!(),
    };
    format!("{text} · Checked {}", stamp(s, *ms))
}

fn next_contacts(s: &mut State, tx: &mut Tx) -> Outcome {
    let grant = s.google.access(Source::Contacts)?;
    let token = s
        .google
        .contacts
        .as_ref()
        .and_then(|p| p.next.clone())
        .ok_or("Refresh contacts first.")?;
    run(
        s,
        tx,
        "Loading more contacts…",
        Job::Read(Source::Contacts),
        move |active| {
            Ok(Reply::MoreContacts(
                grant.while_active(&active).contacts(Some(&token))?,
            ))
        },
    )
}

fn details(s: &State, t: Theme, source: Source) -> El {
    let g = &s.google;
    let mut c = col().w_full().gap(4.);
    if source != Source::Tiller && !g.updated.contains_key(&source) {
        return c.child(t.small("Use the refresh button above to load this preview."));
    }
    let limit = g.limit.max(10);
    let total = match source {
        Source::Tiller => {
            return if s.page != Page::Welcome && s.enabled(Page::Finance) {
                c.child(t.action(
                    "open-google-sheets",
                    "Open Google Sheets in Money",
                    open_sheets,
                ))
            } else {
                c.child(t.small("Choose a Tiller workbook from the Money ledger after setup."))
            };
        }
        Source::Calendar => {
            let events = g.graph_events(&s.day(), s.zone);
            if g.events.is_some() && !events.is_empty() {
                c=c.child(t.small("Save a local copy for planning. This replaces only previously saved Google events."))
                    .child(row().child(t.button("save-calendar","Save today’s schedule",use_calendar)));
            } else if events.is_empty()
                && let Some((day, zone, _)) = &g.events
                && day == &s.day()
                && *zone == s.zone
            {
                c=c.child(t.small("No events today on your primary calendar. Saving clears previous Google events from your plan."))
                    .child(row().child(t.button("save-calendar","Save empty schedule",use_calendar)));
            }
            if events.is_empty() && g.events.is_none() {
                return c.child(t.small("Refresh to check your primary calendar again."));
            }
            for (i, e) in events.iter().take(limit).enumerate() {
                c = c.child(event(s, t, i, e));
            }
            events.len()
        }
        Source::Contacts => {
            if g.contacts().is_empty() {
                c = c.child(t.small("No contacts with a display name on this page."));
            }
            for (i, person) in g.contacts().iter().enumerate() {
                c = c.child(contact(t, i, person));
            }
            if g.contacts.as_ref().is_some_and(|p| p.next.is_some()) && g.contacts().len() < 200 {
                c = c.child(row().child(t.action(
                    "google-contacts-next",
                    "Load more contacts",
                    next_contacts,
                )));
            }
            return c;
        }
        _ => {
            let entries = rows(s, source);
            if entries.is_empty() {
                return c.child(t.small(match source {
                    Source::Drive => "No recent files to show.",
                    Source::Gmail => "No messages in the inbox preview.",
                    Source::Tasks => "No open tasks in the lists checked.",
                    _ => "Refresh after your Fitbit syncs.",
                }));
            }
            for (i, r) in entries.iter().take(limit).enumerate() {
                c = c.child(item(s, t, source, i, r));
            }
            entries.len()
        }
    };
    if total > limit {
        c = c.child(row().child(t.button(
            "google-more-results",
            format!("Show more · {} left", total - limit),
            |s| {
                s.google.limit += 10;
                Ok(())
            },
        )));
    }
    c
}

pub(super) fn services(s: &State, t: Theme, mut c: El, authorized: &[Source]) -> El {
    let g = &s.google;
    let idle = g.pending.is_none();
    if idle && authorized.iter().filter(|v| **v != Source::Tiller).count() > 1 {
        c = c.child(
            row().child(t.action("google-refresh-all", "Refresh previews", |s, tx| {
                let mut queue =
                    refreshable(s.google.grant.as_ref().ok_or("Sign in to Google first.")?);
                if let Some(first) = queue.pop_front() {
                    refresh(s, tx, first)?;
                    s.google.queue = queue;
                }
                Ok(())
            })),
        );
    }
    for &source in authorized {
        let expanded = g.expanded == Some(source);
        let text = summary(s, source);
        let failed = g.failures.contains_key(&source);
        let mut button = row()
            .w(0.)
            .grow(1.)
            .center_y()
            .min_h(controls::HEIGHT)
            .gap(10.)
            .child(rune::icon(glyph(source), 18.).color(t.accent))
            .child(
                col()
                    .w(0.)
                    .grow(1.)
                    .gap(3.)
                    .child(t.body(source.name()))
                    .child(
                        t.small(&text)
                            .color(if failed { t.error } else { t.quiet })
                            .wrap_anywhere(),
                    ),
            );
        if idle && (!failed || source == Source::Tiller) {
            button = controls::pressable(
                button
                    .key(format!("google-section-{source:?}"))
                    .hover(t.tint)
                    .child(
                        rune::icon(if expanded { &nav::DOWN } else { &nav::NEXT }, 16.)
                            .color(t.quiet),
                    ),
                format!(
                    "{} {} · {text}",
                    if expanded { "Hide" } else { "Show" },
                    source.name()
                ),
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if expanded {
                    s.google.expanded = None;
                } else {
                    expand(s, tx, source);
                }
            });
        }
        let mut header = row()
            .w_full()
            .center_y()
            .gap(8.)
            .pt(10.)
            .border_sides([1., 0., 0., 0.], t.line)
            .child(button);
        if idle && source != Source::Tiller {
            header = header.child(refresh_button(t, source));
        }
        c = c.child(header);
        if idle && expanded && (!failed || source == Source::Tiller) {
            c = c.child(details(s, t, source));
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_files_use_local_time_and_identify_generated_names() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.zone = chrono_tz::America::Los_Angeles;
        s.now = chrono::DateTime::parse_from_rfc3339("2027-01-01T01:07:14.086Z")
            .unwrap()
            .timestamp_millis();
        assert_eq!(stamp(&s, s.now), "Today, 5:07 PM");
        assert!(opaque(&format!("{}.pdf", "ac09".repeat(16))));
        assert!(!opaque("January plans"));
        assert!(!opaque("20261231.pdf"));
    }

    #[test]
    fn additional_contacts_extend_the_preview_but_refresh_replaces_it() {
        let mut g = Session::default();
        let page = |ids: &[&str]| ContactPage {
            contacts: ids
                .iter()
                .map(|id| Contact {
                    id: id.to_string(),
                    name: "Same name".into(),
                    email: None,
                    organization: None,
                })
                .collect(),
            next: None,
        };
        g.apply(Ok(Reply::Contacts(page(&["a", "b"]))));
        g.apply(Ok(Reply::MoreContacts(page(&["b", "c"]))));
        assert_eq!(g.contacts.as_ref().unwrap().contacts.len(), 3);
        g.apply(Ok(Reply::Contacts(page(&["c"]))));
        assert_eq!(g.contacts.unwrap().contacts.len(), 1);
    }

    #[test]
    fn drive_row_opens_original_and_service_row_expands_in_place() {
        const URL: &str = "https://docs.google.com/spreadsheets/d/example1234/edit";
        for width in [320., 1120.] {
            let root = tempfile::tempdir().unwrap();
            let s = State::open(root.path()).unwrap();
            let mut rt = rune::Runtime::new(
                s,
                |s: &State, _| {
                    let t = Theme::new(false);
                    let file = Row {
                        title: "Trip plans".into(),
                        detail: "Google Sheets".into(),
                        timestamp: Some(s.now),
                        link: Some(URL.into()),
                    };
                    services(
                        s,
                        t,
                        t.card().child(item(s, t, Source::Drive, 0, &file)),
                        &SOURCES,
                    )
                },
                (width, 920.),
                rune::Env::new(true, 1.),
            );
            rt.frame(0.);
            for (i, key) in ["open-google-Drive-0", "google-section-Drive"]
                .iter()
                .enumerate()
            {
                let (x, y) = rt.find(key).unwrap();
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
                rt.frame(0.02 * (i + 1) as f64);
            }
            assert_eq!(rt.take_url_requests(), [URL]);
            assert_eq!(rt.state.google.expanded, Some(Source::Drive));
        }
    }
}
