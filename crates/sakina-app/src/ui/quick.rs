use super::notes::clip;
use super::*;
use rune::Shortcut;
mod panel;

#[cfg(target_os = "macos")]
pub(crate) use panel::{attach, paste_article, sync};

pub(crate) fn allowed(s: &State) -> bool {
    !s.demo && !s.blocked && !s.scripted && s.enabled(Page::Notes)
}

fn save(folder: &std::path::Path, text: &str, route: Option<uuid::Uuid>) -> Outcome<String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Write something first.".into());
    }
    if text.len() > 65_536 {
        return Err("Too long for a quick note. Shorten it, or write it in Notes.".into());
    }
    if text.contains('\0') {
        return Err("Use plain text only.".into());
    }
    let id = uuid::Uuid::new_v4();
    let name = match route {
        Some(route) => format!("{route}_{id}.md"),
        None => format!("{id}.md"),
    };
    std::fs::create_dir_all(folder).map_err(message)?;
    sakina_storage::Folder::open(folder)
        .and_then(|dir| dir.replace(&name, None, text.as_bytes()))
        .map_err(message)?;
    Ok(name)
}

pub(crate) const DEFAULT_KEY: &str = "super+quote";
const RESERVED: [&str; 14] = [
    "super+q",
    "super+w",
    "super+tab",
    "super+space",
    "super+c",
    "super+v",
    "super+x",
    "super+z",
    "super+a",
    "super+s",
    "super+comma",
    "super+h",
    "super+m",
    "super+backquote",
];

fn modified(mods: rune::Mods) -> bool {
    mods.logo || mods.cmd || mods.ctrl || mods.alt
}

pub(crate) fn key(s: &State) -> Shortcut {
    s.data
        .quick_key
        .as_deref()
        .and_then(|v| v.parse::<Shortcut>().ok())
        .filter(|key| modified(key.modifiers()) && !RESERVED.contains(&key.to_string().as_str()))
        .unwrap_or_else(|| DEFAULT_KEY.parse().unwrap())
}

pub(crate) fn label(key: &Shortcut) -> String {
    let mut text = String::new();
    for part in key.to_string().split('+') {
        text.push_str(match part {
            "ctrl" => "⌃",
            "alt" => "⌥",
            "shift" => "⇧",
            "super" => "⌘",
            "quote" => "'",
            "slash" => "/",
            "comma" => ",",
            "period" => ".",
            "semicolon" => ";",
            "backquote" => "`",
            other => {
                let mut name = other.to_owned();
                name[..1].make_ascii_uppercase();
                text.push_str(&name);
                continue;
            }
        });
    }
    text
}

pub(crate) fn recording(s: &State) -> bool {
    s.quick_recording && s.page == Page::Settings && s.settings == Settings::Notebook
}

pub(crate) fn record(
    s: &mut State,
    ev: &rune::KeyEvent,
    physical: Option<rune::PhysicalKeyCode>,
) -> bool {
    if !recording(s) {
        s.quick_recording = false;
        return false;
    }
    let mods = ev.mods;
    let modified = modified(mods);
    if ev.key == rune::Key::Escape && !modified && !mods.shift {
        s.quick_recording = false;
        s.notice.clear();
        return true;
    }
    let Some(shortcut) = physical.and_then(|code| Shortcut::from_physical_key(code, mods).ok())
    else {
        return true;
    };
    let canonical = shortcut.to_string();
    if !modified {
        s.notice = "Use ⌘, ⌥ or ⌃ with one key.".into();
    } else if RESERVED.contains(&canonical.as_str()) {
        s.notice = format!(
            "{} is used by the Mac. Pick another shortcut.",
            label(&shortcut)
        );
    } else {
        s.notice = match s.update(|d, _| {
            d.quick_key = Some(canonical);
            d.quick_key_off = false;
            Ok(())
        }) {
            Ok(()) => {
                s.quick_recording = false;
                format!("Quick note shortcut is now {}.", label(&shortcut))
            }
            Err(e) => e,
        };
    }
    true
}

pub(super) fn settings(s: &State, t: Theme) -> El {
    let mut card = t.card().child(t.heading("Quick note shortcut"));
    if recording(s) {
        return card.child(t.body("Press the new shortcut, or Esc to cancel."));
    }
    let current = label(&key(s));
    let off = s.data.quick_key_off;
    let target = if s.inbox_route().is_some() {
        &format!("your vault’s {}/ folder", s.inbox_dir())
    } else {
        "the Notes inbox"
    };
    card=card.child(t.body(if off {format!("Shortcut off · {current}")} else {
        format!("Press {current} in any app to save a thought to {target}. It works while Sakina is running.")
    }));
    card.child(
        row()
            .gap(8.)
            .flex_wrap()
            .child(t.action("quick-change", "Change", |s, tx| {
                tx.blur();
                s.quick_recording = true;
                Ok(())
            }))
            .child(t.button(
                "quick-toggle",
                if off { "Turn on" } else { "Turn off" },
                |s| {
                    s.update(|d, _| {
                        d.quick_key_off = !d.quick_key_off;
                        Ok(())
                    })
                },
            )),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Key, KeyEvent, Mods, Shortcut};

    fn setup() -> (tempfile::TempDir, State) {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.navigate(Page::Settings);
        s.settings = Settings::Notebook;
        (root, s)
    }

    fn press(s: &mut State, name: &str, mods: Mods) -> bool {
        let code = name.parse::<Shortcut>().unwrap().physical_key();
        record(
            s,
            &KeyEvent {
                key: Key::Text(name.into()),
                mods,
            },
            Some(code),
        )
    }

    fn command() -> Mods {
        Mods {
            logo: true,
            ..Default::default()
        }
    }

    #[test]
    fn the_default_key_is_command_apostrophe() {
        let (_root, s) = setup();
        assert_eq!(label(&key(&s)), "⌘'");
        assert_eq!(label(&"ctrl+alt+n".parse().unwrap()), "⌃⌥N");
        assert_eq!(label(&"shift+super+slash".parse().unwrap()), "⇧⌘/");
    }

    #[test]
    fn recording_saves_the_new_key_and_it_survives_a_relaunch() {
        let (root, mut s) = setup();
        s.quick_recording = true;
        s.data.quick_key_off = true;
        assert!(press(&mut s, "slash", command()));
        assert_eq!(s.data.quick_key.as_deref(), Some("super+slash"));
        assert!(!s.quick_recording && !s.data.quick_key_off);
        assert_eq!(s.notice, "Quick note shortcut is now ⌘/.");
        assert_eq!(label(&key(&State::open(root.path()).unwrap())), "⌘/");
    }

    #[test]
    fn recording_refuses_reserved_and_unmodified_keys() {
        let (_root, mut s) = setup();
        s.quick_recording = true;
        assert!(press(&mut s, "q", command()));
        assert_eq!(s.notice, "⌘Q is used by the Mac. Pick another shortcut.");
        for shift in [false, true] {
            assert!(press(
                &mut s,
                "n",
                Mods {
                    shift,
                    ..Default::default()
                }
            ));
            assert_eq!(s.notice, "Use ⌘, ⌥ or ⌃ with one key.");
            assert!(recording(&s));
            assert!(s.data.quick_key.is_none());
        }
        assert!(record(&mut s, &Key::Escape.into(), None));
        assert!(!s.quick_recording && s.notice.is_empty());
        assert!(s.data.quick_key.is_none());
    }

    #[test]
    fn leaving_settings_stops_recording() {
        let (_root, mut s) = setup();
        for (page, section) in [
            (Page::Notes, Settings::Notebook),
            (Page::Settings, Settings::General),
        ] {
            s.quick_recording = true;
            s.page = page;
            s.settings = section;
            assert!(!recording(&s));
            assert!(!press(&mut s, "slash", command()));
            assert!(!s.quick_recording && s.data.quick_key.is_none());
        }
    }

    #[test]
    fn capture_regression_unsafe_saved_shortcuts_use_the_default() {
        let (_root, mut s) = setup();
        for key_name in ["super+q", "shift+n", "n"] {
            s.data.quick_key = Some(key_name.into());
            assert_eq!(key(&s).to_string(), DEFAULT_KEY);
        }
    }

    #[test]
    fn an_unparseable_saved_key_falls_back_to_the_default() {
        let (_root, mut s) = setup();
        s.data.quick_key = Some("not a key".into());
        assert_eq!(label(&key(&s)), "⌘'");
    }
}

#[cfg(test)]
mod capture_tests {
    use super::*;
    use std::fs;

    #[test]
    fn vault_inbox_shortcut_stages_and_files_only_with_a_current_connection() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let vault = s.vault();
        crate::ui::plugins::install_fixture(&mut s);
        let binding = s.markdown_binding();
        let route = uuid::Uuid::new_v4();
        s.update(|d, _| {
            d.vault = Some(vault.clone());
            d.vault_inbox = Some(route);
            d.vault_plugin = binding;
            Ok(())
        })
        .unwrap();
        let folder = root.path().join("QuickNotes");
        let name = save(&folder, "First #garden", Some(route)).unwrap();
        notes::inbox::refresh(&mut s);
        assert!(!folder.join(&name).exists());
        assert_eq!(s.notes.len(), 1);
        assert_eq!(s.notes[0].body, "First #garden");
        let mut second = State::open(root.path()).unwrap();
        second
            .update(|d, _| {
                d.vault_inbox = None;
                Ok(())
            })
            .unwrap();
        let name = save(&folder, "Stay here", Some(route)).unwrap();
        notes::inbox::refresh(&mut s);
        assert_eq!(s.notes.len(), 1);
        assert!(folder.join(name).exists());
    }

    #[test]
    fn save_writes_one_uuid_markdown_file_the_inbox_shows() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let folder = s.root.join("QuickNotes");
        let name = save(&folder, "  call dentist \n", None).unwrap();
        assert!(uuid::Uuid::try_parse(name.strip_suffix(".md").unwrap()).is_ok());
        assert_eq!(
            fs::read_to_string(folder.join(&name)).unwrap(),
            "call dentist"
        );
        notes::inbox::refresh(&mut s);
        assert_eq!(
            sakina_storage::Folder::open(&folder)
                .unwrap()
                .notes()
                .unwrap()
                .len(),
            1
        );
        assert!(s.notes.is_empty());
        s.navigate(Page::Notes);
        let mut rt = rune::Runtime::new(s, crate::view, (1120., 780.), rune::Env::new(true, 1.));
        rt.frame(0.);
        assert!(rt.find("file-quick-0").is_some());
    }
    #[test]
    fn save_counts_bytes_after_trimming_and_refuses_blank_long_and_nul() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path();
        assert!(save(folder, " \n\t ", None).is_err());
        assert!(save(folder, &"a".repeat(65_536), None).is_ok());
        assert_eq!(
            save(folder, &"a".repeat(65_537), None).unwrap_err(),
            "Too long for a quick note. Shorten it, or write it in Notes."
        );
        assert!(save(folder, &"é".repeat(32_769), None).is_err());
        assert!(save(folder, &format!(" {} ", "a".repeat(65_536)), None).is_ok());
        assert_eq!(
            save(folder, "a\0b", None).unwrap_err(),
            "Use plain text only."
        );
        assert_eq!(
            sakina_storage::Folder::open(folder)
                .unwrap()
                .notes()
                .unwrap()
                .len(),
            2
        );
    }
    #[test]
    fn capture_is_not_allowed_in_the_sample_workspace_when_blocked_or_with_notes_off() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        assert!(allowed(&s));
        assert!(panel::wanted(&s).is_some());
        s.data.quick_key_off = true;
        assert!(panel::wanted(&s).is_none());
        s.data.quick_key_off = false;
        s.demo = true;
        assert!(!allowed(&s));
        s.demo = false;
        s.blocked = true;
        assert!(!allowed(&s));
        s.blocked = false;
        s.scripted = true;
        assert!(!allowed(&s));
        s.scripted = false;
        s.features
            .as_mut()
            .unwrap()
            .set(s.storage.as_ref(), "notes", false)
            .unwrap();
        assert!(!allowed(&s));
    }
    #[test]
    fn capture_regression_preserves_import_review() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.preview(
            crate::FileKind::Tasks,
            b"- [ ] Pick up tea <!-- sakina-task:8cd2bb0a-5287-46fa-b013-9208ed771e21 -->\n",
        )
        .unwrap();
        notes::nudge(&mut s);
        assert!(s.preview.is_some());
        assert_eq!(s.data.voice_hints, 0);
    }

    #[test]
    fn the_nudge_shows_three_times_then_never() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        for expected in [true, true, true, false] {
            assert_eq!(notes::nudge(&mut s), expected);
        }
        let mut reopened = State::open(root.path()).unwrap();
        assert!(!notes::nudge(&mut reopened));
    }
}
