//! Health in the browser uses the same bounded home summary and artwork as the app.
use super::*;

#[derive(Default)]
pub(super) struct Draft {
    tab: usize,
    pub mood: String,
    pub activities: Vec<String>,
    pub confirm: Option<i64>,
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn word(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}

fn line(name: impl Into<String>, size: f32, color: Color) -> El {
    text(name.into())
        .font(TextStyle::new(size, if size > 24. { 410. } else { 540. }))
        .color(color)
        .wrap_anywhere()
}

fn button(name: &str, action: impl Fn(&mut State, &mut Tx) + 'static) -> El {
    col()
        .center()
        .role("button")
        .label(name.to_owned())
        .min_h(44.)
        .on_press(action)
}

pub(super) fn view(s: &State, wide: bool) -> El {
    let [bg, card, ink, quiet, accent, tint, rule] =
        palette::colors("Rhythm", true).map(Color::srgb);
    let home = &s.home["data"];
    let j = &home["daybook"];
    let tab = s.journal.tab;
    let moods = list(&j["moods"]);
    let level = |i: usize| j["levels"][i].as_i64().unwrap_or(3) as i32;
    let soft = j["soft"] == true;
    let titles = ["Today", "Mood", "Log", "Trends"];
    let mut tabs = row().w_full().max_w(580.).gap(4.);
    for (i, name) in titles.iter().enumerate() {
        tabs = tabs.child(
            button(name, move |s, tx| {
                tx.blur();
                s.journal.tab = i;
                s.journal.confirm = None;
            })
            .w(0.)
            .grow(1.)
            .h(52.)
            .gap(7.)
            .hover(card)
            .child(line(
                name.to_uppercase(),
                11.,
                if tab == i { ink } else { quiet },
            ))
            .child(el().size(38., 2.).fill(if tab == i { ink } else { bg })),
        );
    }
    let mut page = col()
        .key(format!("daybook-{tab}"))
        .w_full()
        .grow(1.)
        .min_h(0.)
        .scroll(ScrollSpec::default())
        .gap(16.);
    let mut header = row().w_full().center_y().px(18.).min_h(60.);
    if tab == 0 {
        header = header
            .h(126.)
            .pixels_fit(&art::MIST, rune::SurfaceFit::Fill)
            .child(
                text("daybook")
                    .font(TextStyle::new(32., 560.).family(rune::Family::Named(
                        "Iowan Old Style, Georgia, Liberation Serif, DejaVu Serif",
                    )))
                    .color(ink),
            )
            .child(line(".", 32., Color::srgb(0xd64926)));
    } else {
        header = header.child(line(titles[tab], 32., ink));
    }
    page = page.child(
        header.child(el().grow(1.)).child(
            button("Refresh", |s, _| modes::refresh(s, None))
                .disabled(s.busy)
                .px(10.)
                .child(line("Refresh", 14., accent)),
        ),
    );
    if s.example {
        page = page.child(line("Sample workspace · Changes are temporary", 13., quiet));
    }
    if s.read_only {
        page = page.child(line("Read only", 14., quiet));
    }
    if !s.message.is_empty() {
        page = page.child(line(&s.message, 15., ink));
    }
    let recent = list(&j["recent_fasts"]);
    let mut body = col().w_full().gap(12.);
    if tab == 0 || tab == 1 {
        let mut mood = col().w_full().gap(12.);
        if !s.read_only {
            let mut faces = row().w_full().flex_wrap().gap(2.);
            for (i, m) in moods.iter().enumerate() {
                let name = word(m).to_owned();
                let id = name.clone();
                let on = s.journal.mood == name;
                faces = faces.child(
                    button(&name, move |s, _| s.journal.mood = id.clone())
                        .min_w(48.)
                        .w(0.)
                        .grow(1.)
                        .py(5.)
                        .gap(5.)
                        .radius(6.)
                        .hover(tint)
                        .border(2., if on { ink } else { bg })
                        .child(art::face(soft, level(i), 42.))
                        .child(line(name, 12., ink)),
                );
            }
            mood = mood
                .child(rune::rule(1., rule).w_full())
                .child(line("HOW’S YOUR DAY", 11., quiet))
                .child(faces)
                .child(rune::rule(1., rule).w_full());
            if !s.journal.mood.is_empty() {
                for (row_index, items) in list(&j["activities"]).chunks(5).enumerate() {
                    let mut grid = row().w_full();
                    for (index, item) in items.iter().enumerate() {
                        let name = word(item).to_owned();
                        let id = name.clone();
                        let on = s.journal.activities.contains(&name);
                        let color = if on { bg } else { quiet };
                        let icon =
                            match art::activity_icon(word(&j["icons"][row_index * 5 + index])) {
                                Some(icon) => rune::icon(icon, 21.).color(color),
                                None => line(
                                    name.chars().take(1).collect::<String>().to_uppercase(),
                                    16.,
                                    color,
                                ),
                            };
                        grid = grid.child(
                            button(&name, move |s, _| {
                                let set = &mut s.journal.activities;
                                if set.contains(&id) {
                                    set.retain(|x| x != &id)
                                } else {
                                    set.push(id.clone())
                                }
                            })
                            .w(0.)
                            .grow(1.)
                            .gap(5.)
                            .hover(card)
                            .child(
                                el().size(44., 44.)
                                    .center()
                                    .radius(22.)
                                    .border(1., rule)
                                    .fill(if on { ink } else { bg })
                                    .child(icon),
                            )
                            .child(line(name, 12., quiet)),
                        );
                    }
                    for _ in items.len()..5 {
                        grid = grid.child(el().w(0.).grow(1.));
                    }
                    mood = mood.child(grid);
                }
                mood=mood.child(text_input(&s.fields[3],TextStyle::new(16.,450.)).key("daybook-note")
                    .label("Reflection").placeholder("A few words, if you like",quiet).color(ink).caret_color(accent)
                    .w_full().h(82.).padding(10.).radius(6.).border(1.,rule).on_edit(|s:&mut State|&mut s.fields[3]))
                    .child(button("Save check-in",|s,tx|{
                        tx.blur();
                        modes::refresh(s,Some(("daybook.entry",json!({"mood":s.journal.mood,"activities":s.journal.activities,"note":s.fields[3].text}))));
                    }).fill(accent).radius(6.).w_full().child(line("Save check-in",15.,bg)));
            }
        }
        if tab == 1 || wide || s.read_only {
            mood = mood.child(line("Recent check-ins", 17., ink));
            if list(&j["entries"]).is_empty() {
                mood = mood.child(line(
                    "No entries yet. Your first one lands here.",
                    14.,
                    quiet,
                ));
            }
            for e in list(&j["entries"]) {
                let name = word(&e["mood"]);
                let mut head = row().center_y().gap(8.);
                if let Some(i) = moods.iter().position(|m| m == name) {
                    head = head.child(art::face(soft, level(i), 26.));
                }
                mood = mood.child(head.child(line(name, 16., ink)).child(line(
                    word(&e["date"]),
                    13.,
                    quiet,
                )));
                let detail = list(&e["activities"])
                    .iter()
                    .map(word)
                    .collect::<Vec<_>>()
                    .join(" · ");
                if !detail.is_empty() {
                    mood = mood.child(line(detail, 14., quiet));
                }
                if !word(&e["note"]).is_empty() {
                    mood = mood.child(line(word(&e["note"]), 15., ink));
                }
            }
        }
        if tab == 0 {
            let mut timer = col().w_full().gap(14.);
            let active = &j["active"];
            let target = active["target_hours"]
                .as_f64()
                .map(|h| (h * 60.).round() as i64)
                .unwrap_or_else(|| j["plan_minutes"].as_i64().unwrap_or_default());
            let start = active["start"].as_i64();
            let minutes = start.map(|ms| (home["now"].as_i64().unwrap_or(ms) - ms).max(0) / 60000);
            let duration = |m: i64| format!("{}h {:02}m", m / 60, m % 60);
            let display = minutes.map_or_else(
                || {
                    if target % 60 == 0 {
                        format!("{}h", target / 60)
                    } else {
                        duration(target)
                    }
                },
                duration,
            );
            timer = timer
                .child(line(
                    format!("YOUR PLAN  ·  {}", word(&j["plan"])),
                    12.,
                    quiet,
                ))
                .child(
                    row()
                        .center_y()
                        .gap(10.)
                        .flex_wrap()
                        .child(line(display, 54., ink))
                        .child(line(
                            if minutes.is_some() {
                                "at last refresh"
                            } else {
                                "planned"
                            },
                            14.,
                            quiet,
                        )),
                );
            let mut phases = row().w_full().gap(4.);
            for (from, end, name) in art::PHASES {
                if from * 60 >= target {
                    break;
                }
                let to = (end * 60).min(target);
                let current = minutes.is_some_and(|m| m >= from * 60 && m < to);
                let range = if to % 60 == 0 {
                    format!("{from}–{}h", to / 60)
                } else {
                    format!("{from}–{}:{:02}", to / 60, to % 60)
                };
                phases = phases.child(
                    col()
                        .w(0.)
                        .grow(1.)
                        .gap(6.)
                        .items_center()
                        .child(
                            el().w_full()
                                .min_h(34.)
                                .border(1., rule)
                                .center()
                                .radius(3.)
                                .fill(if current { accent } else { bg })
                                .child(line(range, 12., if current { bg } else { ink })),
                        )
                        .child(line(name, 11., quiet)),
                );
            }
            timer = timer
                .child(phases)
                .child(line(
                    match minutes {
                        None => "Not fasting",
                        Some(m) if m >= target => "Goal reached",
                        _ => "Fasting",
                    },
                    24.,
                    ink,
                ))
                .child(line(
                    if start.is_some() {
                        format!("Goal · {}", duration(target))
                    } else {
                        "Start when your last meal is done.".into()
                    },
                    15.,
                    quiet,
                ));
            let mut week = row().w_full();
            for (date, name) in list(&j["days"])
                .iter()
                .zip(["M", "T", "W", "T", "F", "S", "S"])
            {
                let dot = moods
                    .iter()
                    .position(|m| *m == j["week"][word(date)])
                    .map_or(bg, |i| art::mood_color(soft, level(i)));
                week = week.child(
                    col()
                        .grow(1.)
                        .gap(6.)
                        .center()
                        .child(el().size(12., 12.).radius(6.).border(1., rule).fill(dot))
                        .child(line(name, 12., if *date == j["day"] { ink } else { quiet }))
                        .child(el().size(10., 10.).radius(2.).border(1., rule).fill(
                            if recent.iter().any(|f| f["date"] == *date) {
                                accent
                            } else {
                                bg
                            },
                        )),
                );
            }
            timer = timer
                .child(rune::rule(1., rule).w_full())
                .child(line("THIS WEEK", 11., quiet))
                .child(week)
                .child(rune::rule(1., rule).w_full());
            if !s.read_only {
                let confirm = s.journal.confirm == start && start.is_some();
                let action = if confirm {
                    "Confirm end"
                } else if start.is_some() {
                    "End fast"
                } else {
                    "Start fast"
                };
                if confirm {
                    timer =
                        timer
                            .child(line("Fasts under 10 hours won’t be saved.", 14., ink))
                            .child(
                                button("Keep fasting", |s, _| s.journal.confirm = None)
                                    .child(line("Keep fasting", 15., accent)),
                            );
                }
                timer = timer.child(
                    button(action, move |s, _| {
                        if confirm {
                            s.journal.confirm = None;
                            modes::refresh(s, Some(("daybook.stop", json!({}))));
                        } else if start.is_some() {
                            s.journal.confirm = start;
                        } else {
                            modes::refresh(
                                s,
                                Some(("daybook.start", json!({"hours":target as f64/60.}))),
                            );
                        }
                    })
                    .fill(accent)
                    .min_h(52.)
                    .radius(6.)
                    .w_full()
                    .child(line(action, 15., bg)),
                );
            }
            body = if wide {
                row()
                    .w_full()
                    .gap(34.)
                    .items_start()
                    .child(timer.w(0.).grow(1.15))
                    .child(mood.w(0.).grow(1.))
            } else {
                body.child(mood).child(timer)
            };
        } else {
            body = mood;
        }
    } else if tab == 2 {
        body = body.child(line("Recent fasts", 18., ink));
        if recent.is_empty() {
            body = body.child(line("No fasts yet. Your first one lands here.", 15., quiet));
        }
        for f in recent {
            let start = f["start"].as_i64().unwrap_or_default();
            let elapsed = f["end"].as_i64().map_or_else(
                || "In progress".to_owned(),
                |end| {
                    format!(
                        "{}h {:02}m",
                        (end - start) / 3600000,
                        (end - start) / 60000 % 60
                    )
                },
            );
            body = body.child(line(
                format!(
                    "{}  ·  {}   ·   {elapsed}",
                    word(&f["date"]),
                    word(&f["time"])
                ),
                16.,
                ink,
            ));
        }
    } else {
        body = body.child(line("Latest mood each day this week", 18., ink));
        for (i, m) in moods.iter().enumerate() {
            let count = list(&j["days"])
                .iter()
                .filter(|d| j["week"][word(d)] == *m)
                .count();
            body = body.child(
                row()
                    .center_y()
                    .gap(10.)
                    .child(art::face(soft, level(i), 30.))
                    .child(line(word(m), 16., ink).grow(1.))
                    .child(line(count.to_string(), 16., ink)),
            );
        }
    }
    col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .items_center()
        .child(page.child(body).disabled(s.busy))
        .child(rune::rule(1., rule).w_full())
        .child(tabs)
}
