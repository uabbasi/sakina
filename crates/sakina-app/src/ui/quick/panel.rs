use super::*;
use std::path::PathBuf;

#[derive(Default)]
pub(crate) struct Quick {
    pub text: TextEdit,
    pub folder: Option<PathBuf>,
    route: Option<uuid::Uuid>,
    pub hint: bool,
    clipping: bool,
    voice: Option<u64>,
    listening: bool,
    save_after_voice: bool,
    transcript: String,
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
    if q.clipping {
        return;
    }
    if q.listening {
        q.save_after_voice = true;
        stop_voice(q);
        return;
    }
    finish_voice(q);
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
    let link = (q.look == Look::Still)
        .then(|| clip::link(&q.text.text))
        .flatten()
        .map(|u| format!("<{u}>"));
    if let Err(error) = save(folder, link.as_deref().unwrap_or(&q.text.text), q.route) {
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
unsafe extern "C" {
    fn sakina_voice_start(id: u64, callback: extern "C" fn(u64, i32, *const std::ffi::c_char));
    fn sakina_voice_stop(id: u64);
}

#[cfg(all(target_os = "macos", not(test)))]
extern "C" fn voice_callback(id: u64, status: i32, text: *const std::ffi::c_char) {
    // SAFETY: QuickVoice lends a non-null, NUL-terminated string only for this call.
    let message = unsafe { std::ffi::CStr::from_ptr(text) }
        .to_string_lossy()
        .into_owned();
    if let Some((_, panel)) = mac::HANDLES.get() {
        panel.update(move |q, tx| {
            if q.voice != Some(id) {
                return;
            }
            let save = q.save_after_voice && status == 0 && message.is_empty();
            voice_update(q, id, status, &message);
            if save {
                submit(q, tx);
            }
        });
    }
}

#[cfg(any(test, target_os = "macos"))]
fn voice_update(q: &mut Quick, id: u64, status: i32, text: &str) {
    if q.voice != Some(id) {
        return;
    }
    if status == 1 {
        q.listening = true;
        q.transcript = text.into();
    } else {
        q.voice = None;
        finish_voice(q);
        q.error = text.into();
    }
}

fn stop_voice(q: &Quick) {
    if let Some(_id) = q.voice {
        #[cfg(all(target_os = "macos", not(test)))]
        // SAFETY: The bridge takes a value, and releases only this session.
        unsafe {
            sakina_voice_stop(_id)
        };
    }
}
fn finish_voice(q: &mut Quick) {
    stop_voice(q);
    q.voice = None;
    q.save_after_voice = false;
    q.listening = false;
    if !q.transcript.is_empty() {
        q.text.insert(&q.transcript);
        q.transcript.clear();
    }
}

fn dictate(q: &mut Quick, tx: &mut Tx) {
    tx.focus("quick-text", false);
    if q.voice.is_some() {
        stop_voice(q);
        return;
    }
    if q.clipping {
        return;
    }
    q.error.clear();
    #[cfg(all(target_os = "macos", not(test)))]
    {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        q.voice = Some(id);
        // SAFETY: Callback has static lifetime and dispatches to this panel.
        unsafe { sakina_voice_start(id, voice_callback) };
    }
    #[cfg(any(test, not(target_os = "macos")))]
    {
        q.error = "Open the installed Sakina app to use the microphone.".into();
    }
}

fn clip_article(q: &mut Quick, _: &mut Tx) {
    #[cfg(not(target_os = "macos"))]
    let _ = q;
    #[cfg(target_os = "macos")]
    if q.voice.is_some() || q.look != Look::Still {
        return;
    }
    #[cfg(target_os = "macos")]
    if !q.clipping
        && let Some((main, panel)) = mac::HANDLES.get()
        && let Some(folder) = q.folder.clone()
        && let Some(url) = clip::link(&q.text.text)
    {
        let original = q.text.text.clone();
        let route = q.route;
        q.error.clear();
        q.clipping = true;
        if let Err(e) = rune::task::spawn("Save article", move || {
            let article = clip::article(&url);
            let link_only = article.is_none();
            let result = save(
                &folder,
                &article.unwrap_or_else(|| format!("<{url}>")),
                route,
            );
            if result.is_ok() {
                main.update(move |s, _| {
                    notes::inbox::refresh(s);
                    if !s.blocked && !s.demo && s.notice.is_empty() && s.inbox_route() == route {
                        s.notice = if link_only {
                            "Saved the link to Inbox. The article text was unavailable."
                        } else {
                            "Saved the article to Inbox."
                        }
                        .into();
                    }
                });
            }
            panel.update(move |q, tx| {
                q.clipping = false;
                if let Err(e) = result {
                    q.error = e;
                    return;
                }
                if q.text.text == original && q.route == route {
                    q.text = TextEdit::default();
                    if !link_only {
                        tx.close_window();
                        return;
                    }
                }
                if link_only {
                    q.error = "Saved the link only. Couldn’t read a public article.".into();
                }
            });
        }) {
            q.clipping = false;
            q.error = message(e);
        }
    }
}

controls::symbol!(
    MIC,
    r#"<rect x="9" y="2" width="6" height="13" rx="3"/><path d="M5 10v2a7 7 0 0 0 14 0v-2M12 19v3M9 22h6"/>"#
);
pub(crate) fn view(q: &Quick, cx: &mut Cx<Quick>) -> El {
    TEXT_SCALE.set(cx.system_text_scale().clamp(1., 3.2));
    let t = q.look.palette(q.light.unwrap_or_else(|| !cx.system_dark()));
    capped(|| panel_content(q, t))
}

fn panel_content(q: &Quick, t: Theme) -> El {
    let field = t
        .text_area(&q.text, "quick-text", "Quick note")
        .placeholder(
            if q.look == Look::Still {
                "Write a note or paste an article URL"
            } else {
                "Quick note"
            },
            t.quiet,
        )
        .w(0.)
        .min_w(0.)
        .grow(1.)
        .h(60.)
        .on_edit(|q: &mut Quick| &mut q.text)
        .on_input_key(|q: &mut Quick, ev: &rune::KeyEvent, tx: &mut Tx| {
            q.error.clear();
            match ev.key {
                rune::Key::Enter
                    if (ev.mods.logo || ev.mods.cmd)
                        && q.look == Look::Still
                        && clip::link(&q.text.text).is_some() =>
                {
                    clip_article(q, tx)
                }
                rune::Key::Enter if !ev.mods.shift => submit(q, tx),
                rune::Key::Escape => {
                    finish_voice(q);
                    tx.close_window()
                }
                _ => return false,
            }
            true
        });
    let mic = t
        .button_row(
            "quick-mic",
            if q.voice.is_some() {
                "Stop dictation"
            } else {
                "Start dictation on this Mac"
            },
        )
        .size(44., 44.)
        .center()
        .radius(10.)
        .fill(t.tint)
        .hover(t.line)
        .preserve_focus_on_press(true)
        .child(if q.voice.is_some() {
            el().size(15., 15.).radius(3.).fill(t.error)
        } else {
            rune::icon(&MIC, 20.).color(t.accent)
        })
        .on_press(dictate);
    let mut footer = row().w_full().center_y().justify_between();
    if q.voice.is_some() {
        let status = if !q.listening {
            "Waiting for permission…"
        } else if q.transcript.is_empty() {
            "Listening on this Mac…"
        } else {
            &q.transcript
        };
        footer = footer
            .child(
                labelled(status, 14., 520., t.accent)
                    .w(0.)
                    .grow(1.)
                    .truncate(),
            )
            .child(labelled("Stop to insert", 13., 500., t.quiet));
    } else if q.clipping {
        footer = footer.child(t.small("Saving article to Inbox…"));
    } else {
        let link = q.look == Look::Still && clip::link(&q.text.text).is_some();
        footer = footer.child(labelled(
            if link {
                "Return saves link"
            } else if q.route.is_some() {
                "Return → Vault Inbox"
            } else {
                "Return saves · Esc closes"
            },
            13.,
            450.,
            t.quiet,
        ));
        if link {
            footer = footer.child(
                t.button_row("quick-clip", "Save article to Inbox as Markdown")
                    .px(10.)
                    .min_h(34.)
                    .center()
                    .radius(8.)
                    .fill(t.tint)
                    .hover(t.line)
                    .child(labelled("Save article  ⌘↩", 14., 600., t.accent))
                    .on_press(clip_article),
            );
        } else if q.hint {
            footer = footer
                .child(labelled("Dictate on this Mac", 13., 450., t.quiet).key("quick-nudge"));
        }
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
pub(crate) use mac::{attach, paste_article, sync};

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
        .on_focus(|q, focused, tx| {
            if !focused && (q.voice.is_none() || q.listening) {
                finish_voice(q);
                tx.close_window()
            }
        });
        let (panel, _) = app.window(
            WindowSpec::from_app("quick", launcher).options(WindowOptions::launcher_panel()),
        );
        let _ = HANDLES.set((app.handle(), panel));
    }

    fn summon(s: &mut State, tx: &mut Tx) {
        if wanted(s).is_none() {
            return;
        }
        present(s, tx, None);
    }

    pub(crate) fn paste_article(s: &mut State, tx: &mut Tx) -> Outcome {
        let route = s.inbox_route();
        tx.read_clipboard(move |s: &mut State, content, tx| {
            if s.page != Page::Home
                || !allowed(s)
                || route != s.inbox_route()
                || s.onboarding.look() != Look::Still
            {
                return;
            }
            if let Some(url) = clip::link(content.text()) {
                present(s, tx, Some(url.to_string()));
            } else {
                s.notice =
                    "Copy one article URL in your browser, then choose Paste article link.".into();
            }
        });
        Ok(())
    }

    fn present(s: &mut State, tx: &mut Tx, link: Option<String>) {
        let Some((_, panel)) = HANDLES.get() else {
            return;
        };
        let folder = s.root.join("QuickNotes");
        let route = s.inbox_route();
        let hint = notes::nudge(s);
        let look = s.onboarding.look();
        let light = (!s.data.match_device).then(|| look.light(s.data.light));
        panel.update(move |q, tx| {
            // Esc preserves the text. Never redirect it to a newly connected vault.
            if q.text.text.is_empty() {
                q.route = route;
            } else if q.route != route {
                q.route = None;
            }
            prepare(q, folder, hint);
            if let Some(url) = link {
                if q.text.text.is_empty() && q.voice.is_none() && !q.clipping {
                    q.text = TextEdit::new(url);
                } else {
                    q.error = "Finish your quick note first. Your clipboard hasn’t changed.".into();
                }
            }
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
    fn the_mic_button_preserves_text_when_speech_is_unavailable() {
        let root = tempfile::tempdir().unwrap();
        let mut rt = box_for(root.path(), "keep me", true);
        let (x, y) = rt.find("quick-mic").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
        assert_eq!(
            rt.state.error,
            "Open the installed Sakina app to use the microphone."
        );
        assert_eq!(rt.state.text.text, "keep me");
        assert!(rt.state.text.focused);
    }

    #[test]
    fn speech_keeps_existing_text_and_ignores_late_results() {
        let mut q = Quick {
            voice: Some(3),
            text: TextEdit::new("One "),
            ..Default::default()
        };
        q.text.set_caret(4);
        voice_update(&mut q, 3, 1, "two");
        voice_update(&mut q, 3, 1, "two three");
        assert!(q.listening);
        finish_voice(&mut q);
        voice_update(&mut q, 3, 1, "late");
        assert_eq!(q.text.text, "One two three");
        assert!(!q.listening && q.transcript.is_empty());
    }

    #[test]
    fn plain_return_saves_a_link_without_fetching() {
        let root = tempfile::tempdir().unwrap();
        let mut rt = box_for(root.path(), "https://example.org/path", false);
        rt.key(Key::Enter.into());
        rt.frame(0.02);
        let path = fs::read_dir(root.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.extension().is_some_and(|ext| ext == "md"))
            .unwrap();
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            "<https://example.org/path>"
        );
    }
    #[test]
    fn article_action_appears_only_for_a_single_url() {
        let root = tempfile::tempdir().unwrap();
        for (text, clip) in [
            ("https://example.org/path", true),
            ("Read https://example.org", false),
        ] {
            let rt = box_for(root.path(), text, true);
            assert_eq!(rt.find("quick-clip").is_some(), clip);
            if clip {
                assert!(rt.find("quick-clip").unwrap().1 < 120.);
            }
        }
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
