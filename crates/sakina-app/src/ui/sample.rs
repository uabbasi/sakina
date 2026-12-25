//! Built-in tour data never opens a personal folder or provider.
use super::*;

pub(super) struct Story {
    pub file: &'static str,
    pub pdf: &'static [u8],
    pub project: &'static str,
    group: &'static str,
    place: &'static str,
    question: &'static str,
    message: &'static str,
    pub notes: [(&'static str, &'static str); 4],
}

pub(super) fn story(look: Look) -> Story {
    match look {
        Look::Still => Story {
            file: "A table for six.pdf",
            pdf: include_bytes!("../../assets/tour/A table for six.pdf"),
            project: "Sunday suppers",
            group: "The shared kitchen",
            place: "Alder Street Market",
            question: "How does lemon change the soup?",
            message: "I’ll bring sourdough. Can you set aside one bowl before adding the lemon?",
            notes: [
                (
                    "Kitchen timeline",
                    "Soften the onions while the lentils rinse. Warm the bowls before serving.",
                ),
                (
                    "The bread swap",
                    "Mira has a rye starter to share. Save two slices for tomorrow.",
                ),
                (
                    "Market list",
                    "Look for mint with firm stems. Buy the lemons loose.",
                ),
                (
                    "Taste test",
                    "Compare two spoonfuls of soup. Add a drop of lemon to the second one.",
                ),
            ],
        },
        Look::Pace => Story {
            file: "The missing invite.pdf",
            pdf: include_bytes!("../../assets/tour/The missing invite.pdf"),
            project: "First hundred customers",
            group: "Relay Product Team",
            place: "Pier Nine Studio",
            question: "Why did half the testers leave?",
            message: "I switched to Mail for the code and lost the form. Can we keep the draft?",
            notes: [
                (
                    "Launch runbook",
                    "Start with a fresh invite on a phone. Keep the browser open during the call.",
                ),
                (
                    "Beta interviews",
                    "Mira recorded five interviews. Three people tried to paste an expired code.",
                ),
                (
                    "Invite funnel",
                    "Of 120 visitors, 84 started signup. Only 42 reached a workspace.",
                ),
                (
                    "Draft experiment",
                    "Save the form locally and compare successful invites next week.",
                ),
            ],
        },
        Look::Folio => Story {
            file: "The greenhouse web.pdf",
            pdf: include_bytes!("../../assets/tour/The greenhouse web.pdf"),
            project: "Greenhouse survey",
            group: "Field Biology Club",
            place: "North Garden",
            question: "Which way does the arrow point?",
            message: "I drew the aphid arrow backwards again. Can we compare sketches before lab?",
            notes: [
                (
                    "Field protocol",
                    "Observe each leaf for the same amount of time. Record the light and location.",
                ),
                (
                    "Leaf journal",
                    "Mira spotted a cluster of aphids under the mint on the shaded bench.",
                ),
                (
                    "Food web",
                    "Draw arrows from food to consumer. Follow energy from mint to aphids to ladybirds.",
                ),
                (
                    "Recall exercise",
                    "Close the field guide. Sketch three species and explain each arrow from memory.",
                ),
            ],
        },
    }
}
const PEOPLE: [&str; 4] = ["Mira Chen", "Theo Banks", "Leila Noor", "Ren Silva"];
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
pub(super) fn is_person(name: &str) -> bool {
    name == "Jamie Lee" || PEOPLE.contains(&name)
}

pub(crate) fn populate(s: &mut State) {
    notes::watch::sample(s);
    let story = story(s.onboarding.look());
    for (i, (name, detail)) in story.notes.iter().enumerate() {
        let next = story.notes[(i + 1) % 4].0;
        let person = PEOPLE[i];
        s.notes.push(sakina_planner::Note{
            path:format!("Notebook/{name}.md"), modified:s.now-i as i64-1,
            body:format!("---\ntags: [fieldnotes, {}]\naliases: [Brief {}]\n---\n# {name}\n\n{detail}\n\n## References\n\n[[{person}]] · [[{next}]] · [[{}]]\n",s.onboarding.look().label().to_lowercase(),i+1,story.file),
        });
    }
    s.notes.push(sakina_planner::Note {
        path: "Inbox/From Jamie.md".into(),
        modified: s.now - 10,
        body: format!(
            "# From Jamie\n\n{}\n\n[[Jamie Lee]] · [[{}]]",
            story.message, story.notes[0].0
        ),
    });
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux")))]
    for (i, name) in PEOPLE.iter().enumerate() {
        s.notes.push(sakina_planner::Note {
            path: format!("People/{name}.md"),
            modified: s.now - 11 - i as i64,
            body: format!(
                "# {name}\n\nSee [[{}]] with [[Jamie Lee]].",
                story.notes[i].0
            ),
        });
    }
}

pub(super) fn guide(s: &State, t: Theme) -> El {
    let story = story(s.onboarding.look());
    t.card()
        .child(t.small("OPEN GUIDE    /    PDF    ·    2 pages    ·    CC0"))
        .child(t.look.display(story.question, 22., t.ink).wrap())
        .child(t.button("tour-pdf", story.file, move |s| {
            notes::attachment::open(s, story.file)
        }))
}

pub(super) fn sources(s: &State, t: Theme) -> El {
    let story = story(s.onboarding.look());
    let page = col()
        .w_full()
        .max_w(740.)
        .gap(14.)
        .child(t.look.display("Sources", 30., t.ink))
        .child(t.small("Sample records only. Follow a source to its note, guide or people."))
        .child(guide(s, t))
        .child(
            t.card()
                .child(t.small(format!(
                    "CALENDAR    /    {}",
                    s.time(s.data.events[0].start)
                )))
                .child(t.heading(&s.data.events[0].title))
                .child(t.body(story.place))
                .child(t.button("tour-event", "Open checklist", |s| notes::open(s, 0))),
        )
        .child(
            t.card()
                .child(t.small("MAIL    /    JAMIE LEE"))
                .child(t.body(story.message))
                .child(t.button("tour-letter", "Open message note", |s| {
                    notes::desk::open_path(s, "Inbox/From Jamie.md")
                })),
        );
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    let page = page.child(t.button(
        "tour-network",
        format!("Explore {}", story.project),
        move |s| knowledge::start::sample_entity(s, story.project),
    ));
    page.child(t.heading(format!("{}   ·   {}", story.project, story.group)))
        .children(story.notes.into_iter().enumerate().map(|(i, (name, _))| {
            t.button(format!("tour-ref-{i}"), name, move |s| {
                notes::desk::open_path(s, &format!("Notebook/{name}.md"))
            })
        }))
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
pub(super) fn graph_files(temp: &tempfile::TempDir, story: &Story) -> Outcome {
    let root = sakina_storage::Folder::open(temp.path()).map_err(message)?;
    let write = |folder: &str, title: &str, body: String| -> Outcome {
        let md = format!(
            "# {title}\n\n{body}\n\n<!-- sakina-id: {} -->\n",
            uuid::Uuid::new_v4()
        );
        root.child(folder, true)
            .map_err(message)?
            .replace(&format!("{title}.md"), None, md.as_bytes())
            .map_err(message)
    };
    let project = story.project;
    let group = story.group;
    let place = story.place;
    write(
        "Groups",
        group,
        format!(
            "We meet at [[{place}]] to work on [[{project}]].\n\n## Connections\n\n- Works on [[{project}]]"
        ),
    )?;
    write(
        "Places",
        place,
        format!("Meeting point for [[{group}]]. [[Theo Banks]] will open the room."),
    )?;
    write(
        "Notes",
        project,
        format!(
            "{}\n\n[[Jamie Lee]] asked us to compare notes.\n\n{}",
            story.question,
            story
                .notes
                .iter()
                .map(|(n, _)| format!("- [[{n}]]"))
                .collect::<Vec<_>>()
                .join("\n")
        ),
    )?;
    for (i, name) in PEOPLE.iter().enumerate() {
        let (title, body) = story.notes[i];
        let other = PEOPLE[(i + 1) % 4];
        write(
            "People",
            name,
            format!(
                "Keeping [[{title}]] up to date with [[{other}]].\n\n## Connections\n\n- Member of [[{group}]]\n- Works on [[{project}]]\n- Friend of [[Jamie Lee]]"
            ),
        )?;
        write(
            "Notes",
            title,
            format!(
                "{body}\n\nFrom [[{name}]] at [[{place}]].\n\nSee [[{project}]] and [[{}]].",
                story.notes[(i + 1) % 4].0
            ),
        )?;
    }
    Ok(())
}
