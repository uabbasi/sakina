//! Built-in tour data never opens a personal folder or provider.
use super::*;

pub(super) struct Story {
    pub owner: &'static str,
    pub role: &'static str,
    pub text: &'static str,
    source: &'static str,
    pub places: [&'static str; 4],
    pub concepts: [(&'static str, &'static str); 8],
    pub page: usize,
    topic: &'static str,
    tag: &'static str,
    entries: [(&'static str, &'static str); 4],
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
        Look::Still | Look::Rhythm | Look::Compass => Story {
            owner: "Mina Shah",
            role: "Neighborhood supper host",
            places: [
                "Alder Street Bakery",
                "Courtyard kitchen",
                "Maple allotments",
                "The long table",
            ],
            concepts: [
                (
                    "Layering flavor",
                    "Warm spices in the oil before adding stock. Compare the aroma before and after.",
                ),
                (
                    "Fermentation",
                    "Mira feeds the starter after breakfast and marks the rise on the jar.",
                ),
                (
                    "Seasonality",
                    "The herb stall sells a different mint each month. Keep the variety on the shopping list.",
                ),
                (
                    "Blind tasting",
                    "Use identical cups and vary the tasting order to check whether the first sip wins.",
                ),
                (
                    "Texture",
                    "A partly blended soup keeps some bite without adding cream.",
                ),
                (
                    "Hydration",
                    "Weigh flour and water separately when sharing a starter recipe.",
                ),
                (
                    "Food waste",
                    "Set aside mint stems for the stock and keep the tops for serving.",
                ),
                (
                    "Acidity",
                    "A little lemon can change how salty a spoonful tastes. Test before seasoning again.",
                ),
            ],
            source: "Sakina kitchen notes · CC0",
            page: 5,
            topic: "Try the lemon test",
            tag: "supper",
            entries: [
                ("16:50", "Rinse the lentils and start the stock"),
                ("17:20", "Bring a starter jar for Mira"),
                ("17:45", "Put the lemon wedges in a separate bowl"),
                ("18:15", "Ask the table which version they prefer"),
            ],
            text: include_str!("../../assets/tour/Supper for six.txt"),
            file: "Supper for six.pdf",
            pdf: include_bytes!("../../assets/tour/Supper for six.pdf"),
            project: "Neighborhood supper",
            group: "The shared kitchen",
            place: "Alder Street Market",
            question: "How does lemon change the soup?",
            message: "I’ll bring sourdough. Can you set aside one bowl before adding the lemon?",
            notes: [
                (
                    "Kitchen timeline",
                    "Soften the onions while the lentils rinse. Warm the bowls before serving.\n\n> [!TIP]\n> The pot needs half an hour to cool. Set the table while it rests.",
                ),
                (
                    "The bread swap",
                    "Mira has a rye starter to share. Save two slices for tomorrow.\n\n> [!TIP]\n> The starter doubles overnight. Borrow a jar from Mira and mark the level with tape.",
                ),
                (
                    "Market list",
                    "Look for mint with firm stems. Buy the lemons loose.\n\n> [!TIP]\n> Six bowls last time, and we finished the pot. Double the stock if the neighbors stay.",
                ),
                (
                    "Taste test",
                    "Compare two spoonfuls of soup. Add a drop of lemon to the second one.\n\n> [!TIP]\n> Serve the bowls in a different order on each side of the table.",
                ),
            ],
        },
        Look::Pace => Story {
            owner: "Rafi Costa",
            role: "Product lead at Relay",
            places: [
                "Relay Studio",
                "Riverside Station",
                "Test room B",
                "Harbor coworking",
            ],
            concepts: [
                (
                    "First impressions",
                    "Watch what a new visitor tries before offering directions.",
                ),
                (
                    "Recall bias",
                    "Compare what testers remember doing with the taps in the session notes.",
                ),
                (
                    "Conversion rate",
                    "Count completed signups against the 84 people who started, then against all 120 visitors.",
                ),
                (
                    "Draft recovery",
                    "Preserve the invite when someone leaves to fetch a code. Clear it on completion.",
                ),
                (
                    "Usability testing",
                    "Give someone a real goal. Stay quiet and write down where they hesitate.",
                ),
                (
                    "Context switching",
                    "An email code sends the tester out of the browser. What should they find on return?",
                ),
                (
                    "Cohorts",
                    "Separate first visits from second attempts to avoid counting a retry as a new person.",
                ),
                (
                    "Stop rule",
                    "Decide when to end the trial before looking at the results.",
                ),
            ],
            source: "18F · CC0",
            page: 30,
            topic: "Plan a usability test",
            tag: "launch",
            entries: [
                ("09:45", "Send a fresh test link to Nadia"),
                ("10:15", "Record the handoff to Mail"),
                ("11:30", "Compare new and returning signups"),
                ("15:00", "Write the stop rule before rollout"),
            ],
            text: include_str!("../../assets/tour/18F method cards.txt"),
            file: "18F method cards.pdf",
            pdf: include_bytes!("../../assets/tour/18F method cards.pdf"),
            project: "First hundred customers",
            group: "Relay Product Team",
            place: "Pier Nine Studio",
            question: "Why did half the testers leave?",
            message: "I switched to Mail for the code and lost the form. Can we keep the draft?",
            notes: [
                (
                    "Launch runbook",
                    "Start with a fresh invite on a phone. Keep the browser open during the call.\n\n> [!TIP]\n> A clean browser and an existing session follow different paths. Try both before the review.",
                ),
                (
                    "Beta interviews",
                    "Mira recorded five interviews. Three people tried to paste an expired code.\n\n> [!TIP]\n> Ask the tester to narrate the last thing they expected to happen. Leave the screen untouched.",
                ),
                (
                    "Invite funnel",
                    "Of 120 visitors, 84 started signup. Only 42 reached a workspace.\n\n> [!TIP]\n> Half the people who started made it through. Count completed workspaces per invite, too.",
                ),
                (
                    "Draft experiment",
                    "Save the form locally and compare successful invites next week.\n\n> [!TIP]\n> Run one change at a time. A faster signup means little if nobody returns tomorrow.",
                ),
            ],
        },
        Look::Folio => Story {
            owner: "Iris Bell",
            role: "Field biology student",
            places: [
                "Glasshouse East",
                "Shaded bench",
                "Museum herbarium",
                "Campus library",
            ],
            concepts: [
                (
                    "Sampling effort",
                    "Use equal observation windows so counts can be compared across leaves.",
                ),
                (
                    "Microclimate",
                    "The bench lip shades leaf B. Record light with each count.",
                ),
                (
                    "Mutualism",
                    "An ant may take honeydew and defend an aphid. Look for evidence of both actions.",
                ),
                (
                    "Retrieval practice",
                    "Try drawing the network from memory before checking your notes.",
                ),
                (
                    "Detection bias",
                    "Aphids under leaves are easy to miss when you only check the top.",
                ),
                (
                    "Leaf galls",
                    "Some aphids induce growths on a host plant. Compare the forms in the paper.",
                ),
                (
                    "Energy flow",
                    "An arrow from a plant to an aphid shows where the consumer gets its energy.",
                ),
                (
                    "Phylogeny",
                    "A branching tree describes ancestry. Compare that with the feeding links in a food web.",
                ),
            ],
            source: "PLOS ONE · CC0",
            page: 4,
            topic: "Read the aphid family tree",
            tag: "ecology",
            entries: [
                ("09:50", "Collect a hand lens from the lab"),
                ("10:10", "Photograph both sides of leaf B"),
                ("10:25", "Count ant visits for three minutes"),
                ("16:00", "Sketch the food web without looking"),
            ],
            text: include_str!("../../assets/tour/Aphid family trees.txt"),
            file: "Aphid family trees.pdf",
            pdf: include_bytes!("../../assets/tour/Aphid family trees.pdf"),
            project: "Greenhouse survey",
            group: "Field Biology Club",
            place: "North Garden",
            question: "Which way does the arrow point?",
            message: "I drew the aphid arrow backwards again. Can we compare sketches before lab?",
            notes: [
                (
                    "Field protocol",
                    "Observe each leaf for the same amount of time. Record the light and location.\n\n> [!TIP]\n> Use the same three leaves each visit. Note the temperature before opening the greenhouse door.",
                ),
                (
                    "Leaf journal",
                    "Mira spotted a cluster of aphids under the mint on the shaded bench.\n\n> [!TIP]\n> Leaf A is in full light. Leaf B sits under the bench lip. Turn each over without brushing the stem.",
                ),
                (
                    "Food web",
                    "Draw arrows from food to consumer. Follow energy from mint to aphids to ladybirds.\n\n> [!TIP]\n> An ant takes honeydew from an aphid. That interaction needs a different label from predation.",
                ),
                (
                    "Recall exercise",
                    "Close the field guide. Sketch three species and explain each arrow from memory.\n\n> [!TIP]\n> Draw the first sketch in pencil. Add corrections in blue so the mistakes stay visible.",
                ),
            ],
        },
    }
}
const PEOPLE: [&str; 4] = ["Mira Chen", "Theo Banks", "Leila Noor", "Ren Silva"];
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
pub(super) fn is_person(name: &str) -> bool {
    name == "Nadia Rahman" || PEOPLE.contains(&name)
}

fn related(story: &Story, i: usize) -> [(&'static str, &'static str, String); 3] {
    let project = story.project;
    let name = PEOPLE[i];
    let title = story.notes[i].0;
    let site = story.places[i];
    let (topic, detail) = story.concepts[i];
    let (second, context) = story.concepts[i + 4];
    let other = story.concepts[(i + 1) % 4].0;
    [
        (
            "Places",
            site,
            format!(
                "Meet [[{name}]] here for [[{project}]].\n\nBring [[{title}]] and compare notes on [[{topic}]]."
            ),
        ),
        (
            "Concepts",
            topic,
            format!(
                "{detail}\n\nDiscuss with [[{name}]] at [[{site}]]. See [[{second}]] and [[{title}]].\n\nPart of [[{project}]]."
            ),
        ),
        (
            "Concepts",
            second,
            format!("{context}\n\nCompare [[{topic}]] with [[{other}]] in [[{title}]]."),
        ),
    ]
}

pub(crate) fn populate(s: &mut State) {
    notes::watch::sample(s);
    let story = story(s.onboarding.look());
    for (i, (name, detail)) in story.notes.iter().enumerate() {
        let next = story.notes[(i + 1) % 4].0;
        let person = PEOPLE[i];
        let concept = story.concepts[i].0;
        let site = story.places[i];
        let (time, task) = story.entries[i];
        let day = s.day();
        let tag = story.tag;
        let project = story.project;
        let file = story.file;
        let page = story.page;
        let marker = if i % 2 == 0 { "@" } else { "⏰ " };
        let body = format!(
            "---\ntags: [{tag}, fieldnotes]\naliases: [{tag} brief {}]\nproject: {project}\nowner: {}\n---\n# {name}\n\n{detail}\n\n## Next step\n\n- [ ] {task} {marker}{day} {time}\n\n## References\n\n[[{person}]] · [[{next}]] · [[{concept}]] · [[{site}]]\n\n[[{file}#page={page}|{}]]\n",
            i + 1,
            story.owner,
            story.topic
        );
        s.notes.push(sakina_planner::Note {
            path: format!("Notebook/{name}.md"),
            modified: s.now - i as i64 - 1,
            body,
        });
    }
    s.notes.push(sakina_planner::Note {
        path: "Inbox/From Nadia.md".into(),
        modified: s.now - 10,
        body: format!(
            "# From Nadia\n\n{}\n\n[[Nadia Rahman]] · [[{}]]",
            story.message, story.notes[0].0
        ),
    });
    let mut plan = format!(
        "# {}\n\n**{}** · {}\n\n{}\n\n## Monday, November 23\n\n| Time | Plan | Notes |\n| --- | --- | --- |\n",
        story.project, story.owner, story.role, story.question
    );
    for (i, (time, task)) in story.entries.iter().enumerate() {
        plan.push_str(&format!("| {time} | {task} | [[{}]] |\n", story.notes[i].0));
    }
    plan.push_str(&format!(
        "\n## Reading\n\n[[{}#page={}|{}]] · {}\n\n[[From Nadia]]\n",
        story.file, story.page, story.topic, story.source
    ));
    s.notes.push(sakina_planner::Note {
        path: format!("Plans/{}.md", story.project),
        modified: s.now - 11,
        body: plan,
    });
    for i in 0..story.notes.len() {
        for (folder, title, text) in related(&story, i) {
            s.notes.push(sakina_planner::Note {
                path: format!("{folder}/{title}.md"),
                modified: s.now - 20 - i as i64,
                body: format!("# {title}\n\n{text}"),
            });
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux")))]
    for (i, name) in PEOPLE.iter().enumerate() {
        s.notes.push(sakina_planner::Note {
            path: format!("People/{name}.md"),
            modified: s.now - 11 - i as i64,
            body: format!(
                "# {name}\n\nSee [[{}]] with [[Nadia Rahman]].",
                story.notes[i].0
            ),
        });
    }
}

pub(super) fn guide(s: &State, t: Theme) -> El {
    let story = story(s.onboarding.look());
    t.card()
        .child(t.small(format!("{}   /   {}", story.owner, story.role)))
        .child(t.look.display(story.question, 23., t.ink).wrap())
        .child(
            row()
                .w_full()
                .gap(6.)
                .flex_wrap()
                .child(t.button("tour-plan", story.project, move |s| {
                    notes::desk::open_path(s, &format!("Plans/{}.md", story.project))
                }))
                .child(t.button("tour-pdf", story.topic, move |s| {
                    notes::attachment::open_page(s, story.file, story.page - 1)
                })),
        )
        .child(t.small(format!(
            "{}  ·  {}  ·  {} pages",
            story.file,
            story.source,
            story.text.lines().count()
        )))
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
pub(super) fn show_project(s: &mut State) -> Outcome {
    knowledge::start::sample_entity(s, story(s.onboarding.look()).project)?;
    s.onboarding.tour_step = 4;
    s.map = Some(network::Map::Whole);
    Ok(())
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
                .child(t.small("MAIL    /    NADIA RAHMAN"))
                .child(t.body(story.message))
                .child(t.button("tour-letter", "Open message note", |s| {
                    notes::desk::open_path(s, "Inbox/From Nadia.md")
                })),
        );
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    let page = page.child(t.button(
        "tour-network",
        format!("Explore {}", story.project),
        show_project,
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
    let old = root
        .read("Me.md")
        .map_err(message)?
        .ok_or("Missing example profile.")?;
    let raw = std::str::from_utf8(&old).map_err(message)?;
    let (_, id) = raw
        .rsplit_once("<!-- sakina-id:")
        .ok_or("Missing example identity.")?;
    let profile = format!(
        "# {}\n\n{} · [[{}]]\n\n{}\n\nThis week, help [[Juniper Studio]] set up for [[Science night]] at [[Harbor School]]. Check the [[Travel fund]] before booking the family trip.\n\n## Connections\n\n- Member of [[{}]]\n- Works on [[{}]]\n\n<!-- sakina-id:{id}",
        story.owner, story.role, story.place, story.question, story.group, story.project
    );
    root.replace("Me.md", Some(&old), profile.as_bytes())
        .map_err(message)?;
    let project = story.project;
    let group = story.group;
    let place = story.place;
    write(
        "Groups",
        group,
        format!(
            "We meet at [[{place}]] to work on [[{project}]].\n\n## Connections\n\n- Works on [[{project}]]\n- Meets at [[{place}]]"
        ),
    )?;
    write(
        "Places",
        place,
        format!("Meeting point for [[{group}]]. [[Theo Banks]] will open the room."),
    )?;
    let source = story.file.trim_end_matches(".pdf");
    write(
        "Sources",
        source,
        format!("{} · page {}\n\n{}", story.topic, story.page, story.source),
    )?;
    write(
        "Projects",
        project,
        format!(
            "{}\n\n[[Nadia Rahman]] asked us to compare notes.\n\n## Connections\n\n- Cites [[{source}]]\n- Explores [[{}]]\n\n## Notes\n\n{}",
            story.question,
            story.concepts[0].0,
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
        let site = story.places[i];
        let topic = story.concepts[i].0;
        let second = story.concepts[i + 4].0;
        for (folder, title, body) in related(story, i) {
            write(folder, title, body)?;
        }
        let other = PEOPLE[(i + 1) % 4];
        write(
            "People",
            name,
            format!(
                "Keeping [[{title}]] up to date with [[{other}]]. Meet at [[{site}]] to discuss [[{topic}]].\n\n## Connections\n\n- Member of [[{group}]]\n- Works on [[{project}]]\n- Friend of [[Nadia Rahman]]"
            ),
        )?;
        write(
            "Notes",
            title,
            format!(
                "{body}\n\nFrom [[{name}]] at [[{site}]]. Compare [[{topic}]] and [[{second}]].\n\nSee [[{}]].\n\n## Connections\n\n- Part of [[{project}]]\n- Explores [[{topic}]]",
                story.notes[(i + 1) % 4].0
            ),
        )?;
    }
    Ok(())
}

pub(super) fn checklist(s: &State, t: Theme) -> El {
    let (hint, ready) = match t.look {
        Look::Still | Look::Rhythm | Look::Compass => (
            "Check what’s in the pantry. Nadia’s note explains when to add the lemon.",
            "Groceries sorted. Time to cook.",
        ),
        Look::Pace => (
            "Check off a launch task. Nadia’s note has feedback from a customer.",
            "Ready for the first demo.",
        ),
        Look::Folio => (
            "Check off an item as you pack. Nadia’s note has a study tip.",
            "Field kit ready. Time for lab.",
        ),
    };
    let done = s.notes.first().is_some_and(|n| {
        let (complete, total) = markdown::progress(&n.body);
        complete == total && total > 0
    });
    let sheet = col()
        .w_full()
        .max_w(620.)
        .gap(14.)
        .child(if done {
            t.body(ready).key("sample-ready")
        } else {
            t.body(hint)
        })
        .child(notes::tour(s, t));
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
    let sheet = sheet
        .child(rune::rule(1., t.line).w_full())
        .child(familiar::highlights(s, &familiar::example_people(s), t));
    col().w_full().items_center().child(sheet)
}

fn go(s: &mut State, tx: &mut Tx, step: usize) -> Outcome {
    if !s.demo || has_draft(s) {
        return Err("Finish your draft first.".into());
    }
    tx.blur();
    tx.instant();
    match step {
        1 | 2 => {
            s.navigate(Page::Today);
        }
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
        3 => knowledge::start::sample_person(s)?,
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
        4 if s.onboarding.tour_step == 5 && s.knowledge.attached() => {
            s.navigate(Page::Knowledge);
            s.map = Some(network::Map::Whole);
        }
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
        4 => show_project(s)?,
        #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux")))]
        3 => notes::desk::open_path(s, "Nadia Rahman.md")?,
        #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux")))]
        4 => s.navigate(Page::Tasks),
        5 => s.navigate(Page::Sources),
        _ => return nav::exit_sample(s),
    }
    s.onboarding.tour_step = step;
    tx.scroll_to_instant(scroll_key(s), 0., 0.);
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
pub(crate) fn tour_graph(s: &mut State) {
    onboarding::campus(s);
    s.notice = show_project(s).err().unwrap_or_default();
}

pub(crate) fn tour_sources(s: &mut State) {
    onboarding::campus(s);
    s.notice = go(s, &mut Tx::default(), 5).err().unwrap_or_default();
}

pub(super) fn navigation(s: &State, t: Theme, compact: bool) -> Option<El> {
    if !s.demo || s.panel.from.is_some() || has_draft(s) || s.preview.is_some() {
        return None;
    }
    let step = s.onboarding.tour_step.max(1);
    let guided = match s.page {
        Page::Today => step <= 2,
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
        Page::Knowledge => (step == 3 || step == 4) && s.knowledge.attached(),
        #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux")))]
        Page::Notes => step == 3,
        #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux")))]
        Page::Tasks => step == 4,
        Page::Sources => step == 5,
        _ => false,
    };
    if !guided {
        if s.page == Page::Settings {
            return None;
        }
        return Some(
            row().px(12.).child(
                t.action(
                    "resume-tour",
                    format!("‹  Return to tour   ·   {step} of 5"),
                    move |s, tx| go(s, tx, step),
                )
                .fill(t.bg)
                .shrink()
                .min_w(0.),
            ),
        );
    }
    let fourth = if cfg!(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "linux"
    )) {
        "Graph"
    } else {
        "Tasks"
    };
    let names = ["Today", "Checklist", "Linked note", fourth, "Sources"];
    let mut bar = row()
        .w_full()
        .center_y()
        .gap(6.)
        .py(4.)
        .px(if compact { 8. } else { 32. })
        .border_sides([0., 0., 1., 0.], t.line);
    if step > 1 {
        let key = if step == 2 {
            "sample-back"
        } else if step == 3 {
            "tour-checklist"
        } else {
            "tour-back"
        };
        bar = bar.child(
            t.action(key, "‹  Back", move |s, tx| go(s, tx, step - 1))
                .min_h(controls::HEIGHT)
                .px(8.)
                .fill(t.bg),
        );
    }
    let label = if compact {
        format!("Tour {step}/5")
    } else {
        format!("Tour   {step} of 5     ·     {}", names[step - 1])
    };
    let next = if step == 5 {
        "Finish tour".to_owned()
    } else if compact {
        format!("Next · {}  →", names[step])
    } else {
        format!("Next   ·   {}  →", names[step])
    };
    let key = [
        "sample-people",
        "sample-look",
        "tour-graph",
        "tour-sources",
        "knowledge-finish",
    ][step - 1];
    Some(
        bar.flex_wrap()
            .child(
                labelled(label, 14., 580., t.ink)
                    .w(0.)
                    .min_w(if compact { 70. * text_scale() } else { 0. })
                    .grow(1.)
                    .wrap(),
            )
            .child(t.primary(key, &next, move |s, tx| go(s, tx, step + 1))),
    )
}
