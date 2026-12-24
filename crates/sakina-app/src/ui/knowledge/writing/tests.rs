use super::*;
use rune::{Env, Key, KeyEvent, Mods, Runtime};

fn command(c: char, shift: bool) -> KeyEvent {
    KeyEvent {
        key: Key::Command(c),
        mods: Mods {
            cmd: true,
            shift,
            ..Default::default()
        },
    }
}
fn key(rt: &mut Runtime<State>, e: impl Into<KeyEvent>) {
    rt.key(e.into());
    rt.frame(0.02);
}
fn tap(rt: &mut Runtime<State>, name: &str) {
    let (x, y) = rt.find(name).unwrap_or_else(|| panic!("missing {name}"));
    assert!(
        (0.0..1120.).contains(&x) && (0.0..780.).contains(&y),
        "{name} outside app {x} {y}"
    );
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
}

#[test]
fn graph_toolbar_shortcuts_modes_and_preview_work_in_a_real_text_field() {
    let root = tempfile::tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.scripted = true;
    crate::ui::knowledge::scene(&mut s);
    let mut rt = Runtime::new(s, view, (1120., 780.), Env::new(true, 1.));
    rt.frame(0.);
    tap(&mut rt, "knowledge-new-note");
    tap(&mut rt, "knowledge-title");
    key(&mut rt, Key::Text("Reading list".into()));
    key(&mut rt, Key::Enter);
    key(&mut rt, Key::Text("A book".into()));
    assert_eq!(rt.state.knowledge.input.text, "A book");
    key(&mut rt, command('a', false));
    tap(&mut rt, "md-bold");
    assert_eq!(rt.state.knowledge.input.text, "**A book**");
    key(&mut rt, command('b', false));
    assert_eq!(rt.state.knowledge.input.text, "A book");
    tap(&mut rt, "md-task");
    assert_eq!(rt.state.knowledge.input.text, "- [ ] A book");
    key(&mut rt, Key::End);
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.knowledge.input.text, "- [ ] A book\n- [ ] ");
    key(&mut rt, Key::Enter);
    key(&mut rt, Key::Text("[[Alex".into()));
    tap(&mut rt, "md-suggestion-0");
    assert!(
        rt.state
            .knowledge
            .input
            .text
            .ends_with("[[Me|Alex Rivera]]")
    );
    tap(&mut rt, "md-preview");
    assert!(rt.find("knowledge-body").is_none());
    tap(&mut rt, "md-preview");
    key(&mut rt, command('j', true));
    key(&mut rt, Key::Text("0".into()));
    key(&mut rt, Key::Text("x".into()));
    assert!(
        rt.state
            .knowledge
            .input
            .text
            .ends_with("\n[Me|Alex Rivera]]")
    );
    key(&mut rt, Key::Text("u".into()));
    key(&mut rt, command('e', true));
    let ctrl = |c: &str| KeyEvent {
        key: Key::Text(c.into()),
        mods: Mods {
            ctrl: true,
            ..Default::default()
        },
    };
    key(&mut rt, ctrl("a"));
    key(&mut rt, ctrl("k"));
    assert_eq!(rt.state.knowledge.input.text, "- [ ] A book\n");
    key(&mut rt, ctrl("y"));
    assert!(
        rt.state
            .knowledge
            .input
            .text
            .ends_with("[[Me|Alex Rivera]]")
    );
    key(&mut rt, command('e', true));
    key(&mut rt, Key::Enter);
    key(&mut rt, Key::Text("[[Sam Ri".into()));
    key(&mut rt, Key::Tab);
    assert!(
        rt.state
            .knowledge
            .input
            .text
            .ends_with("[[People/Sam Rivera|Sam Rivera]]")
    );
    tap(&mut rt, "md-more");
    tap(&mut rt, "md-live");
    assert!(rt.find("md-live-preview").is_some());
    key(&mut rt, command('f', false));
    assert!(rt.find("md-query").is_some());
    key(&mut rt, Key::Text("book".into()));
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.knowledge.input.selected(), "book");
    key(&mut rt, Key::Escape);
    key(&mut rt, command('s', false));
    assert!(
        rt.find("knowledge-save").is_some(),
        "notice = {} has draft = {}",
        rt.state.notice,
        rt.state.knowledge.draft.is_some()
    );
}
