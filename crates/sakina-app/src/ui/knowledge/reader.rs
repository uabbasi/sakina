//! One open page at a time. A tap follows a resolved graph link, never a path
//! or a name taken from Markdown. Reading and browsing never change the files.
use super::*;
use chrono::NaiveDate;

pub(super) fn on_tour(s: &State) -> bool {
    let day = format!("Days/{}.md", s.day());
    s.demo
        && s.knowledge
            .folder
            .as_ref()
            .is_some_and(|f| f.example.is_some())
        && s.knowledge.graph.notes.iter().any(|n| n.path == day)
}

impl Session {
    pub(super) fn follow(&mut self, target: &str) -> Outcome {
        let previous = self.current().ok_or(GONE)?.id.clone();
        let id = self.graph.lookup(target)?.id.clone();
        let mut trail = std::mem::take(&mut self.trail);
        self.select(&id)?;
        if trail.last() == Some(&id) {
            trail.pop();
        } else if previous != id {
            if trail.len() >= 32 {
                trail.remove(0);
            }
            trail.push(previous);
        }
        self.trail = trail;
        self.show(Pane::Note);
        Ok(())
    }
}

fn line(t: Theme) -> El {
    el().w_full().h(1.).fill(t.line)
}

fn go(
    t: Theme,
    key: &'static str,
    title: impl Into<String>,
    action: impl Fn(&mut State) -> Outcome + 'static,
) -> El {
    t.action(key, title, move |s, tx| {
        action(s)?;
        tx.scroll_to_instant("scroll-Knowledge", 0., 0.);
        Ok(())
    })
    .px(2.)
    .min_h(44.)
    .fill(t.bg)
}

pub(super) fn refresh_button(t: Theme) -> El {
    go(t, "knowledge-refresh", "Refresh", |s| {
        refresh(s);
        Ok(())
    })
}

fn to(t: Theme, key: &'static str, title: impl Into<String>, pane: Pane) -> El {
    go(t, key, title, move |s| {
        s.knowledge.show(pane);
        Ok(())
    })
}

fn index(s: &State, t: Theme, folder: &Folder) -> El {
    let g = &s.knowledge;
    let mut page = col().w_full().gap(12.);
    let mut top = row().w_full().center_y().justify_between();
    if g.current().is_some() {
        top = top.child(to(t, "knowledge-return", "‹  Back to note", Pane::Note));
    }
    top = top.child(refresh_button(t));
    page = page.child(top).child(t.heading("Personal Knowledge Graph"));
    if on_tour(s) {
        page = page.child(t.small(format!(
            "{} notes   ·   {} relationships   ·   {} mentions",
            g.graph.current_notes().count(),
            g.graph.connections.len(),
            g.graph.mentions.len()
        )));
    }
    if g.graph.notes.is_empty() {
        page = page.child(browse::notebook(g, t, false));
    } else {
        let mut modes = row().w_full().gap(18.);
        for (key, name, all) in [
            ("knowledge-people", "People", false),
            ("knowledge-notes", "All notes", true),
        ] {
            modes = modes.child(
                go(t, key, name, move |s| {
                    s.knowledge.all_notes = all;
                    s.knowledge.search = TextEdit::default();
                    Ok(())
                })
                .px(12.)
                .fill(if g.all_notes == all { t.tint } else { t.bg }),
            );
        }
        page = page.child(modes).child(browse::choices(g, t, false));
    }
    let mut tools = row().w_full().gap(18.).child(to(
        t,
        "knowledge-review",
        format!("Review ({})", g.graph.suggestions.len()),
        Pane::Review,
    ));
    if !g.graph.issues.is_empty() {
        tools = tools.child(to(
            t,
            "knowledge-issues",
            format!("Check notes ({})", g.graph.issues.len()),
            Pane::Issues,
        ));
    }
    page.child(row().w_full().gap(16.).child(writing::create(t)).child(to(
        t,
        "knowledge-add",
        "Add person",
        Pane::Add,
    )))
    .child(tools)
    .child(contacts::button_for_cards(s, t))
    .child(line(t))
    .child(
        t.small(if folder.example.is_some() {
            "Closing the example discards your changes.".to_string()
        } else {
            folder.path.display().to_string()
        })
        .wrap_anywhere(),
    )
    .child(go(t, "knowledge-close", "Close folder", |s| {
        s.assistant = Default::default();
        s.knowledge = Session::default();
        Ok(())
    }))
}

pub(in crate::ui) fn map_directory(s: &State, t: Theme) -> El {
    let count = s.knowledge.graph.current_notes().count();
    go(t, "map-all", format!("Browse all {count}"), |s| {
        s.map = None;
        s.knowledge.all_notes = true;
        s.knowledge.search = TextEdit::default();
        s.knowledge.show(Pane::Browse);
        Ok(())
    })
}

pub(super) fn map(s: &State, t: Theme, width: f32, n: &Note) -> El {
    let g = &s.knowledge;
    let mut relations = std::collections::HashMap::new();
    for edge in g.graph.related(&n.id) {
        relations.insert(edge.to, edge.relation);
    }
    for (other, label) in browse::links(g, n) {
        relations
            .entry(other.id.clone())
            .or_insert_with(|| label.to_owned());
    }
    let mut nodes: Vec<_> = g
        .graph
        .current_notes()
        .filter_map(|other| {
            let relation = relations.remove(&other.id)?;
            let kind = if other.person || other.owner {
                "Person"
            } else if other.date.is_some() {
                "Day"
            } else if other.path.starts_with("Groups/") {
                "Group"
            } else if other.path.starts_with("Concepts/") {
                "Concept"
            } else if other.path.starts_with("Places/") {
                "Place"
            } else {
                "Note"
            };
            Some(network::Node {
                id: other.id.clone(),
                label: day_title(other),
                kind,
                relation,
            })
        })
        .collect();
    // Show several kinds on the first page, even on a small phone.
    nodes.sort_by(|a, b| a.label.cmp(&b.label));
    let mut seen = std::collections::HashMap::new();
    nodes.sort_by_cached_key(|v| {
        let count = seen.entry(v.kind).or_insert(0);
        *count += 1;
        (
            *count,
            match v.kind {
                "Person" => 0,
                "Concept" => 1,
                "Place" => 2,
                "Note" => 3,
                _ => 4,
            },
        )
    });
    network::view(
        s,
        t,
        width,
        &day_title(n),
        nodes,
        |s, id| s.knowledge.follow(id),
        if g.trail.is_empty() {
            None
        } else {
            Some(|s| {
                let id = s.knowledge.trail.last().ok_or(GONE)?.clone();
                s.knowledge.follow(&id)
            })
        },
    )
}

fn header(s: &State, t: Theme) -> El {
    let g = &s.knowledge;
    let mut bar = row().w_full().center_y().justify_between();
    if let Some(n) = g
        .trail
        .last()
        .and_then(|id| g.graph.notes.iter().find(|n| &n.id == id))
    {
        let title = if day(n).is_some() {
            "‹  Back to day"
        } else {
            "‹  Back"
        };
        let id = n.id.clone();
        bar = bar.child(go(t, "knowledge-previous", title, move |s| {
            s.knowledge.follow(&id)
        }));
    } else if on_tour(s) {
        bar = bar.child(go(t, "knowledge-tour", "‹  Back to tour", return_to_tour));
    } else {
        bar = bar.child(
            labelled("Personal Knowledge Graph", 14., 500., t.quiet)
                .w(0.)
                .grow(1.)
                .wrap(),
        );
    }
    bar.child(network::button(t).fill(t.bg)).child(to(
        t,
        "knowledge-browse",
        "Browse",
        Pane::Browse,
    ))
}

pub(super) fn page(s: &State, t: Theme, folder: &Folder) -> El {
    let g = &s.knowledge;
    let mut page = col().w_full().max_w(650.).gap(14.);
    let back = to(t, "knowledge-browse", "‹  Browse", Pane::Browse);
    match g.pane {
        Pane::Browse => return page.child(index(s, t, folder)),
        Pane::Contacts => return page.child(back).child(contacts::review(s, t)),
        Pane::Issues => return page.child(back).child(browse::issues(g, t)),
        Pane::Review => return page.child(back).child(edit::review(g, t)),
        _ => {}
    }
    let Some(note) = g.current() else {
        return page.child(index(s, t, folder));
    };
    if matches!(
        g.pane,
        Pane::Connections | Pane::Mentions | Pane::Timeline | Pane::Markdown
    ) {
        page = page
            .child(to(t, "knowledge-return", "‹  Back to note", Pane::Note))
            .child(t.heading(&note.name).wrap_anywhere())
            .child(t.small(note.location()).wrap_anywhere());
        return match g.pane {
            Pane::Connections => {
                page = page
                    .child(
                        row()
                            .w_full()
                            .justify_between()
                            .child(to(t, "knowledge-mentions", "Mentions", Pane::Mentions))
                            .child(to(t, "knowledge-timeline", "Timeline", Pane::Timeline))
                            .child(to(t, "knowledge-note", "Markdown", Pane::Markdown)),
                    )
                    .child(line(t))
                    .child(t.heading("Connections"));
                browse::connections(g, t, note, page)
            }
            Pane::Mentions => browse::mentions(g, t, note, page),
            Pane::Timeline => browse::timeline(g, t, note, page),
            _ => {
                let source = if let Some((_, raw)) = g.graph.current_source(&note.path) {
                    raw
                } else {
                    page = page
                        .child(t.small("Note text only. The complete file is unavailable here."));
                    &note.body
                };
                page.child(source_view(t, source))
            }
        };
    }
    page = page.child(header(s, t));
    let tour = on_tour(s);
    let date = day(note);
    let links = browse::links(g, note);
    let is_first_day = tour && note.path == format!("Days/{}.md", s.day());
    if is_first_day || (tour && note.name == "Nadia Rahman") {
        page = page.child(familiar::progress(t, 3));
    }
    let title = t
        .look
        .display(
            day_title(note),
            if date.is_some() { 31. } else { 36. },
            t.ink,
        )
        .wrap_anywhere();
    if note.person {
        let index = familiar::example_people(s)
            .iter()
            .position(|p| p.name == note.name)
            .unwrap_or(0);
        page = page.child(
            row()
                .w_full()
                .center_y()
                .gap(14.)
                .child(familiar::avatar(t, &note.name, index, 52.))
                .child(title.w(0.).min_w(0.).grow(1.)),
        );
    } else {
        page = page.child(title);
    }
    if !note.aliases.is_empty() {
        page = page.child(
            t.small(format!("Also known as {}", note.aliases.join(", ")))
                .wrap_anywhere(),
        );
    }
    if is_first_day && links.iter().any(|(n, _)| n.name == "Nadia Rahman") {
        page = page.child(t.body("Your calendar and notes for the day, together."));
    }
    let prose = browse::prose(note);
    let editable = g.graph.current_source(&note.path).is_some();
    let mut showed_actions = false;
    let mut finish = (tour && note.person && !note.owner)
        .then(|| go(t, "knowledge-finish", "Finish tour  →", nav::exit_sample));
    if date.is_some()
        && let Some(entry) = daily(prose, &links)
    {
        page = page.child(entry.view(t, &links));
    } else {
        if note.person
            && let Some((evidence, rest)) = activity(t, prose)
        {
            if !rest.is_empty() {
                page = page.child(article(g, t, note, rest));
            } else if tour && note.name == "Nadia Rahman" {
                page = page.child(t.body("What would you like to remember about Nadia?"));
            }
            if editable {
                page = page.child(writing::actions(t, note));
                showed_actions = true;
            }
            if let Some(done) = finish.take() {
                page = page.child(
                    row()
                        .w_full()
                        .justify_between()
                        .child(go(t, "tour-checklist", "‹  My list", return_to_tour))
                        .child(done),
                );
            }
            if tour && note.name == "Nadia Rahman" {
                page = page.child(go(t, "tour-sources", "Explore sources  →", |s| {
                    s.navigate(Page::Sources);
                    Ok(())
                }));
            }
            page = page.child(evidence);
        } else if !prose.is_empty() {
            page = page.child(article(g, t, note, prose));
        }
        if !links.is_empty() {
            let mut related = section(t, "Linked notes");
            for (i, (n, _)) in links.iter().take(6).enumerate() {
                related = related.child(link(t, n, i, None));
            }
            if links.len() > 6 {
                related = related.child(to(
                    t,
                    "knowledge-show-mentions",
                    "See all mentions",
                    Pane::Mentions,
                ));
            }
            page = page.child(related);
        }
    }
    if editable && !showed_actions {
        page = page.child(writing::actions(t, note));
    }
    if folder.example.is_some() && !s.demo {
        page = page.child(t.small("Changes stay in this example."));
    }
    let footer = row()
        .w_full()
        .center_y()
        .justify_between()
        .child(to(
            t,
            "knowledge-connections",
            "Note details",
            Pane::Connections,
        ))
        .children(finish);
    page.child(line(t)).child(footer)
}

fn day(note: &Note) -> Option<NaiveDate> {
    note.date
        .as_deref()
        .filter(|d| *d == note.name)?
        .parse()
        .ok()
}

fn day_title(n: &Note) -> String {
    day(n)
        .map(|d| d.format("%A, %b %-d, %Y").to_string())
        .unwrap_or_else(|| n.name.clone())
}

pub(super) fn source_view(t: Theme, source: &str) -> El {
    text(source.to_owned())
        .font(TextStyle::new(14., 430.).mono().lh(21.))
        .color(t.ink)
        .w_full()
        .wrap_anywhere()
        .selectable(true)
}

// A displayed article is a suffix of the editable body. Keep task line
// numbers relative to that body, even after omitting a title or activity.
pub(super) fn article(g: &Session, t: Theme, note: &Note, prose: &str) -> El {
    let offset = g
        .graph
        .editable_body(&note.id)
        .ok()
        .and_then(|body| body.trim_end().strip_suffix(prose.trim_end()))
        .map(|prefix| prefix.matches('\n').count());
    let body = markdown::document(
        t,
        prose,
        markdown::Actions {
            line_offset: offset.unwrap_or(0),
            toggle: offset.map(|_| toggle_task as _),
            follow: Some(follow_link),
        },
    );
    if prose.contains('[')
        && let (done, total @ 1..) = markdown::progress(prose)
    {
        return col()
            .w_full()
            .gap(6.)
            .child(t.small(format!("{done} of {total} done")))
            .child(body);
    }
    body
}

fn toggle_task(s: &mut State, line: usize) -> Outcome {
    let g = &mut s.knowledge;
    let id = g.current().ok_or(GONE)?.id.clone();
    let body = markdown::toggled(g.graph.editable_body(&id)?, line).ok_or(GONE)?;
    writing::edit_task(g, &id, &body)
}

// Match only destinations already resolved by the graph for this note.
// A display alias, external URI or unresolved path never becomes a file read.
pub(super) fn follow_link(s: &mut State, target: &str) -> Outcome {
    let g = &mut s.knowledge;
    let note = g.current().ok_or(GONE)?;
    let target = target.split('#').next().unwrap_or_default().to_lowercase();
    let target = target.strip_suffix(".md").unwrap_or(&target);
    let mut matching = g.graph.notes.iter().filter(|n| {
        let path = n.path.to_lowercase();
        let path = path.strip_suffix(".md").unwrap_or(&path);
        path == target || (!target.contains('/') && path.rsplit('/').next() == Some(target))
    });
    let Some(dest) = matching.next() else {
        return Err("No matching note in this folder.".into());
    };
    if matching.next().is_some()
        || !(g
            .graph
            .mentions
            .iter()
            .any(|m| m.from == note.id && m.to == dest.id)
            || g.graph
                .connections
                .iter()
                .any(|c| c.from == note.id && c.to == dest.id))
    {
        return Err("Check this link in the original note.".into());
    }
    let id = dest.id.clone();
    g.follow(&id)
}

fn section(t: Theme, title: &str) -> El {
    col()
        .w_full()
        .gap(0.)
        .child(
            text(title.to_uppercase())
                .font(TextStyle::new(12., 650.).tracking(1.2))
                .color(t.quiet)
                .pb(9.),
        )
        .child(line(t))
}

fn link(t: Theme, note: &Note, i: usize, when: Option<&str>) -> El {
    let title = day_title(note);
    let id = note.id.clone();
    let mut button = row()
        .w_full()
        .key(format!("knowledge-follow-{i}"))
        .role("button")
        .label(title.clone())
        .focusable(true)
        .center_y()
        .min_h(54.)
        .py(7.)
        .gap(12.)
        .press(t.tint)
        .hover(t.tint.alpha(0.6));
    if note.person {
        button = button.child(familiar::avatar(t, &note.name, i, 36.));
    } else if let Some(time) = when {
        button = button.child(labelled(time, 14., 500., t.quiet));
    }
    col()
        .w_full()
        .child(
            button
                .child(
                    labelled(title, 17., 550., t.accent)
                        .w(0.)
                        .min_w(0.)
                        .grow(1.)
                        .wrap_anywhere(),
                )
                .child(labelled("›", 24., 450., t.accent).pr(4.))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    s.notice = s.knowledge.follow(&id).err().unwrap_or_default();
                    tx.scroll_to_instant("scroll-Knowledge", 0., 0.);
                }),
        )
        .child(line(t))
}

// Recognize only the graph writer's day format. Unknown text stays
// selectable as written. The complete source remains available on every note.
type Links<'a> = [(&'a Note, &'static str)];
struct Day<'a> {
    owner: usize,
    people: Vec<usize>,
    events: Vec<(usize, &'a str)>,
    prose: Vec<&'a str>,
}

fn daily<'a>(body: &'a str, links: &Links<'_>) -> Option<Day<'a>> {
    // A custom day (including backlinks, repeated links or aliases) falls
    // back to the original text and the ordinary list of resolved links.
    if links.len() > 128 {
        return None;
    }
    let mut used = std::collections::HashSet::new();
    let mut lookup = |line: &str| {
        let inner = line.strip_prefix("[[")?.strip_suffix("]]")?;
        let (target, alias) = inner
            .split_once('|')
            .map_or((inner, None), |(path, label)| (path, Some(label)));
        let index = links.iter().position(|(n, label)| {
            let path = n.path.strip_suffix(".md").unwrap_or(&n.path);
            *label == "In this note"
                && (path == target || path.rsplit('/').next() == Some(target))
                && alias.is_none_or(|title| {
                    n.name == title || n.name.starts_with(&format!("{title} · "))
                })
        })?;
        used.insert(index).then_some(index)
    };
    let mut lines = body.lines();
    let owner = lookup(lines.next()?)?;
    if !links[owner].0.owner {
        return None;
    }
    let mut entry = Day {
        owner,
        people: vec![],
        events: vec![],
        prose: vec![],
    };
    let mut section = "";
    for line in lines {
        match line {
            "## People" | "## On my calendar" | "## What matters today" => section = line,
            "" => (),
            _ if section == "## People" && line.starts_with("- [[") => {
                let i = lookup(line.strip_prefix("- ")?)?;
                if !links[i].0.person {
                    return None;
                }
                entry.people.push(i);
            }
            _ if section == "## On my calendar" && line.starts_with("- ") => {
                let (time, target) = line.strip_prefix("- ")?.split_once(" · ")?;
                let i = lookup(target)?;
                if time.len() > 12 || links[i].0.person {
                    return None;
                }
                entry.events.push((i, time));
            }
            _ if line.starts_with('#') => return None,
            _ => entry.prose.push(line),
        }
    }
    (entry.people.len() + entry.events.len() + 1 == links.len()).then_some(entry)
}

impl Day<'_> {
    fn view(&self, t: Theme, links: &Links<'_>) -> El {
        let mut body = col().w_full().gap(20.);
        let prose = self.prose.join("\n");
        if !prose.trim().is_empty() {
            body = body.child(markdown::render(t, prose.trim()));
        }
        if !self.people.is_empty() {
            let mut people = section(t, "People");
            for &i in &self.people {
                people = people.child(link(t, links[i].0, i, None));
            }
            body = body.child(people);
        }
        if !self.events.is_empty() {
            let mut events = section(t, "On my calendar");
            for &(i, when) in &self.events {
                events = events.child(link(t, links[i].0, i, Some(when)));
            }
            body = body.child(events);
        }
        body.child(section(t, "My note").child(link(t, links[self.owner].0, self.owner, None)))
    }
}

fn activity(t: Theme, prose: &str) -> Option<(El, &str)> {
    let (header, rest) = prose.split_once("\n\n")?;
    let dates = header.strip_prefix("Sampled activity over 30 calendar days · ")?;
    let (start, end) = dates.split_once(" through ")?;
    let start = start.parse::<NaiveDate>().ok()?;
    let end = end.parse::<NaiveDate>().ok()?;
    if (end - start).num_days() != 29 {
        return None;
    }
    let (list, after) = rest.split_once("\n\n").unwrap_or((rest, ""));
    let mut activity = section(
        t,
        &format!(
            "Activity  ·  {} – {}",
            start.format("%b %-d"),
            end.format("%b %-d, %Y")
        ),
    );
    for entry in list.lines() {
        let (label, value) = entry.strip_prefix("- ")?.rsplit_once(" · ")?;
        let label = match label {
            "Apple Calendar invitations" | "Google Calendar invitations" => label,
            "Gmail sent directly to this person" => "Gmail sent directly",
            "Apple Mail · sent" => "Apple Mail sent",
            "Mail · received" => "Mail received",
            "Messages · sent" => "Messages sent",
            "Messages · received" => "Messages received",
            _ => return None,
        };
        let (count, unit) = value.split_once(' ')?;
        if !matches!(count.parse::<u8>(), Ok(1..=30)) || !matches!(unit, "day" | "days") {
            return None;
        }
        activity = activity.child(
            row()
                .w_full()
                .min_h(37.)
                .center_y()
                .gap(8.)
                .child(labelled(label, 15., 450., t.ink).w(0.).grow(1.).wrap())
                .child(labelled(value, 15., 610., t.ink)),
        );
    }
    let footer =
        "Each source counts distinct days. Days may overlap. Invitations don’t confirm attendance.";
    let after = if let Some(rest) = after.strip_prefix(footer) {
        activity = activity.child(
            t.small("The same day can appear in more than one row. Invitations don’t confirm attendance.")
                .pt(6.),
        );
        rest
    } else {
        after
    };
    Some((activity, after.trim()))
}
