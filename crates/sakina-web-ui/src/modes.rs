use super::*;

pub(super) const MODES: [(&str, &str); 5] = [
    ("Calm", "Notes"),
    ("Pace", "Tasks"),
    ("Folio", "Learning"),
    ("Rhythm", "Health"),
    ("Compass", "Money"),
];

async fn read(command: Value) -> Result<Value, String> {
    serde_json::from_str(&call(command).await?).map_err(|_| "Couldn’t read the workspace.".into())
}

pub(super) fn start(s: &mut State, _: &mut Tx) {
    let Some(handle) = s.handle.clone() else {
        return;
    };
    s.busy = true;
    js_sys::futures::spawn_local(async move {
        let result = read(json!({"method":"settings"})).await;
        handle.update(move |s, _| {
            s.busy = false;
            match result {
                Ok(reply) => {
                    let config = &reply["data"];
                    s.example = config["example"] == true;
                    s.read_only = config["read_only"] != false;
                    s.light = config["light"].as_bool();
                    s.owner = config["owner"] == true;
                    s.apple_host = config["apple_notes"] == true;
                    if s.owner {
                        s.mode = MODES
                            .iter()
                            .position(|m| config["mode"] == m.0)
                            .unwrap_or_default();
                    }
                    if s.mode == 0 {
                        super::refresh(s, None);
                    } else {
                        refresh(s, None);
                    }
                }
                Err(message) => s.message = message,
            }
        });
    });
}

pub(super) fn refresh(s: &mut State, change: Option<(&'static str, Value)>) {
    if s.busy || (s.read_only && change.is_some()) {
        return;
    }
    let Some(handle) = s.handle.clone() else {
        return;
    };
    let mode = MODES[s.mode].0;
    let revision = s.home["revision"].clone();
    s.busy = true;
    s.message.clear();
    js_sys::futures::spawn_local(async move {
        let mut saved = None;
        if let Some((method, params)) = change {
            if let Err(message) =
                call(json!({"method":method,"params":params,"revision":revision})).await
            {
                handle.update(move |s, _| {
                    s.message = message;
                    s.busy = false;
                });
                return;
            }
            saved = Some(method);
        }
        let result = read(json!({"method":"home","params":{"mode":mode}})).await;
        handle.update(move |s, _| {
            s.busy = false;
            if let Some(method) = saved {
                match method {
                    "finance.expense" => {
                        s.fields[4].clear();
                        s.fields[5].clear();
                    }
                    "finance.budget" => s.fields[0].clear(),
                    "tasks.set" => {}
                    _ => s.fields[s.mode].clear(),
                }
                s.message = "Saved".into();
            }
            match result {
                Ok(data) => s.home = data,
                Err(message) => {
                    if saved.is_some() {
                        s.home = Value::Null;
                        s.message = format!("Saved. Refresh to see your changes. {message}");
                    } else {
                        s.message = message;
                    }
                }
            }
        });
    });
}

fn label(name: &str, color: Color) -> El {
    text(name.to_owned())
        .font(TextStyle::new(16., 560.))
        .color(color)
        .wrap_anywhere()
}

pub(super) fn nav(s: &State, bg: Color, card: Color, ink: Color, accent: Color, wide: bool) -> El {
    use symbols::{BOLT, BOOK, COMPASS, LOTUS, PULSE};
    let icons = [&LOTUS, &BOLT, &BOOK, &PULSE, &COMPASS];
    let mut bar = if wide {
        col()
            .w(212.)
            .h_full()
            .fill(bg)
            .px(12.)
            .py(20.)
            .gap(4.)
            .child(
                row()
                    .h(44.)
                    .center_y()
                    .px(12.)
                    .child(text("Sakina").font(TextStyle::new(23., 720.)).color(ink)),
            )
            .child(el().h(10.))
    } else {
        row().w_full().flex_wrap().gap(4.)
    };
    for (i, (_, name)) in MODES.iter().copied().enumerate() {
        let active = s.mode == i;
        let item = if wide {
            row()
                .w_full()
                .center_y()
                .gap(10.)
                .child(rune::icon(icons[i], 20.).color(if active { accent } else { ink }))
        } else {
            el().center()
        };
        bar = bar.child(
            item.key(name)
                .role("button")
                .label(name)
                .h(44.)
                .px(12.)
                .radius(10.)
                .fill(if active { card } else { bg })
                .disabled(s.busy)
                .child(label(name, if active { accent } else { ink }))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if !s.busy && s.mode != i {
                        s.mode = i;
                        s.home = Value::Null;
                        super::load(s, tx);
                    }
                }),
        );
    }
    bar
}

pub(super) fn view(s: &State, [bg, card, ink, quiet, accent, line]: [Color; 6]) -> El {
    let home = &s.home["data"];
    let title = MODES[s.mode].1;
    let button = |name: &str, method: &'static str, params: Value| {
        el().role("button")
            .label(name.to_owned())
            .center()
            .min_h(44.)
            .px(12.)
            .radius(10.)
            .fill(if method.is_empty() { card } else { accent })
            .disabled(s.busy)
            .child(label(name, if method.is_empty() { accent } else { bg }))
            .on_press(move |s: &mut State, _: &mut Tx| {
                if method.is_empty() {
                    refresh(s, None);
                } else {
                    refresh(s, Some((method, params.clone())));
                }
            })
    };
    let field = |i: usize, hint: &'static str| {
        text_input(&s.fields[i], TextStyle::new(17., 440.))
            .single_line()
            .align_y(rune::Align::Center)
            .border(1., line)
            .focus_ring(2., -2., accent)
            .label(hint)
            .key(hint)
            .w_full()
            .h(46.)
            .px(14.)
            .radius(10.)
            .fill(card)
            .color(ink)
            .caret_color(accent)
            .placeholder(hint, quiet)
            .disabled(s.busy)
            .on_edit(move |s: &mut State| &mut s.fields[i])
    };
    let mut page = col()
        .w_full()
        .grow(1.)
        .shrink()
        .scroll(ScrollSpec::default())
        .gap(12.)
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    text(title)
                        .font(TextStyle::new(30., 710.))
                        .color(ink)
                        .grow(1.),
                )
                .child(button("Refresh", "", Value::Null)),
        );
    if s.example {
        page = page.child(label("Sample workspace · Changes are temporary", quiet));
    }
    if s.read_only {
        page = page.child(label("Read only", quiet));
    }
    if !s.message.is_empty() {
        page = page.child(label(&s.message, ink));
    }
    if s.busy {
        return page.child(label("Updating…", quiet));
    }
    if home.is_null() {
        return page;
    }
    if let Some(reason) = home["unavailable"].as_str() {
        return page.child(label(reason, quiet));
    }
    fn list(v: &Value) -> &[Value] {
        v.as_array().map(Vec::as_slice).unwrap_or_default()
    }
    match s.mode {
        1 | 2 => {
            let study = s.mode == 2;
            if !s.read_only {
                let (hint, action, method) = if study {
                    ("What do you want to study?", "Add study task", "school.add")
                } else {
                    ("What needs doing?", "Add task", "tasks.add")
                };
                page = page.child(field(s.mode, hint)).child(button(
                    action,
                    method,
                    json!({"title":s.fields[s.mode].text}),
                ));
            }
            for item in list(&home["assignments"]) {
                if let Some(title) = item["title"].as_str() {
                    page = page.child(label(title, ink));
                }
            }
            let tasks = list(&home["tasks"]);
            if tasks.is_empty() {
                page = page.child(label(
                    if study {
                        "No study tasks yet."
                    } else {
                        "No tasks yet."
                    },
                    quiet,
                ));
            }
            for task in tasks {
                let name = task["title"].as_str().unwrap_or_default();
                let name = if study {
                    name.trim_start_matches("School · ")
                } else {
                    name
                };
                let done = task["done"] == true;
                let mut entry = row().center_y().w_full().gap(10.).child(
                    label(name, if done { quiet } else { ink })
                        .grow(1.)
                        .shrink(),
                );
                if !s.read_only {
                    entry = entry.child(button(
                        if done { "Reopen" } else { "Done" },
                        "tasks.set",
                        json!({"id":task["id"],"done":!done}),
                    ));
                } else if done {
                    entry = entry.child(label("Done", quiet));
                }
                page = page.child(entry);
                if let Some(step) = task["next_step"].as_str() {
                    page = page.child(label(step, quiet));
                }
                page = page.child(rune::rule(1., line).w_full());
            }
        }
        3 => {
            let journal = &home["daybook"];
            if !s.read_only {
                let mut moods = row().w_full().flex_wrap().gap(8.);
                for name in list(&journal["moods"]).iter().filter_map(Value::as_str) {
                    moods = moods.child(button(
                        name,
                        "daybook.entry",
                        json!({"mood":name,"note":s.fields[3].text}),
                    ));
                }
                page = page
                    .child(label("How are you feeling? Choose a mood to save.", ink))
                    .child(field(3, "Add a reflection (optional)"))
                    .child(moods);
            }
            for entry in list(&journal["entries"]) {
                page = page.child(rune::rule(1., line).w_full()).child(label(
                    &format!(
                        "{}  ·  {}",
                        entry["date"].as_str().unwrap_or_default(),
                        entry["mood"].as_str().unwrap_or_default()
                    ),
                    ink,
                ));
                if let Some(note) = entry["note"].as_str().filter(|s| !s.is_empty()) {
                    page = page.child(label(note, quiet));
                }
            }
        }
        4 => {
            let m = &home["finance"]["spending"];
            let money = |v: &Value| v.as_str().unwrap_or("0").to_owned();
            page = page.child(label(
                &format!(
                    "{}   ·   ${} spent",
                    m["month"].as_str().unwrap_or_default(),
                    money(&m["expense"])
                ),
                ink,
            ));
            if let Some(left) = m["left"].as_str() {
                let status = if let Some(over) = left.strip_prefix('-') {
                    format!("${over} over budget")
                } else {
                    format!("${left} left")
                };
                page = page.child(label(&status, ink));
            }
            for cat in list(&home["categories"]) {
                page = page.child(label(
                    &format!(
                        "{}   ${}",
                        cat["name"].as_str().unwrap_or_default(),
                        money(&cat["value"])
                    ),
                    quiet,
                ));
            }
            if !s.read_only {
                page = page
                    .child(field(4, "Category"))
                    .child(field(5, "Amount in USD"))
                    .child(button(
                        "Add expense",
                        "finance.expense",
                        json!({"category":s.fields[4].text,"amount":s.fields[5].text}),
                    ))
                    .child(rune::rule(1., line).w_full())
                    .child(field(0, "Monthly budget in USD"))
                    .child(button(
                        "Save budget",
                        "finance.budget",
                        json!({"amount":s.fields[0].text}),
                    ));
            }
        }
        _ => {}
    }
    page
}
