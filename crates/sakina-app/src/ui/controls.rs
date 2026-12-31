//! Shared Rune controls. Screens own the data bindings and submit actions.
//! Use field for short values and text_area for paragraphs. Use line_input
//! and document only when the surrounding surface supplies its own frame.
//! Pair a field with its button using field_action. Use icon_button for tools
//! and pressable for custom content such as result rows and graph nodes.
use super::*;

pub(super) fn meter(t: Theme, done: usize, total: usize) -> El {
    let mut bar = row().w_full().h(5.).radius(2.5).fill(t.line);
    if done > 0 {
        bar = bar.child(
            el().w(0.)
                .grow(done as f32)
                .h(5.)
                .radius(2.5)
                .fill(t.accent),
        );
    }
    if done < total {
        bar = bar.child(el().w(0.).grow((total - done) as f32));
    }
    bar
}

use rune::{Align, Icon, icon, text_input};

macro_rules! symbol {
    ($name:ident, $body:literal) => {
        pub(super) static $name: rune::Icon = rune::Icon {
            name: concat!("sakina-", stringify!($name)),
            view: 24.,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</g>"
            ),
        };
    };
}

pub(super) use symbol;

// Android asks for 48 points, Apple for 44.
pub(super) const HEIGHT: f32 = if cfg!(target_os = "android") {
    48.
} else {
    44.
};
pub(super) const TOOL_SIZE: f32 = if cfg!(any(target_os = "ios", target_os = "android")) {
    HEIGHT
} else {
    36.
};

// Custom layouts (list items, checkboxes, graph nodes) retain their hit area.
pub(super) fn pressable(content: El, label: impl Into<String>) -> El {
    content.role("button").label(label.into()).focusable(true)
}

/// The same for a button that is part of a field's text.
pub(super) fn pressable_text(link: rune::Link, label: String) -> rune::Link {
    link.role("button").label(label)
}

impl Theme {
    pub(super) fn control_radius(self) -> f32 {
        match self.look {
            Look::Still => 11.,
            Look::Pace => 7.,
            Look::Folio => 8.,
            Look::Rhythm => 20.,
            Look::Compass => 9.,
        }
    }

    // Center the whole line, including its placeholder, caret and IME hit area.
    // Title, table and toolbar fields supply their own surface and width.
    pub(super) fn line_input(self, value: &TextEdit, style: TextStyle) -> El {
        text_input(value, style)
            .single_line()
            .align_y(Align::Center)
            .color(self.ink)
            .h(room(HEIGHT))
    }

    fn framed(self, field: El) -> El {
        field
            .w_full()
            .px(12.)
            .placeholder_font(font(15., 400.).lh(leading(15., 22.)))
            .radius(self.control_radius())
            .fill(self.bg)
            .border(1., self.line)
            .focus_ring(2., -2., self.accent)
    }

    pub(super) fn field(self, edit: &TextEdit, key: impl Into<String>, label: &str) -> El {
        self.framed(self.line_input(edit, font(16., 450.)))
            .key(key.into())
            .label(label)
            .placeholder(label, self.quiet)
    }

    pub(super) fn input(self, s: &State, hint: &str) -> El {
        self.field(&s.input, "input", hint)
            .on_edit(|s: &mut State| &mut s.input)
    }

    pub(super) fn document(self, edit: &TextEdit, style: TextStyle) -> El {
        text_input(edit, style)
            .w_full()
            .color(self.ink)
            .wrap_anywhere()
            .return_inserts_newline(true)
    }

    pub(super) fn text_area(self, edit: &TextEdit, key: impl Into<String>, label: &str) -> El {
        self.framed(self.document(edit, font(16., 450.).lh(leading(16., 22.))))
            .key(key.into())
            .label(label)
            .min_h(HEIGHT)
            .py(10.)
            .indent_with_tab(false)
    }

    pub(super) fn button_row(self, key: impl Into<String>, label: &str) -> El {
        pressable(row(), label)
            .selection_enabled(false)
            .key(key.into())
            .focus_ring(2., -2., self.accent)
    }

    pub(super) fn icon_button(
        self,
        key: impl Into<String>,
        label: &str,
        glyph: &'static Icon,
        ink: Color,
    ) -> El {
        self.button_row(key, label)
            .help(label)
            .size(TOOL_SIZE, TOOL_SIZE)
            .center()
            .radius(8.)
            .hover(self.card)
            .press(self.tint)
            .child(icon(glyph, 18.).color(ink))
    }

    pub(super) fn primary(
        self,
        key: &str,
        name: &str,
        f: impl Fn(&mut State, &mut Tx) -> Outcome + 'static,
    ) -> El {
        self.control(key.into(), name.into(), self.accent, self.bg, None, f)
            .hover(self.accent.alpha(0.9))
            .press(self.accent.alpha(0.8))
    }
    pub(super) fn button(
        self,
        key: impl Into<String>,
        name: impl Into<String>,
        f: impl Fn(&mut State) -> Outcome + 'static,
    ) -> El {
        self.action(key, name, move |s, _| f(s))
    }
    pub(super) fn action(
        self,
        key: impl Into<String>,
        name: impl Into<String>,
        f: impl Fn(&mut State, &mut Tx) -> Outcome + 'static,
    ) -> El {
        self.control(key.into(), name.into(), self.tint, self.accent, None, f)
    }
    pub(super) fn tool(
        self,
        key: impl Into<String>,
        name: &str,
        glyph: &'static Icon,
        f: impl Fn(&mut State, &mut Tx) -> Outcome + 'static,
    ) -> El {
        self.control(key.into(), name.into(), self.bg, self.quiet, Some(glyph), f)
            .px(5.)
    }

    pub(super) fn control(
        self,
        key: String,
        name: String,
        fill: Color,
        ink: Color,
        glyph: Option<&'static Icon>,
        f: impl Fn(&mut State, &mut Tx) -> Outcome + 'static,
    ) -> El {
        let mut button = self.button_row(key, &name).center();
        if let Some(icon_data) = glyph {
            button = button.gap(5.).child(icon(icon_data, 16.).color(ink));
        }
        button
            .px(13.)
            .max_w_full()
            .min_h(HEIGHT)
            .radius(self.control_radius())
            .fill(fill)
            .hover(self.accent.alpha(0.14))
            .press(self.accent.alpha(0.22))
            .child(
                labelled(name, 14., 600., ink)
                    .shrink()
                    .min_w(0.)
                    .wrap_anywhere()
                    .align(rune::Align::Center),
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                // A disappearing button would transfer keyboard focus to the
                // next editor and scroll the timer out of view on phones.
                if cfg!(any(target_os = "ios", target_os = "android")) {
                    tx.blur();
                }
                s.notice.clear();
                if let Err(e) = f(s, tx) {
                    s.notice = e;
                }
            })
    }
}

pub(super) fn field_action(field: El, action: El) -> El {
    row()
        .w_full()
        .gap(8.)
        .center_y()
        .child(field.w(0.).min_w(0.).grow(1.))
        .child(action)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Key, Runtime};

    #[test]
    fn select_copy_and_paste_use_the_current_card_or_editor() {
        let dir = tempfile::tempdir().unwrap();
        let s = State::open(dir.path()).unwrap();
        let mut rt = Runtime::new(
            s,
            |s, _| {
                let t = Theme::new(false);
                col()
                    .w_full()
                    .child(
                        t.card()
                            .child(t.heading("Title"))
                            .child(t.body("Hello world").key("words"))
                            .child(t.small("By River"))
                            .child(t.button("skip", "Skip", |_| Ok(()))),
                    )
                    .child(
                        t.text_area(&s.body, "edit", "Write")
                            .h(140.)
                            .on_edit(|s: &mut State| &mut s.body),
                    )
            },
            (360., 480.),
            Env::new(true, 1.),
        );
        let clipboard = rune::clipboard::memory();
        rt.use_clipboard(&clipboard);
        rt.frame(0.);
        let command = |rt: &mut Runtime<State>, c| {
            rt.key(rune::KeyEvent {
                key: Key::Command(c),
                mods: rune::Mods {
                    cmd: true,
                    logo: cfg!(target_os = "macos"),
                    ctrl: !cfg!(target_os = "macos"),
                    ..Default::default()
                },
            });
            rt.frame(0.05);
        };
        rt.update(|_, tx| tx.select_text("words", 0..5));
        command(&mut rt, 'c');
        assert_eq!(clipboard.text().unwrap().as_str(), "Hello");
        command(&mut rt, 'a');
        command(&mut rt, 'c');
        let all = "Title\nHello world\nBy River";
        assert_eq!(clipboard.text().unwrap().as_str(), all);
        let (x, y) = rt.find("edit").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.05);
        command(&mut rt, 'v');
        // Apply the clipboard reply on the next frame.
        rt.frame(0.05);
        assert_eq!(rt.state.body.text, all);
    }

    #[test]
    fn dragging_over_a_task_copies_its_title_without_completing_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.input = TextEdit::new("Visit the garden");
        s.edit_task(None).unwrap();
        let mut rt = Runtime::new(
            s,
            |s, _| task_row(Theme::new(false), &TaskList::new(s, false), 0),
            (360., 52.),
            Env::new(true, 1.),
        );
        rt.frame(0.);
        let [x, y, w, h] = rt.presented("toggle-0").unwrap().0;
        let y = y + h / 2.;
        rt.pointer_down(x + 34., y);
        rt.frame(0.02);
        rt.pointer_move(x + w - 10., y);
        rt.frame(0.02);
        rt.pointer_up(x + w - 10., y);
        rt.frame(0.02);
        assert_eq!(rt.selected_text().as_deref(), Some("Visit the garden"));
        assert!(!rt.state.tasks[0].done);
        rt.click("toggle-0");
        rt.frame(0.02);
        assert!(rt.state.tasks[0].done);
    }

    #[test]
    fn brief_time_is_centered_and_never_edits_the_underlying_draft() {
        for width in [320., 393., 760.] {
            let dir = tempfile::tempdir().unwrap();
            let mut s = State::open(dir.path()).unwrap();
            s.input = TextEdit::new("Unfinished note title");
            let mut rt = Runtime::new(
                s,
                |s, _| today_settings(s, Theme::new(false)),
                (width, 560.),
                Env::new(true, 1.),
            );
            let key = "brief-time-input";
            for value in ["", "08:15"] {
                rt.state.panel.brief_time = TextEdit::new(value);
                rt.invalidate();
                rt.frame(0.1);
                let ([x, y, w, h], _) = rt.presented(key).unwrap();
                let ([bx, by, bw, bh], _) = rt.presented("brief-time").unwrap();
                assert!(x + w < bx && bx + bw <= width);
                assert_eq!((y, h), (by, bh));
                for rect in [
                    rt.input_caret(key).unwrap(),
                    rt.text_line(key, 0).unwrap().rect,
                ] {
                    assert!(
                        (rect[1] + rect[3] * 0.5 - y - h * 0.5).abs() <= 1.,
                        "{width} {value} {rect:?} {y} {h}"
                    );
                }
            }
            rt.click("brief-time");
            assert_eq!(
                rt.state.data.rhythm.brief_minute, 495,
                "{}",
                rt.state.notice
            );
            assert!(rt.state.panel.brief_time.text.is_empty());
            assert_eq!(rt.state.input.text, "Unfinished note title");
        }
    }

    #[test]
    fn long_fields_stay_on_one_line_and_editors_keep_line_breaks() {
        for look in [
            Look::Still,
            Look::Pace,
            Look::Folio,
            Look::Rhythm,
            Look::Compass,
        ] {
            let mut rt = Runtime::new(
                (
                    look,
                    TextEdit::new("long search ".repeat(24)),
                    TextEdit::default(),
                ),
                |(look, query, note): &(Look, TextEdit, TextEdit), _| {
                    let t = look.theme(false);
                    col()
                        .w_full()
                        .gap(8.)
                        .child(
                            t.field(query, "find", "Search")
                                .on_edit(|s: &mut (Look, TextEdit, TextEdit)| &mut s.1),
                        )
                        .child(
                            t.text_area(note, "note", "Note")
                                .h(120.)
                                .on_edit(|s: &mut (Look, TextEdit, TextEdit)| &mut s.2),
                        )
                },
                (240., 320.),
                Env::new(true, 1.),
            );
            rt.frame(0.);
            assert_eq!(rt.text_line("find", 0).unwrap().next, None);
            let ([_, y, _, _], _) = rt.presented("note").unwrap();
            assert!((rt.input_caret("note").unwrap()[1] - y - 10.).abs() < 3.);
            rt.click("note");
            assert!(rt.state.2.focused);
            rt.key(Key::Enter.into());
            rt.frame(0.02);
            assert_eq!(rt.state.2.text, "\n");
        }
    }
}
