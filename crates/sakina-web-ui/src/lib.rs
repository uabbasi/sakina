//! The browser owns focus, selection and the draft. Only workspace operations
//! travel to the same Rust service used by the CLI.
#![cfg(target_arch = "wasm32")]
#![forbid(unsafe_code)]

mod apple;
mod daybook;
mod modes;
use rune::{
    App, AppHandle, AppSpec, Color, Cx, El, Key, ScrollSpec, TextEdit, TextStyle, Tx, col, el, row,
    text, text_input,
};
use sakina_ui_core::{daybook as art, palette, symbols};
use serde::Deserialize;
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = sakinaRequest)]
    fn request(body: &str) -> js_sys::Promise;
}

#[derive(Deserialize)]
struct Note {
    path: String,
    body: String,
    modified: i64,
    apple: Option<String>,
    original: Option<String>,
    #[serde(default)]
    attachments: usize,
}

#[derive(Default, Deserialize)]
struct Notes {
    revision: String,
    data: Vec<Note>,
}

#[derive(Default)]
struct State {
    handle: Option<AppHandle<State>>,
    notes: Notes,
    owner: bool,
    apple_host: bool,
    apple_loading: bool,
    apple_connected: bool,
    apple_warning: String,
    source: usize,
    more: usize,
    light: Option<bool>,
    mode: usize,
    home: Value,
    journal: daybook::Draft,
    fields: [TextEdit; 6],
    read_only: bool,
    example: bool,
    search: TextEdit,
    draft: Option<TextEdit>,
    current: Option<usize>,
    discard: bool,
    save_copy: bool,
    busy: bool,
    message: String,
}

async fn call(command: Value) -> Result<String, String> {
    let answer = request(&command.to_string()).await.map_err(|e| {
        e.as_string()
            .unwrap_or_else(|| "Lost the connection. Check the server before trying again.".into())
    })?;
    answer
        .as_string()
        .ok_or_else(|| "Couldn’t read the reply.".into())
}

fn load(s: &mut State, _tx: &mut Tx) {
    if s.draft.is_some() || s.busy {
        return;
    }
    if !s.owner && s.notes.revision.is_empty() {
        modes::start(s, _tx);
    } else if s.mode == 0 {
        refresh(s, None);
    } else {
        modes::refresh(s, None);
    }
}

fn refresh(s: &mut State, write: Option<Value>) {
    if apple::current(s).is_some() {
        if !s.apple_loading {
            s.busy = true;
            apple::fetch(s);
        }
        return;
    }
    let Some(handle) = s.handle.clone() else {
        return;
    };
    s.busy = true;
    s.message.clear();
    js_sys::futures::spawn_local(async move {
        let saving = write.is_some();
        let result: Result<_, String> = async {
            let reply = call(write.unwrap_or_else(|| json!({"method":"notes"}))).await?;
            let notes: Notes = serde_json::from_str(&reply).map_err(|_| "Couldn’t read notes.")?;
            Ok(notes)
        }
        .await;
        handle.update(move |s, tx| {
            s.busy = false;
            match result {
                Ok(mut notes) => {
                    // A refresh may reorder rows. Match by path and original contents.
                    if !saving && let Some(i) = s.current {
                        let old = &s.notes.data[i];
                        s.current = notes.data.iter().position(|n| n.path == old.path && n.body == old.body);
                        if s.current.is_none() {
                            s.save_copy = true;
                            s.message = "This note changed or was removed elsewhere. Save your draft as a new note to keep both versions.".into();
                        }
                    }
                    if saving {
                        notes.data.extend(s.notes.data.drain(..).filter(|n| n.apple.is_some()));
                        close(s, tx);
                        s.search.clear();
                        s.source = 0;
                        s.message = "Saved".into();
                    } else {
                        apple::fetch(s);
                    }
                    s.notes = notes;
                }
                Err(message) => s.message = message,
            }
        });
    });
}

fn open(s: &mut State, index: Option<usize>, tx: &mut Tx) {
    if s.busy || s.draft.is_some() {
        return;
    }
    s.current = index;
    s.draft = Some(TextEdit::new(index.map_or("", |i| &s.notes.data[i].body)));
    s.message.clear();
    if !apple::protected(s) {
        tx.focus("body", false);
    }
}

fn dirty(s: &State) -> bool {
    s.draft
        .as_ref()
        .is_some_and(|d| d.text != s.current.map_or("", |i| s.notes.data[i].body.as_str()))
}

fn close(s: &mut State, _: &mut Tx) {
    if s.busy {
        return;
    }
    s.draft = None;
    s.current = None;
    s.discard = false;
    s.save_copy = false;
    s.message.clear();
}

fn back(s: &mut State, tx: &mut Tx) {
    if dirty(s) {
        s.discard = true;
    } else {
        close(s, tx);
    }
}

fn save(s: &mut State, tx: &mut Tx) {
    if s.busy || apple::protected(s) {
        return;
    }
    let Some(draft) = &s.draft else { return };
    if !dirty(s) {
        return close(s, tx);
    }
    if apple::current(s).is_some() {
        return apple::act(s, true);
    }
    let command = match s.current {
        Some(i) => json!({"method":"notes.edit", "revision":s.notes.revision,
            "params":{"path":s.notes.data[i].path, "body":draft.text}}),
        None => {
            json!({"method":"notes.create","revision":s.notes.revision,"params":{"body":draft.text}})
        }
    };
    refresh(s, Some(command));
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let mode = modes::MODES[s.mode].0;
    let light = s
        .light
        .map_or_else(|| !cx.system_dark(), |light| light ^ (mode == "Folio"));
    let [bg, card, ink, quiet, accent, tint, line] =
        palette::colors(mode, s.mode == 3 || light).map(Color::srgb);
    let label = |word: &str| text(word.to_string()).font(TextStyle::new(15., 600.));
    let button = |name: &'static str, primary: bool, action: fn(&mut State, &mut Tx)| {
        el().key(name)
            .label(name)
            .role("button")
            .center()
            .h(44.)
            .px(14.)
            .radius(10.)
            .fill(if primary { accent } else { bg })
            .disabled(s.busy)
            .child(label(name).color(if primary { bg } else { accent }))
            .on_press(action)
    };
    let mut page = col().w_full().max_w(850.).h_full().px(18.).py(20.).gap(14.);
    let wide = s.owner && s.draft.is_none() && cx.window_size().0 >= 900.;
    let frame = |page| {
        let content = col().grow(1.).min_w(0.).h_full().items_center().child(page);
        let mut layout = row().w_full().h_full().fill(bg);
        if wide {
            layout = layout.child(modes::nav(s, card, tint, ink, accent, true));
        }
        layout.child(content)
    };
    if s.draft.is_none() && s.owner {
        if !wide {
            page = page.child(modes::nav(s, bg, tint, ink, accent, false));
        }
        if s.mode != 0 {
            page = page.child(modes::view(
                s,
                [bg, card, ink, quiet, accent, line],
                cx.window_size().0 >= 820.,
            ));
            return frame(page);
        }
    }
    let mut bar = row().w_full().center_y().flex_wrap();
    if let Some(draft) = &s.draft {
        if s.discard {
            bar = bar
                .child(button("Keep writing", false, |s, tx| {
                    s.discard = false;
                    tx.focus("body", false);
                }))
                .child(button("Discard changes", false, close));
        } else {
            bar = bar
                .child(button("‹ Notes", false, back))
                .child(el().grow(1.));
            if apple::current(s).is_some() && !s.read_only {
                bar = bar.child(button("Open in Apple Notes", false, |s, _| {
                    apple::act(s, false)
                }));
            }
            if !apple::protected(s) {
                if !s.message.is_empty() && !s.save_copy {
                    bar = bar.child(button("Refresh", false, |s, _| refresh(s, None)));
                }
                let action = if s.busy {
                    "Working…"
                } else if s.save_copy {
                    if s.apple_host {
                        "Save local copy"
                    } else {
                        "Save a copy"
                    }
                } else {
                    "Save"
                };
                bar = bar.child(button(action, true, save));
            }
        }
        page = page.child(bar).child(rune::rule(1., line).w_full());
        if !s.message.is_empty() {
            page = page.child(label(&s.message).color(ink).wrap_anywhere());
        }
        let style = TextStyle::new(18., 430.).lh(28.);
        if let Some(note) = apple::current(s) {
            page = page.child(
                label(if note.original.is_none() {
                    "Edit the original in Apple Notes to preserve formatting and attachments."
                } else {
                    "Saves to Apple Notes"
                })
                .color(quiet)
                .wrap_anywhere(),
            );
        }
        let body = if apple::protected(s) {
            text(draft.text.clone())
                .font(style)
                .color(ink)
                .w_full()
                .wrap_anywhere()
                .selectable(true)
        } else {
            text_input(draft, style)
                .key("body")
                .caret_color(accent)
                .caret_blink(false)
                .label("Note body")
                .w_full()
                .min_h(300.)
                .wrap_anywhere()
                .return_inserts_newline(true)
                .smart_quotes(false)
                .smart_dashes(false)
                .line_home_end(true)
                .placeholder("Start writing…", quiet)
                .color(ink)
                .disabled(s.busy)
                .on_edit_opt(|s: &mut State| s.draft.as_mut())
                .on_key_preview(|s: &mut State, ev, tx| {
                    if (ev.mods.cmd || ev.mods.ctrl) && ev.key == Key::Text("s".into()) {
                        save(s, tx);
                        return true;
                    }
                    if ev.key == Key::Escape {
                        back(s, tx);
                        return true;
                    }

                    false
                })
        };
        page = page.child(
            col()
                .w_full()
                .grow(1.)
                .shrink()
                .scroll(ScrollSpec::default())
                .child(body),
        );
    } else {
        bar = bar
            .child(
                text("Notes")
                    .font(TextStyle::new(30., 710.))
                    .color(ink)
                    .grow(1.),
            )
            .child(button("Refresh", false, load));
        if !s.read_only && !s.notes.revision.is_empty() {
            bar = bar.child(button("New note", true, |s, tx| open(s, None, tx)));
        }
        page = page.child(bar);
        if s.example {
            page = page.child(label("Sample workspace · Changes are temporary").color(quiet));
        }
        if s.read_only {
            page = page.child(label("Read only").color(quiet));
        }
        if !s.message.is_empty() {
            page = page.child(label(&s.message).color(ink).wrap_anywhere());
        }
        if s.busy {
            page = page.child(label("Loading notes…").color(quiet));
        } else if !s.notes.revision.is_empty() {
            page = page.child(
                text_input(&s.search, TextStyle::new(16., 450.))
                    .single_line()
                    .align_y(rune::Align::Center)
                    .border(1., line)
                    .focus_ring(2., -2., accent)
                    .key("search")
                    .caret_color(accent)
                    .label("Search notes")
                    .placeholder("Search notes", quiet)
                    .color(ink)
                    .fill(card)
                    .w_full()
                    .h(46.)
                    .px(14.)
                    .radius(10.)
                    .on_edit(|s: &mut State| &mut s.search),
            );
            if s.apple_loading {
                page = page.child(label("Loading Apple Notes…").color(quiet));
            }
            if !s.apple_warning.is_empty() {
                page = page
                    .child(
                        label(&s.apple_warning)
                            .color(Color::srgb(if light { 0xad2032 } else { 0xff999b }))
                            .wrap_anywhere(),
                    )
                    .child(button("Retry Notes", false, |s, _| apple::fetch(s)));
            }
            let total = s.notes.data.len();
            let apples = s.notes.data.iter().filter(|n| n.apple.is_some()).count();
            if s.apple_connected || s.source != 0 {
                let mut filters = row().w_full().flex_wrap().gap(4.);
                for (i, name) in [
                    format!("All  {total}"),
                    format!("Sakina  {}", total - apples),
                    format!("Apple Notes  {apples}"),
                ]
                .into_iter()
                .enumerate()
                {
                    filters = filters.child(
                        el().role("button")
                            .key(format!("source-{i}"))
                            .label(name.clone())
                            .h(44.)
                            .px(10.)
                            .center()
                            .radius(10.)
                            .fill(if s.source == i { tint } else { bg })
                            .child(label(&name).color(if s.source == i { accent } else { quiet }))
                            .on_press(move |s: &mut State, _: &mut Tx| {
                                s.source = i;
                                s.more = 0;
                            }),
                    );
                }
                page = page.child(filters);
            }
            let q = s.search.text.trim().to_lowercase();
            let mut rows = col()
                .w_full()
                .grow(1.)
                .shrink()
                .scroll(ScrollSpec::default());
            let mut count = 0;
            let mut ordered: Vec<_> = s.notes.data.iter().enumerate().collect();
            ordered.sort_by_key(|(_, n)| std::cmp::Reverse(n.modified));
            for (i, n) in ordered {
                let apple = n.apple.is_some();
                if (s.source == 1 && apple) || (s.source == 2 && !apple) {
                    continue;
                }
                if !q.is_empty()
                    && !n.path.to_lowercase().contains(&q)
                    && !n.body.to_lowercase().contains(&q)
                {
                    continue;
                }
                if count >= 100 + s.more {
                    rows = rows.child(button("Show more notes", false, |s, _| s.more += 100));
                    break;
                }
                let title = if apple {
                    n.path.as_str()
                } else {
                    n.path
                        .trim_end_matches(".md")
                        .rsplit('/')
                        .next()
                        .unwrap_or(&n.path)
                };
                let snippet = n
                    .body
                    .lines()
                    .map(str::trim)
                    .find(|l| {
                        !l.is_empty()
                            && *l != "---"
                            && !l.starts_with("alias:")
                            && !l.starts_with("aliases:")
                            && l.trim_start_matches('#').trim() != title
                    })
                    .unwrap_or("");
                let mut snippet = snippet.chars().take(160).collect::<String>();
                if apple {
                    let mut source = String::from("Apple Notes");
                    if n.attachments > 0 {
                        source.push_str(&format!(" · {} attached", n.attachments));
                    }
                    snippet = if snippet.is_empty() {
                        source
                    } else {
                        format!("{source}  ·  {snippet}")
                    };
                }
                let mut entry = col()
                    .key(format!("note-{i}"))
                    .role("button")
                    .label(title.to_owned())
                    .w_full()
                    .py(13.)
                    .gap(5.)
                    .on_press(move |s: &mut State, tx: &mut Tx| open(s, Some(i), tx))
                    .child(
                        text(title.to_owned())
                            .font(TextStyle::new(17., 640.))
                            .color(ink)
                            .truncate(),
                    );
                if !snippet.is_empty() {
                    entry = entry.child(
                        text(snippet)
                            .font(TextStyle::new(15., 420.))
                            .color(quiet)
                            .truncate(),
                    );
                }
                rows = rows.child(entry).child(rune::rule(1., line).w_full());
                count += 1;
            }
            if count == 0 && !s.apple_loading {
                rows = rows.child(
                    label(if q.is_empty() && s.source == 0 {
                        "Write your first note."
                    } else {
                        "No matching notes."
                    })
                    .color(quiet),
                );
            }
            page = page.child(rows);
        }
    }
    frame(page)
}

#[wasm_bindgen(start)]
pub fn start() {
    let app = App::new(AppSpec::new("Sakina", (900., 740.), State::default, view));
    let handle = app.handle();
    let guard = handle.clone();
    let mut warned = false;
    app.on_frame_drawn(move |rt| {
        let unsaved = dirty(&rt.state) || rt.state.fields.iter().any(|v| !v.text.is_empty());
        if warned != unsaved {
            warned = unsaved;
            guard.update(move |_, tx| tx.set_confirm_leave(unsaved));
        }
    })
    .on_ready(move |_| {
        let connection = handle.clone();
        handle.update(move |s, tx| {
            s.handle = Some(connection);
            modes::start(s, tx)
        });
    })
    .run();
}
