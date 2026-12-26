use super::*;

pub(super) fn tabs(session: &Session, t: Theme) -> El {
    let graph = &session.graph;
    let mut tabs = row()
        .w_full()
        .scroll_x()
        .gap(7.)
        .child(t.button("knowledge-people", "People", |s| {
            let g = &mut s.knowledge;
            g.all_notes = false;
            g.search = TextEdit::default();
            g.show(Pane::Profile);
            if !g.current().is_some_and(|n| n.owner || n.person) {
                g.selected = g
                    .graph
                    .notes
                    .iter()
                    .find(|n| n.owner || n.person)
                    .map(|n| n.id.clone());
            }
            Ok(())
        }))
        .child(t.button("knowledge-notes", "All notes", |s| {
            s.knowledge.all_notes = true;
            s.knowledge.search = TextEdit::default();
            s.knowledge.show(Pane::Profile);
            Ok(())
        }))
        .child(t.button(
            "knowledge-review",
            format!("Review  ·  {}", graph.suggestions.len()),
            |s| {
                s.knowledge.show(Pane::Review);
                Ok(())
            },
        ));
    if !graph.issues.is_empty() {
        tabs = tabs.child(t.button(
            "knowledge-issues",
            format!("Check  ·  {}", graph.issues.len()),
            |s| {
                s.knowledge.show(Pane::Issues);
                Ok(())
            },
        ));
    }
    tabs.child(t.button("knowledge-add", "Add person", |s| {
        s.knowledge.show(Pane::Add);
        Ok(())
    }))
    .child(writing::create(t))
}

// Never use a name, path or source identifier as a Rune key.
pub(super) fn item(
    t: Theme,
    key: String,
    label: String,
    caption: String,
    selected: bool,
    choose: impl Fn(&mut Session) -> Outcome + 'static,
) -> El {
    col()
        .key(key)
        .w_full()
        .role("button")
        .label(label.clone())
        .focusable(true)
        .px(12.)
        .py(9.)
        .gap(4.)
        .radius(10.)
        .fill(if selected { t.tint } else { t.bg })
        .press(t.accent.alpha(0.2))
        .child(
            labelled(label, 15., 600., if selected { t.accent } else { t.ink })
                .wrap_anywhere()
                .w_full(),
        )
        .child(t.small(caption).wrap_anywhere())
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.notice = choose(&mut s.knowledge).err().unwrap_or_default();
            tx.scroll_to_instant("scroll-Knowledge", 0., 0.);
        })
}

fn note_link(t: Theme, key: String, title: String, caption: String, id: &str) -> El {
    let id = id.to_owned();
    item(t, key, title, caption, false, move |session| {
        session.select(&id)
    })
}

fn can_link(note: &Note) -> bool {
    !note.id.is_empty()
        && !note.path.split_once('/').is_some_and(|(folder, _)| {
            ["History", "Review", "Conflicts"]
                .iter()
                .any(|name| name.eq_ignore_ascii_case(folder))
        })
}

pub(super) fn choices(s: &Session, t: Theme, link: bool) -> El {
    let mut pane = col().w_full().gap(10.);
    let query = s.search.text.trim().to_lowercase();
    let mut notes: Vec<_> = s
        .graph
        .notes
        .iter()
        .filter(|n| {
            (if link {
                can_link(n) && s.selected.as_ref() != Some(&n.id)
            } else {
                s.all_notes || n.person || n.owner
            }) && (query.is_empty()
                || n.name.to_lowercase().contains(&query)
                || n.path.to_lowercase().contains(&query)
                || n.kind().to_lowercase().contains(&query)
                || n.aliases
                    .iter()
                    .chain(&n.tags)
                    .any(|name| name.to_lowercase().contains(&query)))
        })
        .collect();
    notes.sort_by_cached_key(|n| (!n.owner, n.name.to_lowercase()));
    let what = if link {
        "Choose a note"
    } else if s.all_notes {
        "All notes"
    } else {
        "People"
    };
    pane = pane
        .child(t.heading(format!("{what}   ·   {}", notes.len())))
        .child(
            text_input(&s.search, TextStyle::new(15., 450.))
                .key("knowledge-search")
                .label("Find by name, type, tag or file")
                .placeholder("Find by name, type, tag or file", t.quiet)
                .h(40.)
                .w_full()
                .px(12.)
                .radius(10.)
                .fill(t.bg)
                .border(1., t.line)
                .color(t.ink)
                .on_edit(|s: &mut State| &mut s.knowledge.search),
        );
    if notes.is_empty() {
        return pane.child(t.small("No matching notes."));
    }
    let mut list = col()
        .w_full()
        .gap(5.)
        .max_h(360.)
        .scroll(ScrollSpec::default());
    for (i, n) in notes.iter().enumerate() {
        let id = n.id.clone();
        let caption = if n.owner {
            format!("Me   ·   {}", n.path)
        } else {
            format!("{}   ·   {}", n.kind(), n.location())
        };
        list = list.child(item(
            t,
            format!("knowledge-note-{i}"),
            n.name.clone(),
            caption,
            s.selected.as_ref() == Some(&id),
            move |session| {
                if link {
                    let from = session
                        .current()
                        .ok_or("Choose the first note again.")?
                        .id
                        .clone();
                    session.preview(Change::Link {
                        from,
                        relation: session.input.text.trim().to_owned(),
                        to: id.clone(),
                    })
                } else {
                    session.select(&id)
                }
            },
        ));
    }
    pane.child(list)
}

pub(super) fn notebook(s: &Session, t: Theme, split: bool) -> El {
    if s.graph.notes.is_empty() {
        return t
            .card()
            .child(t.heading("Start with yourself"))
            .child(t.body(
                "Create Me.md here or write your first Markdown note in the folder and refresh.",
            ))
            .child(t.button("knowledge-init", "Create my note", |s| {
                s.knowledge.show(Pane::Initialize);
                Ok(())
            }));
    }
    let list = t.card().padding(14.).child(choices(s, t, false));
    let details = match s.current() {
        Some(note) => profile(s, t, note),
        None => t
            .card()
            .child(t.heading("Choose a note"))
            .child(t.small("Check for duplicate notes if a page won’t open.")),
    };
    if split {
        row()
            .w_full()
            .gap(16.)
            .child(list.w(244.))
            .child(details.w(0.).min_w(0.).grow(1.))
    } else {
        // Following a link should land on its content even in a narrow window.
        col().w_full().gap(12.).child(details).child(list)
    }
}

fn profile(s: &Session, t: Theme, note: &Note) -> El {
    let mut card = t
        .card()
        .child(t.heading(&note.name).wrap_anywhere())
        .child(t.small(note.location()).wrap_anywhere());
    if !note.aliases.is_empty() {
        card = card.child(
            t.small(format!("Also known as {}", note.aliases.join(", ")))
                .wrap_anywhere(),
        );
    }
    if s.graph.current_source(&note.path).is_some() {
        card = card.child(writing::actions(t, note));
    }
    let prose = prose(note);
    if !matches!(s.pane, Pane::Note | Pane::Markdown)
        && !prose.starts_with('#')
        && !prose.is_empty()
    {
        let excerpt = prose
            .lines()
            .take_while(|line| !line.trim().is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let mut text: String = excerpt.chars().take(300).collect();
        if text.len() < excerpt.len() {
            text.push('…');
        }
        card = card
            .child(markdown::notes(t, &text, None, reader::follow_link).key("knowledge-excerpt"));
    }
    let mut tabs = row().w_full().gap(6.).scroll_x();
    for (key, name, pane) in [
        ("connections", "Connections", Pane::Profile),
        ("mentions", "Mentions", Pane::Mentions),
        ("timeline", "Timeline", Pane::Timeline),
        ("note", "Full note", Pane::Note),
        ("source", "Markdown", Pane::Markdown),
    ] {
        tabs = tabs.child(
            t.button(format!("knowledge-{key}"), name, move |s| {
                s.knowledge.show(pane);
                Ok(())
            })
            .fill(if s.pane == pane { t.tint } else { t.bg }),
        );
    }
    card = card.child(tabs.key("knowledge-detail-tabs"));
    match s.pane {
        Pane::Note => {
            if let Some(id) = s.trail.last() {
                let id = id.clone();
                card = card.child(t.button("knowledge-previous", "‹  Back", move |s| {
                    s.knowledge.follow(&id)
                }));
            }
            linked(s, t, note, card).child(reader::article(s, t, note, prose))
        }
        Pane::Markdown => {
            let source = s
                .graph
                .current_source(&note.path)
                .map_or(note.body.as_str(), |(_, raw)| raw);
            card.child(reader::source_view(t, source))
        }
        Pane::Mentions => mentions(s, t, note, card),
        Pane::Timeline => timeline(s, t, note, card),
        _ => linked(s, t, note, connections(s, t, note, card)),
    }
}

pub(super) fn prose(note: &Note) -> &str {
    let body = note.body.trim();
    body.lines()
        .next()
        .and_then(|first| {
            first
                .strip_prefix("# ")
                .filter(|h| h.trim() == note.name)
                .map(|_| body[first.len()..].trim())
        })
        .unwrap_or(body)
}

// Surface both directions beside the text without labelling mentions as
// relationships. Prioritize people and dated notes over the owner's page.
pub(super) fn links<'a>(s: &'a Session, note: &Note) -> Vec<(&'a Note, &'static str)> {
    let mut captions = std::collections::HashMap::new();
    for m in &s.graph.mentions {
        let (id, caption) = if m.from == note.id {
            (&m.to, "In this note")
        } else if m.to == note.id {
            (&m.from, "Links here")
        } else {
            continue;
        };
        if *id != note.id {
            captions.entry(id).or_insert((caption, m.line));
        }
    }
    if captions.is_empty() {
        return vec![];
    }
    let mut direct: Vec<_> = s
        .graph
        .notes
        .iter()
        .filter_map(|n| captions.get(&n.id).map(|(caption, _)| (n, *caption)))
        .collect();
    direct.sort_by_key(|(n, _)| {
        (
            n.owner,
            !n.person,
            std::cmp::Reverse(&n.date),
            captions[&n.id].1,
        )
    });
    direct
}

fn linked(s: &Session, t: Theme, note: &Note, card: El) -> El {
    let direct = links(s, note);
    if direct.is_empty() {
        return card;
    }
    let mut links = col()
        .w_full()
        .gap(5.)
        .max_h(156.)
        .scroll(ScrollSpec::default());
    for (i, (other, caption)) in direct.into_iter().enumerate() {
        let id = other.id.clone();
        links = links.child(item(
            t,
            format!("knowledge-follow-{i}"),
            other.name.clone(),
            format!("{caption}   ·   {}", other.path),
            false,
            move |session| {
                session.select(&id)?;
                session.show(Pane::Note);
                Ok(())
            },
        ));
    }
    card.child(links)
}

pub(super) fn connections(s: &Session, t: Theme, note: &Note, mut card: El) -> El {
    let links = s.graph.related(&note.id);
    if links.is_empty() {
        card = card.child(t.small("No connections in this note yet."));
    }
    for (i, link) in links.iter().enumerate() {
        if let Ok(other) = s.graph.lookup(&link.to) {
            card = card.child(note_link(
                t,
                format!("knowledge-connection-{i}"),
                format!("{}   ·   {}", link.relation, other.name),
                format!("Line {} in {}", link.line, link.source_label()),
                &link.to,
            ));
        }
    }
    if !can_link(note) {
        return card;
    }
    card.child(t.button("knowledge-link", "Add connection", |s| {
        s.knowledge.search = TextEdit::default();
        s.knowledge.show(Pane::Connect);
        Ok(())
    }))
}

pub(super) fn mentions(s: &Session, t: Theme, note: &Note, mut card: El) -> El {
    card = card
        .child(t.small("A mention is a link in the text. It doesn’t establish a relationship."));
    let mut any = false;
    for (i, m) in s.graph.mentions.iter().enumerate() {
        let (kind, id) = if m.to == note.id {
            ("Mentioned in", &m.from)
        } else if m.from == note.id {
            ("Mentions", &m.to)
        } else {
            continue;
        };
        if let Ok(other) = s.graph.lookup(id) {
            let source = if m.from == note.id {
                &note.path
            } else {
                &other.path
            };
            card = card.child(note_link(
                t,
                format!("knowledge-mention-{i}"),
                format!("{kind}   ·   {}", other.name),
                format!("{source}   ·   line {}", m.line),
                id,
            ));
            any = true;
        }
    }
    if any {
        card
    } else {
        card.child(t.small("No mentions to show."))
    }
}

pub(super) fn timeline(s: &Session, t: Theme, note: &Note, mut card: El) -> El {
    let timeline = s.graph.timeline(&note.id);
    if timeline.is_empty() {
        return card.child(t.small("No dated notes to show."));
    }
    card = card.child(t.small("Dated notes. A mention alone doesn’t confirm attendance."));
    for (i, n) in timeline.iter().enumerate() {
        card = card.child(note_link(
            t,
            format!("knowledge-day-{i}"),
            format!(
                "{}   ·   {}",
                n.date.as_deref().unwrap_or("Date unknown"),
                n.name
            ),
            n.path.clone(),
            &n.id,
        ));
    }
    card
}

pub(super) fn issues(s: &Session, t: Theme) -> El {
    let mut card = t
        .card()
        .child(t.heading("Check these notes"))
        .child(t.small("Edit the files in your Markdown editor, then refresh."));
    for issue in &s.graph.issues {
        card = card.child(t.body(&issue.message).wrap_anywhere()).child(
            t.small(format!("{}   ·   line {}", issue.path, issue.line))
                .wrap_anywhere(),
        );
    }
    card
}
