//! Shared Markdown source editor. The caller owns the text and the save
//! operation. Suggestions and editing state never cross folder boundaries.
use super::*;
use rune::{Icon, Key, KeyEvent, icon};

nav::symbol!(
    HEADING,
    r#"<path d="M3 5v14M13 5v14M3 12h10M17 13a2.2 2.2 0 014 1c0 2-4 3-4 5h4"/>"#
);
nav::symbol!(
    BOLD,
    r#"<path stroke-width="2.8" d="M7 4h6a4 4 0 010 8H7zm0 8h7a4 4 0 010 8H7z"/>"#
);
nav::symbol!(ITALIC, r#"<path d="M10 5h9M5 19h9M15 5L9 19"/>"#);
nav::symbol!(
    TASK,
    r#"<rect x="3" y="3" width="18" height="18" rx="5"/><path d="M7 12l3 3 7-7"/>"#
);
nav::symbol!(
    LIST,
    r#"<path d="M9 6h12M9 12h12M9 18h12M3 6h1M3 12h1M3 18h1"/>"#
);
nav::symbol!(
    LINK,
    r#"<path d="M9 15l6-6M10 7l3-3a5 5 0 017 7l-3 3M14 17l-3 3a5 5 0 01-7-7l3-3"/>"#
);
mod format;
mod keys;

#[derive(Default)]
pub(crate) struct Tools {
    pub(super) preview: bool,
    pub(super) live: bool,
    more: bool,
    keys: keys::Keys,
    finding: bool,
    query: TextEdit,
    replacement: TextEdit,
}

impl Tools {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    fn find(&self, edit: &mut TextEdit, replace: bool) -> Outcome {
        let needle = &self.query.text;
        if needle.is_empty() {
            return Err("Enter text to find.".into());
        }
        let matched = replace && edit.selected() == needle;
        if matched {
            edit.insert(&self.replacement.text);
        }
        let start = edit.range().1;
        if let Some(index) = edit.text[start..]
            .find(needle)
            .map(|i| start + i)
            .or_else(|| edit.text.find(needle))
        {
            edit.set_selection(index, index + needle.len());
        } else if !matched {
            return Err("No match in this note.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub(super) struct Field {
    pub key: &'static str,
    pub access: fn(&mut State) -> (&mut TextEdit, &mut Tools),
    pub save: fn(&mut State) -> Outcome,
}

pub(super) fn notebook(save: fn(&mut State) -> Outcome) -> Field {
    Field {
        key: "body",
        access: |s| (&mut s.body, &mut s.markdown_editor),
        save,
    }
}

fn preview(t: Theme, source: &str, mut actions: markdown::Actions) -> El {
    let Some((start, props)) = notes::properties(source) else {
        return markdown::document(t, source, actions);
    };
    actions.line_offset = source[..start].matches('\n').count();
    let mut bar = row()
        .gap(6.)
        .w_full()
        .flex_wrap()
        .center_y()
        .child(labelled(
            format!("Properties  ·  {}", props.len()),
            13.,
            530.,
            t.quiet,
        ));
    for key in props.keys().take(4) {
        bar = bar.child(
            labelled(key, 13., 510., t.accent)
                .wrap_anywhere()
                .fill(t.tint)
                .px(8.)
                .py(4.)
                .radius(9.),
        );
    }
    col()
        .w_full()
        .gap(10.)
        .child(bar)
        .child(markdown::document(t, &source[start..], actions))
}

impl Field {
    fn save(self, s: &mut State, tx: &mut Tx) {
        s.notice.clear();
        if let Err(error) = (self.save)(s) {
            s.notice = error;
        }
        tx.scroll_to_instant(scroll_key(s), 0., 0.);
    }

    fn key(self, s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let (edit, tools) = (self.access)(s);
        if edit.preedit().is_some() {
            return false;
        }
        if !ev.mods.alt && ev.is_command('s') && !ev.mods.shift {
            if !tx.key_repeat() {
                self.save(s, tx);
            }
            return true;
        }
        if edit.has_extra_carets() {
            return false;
        }
        if tools.keys.handle(edit, ev) {
            return true;
        }
        if ev.mods.alt {
            return false;
        }
        if let Key::Command(c) = ev.key {
            let token = match (c, ev.mods.shift) {
                ('b', false) => "**",
                ('i', false) => "*",
                ('k', false) => "[",
                ('k', true) => "[[",
                ('h', true) => "## ",
                ('x', true) => "- [ ] ",
                ('f', false) => {
                    tools.finding = true;
                    tools.more = true;
                    if !edit.selected().is_empty() && !edit.selected().contains('\n') {
                        tools.query = TextEdit::new(edit.selected());
                    }
                    tx.focus("md-query", true);
                    return true;
                }
                _ => return false,
            };
            format::apply(edit, token);
            return true;
        }
        if ev.mods.cmd || ev.mods.ctrl {
            return false;
        }
        match ev.key {
            Key::Enter if ev.mods.shift => {
                let nl = if edit.text.contains("\r\n") {
                    "  \r\n"
                } else {
                    "  \n"
                };
                edit.undo_group(|edit| edit.insert(nl));
                true
            }
            Key::Enter if !ev.mods.shift && format::table_return(edit) => true,
            Key::Tab if let Some(moved) = format::table_tab(edit, ev.mods.shift) => moved,
            Key::Tab
                if !ev.mods.shift
                    && format::unfinished(edit).is_none()
                    && let Some((_, suffix)) = format::word(edit) =>
            {
                edit.undo_group(|edit| edit.insert(&suffix));
                true
            }
            Key::Tab | Key::Enter => format::list_key(edit, ev.key == Key::Tab, ev.mods.shift),
            Key::Escape if tools.finding => {
                tools.finding = false;
                true
            }
            _ => false,
        }
    }

    fn button(self, t: Theme, (id, label, token): (&str, &str, &'static str)) -> El {
        t.action(format!("md-{id}"), label, move |s, tx| {
            format::apply((self.access)(s).0, token);
            tx.focus(self.key, false);
            Ok(())
        })
        .fill(t.card)
        .px(9.)
        .min_h(40.)
    }

    pub(super) fn toolbar(self, t: Theme, tools: &Tools) -> El {
        let mode = t
            .action(
                "md-preview",
                if tools.preview { "Write" } else { "Read" },
                move |s, tx| {
                    let tools = (self.access)(s).1;
                    tools.preview = !tools.preview;
                    if !tools.preview {
                        tx.focus(self.key, false);
                    }
                    Ok(())
                },
            )
            .fill(t.bg)
            .px(7.);
        let mut bar = row().w_full().center_y().scroll_x();
        if tools.preview {
            return bar.child(mode.min_h(44.));
        }
        for (id, label, glyph, token) in [
            ("heading", "Heading", &HEADING, "## "),
            ("bold", "Bold", &BOLD, "**"),
            ("italic", "Italic", &ITALIC, "*"),
            ("task", "Checklist", &TASK, "- [ ] "),
            ("bullets", "Bulleted list", &LIST, "- "),
            ("link", "Link to note", &LINK, "[["),
        ] {
            bar = bar.child(
                row()
                    .key(format!("md-{id}"))
                    .label(label)
                    .help(label)
                    .role("button")
                    .focusable(true)
                    .w(44.)
                    .h(44.)
                    .center()
                    .radius(8.)
                    .hover(t.tint)
                    .press(t.accent.alpha(0.2))
                    .child(icon(glyph, 19.).color(t.ink))
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        format::apply((self.access)(s).0, token);
                        tx.focus(self.key, false);
                    }),
            );
        }
        row()
            .w_full()
            .center_y()
            .child(bar.w(0.).min_w(0.).grow(1.))
            .child(
                t.button(
                    "md-more",
                    if tools.more { "Less" } else { "•••" },
                    move |s| {
                        let tools = (self.access)(s).1;
                        tools.more = !tools.more;
                        Ok(())
                    },
                )
                .label(if tools.more {
                    "Hide formatting tools"
                } else {
                    "More formatting tools"
                })
                .fill(if tools.more { t.tint } else { t.bg })
                .px(7.)
                .min_w(44.)
                .min_h(44.),
            )
            .child(el().w(1.).h(18.).fill(t.line))
            .child(mode)
    }

    fn extra(self, t: Theme, live: bool) -> El {
        let mut bar = row()
            .key("md-extra")
            .w_full()
            .center_y()
            .gap(3.)
            .scroll_x()
            .child(
                t.action(
                    "md-live",
                    if live {
                        "Hide preview"
                    } else {
                        "Split preview"
                    },
                    move |s, tx| {
                        let tools = (self.access)(s).1;
                        tools.live = !tools.live;
                        tx.focus(self.key, false);
                        Ok(())
                    },
                )
                .px(9.)
                .min_h(40.),
            )
            .child(
                t.action("md-find", "Find", move |s, tx| {
                    let tools = (self.access)(s).1;
                    tools.finding = !tools.finding;
                    tx.focus(if tools.finding { "md-query" } else { self.key }, false);
                    Ok(())
                })
                .px(9.)
                .min_h(40.),
            );
        for command in [
            ("table", "Table", "table"),
            ("undo", "Undo", "undo"),
            ("redo", "Redo", "redo"),
            ("number", "Number", "1. "),
            ("quote", "Quote", "> "),
            ("code", "Code", "`"),
            ("strike", "Strike", "~~"),
            ("highlight", "Highlight", "=="),
            ("url", "URL", "["),
            ("indent", "Indent", "  "),
            ("outdent", "Outdent", ""),
        ] {
            bar = bar.child(self.button(t, command));
        }
        for (ch, name, rgb) in markdown::COLORS {
            bar = bar.child(
                t.action(format!("md-{name}"), "●", move |s, tx| {
                    let (edit, _) = (self.access)(s);
                    let (a, b) = edit.range();
                    let value = format!("=={ch}{}==", edit.selected());
                    format::replace(edit, a..b, &value);
                    edit.set_selection(a + 2 + ch.len_utf8(), b + 2 + ch.len_utf8());
                    tx.focus(self.key, false);
                    Ok(())
                })
                .min_h(44.)
                .w(44.)
                .fill(Color::srgb(rgb).alpha(0.45))
                .label(format!("{name} highlight")),
            );
        }
        bar
    }

    fn search(self, t: Theme, tools: &Tools) -> El {
        let mut panel = col().key("md-search").gap(6.).w_full();
        for (id, label, action, edit, replace) in [
            ("md-query", "Find in note", "Next", &tools.query, false),
            (
                "md-replacement",
                "Replace with",
                "Replace",
                &tools.replacement,
                true,
            ),
        ] {
            let find = move |s: &mut State| {
                let (edit, tools) = (self.access)(s);
                tools.find(edit, replace)
            };
            panel = panel.child(
                row()
                    .w_full()
                    .gap(8.)
                    .child(
                        text_input(edit, TextStyle::new(15., 450.))
                            .key(id)
                            .label(label)
                            .placeholder(label, t.quiet)
                            .single_line()
                            .w(0.)
                            .grow(1.)
                            .h(42.)
                            .px(10.)
                            .py(10.)
                            .fill(t.bg)
                            .color(t.ink)
                            .radius(8.)
                            .on_edit(move |s: &mut State| {
                                let tools = (self.access)(s).1;
                                if replace {
                                    &mut tools.replacement
                                } else {
                                    &mut tools.query
                                }
                            })
                            .on_key_preview(move |s: &mut State, ev, tx| {
                                if ev.key != Key::Escape {
                                    return false;
                                }
                                (self.access)(s).1.finding = false;
                                tx.focus(self.key, true);
                                true
                            })
                            .on_submit(move |s: &mut State, _| {
                                s.notice = find(s).err().unwrap_or_default()
                            }),
                    )
                    .child(t.button(format!("{id}-go"), action, find).w(90.)),
            );
        }
        panel
    }

    #[cfg(any(test, target_os = "macos", target_os = "ios", target_os = "linux"))]
    pub(super) fn view<'a>(
        self,
        t: Theme,
        edit: &TextEdit,
        tools: &Tools,
        names: impl Iterator<Item = (&'a str, Option<&'a str>)>,
    ) -> El {
        col()
            .w_full()
            .gap(6.)
            .child(self.toolbar(t, tools))
            .child(self.content(t, edit, tools, Default::default(), names, 340.))
    }

    pub(super) fn content<'a>(
        self,
        t: Theme,
        edit: &TextEdit,
        tools: &Tools,
        actions: markdown::Actions,
        names: impl Iterator<Item = (&'a str, Option<&'a str>)>,
        height: f32,
    ) -> El {
        let mut content = col().key("md-editor").instant_changes().gap(6.).w_full();
        if tools.preview {
            return content.child(
                col()
                    .key("md-read")
                    .w_full()
                    .max_h(height + 38.)
                    .scroll(ScrollSpec::default())
                    .pr(12.)
                    .child(preview(t, &edit.text, actions).key("md-rendered"))
                    .scroll_bar_styled(t.scrollbar()),
            );
        }
        let mut height = height;
        if tools.more {
            height = (height - 46.).max(180.);
            content = content.child(self.extra(t, tools.live));
            if tools.finding {
                content = content.child(self.search(t, tools));
            }
        }
        let mut first = None;
        let mut suggestions = row().key("md-suggestions").gap(5.).w_full().scroll_x();
        let link = format::unfinished(edit);
        if let Some((_, fragment)) = link {
            let query = fragment.to_lowercase();
            // Graph links resolve to the file path. A heading can differ
            // from its file name (particularly the owner's Me.md).
            let safe = |s: &str| !s.contains(['[', ']', '|', '#', '\n', '\r']);
            for (i, (target, name)) in names
                .map(|(path, label)| {
                    let path = path.strip_suffix(".md").unwrap_or(path);
                    (path, label.unwrap_or(path))
                })
                .filter(|(target, name)| {
                    safe(target)
                        && safe(name)
                        && (name.to_lowercase().contains(&query)
                            || target.to_lowercase().contains(&query))
                })
                .take(6)
                .enumerate()
            {
                let title = if target == name {
                    name.to_owned()
                } else {
                    format!("{target}|{name}")
                };
                if i == 0 {
                    first = Some(title.clone());
                }
                suggestions = suggestions.child(t.action(
                    format!("md-suggestion-{i}"),
                    name,
                    move |s, tx| {
                        format::complete((self.access)(s).0, &title);
                        tx.focus(self.key, false);
                        Ok(())
                    },
                ));
            }
        }
        let offer_link = first.is_some();
        let completion = if link.is_none() {
            format::word(edit)
        } else {
            None
        };
        let field = text_input(edit, markdown::type_style(t, 0))
            .key(self.key)
            .label("Note body")
            .placeholder("Start writing…", t.quiet)
            .min_h(height)
            .wrap_anywhere()
            .w_full()
            .color(t.ink)
            .smart_quotes(false)
            .smart_dashes(false)
            .line_home_end(true)
            .return_inserts_newline(true)
            .on_edit(move |s: &mut State| (self.access)(s).0)
            .on_key_preview(move |s: &mut State, ev, tx| {
                if ev.key == Key::Tab
                    && ev.mods == rune::Mods::NONE
                    && let Some(title) = first.as_ref()
                {
                    format::complete((self.access)(s).0, title);
                    return true;
                }
                self.key(s, ev, tx)
            })
            .on_submit(move |s: &mut State, tx| self.save(s, tx));
        let field = markdown::live(field, edit, t).on_link(move |s: &mut State, id, tx| {
            let Some(at) = id
                .strip_prefix("check-")
                .and_then(|id| id.parse::<usize>().ok())
            else {
                return;
            };
            let edit = (self.access)(s).0;
            let Some(marker) = edit.text.get(at.saturating_sub(1)..at + 2) else {
                return;
            };
            let value = match marker {
                "[ ]" => "x",
                "[x]" | "[X]" => " ",
                _ => return,
            };
            let (anchor, focus) = (edit.anchor, edit.focus);
            format::replace(edit, at..at + 1, value);
            edit.set_selection(anchor, focus);
            tx.focus(self.key, false);
        });
        // The input must measure its full text for Rune to scroll to the caret.
        let viewport = col()
            .key("md-write")
            .w_full()
            .h(height)
            .scroll(ScrollSpec::default())
            .pr(12.)
            .child(field)
            .scroll_bar_styled(t.scrollbar());
        let mut writing = col().w(250.).min_w(230.).grow(1.).gap(4.).child(viewport);
        if offer_link {
            writing = writing.child(suggestions);
        } else {
            let mut footer = row().w_full().center_y().gap(8.).min_h(34.);
            if let Some((word, _)) = completion {
                footer = footer.child(
                    t.action("md-complete", format!("{word}   ⇥ Tab"), move |s, tx| {
                        let edit = (self.access)(s).0;
                        if let Some((current, suffix)) = format::word(edit)
                            && current == word
                        {
                            edit.undo_group(|edit| edit.insert(&suffix));
                        }
                        tx.focus(self.key, false);
                        Ok(())
                    })
                    .min_h(34.),
                );
            }
            let status = if edit.text.len() > 128 * 1024 {
                format!("{} KiB", edit.text.len().div_ceil(1024))
            } else {
                let count = edit
                    .text
                    .split_whitespace()
                    .filter(|word| word.contains(char::is_alphanumeric))
                    .count();
                format!(
                    "{}{} {}   ·   {} characters",
                    tools.keys.name(),
                    count,
                    if count == 1 { "word" } else { "words" },
                    edit.text.chars().count()
                )
            };
            if !edit.text.is_empty() {
                writing = writing.child(footer.child(t.small(status).w(0.).grow(1.).wrap()));
            }
        }
        let mut panes = row()
            .key("md-panes")
            .w_full()
            .flex_wrap()
            .gap(10.)
            .child(writing);
        if tools.live {
            panes = panes.child(
                col()
                    .key("md-split")
                    .max_h(height + 38.)
                    .scroll(ScrollSpec::default())
                    .w(250.)
                    .min_w(230.)
                    .grow(1.)
                    .padding(12.)
                    .child(preview(t, &edit.text, actions).key("md-live-preview"))
                    .scroll_bar_styled(t.scrollbar()),
            );
        }
        content.child(panes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn notes(s: &State, t: Theme, save: fn(&mut State) -> Outcome) -> El {
        notebook(save).view(
            t,
            &s.body,
            &s.markdown_editor,
            s.visible_notes().map(|n| (n.path.as_str(), None)),
        )
    }
    #[test]
    fn inline_checkbox_updates_the_markdown_and_undo_restores_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::open(dir.path()).unwrap();
        let src = "- [ ] Mint\n- [x] Lemons\n\n```\n- [ ] sample\n```";
        state.body = TextEdit::new(src);
        let mut rt = rune::Runtime::new(
            state,
            |s, _| notes(s, Theme::new(false), |_| Ok(())),
            (760., 660.),
            rune::Env::new(false, 1.),
        );
        rt.frame(0.);
        let body = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("body"))
            .unwrap();
        let [x, y, _, _] = body.rect;
        rt.pointer_down(x + 8., y + 13.);
        rt.pointer_up(x + 8., y + 13.);
        rt.frame(0.05);
        assert_eq!(rt.state.body.text, src.replacen("[ ]", "[x]", 1));
        rt.state.body.undo();
        assert_eq!(rt.state.body.text, src);
        rt.invalidate();
        rt.frame(0.65);
        let (second_x, second_y) = rt.find("check-14").unwrap();
        assert!(
            (second_x - x).abs() < 14.,
            "checkbox drifted off the marker"
        );
        rt.pointer_down(second_x, second_y);
        rt.pointer_up(second_x, second_y);
        rt.frame(0.05);
        assert_eq!(rt.state.body.text, src.replace("[x]", "[ ]"));
    }

    #[test]
    fn tab_accepts_a_word_with_undo_and_still_indents_an_empty_item() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        let src = "- [ ] limes\n- [ ] lim";
        s.body = TextEdit::new(src);
        let mut rt = rune::Runtime::new(
            s,
            |s, _| notes(s, Theme::new(false), |_| Ok(())),
            (820., 780.),
            rune::Env::new(false, 1.),
        );
        rt.frame(0.);
        let (x, y) = rt.find("body").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
        rt.state.body.set_caret(src.len());
        rt.invalidate();
        rt.frame(0.02);
        assert!(rt.find("md-complete").is_some());
        rt.key(Key::Tab.into());
        rt.frame(0.02);
        assert_eq!(rt.state.body.text, format!("{src}es"));
        assert!(rt.find("md-complete").is_none());
        rt.state.body.undo();
        assert_eq!(rt.state.body.text, src);
        rt.invalidate();
        rt.frame(0.02);
        rt.key(Key::Enter.into());
        rt.frame(0.02);
        assert_eq!(rt.state.body.text, format!("{src}\n- [ ] "));
        rt.key(Key::Tab.into());
        rt.frame(0.02);
        assert_eq!(rt.state.body.text, format!("{src}\n  - [ ] "));
    }

    #[test]
    fn last_named_task_fits_both_previews_even_with_a_trailing_empty_item() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.body = TextEdit::new(
            "# Dinner for six\n\n[[Jamie Lee]] is bringing bread at **six**. We’re making lentil soup.\n\n- [x] Red lentils\n- [ ] Two lemons\n- [ ] Fresh mint\n- [ ] limes\n- [ ] limon\n- [ ] futura\n- [ ] \n   ",
        );
        let mut rt = rune::Runtime::new(
            s,
            |s, _| notes(s, Theme::new(false), |_| Ok(())),
            (860., 800.),
            rune::Env::new(false, 1.),
        );
        for key in ["md-rendered", "md-live-preview"] {
            rt.state.markdown_editor.preview = key == "md-rendered";
            rt.state.markdown_editor.live = key == "md-live-preview";
            rt.invalidate();
            rt.frame(0.05);
            let elements = rt.elements();
            let pane = elements
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap();
            let item = elements
                .iter()
                .find(|e| e.text.as_deref() == Some("futura") && !e.exiting)
                .unwrap();
            assert!(
                item.rect[1] + item.rect[3] <= pane.rect[1] + pane.rect[3],
                "{key} clips futura at {:?} in {:?}",
                item.rect,
                pane.rect
            );
        }
    }

    #[test]
    fn replace_only_changes_a_found_selection_and_wraps() {
        let mut tools = Tools {
            query: TextEdit::new("é"),
            replacement: TextEdit::new("e"),
            ..Default::default()
        };
        let mut edit = TextEdit::new("café thé");
        edit.set_selection(0, 3);
        tools.find(&mut edit, true).unwrap();
        assert_eq!(edit.selected(), "é");
        tools.find(&mut edit, true).unwrap();
        assert_eq!(edit.text, "cafe thé");
        assert_eq!(edit.selected(), "é");
        tools.find(&mut edit, false).unwrap();
        assert_eq!(edit.range(), (7, 9));
        tools.reset();
        assert!(tools.find(&mut edit, true).is_err());
    }

    #[test]
    fn phone_editor_can_insert_a_link_and_save_without_a_graph() {
        use rune::{Env, Runtime};
        let tmp = tempfile::tempdir().unwrap();
        let mut state = State::open(tmp.path()).unwrap();
        state.notes.push(sakina_planner::Note {
            path: "Class/Review.md".into(),
            body: String::new(),
            modified: 0,
        });
        let mut rt = Runtime::new(
            state,
            |s: &State, _: &mut Cx<State>| {
                Theme::new(true)
                    .card()
                    .child(notes(s, Theme::new(true), |s| {
                        s.notice = s.body.text.clone();
                        Ok(())
                    }))
            },
            (375., 812.),
            Env::new(true, 1.),
        );
        rt.frame(0.);
        let tap = |rt: &mut Runtime<State>, id: &str| {
            let (x, y) = rt.find(id).unwrap_or_else(|| panic!("{id} absent"));
            assert!(
                (0.0..375.).contains(&x) && (0.0..812.).contains(&y),
                "{id} outside phone"
            );
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.02);
        };
        tap(&mut rt, "md-link");
        tap(&mut rt, "md-suggestion-0");
        assert_eq!(rt.state.body.text, "[[Class/Review]]");
        tap(&mut rt, "md-more");
        tap(&mut rt, "md-live");
        let (x, y) = rt.find("md-live-preview").unwrap();
        let (_, input_y) = rt.find("body").unwrap();
        assert!(
            x < 375. && y > input_y && y < 812.,
            "live preview={x} {y}, body={input_y}"
        );
        rt.key(KeyEvent {
            key: Key::Command('s'),
            mods: rune::Mods {
                cmd: true,
                ..Default::default()
            },
        });
        rt.frame(0.02);
        assert_eq!(rt.state.notice, "[[Class/Review]]");
    }
}
