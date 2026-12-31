use super::*;
use std::path::PathBuf;

#[derive(Default)]
pub(crate) struct Quick {
    pub text: TextEdit,
    pub folder: Option<PathBuf>,
    pub hint: bool,
    pub error: String,
    look: Look,
    light: Option<bool>,
}

fn prepare(q: &mut Quick, folder: PathBuf, hint: bool) {
    q.folder = Some(folder);
    q.hint = hint;
    q.error.clear();
    q.text.focused = true;
}

fn submit(q: &mut Quick, tx: &mut Tx) {
    if q.text.text.trim().is_empty() {
        q.text = TextEdit::new("");
        q.error.clear();
        tx.close_window();
        return;
    }
    let Some(folder) = &q.folder else {
        q.error = "Sakina isn’t ready. Try again.".into();
        return;
    };
    if let Err(error) = save(folder, &q.text.text) {
        q.error = error;
        return;
    }
    q.text = TextEdit::new("");
    q.error.clear();
    tx.close_window();
    #[cfg(target_os = "macos")]
    if let Some((main, _)) = mac::HANDLES.get() {
        main.update(|s, _| notes::inbox::refresh(s));
    }
}

#[cfg(all(target_os = "macos", not(test)))]
fn dictate() -> bool {
    use rune_objc::{AnyObject, BOOL, from_objc_bool, lookup_class, msg_send, sel};
    let Some(class) = lookup_class(c"NSApplication") else {
        return false;
    };
    let nil = std::ptr::null_mut::<AnyObject>();
    // SAFETY: This button runs on the main thread and sends the standard AppKit action to the first responder.
    unsafe {
        let app: *mut AnyObject = msg_send![class, sharedApplication];
        let accepted: BOOL = msg_send![app, sendAction: sel!(startDictation:), to: nil, from: nil];
        from_objc_bool(accepted)
    }
}

#[cfg(any(test, not(target_os = "macos")))]
fn dictate() -> bool {
    false
}

pub(crate) fn view(q: &Quick, cx: &mut Cx<Quick>) -> El {
    TEXT_SCALE.set(cx.system_text_scale().clamp(1., 3.2));
    let t = q.look.palette(q.light.unwrap_or_else(|| !cx.system_dark()));
    capped(|| panel_content(q, t))
}

fn panel_content(q: &Quick, t: Theme) -> El {
    let field = t
        .text_area(&q.text, "quick-text", "Quick note")
        .placeholder("Quick note", t.quiet)
        .w(0.)
        .min_w(0.)
        .grow(1.)
        .h(64.)
        .on_edit(|q: &mut Quick| &mut q.text)
        .on_input_key(|q: &mut Quick, ev: &rune::KeyEvent, tx: &mut Tx| {
            match ev.key {
                rune::Key::Enter if !ev.mods.shift => submit(q, tx),
                rune::Key::Escape => tx.close_window(),
                _ => return false,
            }
            true
        });
    let mic = t
        .button_row("quick-mic", "Start dictation")
        .size(44., 44.)
        .center()
        .radius(10.)
        .fill(t.tint)
        .hover(t.accent.alpha(0.2))
        .child(labelled("🎤", 20., 500., t.ink))
        .on_press(|q: &mut Quick, tx: &mut Tx| {
            tx.focus("quick-text", false);
            q.error=if dictate(){ String::new() }else{
                "Dictation is off. Turn it on in System Settings → Keyboard → Dictation, or type here.".into()
            };
        });
    let mut footer = row().w_full().center_y().justify_between().child(labelled(
        "Return saves · Esc closes",
        13.,
        450.,
        t.quiet,
    ));
    if q.hint {
        footer = footer.child(labelled("Press 🎤 to speak", 13., 450., t.quiet).key("quick-nudge"));
    }
    let mut card = col()
        .w_full()
        .h_full()
        .radius(14.)
        .clip_rounded(14.)
        .fill(t.card)
        .border(1., t.line)
        .padding(12.)
        .gap(6.)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .window_drag()
                .child(field)
                .child(mic),
        );
    if q.error.is_empty() {
        card = card.child(footer);
    } else {
        card = card.child(
            t.small(&q.error)
                .color(t.error)
                .key("quick-error")
                .wrap_anywhere(),
        );
    }
    card
}

pub(super) fn wanted(s: &State) -> Option<Shortcut> {
    (allowed(s) && !s.data.quick_key_off && !recording(s)).then(|| key(s))
}

#[cfg(target_os = "macos")]
pub(crate) use mac::{attach, sync};

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use rune::{
        Align, AppHandle, DisplayTarget, OverlayPlacement, ScreenEdge, ShortcutError, ShortcutId,
        WindowOptions, WindowSpec,
    };
    use std::sync::{Mutex, OnceLock};

    pub(super) static HANDLES: OnceLock<(AppHandle<State>, AppHandle<Quick>)> = OnceLock::new();

    pub(crate) fn attach(app: &mut App<State>) {
        let launcher = App::new(AppSpec::new(
            "Quick note",
            (480., 132.),
            || unreachable!(),
            view,
        ))
        .windowless()
        .init(|| {
            let mut q = Quick::default();
            q.text.focused = true;
            q
        })
        .on_focus(|_, focused, tx| {
            if !focused {
                tx.close_window()
            }
        });
        let (panel, _) = app.window(
            WindowSpec::from_app("quick", launcher).options(WindowOptions::launcher_panel()),
        );
        let _ = HANDLES.set((app.handle(), panel));
    }

    fn summon(s: &mut State, tx: &mut Tx) {
        let Some((_, panel)) = HANDLES.get() else {
            return;
        };
        if wanted(s).is_none() {
            return;
        }
        let folder = s.root.join("QuickNotes");
        let hint = notes::nudge(s);
        let look = s.onboarding.look();
        let light = (!s.data.match_device).then(|| look.light(s.data.light));
        panel.update(move |q, tx| {
            prepare(q, folder, hint);
            q.look = look;
            q.light = light;
            tx.focus("quick-text", false);
        });
        panel.place(
            DisplayTarget::Primary,
            OverlayPlacement::Edge {
                edge: ScreenEdge::Top,
                margin: 150.,
                align: Align::Center,
                inset: 0.,
            },
        );
        if let Some(token) = tx.activation_token() {
            panel.activate(token);
        } else {
            panel.open();
        }
    }

    pub(crate) fn sync(s: &mut State) -> bool {
        static BOUND: Mutex<Option<(Shortcut, ShortcutId)>> = Mutex::new(None);
        let Some((main, _)) = HANDLES.get() else {
            return false;
        };
        if !recording(s) {
            s.quick_recording = false;
        }
        let desired = wanted(s);
        let mut bound = BOUND.lock().unwrap();
        if bound.as_ref().map(|(key, _)| key) == desired.as_ref() {
            return false;
        }
        if let Some((_, id)) = bound.take() {
            let _ = main.unregister_shortcut(id);
        }
        let Some(key) = desired else { return false };
        match main.register_shortcut(key.clone(), summon) {
            Ok(id) => *bound = Some((key, id)),
            Err(ShortcutError::NotRunning) => (),
            Err(e) => {
                let reason = if matches!(e, ShortcutError::Conflict) {
                    format!(
                        "is used by {}",
                        main.shortcut_owner(&key)
                            .unwrap_or_else(|| "another app".into())
                    )
                } else {
                    format!("couldn’t be registered ({e})")
                };
                let result = s.update(|d, _| {
                    d.quick_key_off = true;
                    Ok(())
                });
                s.notice = match result {
                    Ok(()) => format!(
                        "{} {reason}. The quick note shortcut is off. Pick another in Settings → Notes.",
                        label(&key)
                    ),
                    Err(error) => format!("{} {reason}. {error}", label(&key)),
                };
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Key, KeyEvent, Mods, Runtime};
    use std::fs;

    fn box_for(folder: &std::path::Path, text: &str, hint: bool) -> Runtime<Quick> {
        let mut q = Quick::default();
        prepare(&mut q, folder.to_owned(), hint);
        q.text = TextEdit::new(text);
        q.text.focused = true;
        let mut rt = Runtime::new(q, view, (480., 132.), Env::new(true, 2.));
        rt.frame(0.);
        rt.update(|_, tx| tx.focus("quick-text", false));
        rt.frame(0.);
        assert!(rt.state.text.focused, "quick-text did not receive focus");
        rt
    }
    #[test]
    fn return_saves_the_text_clears_the_box_and_shift_return_adds_a_line() {
        let root = tempfile::tempdir().unwrap();
        let mut rt = box_for(root.path(), "", true);
        rt.key(Key::Text("milk".into()).into());
        rt.frame(0.02);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods {
                shift: true,
                ..Default::default()
            },
        });
        rt.frame(0.02);
        rt.key(Key::Text("eggs".into()).into());
        rt.frame(0.02);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
        rt.key(Key::Enter.into());
        rt.frame(0.02);
        let mut files = fs::read_dir(root.path()).unwrap().filter(|f| {
            f.as_ref()
                .unwrap()
                .path()
                .extension()
                .is_some_and(|ext| ext == "md")
        });
        assert_eq!(
            fs::read_to_string(files.next().unwrap().unwrap().path()).unwrap(),
            "milk\neggs"
        );
        assert!(files.next().is_none());
        assert!(rt.state.text.text.is_empty() && rt.state.error.is_empty());
    }
    #[test]
    fn a_refused_save_keeps_the_text_and_says_why() {
        let root = tempfile::tempdir().unwrap();
        let text = "a".repeat(65_537);
        let mut rt = box_for(root.path(), &text, false);
        rt.key(Key::Enter.into());
        rt.frame(0.02);
        assert_eq!(
            rt.state.error,
            "Too long for a quick note. Shorten it, or write it in Notes."
        );
        assert_eq!(rt.state.text.text, text);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    }
    #[test]
    fn return_on_a_blank_box_writes_nothing() {
        let root = tempfile::tempdir().unwrap();
        let mut rt = box_for(root.path(), "  \n", false);
        rt.key(Key::Enter.into());
        rt.frame(0.02);
        assert!(rt.state.error.is_empty());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    }
    #[test]
    fn the_mic_button_says_how_to_turn_dictation_on_when_it_cannot_start() {
        let root = tempfile::tempdir().unwrap();
        let mut rt = box_for(root.path(), "keep me", true);
        let (x, y) = rt.find("quick-mic").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
        assert_eq!(
            rt.state.error,
            "Dictation is off. Turn it on in System Settings → Keyboard → Dictation, or type here."
        );
        assert_eq!(rt.state.text.text, "keep me");
        assert!(rt.state.text.focused);
    }

    #[test]
    fn escape_keeps_what_was_typed() {
        let root = tempfile::tempdir().unwrap();
        let mut rt = box_for(root.path(), "", false);
        rt.key(Key::Text("half a thought".into()).into());
        rt.frame(0.02);
        rt.key(Key::Escape.into());
        rt.frame(0.02);
        assert_eq!(rt.state.text.text, "half a thought");
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    }
    #[test]
    fn summoning_again_keeps_unsaved_text() {
        let mut q = Quick {
            text: TextEdit::new("draft"),
            error: "old".into(),
            ..Default::default()
        };
        let other = std::path::PathBuf::from("other");
        prepare(&mut q, other.clone(), true);
        assert_eq!(q.text.text, "draft");
        assert_eq!(q.folder, Some(other));
        assert!(q.hint && q.error.is_empty());
    }
    #[test]
    fn capture_regression_voice_hint_fits_inside_the_panel() {
        let root = tempfile::tempdir().unwrap();
        let rt = box_for(root.path(), "", true);
        let elements = rt.elements();
        let hint = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("quick-nudge"))
            .unwrap();
        let [x, _, width, _] = hint.rect;
        assert!(width > 0. && x + width <= 480., "{:?}", hint.rect);
    }

    #[test]
    fn the_box_shows_the_field_the_mic_and_the_nudge_only_when_asked() {
        let root = tempfile::tempdir().unwrap();
        for hint in [false, true] {
            let rt = box_for(root.path(), "", hint);
            assert!(rt.find("quick-text").is_some() && rt.find("quick-mic").is_some());
            assert_eq!(rt.find("quick-nudge").is_some(), hint);
        }
    }
}
