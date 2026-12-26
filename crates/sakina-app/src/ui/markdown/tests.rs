use super::*;
use rune::{Env, Runtime};

#[test]
fn list_preview_reads_like_markdown() {
    let source =
        "---\ntags: [lab]\n---\n# Biology lab\n\nMeet [[Jamie Lee|Jamie]] at the **greenhouse**.";
    assert_eq!(super::preview(source), "Meet Jamie at the greenhouse.");
    assert_eq!(
        super::preview("- [ ] Red lentils\n- [ ] Mint"),
        "Red lentils"
    );
}

#[test]
fn a_task_changes_one_byte_even_with_indent_unicode_and_mixed_newlines() {
    let source = "# 🌙\r\n\r\n- [X]  thé  \n  - [ ] one\r\n    - [ ] two\r\n";
    assert_eq!(progress(source), (1, 3));
    assert_eq!(toggled(source, 2), Some(source.replace("[X]", "[ ]")));
    assert_eq!(toggled(source, 3), Some(source.replacen("[ ]", "[x]", 1)));
    assert_eq!(
        toggled(source, 4),
        Some(source.replace("[ ] two", "[x] two"))
    );
    assert_eq!(toggled("1. [ ] hello", 0).as_deref(), Some("1. [x] hello"));
    assert_eq!(
        toggled("> * [x] hello", 0).as_deref(),
        Some("> * [ ] hello")
    );
    assert_eq!(
        toggled("-   [ ] hello", 0).as_deref(),
        Some("-   [x] hello")
    );
    assert!(toggled(source, usize::MAX).is_none());
}

#[test]
fn examples_in_code_metadata_and_plain_text_are_never_actions() {
    let source = "---\n- [ ] property\n---\n\n```md\n- [ ] sample\n```\n\n`- [ ] example`\n\n    * [ ] code\n\n- [ ]busy\n\n[ ] nope";
    assert!(
        decorations(source, 0..0, Theme::new(false))
            .boxes
            .is_empty()
    );
    assert_eq!(progress(source), (0, 0));
    for n in 0..source.lines().count() {
        assert_eq!(toggled(source, n), None, "line {n}");
    }
}

fn preview(s: &State, _: &mut Cx<State>) -> El {
    notes(
        Theme::new(false),
        &s.body.text,
        Some(|s, i| {
            s.body = TextEdit::new(toggled(&s.body.text, i).unwrap());
            Ok(())
        }),
        |s, name| {
            s.input = TextEdit::new(name);
            Ok(())
        },
    )
}

fn tap(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.05);
}

#[test]
fn phone_taps_change_tasks_and_follow_only_local_targets() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = State::open(dir.path()).unwrap();
    let source = "# Tonight\n\n- [ ] **Pack** a *picnic* for [[People/Ari#Gear|Ari]]\n- [X] Check `weather`\n\n> ~~Stay~~ Go!\n\n1. First\n2. Next\n\n| Day | Place |\n| :--- | :--- |\n| Sun | Hill |\n\n```\n- [ ] example\n```\n\n[web](https://example.com) ![photo](https://example.com/image) [[../outside]] [[file:///private]] [[/wrong]]";
    state.body = TextEdit::new(source);
    let mut rt = Runtime::new(state, preview, (320., 800.), Env::new(true, 1.));
    rt.frame(0.);
    let labels: Vec<_> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    for expected in [
        "Tonight",
        "Pack a picnic for Ari",
        "Check weather",
        "Stay Go!",
        "1.",
        "Next",
        "Place",
        "Hill",
        "- [ ] example",
    ] {
        assert!(
            labels.iter().any(|v| v == expected),
            "{expected} in {labels:?}"
        );
    }
    assert!(rt.find("md-link-1").is_none());
    assert!(rt.find("md-task-14").is_none());
    tap(&mut rt, "md-link-0");
    assert_eq!(rt.state.input.text, "People/Ari#Gear");
    tap(&mut rt, "md-task-2");
    assert_eq!(rt.state.body.text, source.replacen("[ ]", "[x]", 1));
    tap(&mut rt, "md-task-2");
    assert_eq!(rt.state.body.text, source);
    assert!(rt.take_url_requests().is_empty());
}

#[test]
fn preview_has_no_activatable_controls_even_for_valid_syntax() {
    let mut rt = Runtime::new(
        (),
        |_, _| render(Theme::new(true), "- [ ] [[Example]]"),
        (320., 640.),
        Env::new(true, 1.),
    );
    rt.frame(0.);
    assert!(rt.find("md-task-0").is_none());
    assert!(rt.find("md-link-0").is_none());
    assert!(rt.take_url_requests().is_empty());
}

#[test]
fn live_markdown_keeps_source_and_reveals_the_active_line() {
    let source = "# Title\n**café** and [[People/Ari|Ari]]\n*edit*\n\x60**code**\x60";
    let cursor = source.find("edit").unwrap();
    let Decorations {
        spans,
        hidden,
        skip,
        ..
    } = decorations(source, cursor..cursor, Theme::new(true));
    assert_eq!(spans.len(), 5);
    assert_eq!(
        skip.iter().map(|r| &source[r.clone()]).collect::<Vec<_>>(),
        ["[[People/Ari|Ari]]", "\x60**code**\x60"]
    );
    let mut display = source.to_owned();
    for r in hidden.into_iter().rev() {
        display.replace_range(r, "");
    }
    assert_eq!(display, "Title\ncafé and Ari\n*edit*\n**code**");
}

#[test]
fn attachment_links_use_one_label_and_never_open_remote_files() {
    let root = tempfile::tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.body = TextEdit::new(
        "![[Paper.pdf]]\n\n[Page](docs/book.pdf#page=3)\n\n![alt](https://outside/a.png) ![](../a.jpg)",
    );
    let mut rt = Runtime::new(s, preview, (360., 820.), Env::new(false, 1.));
    rt.frame(0.);
    let labels: Vec<_> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    assert!(labels.iter().any(|v| v == "Open · Paper.pdf"), "{labels:?}");
    tap(&mut rt, "md-link-0");
    assert_eq!(rt.state.input.text, "Paper.pdf");
    tap(&mut rt, "md-link-1");
    assert_eq!(rt.state.input.text, "docs/book.pdf#page=3");
    assert!(rt.find("md-link-2").is_none());
    assert!(rt.take_url_requests().is_empty());
}

#[test]
fn large_sections_preserve_unicode_and_do_not_cut_through_code() {
    let source = format!(
        "{}\n\n~~~\n{}\n- [ ] literal\n~~~\r\n\r\n- [ ] real\n",
        "🌙\r\n\r\n".repeat(12000),
        "🌲".repeat(70000)
    );
    let parts = sections(&source);
    assert!(parts.len() > 2);
    assert!(parts.iter().all(|r| r.bytes.len() <= 65536));
    assert_eq!(
        parts
            .iter()
            .map(|r| &source[r.bytes.clone()])
            .collect::<String>(),
        source
    );
    assert_eq!(
        parts
            .iter()
            .filter(|r| !r.plain)
            .map(|r| progress(&source[r.bytes.clone()]).1)
            .sum::<usize>(),
        1
    );
}
