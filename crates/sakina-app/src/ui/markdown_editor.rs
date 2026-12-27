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
nav::symbol!(UNDO, r#"<path d="M9 5l-6 6 6 6M3 11h11a6 6 0 016 6v2"/>"#);
nav::symbol!(REDO, r#"<path d="M15 5l6 6-6 6M21 11H10a6 6 0 00-6 6v2"/>"#);
nav::symbol!(
    TABLE,
    r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18M3 14h18M12 9v11"/>"#
);
nav::symbol!(
    NUMBER,
    r#"<path d="M10 7h11M10 17h11M3 5l2-1v6M3 15a2 2 0 014 0c0 1-4 4-4 4h4"/>"#
);
nav::symbol!(QUOTE, r#"<path d="M4 5v14M9 7h12M9 12h10M9 17h6"/>"#);
nav::symbol!(CODE, r#"<path d="M7 7l-5 5 5 5M17 7l5 5-5 5M14 4l-4 16"/>"#);
nav::symbol!(
    STRIKE,
    r#"<path d="M18 7c-1-5-12-4-11 1 0 2 3 3 5 4m4 1c5 5-5 11-11 4M3 12h18"/>"#
);
nav::symbol!(
    MARK,
    r#"<path d="M3 21h9M5 16l3-3 4 4-3 3H5zM7 12l9-9 5 5-9 9z"/>"#
);
nav::symbol!(
    OUTBOUND,
    r#"<path d="M13 4h7v7M20 4l-9 9M10 5H5v14h14v-5"/>"#
);
nav::symbol!(
    INDENT,
    r#"<path d="M3 5h18M3 19h18M12 10h9M12 14h9M3 9l4 3-4 3"/>"#
);
nav::symbol!(
    OUTDENT,
    r#"<path d="M3 5h18M3 19h18M12 10h9M12 14h9M7 9l-4 3 4 3"/>"#
);
nav::symbol!(
    SPLIT,
    r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M12 4v16"/>"#
);
mod format;
mod keys;

#[derive(Default)]
pub(crate) struct Tools {
    pub(super) preview: bool,
    pub(super) live: bool,
    pub(super) focus: bool,
    more: bool,
    keys: keys::Keys,
    before_press: Option<(usize, usize)>,
    finding: bool,
    slash_choice: Option<usize>,
    slash_dismissed: bool,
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
        if self.key == "body" && ev.is_command('f') && ev.mods.shift && !ev.mods.alt {
            if !tx.key_repeat() {
                tools.focus = !tools.focus;
                tools.more = false;
                tools.finding = false;
            }
            return true;
        }
        if edit.has_extra_carets() {
            return false;
        }
        if tools.keys.handle(edit, ev) {
            return true;
        }
        if !tools.slash_dismissed
            && ev.mods == rune::Mods::NONE
            && matches!(ev.key, Key::Up | Key::Down | Key::Escape | Key::Enter)
        {
            let matches = format::commands(edit);
            if !matches.is_empty() {
                let i = tools.slash_choice.unwrap_or(0).min(matches.len() - 1);
                match ev.key {
                    Key::Escape => {
                        tools.slash_dismissed = true;
                        return true;
                    }
                    Key::Up | Key::Down => {
                        tools.slash_choice = Some(if ev.key == Key::Down {
                            (i + 1) % matches.len()
                        } else {
                            (i + matches.len() - 1) % matches.len()
                        });
                        return true;
                    }
                    Key::Enter if tools.slash_choice.is_some() || matches.len() == 1 => {
                        format::insert_command(edit, matches[i].1);
                        tools.slash_choice = None;
                        return true;
                    }
                    _ => {}
                }
            }
        }
        tools.slash_choice = None;
        tools.slash_dismissed = false;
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
                    tools.more = false;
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
            Key::Escape if tools.focus && !tools.finding => {
                tools.focus = false;
                true
            }
            Key::Escape if tools.more || tools.finding => {
                tools.more = false;
                tools.finding = false;
                true
            }
            _ => false,
        }
    }

    fn tool(t: Theme, id: &str, label: &str, glyph: &'static Icon) -> El {
        let size = if cfg!(any(target_os = "ios", target_os = "android")) {
            44.
        } else {
            36.
        };
        row()
            .key(format!("md-{id}"))
            .label(label)
            .help(label)
            .role("button")
            .focusable(true)
            .size(size, size)
            .radius(7.)
            .center()
            .hover(t.card)
            .press(t.tint)
            .child(icon(glyph, 18.).color(t.ink))
    }

    fn format(
        self,
        t: Theme,
        (id, label, glyph, token): (&str, &str, &'static Icon, &'static str),
    ) -> El {
        Self::tool(t, id, label, glyph).on_press(move |s: &mut State, tx: &mut Tx| {
            let (edit, tools) = (self.access)(s);
            format::apply(edit, token);
            tools.more = false;
            tx.focus(self.key, false);
        })
    }

    pub(super) fn toolbar(self, t: Theme, tools: &Tools, compact: bool) -> El {
        let mode = t
            .action(
                "md-preview",
                if tools.preview { "Write" } else { "Read" },
                move |s, tx| {
                    let tools = (self.access)(s).1;
                    tools.preview = !tools.preview;
                    tools.more = false;
                    tools.finding = false;
                    if !tools.preview {
                        tx.focus(self.key, false);
                    }
                    Ok(())
                },
            )
            .fill(t.bg)
            .px(8.);
        let mut bar = row().key("md-toolbar").w_full().center_y();
        if tools.preview {
            return bar.child(mode);
        }
        if !compact {
            bar = bar.child(self.format(t, ("heading", "Heading", &HEADING, "## ")));
        }
        for command in [
            ("bold", "Bold", &BOLD, "**"),
            ("italic", "Italic", &ITALIC, "*"),
            ("task", "Checklist", &TASK, "- [ ] "),
            ("link", "Link to note", &LINK, "[["),
        ] {
            bar = bar.child(self.format(t, command));
        }
        if !compact {
            bar = bar.child(self.format(t, ("bullets", "Bulleted list", &LIST, "- ")));
        }
        bar.child(
            Self::tool(
                t,
                "more",
                if tools.more {
                    "Close formatting tools"
                } else {
                    "More formatting tools"
                },
                &nav::MORE,
            )
            .fill(if tools.more { t.tint } else { t.bg })
            .on_press(move |s: &mut State, _: &mut Tx| {
                let tools = (self.access)(s).1;
                tools.more = !tools.more;
            }),
        )
        .child(el().grow(1.))
        .child(el().w(1.).h(18.).fill(t.line))
        .child(mode)
    }

    pub(super) fn panels(self, t: Theme, tools: &Tools, compact: bool) -> Option<El> {
        if tools.preview || (!tools.more && !tools.finding) {
            return None;
        }
        let mut panel = col().w_full().gap(8.).py(6.);
        if tools.more {
            panel = panel.child(self.extra(t, tools.live, compact));
        }
        if tools.finding {
            panel = panel.child(self.search(t, tools));
        }
        Some(panel)
    }

    fn extra(self, t: Theme, live: bool, compact: bool) -> El {
        let mut bar = row()
            .key("md-extra")
            .w_full()
            .flex_wrap()
            .center_y()
            .gap(2.)
            .child(
                Self::tool(
                    t,
                    "live",
                    if live {
                        "Hide preview"
                    } else {
                        "Split preview"
                    },
                    &SPLIT,
                )
                .fill(if live { t.tint } else { t.bg })
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    let tools = (self.access)(s).1;
                    tools.live = !tools.live;
                    tools.more = false;
                    tx.focus(self.key, false);
                }),
            )
            .child(
                Self::tool(t, "find", "Find and replace", &nav::SEARCH).on_press(
                    move |s: &mut State, tx: &mut Tx| {
                        let tools = (self.access)(s).1;
                        tools.more = false;
                        tools.finding = true;
                        tx.focus("md-query", true);
                    },
                ),
            );
        if self.key == "body" {
            bar = bar.child(
                t.action("md-focus", "Focus", |s, tx| {
                    s.markdown_editor.focus = true;
                    s.markdown_editor.more = false;
                    s.markdown_editor.finding = false;
                    tx.focus("body", false);
                    Ok(())
                })
                .help("Hide navigation while writing")
                .fill(t.bg)
                .min_h(36.)
                .px(8.),
            );
        }
        if compact {
            bar = bar
                .child(self.format(t, ("heading", "Heading", &HEADING, "## ")))
                .child(self.format(t, ("bullets", "Bulleted list", &LIST, "- ")));
        }
        for command in [
            ("undo", "Undo", &UNDO, "undo"),
            ("redo", "Redo", &REDO, "redo"),
            ("table", "Insert table", &TABLE, "table"),
            ("number", "Numbered list", &NUMBER, "1. "),
            ("quote", "Quote", &QUOTE, "> "),
            ("code", "Inline code", &CODE, "\x60"),
            ("strike", "Strikethrough", &STRIKE, "~~"),
            ("highlight", "Highlight", &MARK, "=="),
            ("url", "Web link", &OUTBOUND, "["),
            ("indent", "Indent", &INDENT, "  "),
            ("outdent", "Outdent", &OUTDENT, ""),
        ] {
            bar = bar.child(self.format(t, command));
        }
        let mut colors = row().center_y();
        for (ch, name, rgb) in markdown::COLORS {
            let label = format!("{name} highlight");
            let size = if cfg!(any(target_os = "android", target_os = "ios")) {
                44.
            } else {
                29.
            };
            colors = colors.child(
                row()
                    .key(format!("md-{name}"))
                    .size(size, size)
                    .role("button")
                    .focusable(true)
                    .label(&label)
                    .help(label)
                    .center()
                    .radius(6.)
                    .hover(t.card)
                    .press(t.tint)
                    .child(el().size(13., 13.).radius(7.).fill(Color::srgb(rgb)))
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        let (edit, tools) = (self.access)(s);
                        if edit.preedit().is_some() || edit.has_extra_carets() {
                            return;
                        }
                        let (a, b) = edit.range();
                        let value = format!("=={ch}{}==", edit.selected());
                        format::replace(edit, a..b, &value);
                        edit.set_selection(a + 2 + ch.len_utf8(), b + 2 + ch.len_utf8());
                        tools.more = false;
                        tx.focus(self.key, false);
                    }),
            );
        }
        bar.child(colors)
    }

    fn search(self, t: Theme, tools: &Tools) -> El {
        let mut panel = col().key("md-search").gap(6.).w_full().child(
            row()
                .w_full()
                .center_y()
                .child(t.small("Find and replace"))
                .child(el().grow(1.))
                .child(
                    Self::tool(t, "close-find", "Close find", &nav::CLOSE).on_press(
                        move |s: &mut State, tx: &mut Tx| {
                            (self.access)(s).1.finding = false;
                            tx.focus(self.key, false);
                        },
                    ),
                ),
        );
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
            .child(self.toolbar(t, tools, true))
            .children(self.panels(t, tools, true))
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
        let content = col().key("md-editor").instant_changes().gap(6.).w_full();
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
        if tools.finding {
            height = (height - 138.).max(180.);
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
        let commands = if tools.slash_dismissed {
            vec![]
        } else {
            format::commands(edit)
        };
        let completion = if link.is_none() && commands.is_empty() {
            format::word(edit)
        } else {
            None
        };
        let field = text_input(edit, markdown::type_style(t, 0))
            .key(self.key)
            .label("Note body")
            .placeholder("Start writing, or type / for commands", t.quiet)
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
        let (field, links) = markdown::live(field, edit, t, actions);
        let follow = actions.follow;
        // Rune moves the caret on press. Only restore it on a completed link tap,
        // so dragging across the same text still selects normally.
        let field = field
            .on_input_press(move |s: &mut State, _, _| {
                let (edit, tools) = (self.access)(s);
                tools.before_press = Some((edit.anchor, edit.focus));
                false
            })
            .on_link(move |s: &mut State, id, tx| {
                if let Some(target) = id
                    .strip_prefix("edit-link-")
                    .and_then(|id| id.parse::<usize>().ok())
                    .and_then(|i| links.get(i))
                {
                    let (edit, tools) = (self.access)(s);
                    if let Some((anchor, focus)) = tools.before_press.take() {
                        edit.set_selection(anchor, focus);
                    }
                    target.open(s, tx, follow);
                    return;
                }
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
        } else if !commands.is_empty() {
            let i = tools.slash_choice.unwrap_or(0).min(commands.len() - 1);
            let (label, token) = commands[i];
            let mut choices = row().w_full().center_y().gap(4.);
            if commands.len() > 1 {
                for (id, caption, step) in [("prev", "‹", commands.len() - 1), ("next", "›", 1)]
                {
                    let next = (i + step) % commands.len();
                    choices = choices.child(
                        t.action(format!("md-command-{id}"), caption, move |s, tx| {
                            (self.access)(s).1.slash_choice = Some(next);
                            tx.focus(self.key, false);
                            Ok(())
                        })
                        .label(if id == "prev" {
                            "Previous command"
                        } else {
                            "Next command"
                        })
                        .fill(t.bg)
                        .min_w(40.),
                    );
                }
            }
            writing = writing.child(
                choices
                    .child(
                        t.action("md-command", format!("{label}  ↵"), move |s, tx| {
                            let (edit, tools) = (self.access)(s);
                            format::insert_command(edit, token);
                            tools.slash_choice = None;
                            tx.focus(self.key, false);
                            Ok(())
                        })
                        .px(8.),
                    )
                    .child(el().grow(1.))
                    .child(
                        Self::tool(t, "dismiss-command", "Dismiss commands", &nav::CLOSE).on_press(
                            move |s: &mut State, tx: &mut Tx| {
                                (self.access)(s).1.slash_dismissed = true;
                                tx.focus(self.key, false);
                            },
                        ),
                    ),
            );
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
            let (sample, label) = if edit.selected().is_empty() {
                (edit.text.as_str(), tools.keys.name())
            } else {
                (edit.selected(), "Selection   ·   ")
            };
            let status = if sample.len() > 128 * 1024 {
                format!("{label}{} KiB", sample.len().div_ceil(1024))
            } else {
                let words = sample
                    .split_whitespace()
                    .filter(|word| word.contains(char::is_alphanumeric))
                    .count();
                let chars = sample.chars().count();
                format!(
                    "{label}{words} {}   ·   {chars} {}",
                    if words == 1 { "word" } else { "words" },
                    if chars == 1 {
                        "character"
                    } else {
                        "characters"
                    }
                )
            };
            if !edit.text.is_empty() && !tools.more {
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
    fn tap_tool(rt: &mut rune::Runtime<State>, key: &str) {
        rt.frame(0.1);
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.03);
    }

    #[test]
    fn expanded_tools_fit_above_title_and_preserve_selection() {
        for size in [(320., 650.), (393., 852.), (820., 760.), (1120., 780.)] {
            let dir = tempfile::tempdir().unwrap();
            let mut s = State::open(dir.path()).unwrap();
            notes::compose(&mut s, "Title", "Fresh mint").unwrap();
            s.body.set_selection(0, 5);
            let mut rt = rune::Runtime::new(s, view, size, rune::Env::new(true, 1.));
            tap_tool(&mut rt, "md-more");
            let (_, title) = rt.find("input").unwrap();
            for key in [
                "md-bold",
                "md-task",
                "md-live",
                "md-find",
                "md-table",
                "md-outdent",
                "md-Purple",
            ] {
                let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key} missing"));
                assert!(
                    x > 0. && x < size.0 && y > 0. && y < title,
                    "{size:?} {key} {x} {y} title={title}"
                );
            }
            tap_tool(&mut rt, "md-highlight");
            assert_eq!(rt.state.body.text, "==Fresh== mint");
            assert!(rt.find("md-extra").is_none());
            rt.state.body.undo();
            assert_eq!(rt.state.body.text, "Fresh mint");
        }
    }

    #[test]
    fn slash_commands_are_opt_in_and_undo_as_one_edit() {
        for line in [
            "https://example.org/table",
            "/usr/bin",
            "    /table",
            "~~~\n/table",
            "/",
        ] {
            let mut e = TextEdit::new(line);
            e.set_caret(line.len());
            if line == "/" {
                assert!(format::commands(&e).len() > 1);
            } else {
                assert!(format::commands(&e).is_empty());
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        let source = "Café\r\n/tab";
        notes::compose(&mut s, "Title", source).unwrap();
        s.body.set_caret(source.len());
        let mut rt = rune::Runtime::new(s, view, (390., 844.), rune::Env::new(true, 1.));
        tap_tool(&mut rt, "body");
        rt.state.body.set_caret(source.len());
        rt.invalidate();
        rt.frame(0.05);
        assert!(rt.find("md-command").is_some());
        rt.key(Key::Enter.into());
        rt.frame(0.02);
        assert!(
            rt.state
                .body
                .text
                .starts_with("Café\r\n| Column 1 | Column 2 |"),
            "{}",
            rt.state.body.text
        );
        rt.state.body.undo();
        assert_eq!(rt.state.body.text, source);
    }
    #[test]
    fn focus_keeps_the_draft_and_restores_the_toolbar() {
        for size in [(393., 852.), (1120., 780.)] {
            let dir = tempfile::tempdir().unwrap();
            let mut s = State::open(dir.path()).unwrap();
            notes::compose(&mut s, "Title", "Fresh mint").unwrap();
            s.body.set_selection(0, 5);
            let mut rt = rune::Runtime::new(s, view, size, rune::Env::new(true, 1.));
            tap_tool(&mut rt, "md-more");
            tap_tool(&mut rt, "md-focus");
            assert!(rt.find("md-toolbar").is_none());
            assert!(rt.find("sidebar").is_none());
            assert!(rt.find("exit-focus").is_some());
            assert!(rt.find("create").is_some());
            assert_eq!(rt.state.body.selected(), "Fresh");
            rt.key(Key::Escape.into());
            rt.frame(0.1);
            assert!(rt.find("md-toolbar").is_some());
            rt.key(KeyEvent {
                key: Key::Command('f'),
                mods: rune::Mods {
                    cmd: true,
                    shift: true,
                    ..Default::default()
                },
            });
            rt.frame(0.05);
            assert!(rt.find("exit-focus").is_some());
            tap_tool(&mut rt, "exit-focus");
            assert_eq!(rt.state.body.text, "Fresh mint");
        }
    }
}
