use super::*;
use rune::Shortcut;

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

pub(crate) fn key(s: &State) -> Shortcut {
    s.data
        .quick_key
        .as_deref()
        .and_then(|v| v.parse().ok())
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
    let modified = mods.logo || mods.cmd || mods.ctrl || mods.alt;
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
    card=card.child(t.body(if off {format!("Shortcut off · {current}")} else {
        format!("Press {current} in any app to save a thought to the Notes inbox. It works while Sakina is running.")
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
    fn an_unparseable_saved_key_falls_back_to_the_default() {
        let (_root, mut s) = setup();
        s.data.quick_key = Some("not a key".into());
        assert_eq!(label(&key(&s)), "⌘'");
    }
}
