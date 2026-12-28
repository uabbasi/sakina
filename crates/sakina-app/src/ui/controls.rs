//! Shared Rune controls. Screens own the data bindings and submit actions.
//! Use field for short values and text_area for paragraphs. Use line_input
//! and document only when the surrounding surface supplies its own frame.
//! Pair a field with its button using field_action. Use icon_button for tools
//! and pressable for custom content such as result rows and graph nodes.
use super::*;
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

const HEIGHT: f32 = 44.;
pub(super) const TOOL_SIZE: f32 = if cfg!(any(target_os = "ios", target_os = "android")) {
    44.
} else {
    36.
};

// Custom layouts (list items, checkboxes, graph nodes) retain their hit area.
pub(super) fn pressable(content: El, label: impl Into<String>) -> El {
    content.role("button").label(label.into()).focusable(true)
}

impl Theme {
    fn control_radius(self) -> f32 {
        self.look.rounding() * 0.7
    }

    // Center the whole line, including its placeholder, caret and IME hit area.
    // Title, table and toolbar fields supply their own surface and width.
    pub(super) fn line_input(self, value: &TextEdit, style: TextStyle) -> El {
        text_input(value, style)
            .single_line()
            .align_y(Align::Center)
            .color(self.ink)
            .h(HEIGHT)
    }

    fn framed(self, field: El) -> El {
        field
            .w_full()
            .px(12.)
            .placeholder_font(TextStyle::new(15., 400.).lh(22.))
            .radius(self.control_radius())
            .fill(self.bg)
            .border(1., self.line)
            .focus_ring(2., -2., self.accent)
    }

    pub(super) fn field(self, edit: &TextEdit, key: impl Into<String>, label: &str) -> El {
        self.framed(self.line_input(edit, TextStyle::new(16., 450.)))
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
        self.framed(self.document(edit, TextStyle::new(16., 450.).lh(22.)))
            .key(key.into())
            .label(label)
            .min_h(HEIGHT)
            .py(10.)
            .indent_with_tab(false)
    }

    pub(super) fn button_row(self, key: impl Into<String>, label: &str) -> El {
        pressable(row(), label)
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
        self.control(key.into(), name.into(), self.accent, self.bg, f)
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
        self.control(key.into(), name.into(), self.tint, self.accent, f)
    }
    fn control(
        self,
        key: String,
        name: String,
        fill: Color,
        ink: Color,
        f: impl Fn(&mut State, &mut Tx) -> Outcome + 'static,
    ) -> El {
        self.button_row(key, &name)
            .center()
            .px(13.)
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
        for look in [Look::Still, Look::Pace, Look::Folio] {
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
