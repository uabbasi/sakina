use super::*;
use rune::{Env, Runtime};

#[test]
fn copy_spans_paragraphs_and_uses_visible_link_text() {
    let mut rt = Runtime::new(
        (),
        |_, _| {
            render(
                Theme::new(false),
                "First **line**\n\nRead [[Basil|the guide]].",
            )
            .key("article")
        },
        (340., 300.),
        Env::new(true, 1.),
    );
    rt.frame(0.);
    rt.update(|_, tx| tx.select_all_text("article"));
    rt.frame(0.1);
    assert_eq!(
        rt.selected_text().as_deref(),
        Some("First line\nRead the guide.")
    );
}

#[test]
fn list_preview_reads_like_markdown() {
    assert_eq!(
        note_preview(
            "**Balcony**\n\n#garden/plans #may\n\nPlant   the mint.",
            "Balcony"
        ),
        "Plant the mint."
    );
    assert_eq!(note_preview("Balcony\n#garden", "Balcony"), "#garden");
    assert_eq!(note_preview("Balcony", "Balcony"), "");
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
fn reading_hides_block_ids_but_keeps_targets_aliases_and_literal_carets() {
    let root = tempfile::tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    s.body = TextEdit::new(
        "A passage. ^ab-12\n\n![[Travel notes#^ab-12]]\n\n[[Field#^a|Alias]]\n\nx^2 and \x60^literal\x60",
    );
    let mut rt = Runtime::new(s, preview, (360., 820.), Env::new(false, 1.));
    rt.frame(0.);
    let labels: Vec<_> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    for value in ["A passage.", "Travel notes", "Alias", "x^2 and ^literal"] {
        assert!(labels.iter().any(|v| v == value), "{labels:?}");
    }
    tap(&mut rt, "md-link-0");
    assert_eq!(rt.state.input.text, "Travel notes#^ab-12");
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

#[test]
fn extended_syntax_is_visible_in_the_native_reader() {
    let source = "> [!tip] Night garden\n> ==Basil== and $x^2$.[^lab]\n\nPlant | Count\n:--- | ---:\nMint | 12\n\nDusk\n: After sunset\n\n~~~rust\n==literal==\n~~~\n\n[^lab]: Field journal";
    let mut rt = Runtime::new(
        source,
        |s, _| render(Theme::new(false), s),
        (360., 1200.),
        Env::new(true, 1.),
    );
    rt.frame(0.);
    let labels: Vec<_> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    for value in [
        "TIP",
        "Night garden\nBasil and x^2.[1]",
        "Plant",
        "Count",
        "Mint",
        "12",
        "Dusk",
        "After sunset",
        "rust",
        "==literal==",
        "[1]",
        "Field journal",
    ] {
        assert!(
            labels.iter().any(|s| s == value),
            "{value:?} missing from {labels:?}"
        );
    }
    assert_eq!(super::preview(source), "Night garden");
    assert_eq!(
        super::preview(r"==Mint== and \==plain=="),
        "Mint and ==plain=="
    );
}

#[test]
fn editing_prose_hides_only_markup_and_keeps_literals() {
    let source =
        "==café== ~~old~~ [葉](Garden.md) [map][id]\n~~~\n==code==\n~~~\n\n[id]: Map.md\n\nend";
    let marks = decorations(source, source.len()..source.len(), Theme::new(true));
    assert_eq!(marks.strikes.len(), 1);
    let mut display = source.to_owned();
    for r in marks.hidden.into_iter().rev() {
        display.replace_range(r, "");
    }
    assert_eq!(
        display,
        "café old 葉 map\n~~~\n==code==\n~~~\n\n[id]: Map.md\n\nend"
    );
}

#[test]
fn relative_links_stay_in_the_visible_notebook() {
    for bad in [
        "../bad.md",
        "%2E%2E/bad.md",
        "/path.md",
        "%2Ffile.md",
        "file:secret.md",
        "https://a/a.md",
        "a%00.md",
        "a%23b.md",
        "a%5Cb.md",
        "a.md?b=1",
        ".secret.md",
        "dir/.private/note.md",
    ] {
        assert_eq!(
            destination("Index.md", LinkType::Inline, bad),
            None,
            "{bad}"
        );
    }
    let wiki = LinkType::WikiLink { has_pothole: false };
    let named = Some("What next?".to_owned());
    assert_eq!(destination("Index.md", wiki, "What next?"), named);
    let named = Some("What next?.md".to_owned());
    assert_eq!(
        destination("Index.md", LinkType::Inline, "What%20next%3F.md"),
        named
    );
    let body = "[pond][p] [next](./Leaf.md) [[Garden|alias]] ![[Image.jpg]] [a](a.pdf) \x60[[code]]\x60\n\n[p]: ../Fields/Water%20Lily.md#in-bloom";
    assert_eq!(
        note_links(body, "Trips/Log.md").collect::<Vec<_>>(),
        ["Fields/Water Lily.md", "Trips/Leaf.md", "Garden"]
    );
    let source = "# Pond\n\n## In *bloom* {#spring}\n\n~~~\nNo ^bud\n~~~\n\nLily ^bud\n\n- tea\n- cup\n\n^list\n";
    for name in ["spring", "in-bloom", "In bloom"] {
        assert_eq!(heading_offset(source, name), source.find("##"));
    }
    assert_eq!(heading_offset(source, "^bud"), source.find("Lily"));
    assert_eq!(heading_offset(source, "^list"), source.find("- tea"));
}

#[test]
#[ignore = "Set SAKINA_COMMONMARK_SPEC to the CommonMark 0.31.2 spec.json"]
fn commonmark_native_corpus() {
    let cases: Vec<serde_json::Value> = serde_json::from_slice(
        &std::fs::read(std::env::var_os("SAKINA_COMMONMARK_SPEC").unwrap()).unwrap(),
    )
    .unwrap();
    assert_eq!(cases.len(), 652);
    for case in cases {
        let source = case["markdown"].as_str().unwrap();
        let mut rt = Runtime::new(
            source.to_owned(),
            |s: &String, _| render(Theme::new(false), s),
            (390., 1100.),
            Env::new(true, 1.),
        );
        rt.frame(0.02);
        assert!(rt.take_url_requests().is_empty());
        // A plain paragraph has a directly comparable text representation.
        let html = case["html"].as_str().unwrap();
        if let Some(text) = html
            .strip_prefix("<p>")
            .and_then(|s| s.strip_suffix("</p>\n"))
            && !text.contains(['<', '&'])
            && !source.contains("[[")
        {
            let labels: String = rt.elements().into_iter().filter_map(|e| e.text).collect();
            assert_eq!(labels, text, "example {}", case["example"]);
        }
        let mut display = source.to_owned();
        let marks = decorations(source, source.len()..source.len(), Theme::new(true));
        for r in marks.hidden.into_iter().rev() {
            display.replace_range(r, "");
        }
        assert_eq!(
            sections(source)
                .into_iter()
                .map(|s| &source[s.bytes])
                .collect::<String>(),
            source
        );
        super::preview(source);
    }
}

#[test]
fn footnotes_and_relative_links_do_not_open_external_urls() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = State::open(dir.path()).unwrap();
    s.body = TextEdit::new(
        "Mint[^seed] and sage[^seed]. [](Green%20House.md#bed) [web](https://example.org)\n\n[^seed]: Seed tray",
    );
    let mut rt = Runtime::new(s, preview, (360., 820.), Env::new(false, 1.));
    rt.frame(0.);
    assert!(rt.find("md-footnote-1").is_some());
    assert!(rt.find("md-footnote-2").is_none());
    tap(&mut rt, "md-link-0");
    tap(&mut rt, "md-link-1");
    assert!(rt.state.input.text.is_empty());
    tap(&mut rt, "md-link-2");
    assert_eq!(rt.state.input.text, "Green House.md#bed");
    assert!(rt.find("md-link-3").is_none());
    assert!(rt.take_url_requests().is_empty());
}

#[test]
fn table_line_breaks_and_safe_inline_formats_leave_other_html_literal() {
    let mut rt = Runtime::new(
        (),
        |_, _| {
            render(
                Theme::new(false),
                "Name | Formula\n--- | ---\nWater<br>Ice | H<sub>2</sub>O\n\n<kbd>Tab</kbd> <mark>key</mark> x<sup>2</sup> <u>name</u> <del>old</del> <a href=\"https://example.org\">link</a>",
            )
        },
        (390., 820.),
        Env::new(true, 1.),
    );
    rt.frame(0.);
    let labels: Vec<_> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    for label in [
        "Water\nIce",
        "H2O",
        "Tab key x2 name old <a href=\"https://example.org\">link</a>",
    ] {
        assert!(labels.iter().any(|s| s == label), "{labels:?}");
    }
    assert!(rt.take_url_requests().is_empty());
}

#[test]
fn language_fences_use_rune_highlighting_without_rewriting_source() {
    let source = "let message = \"héllo\"; // 世界";
    let mut block = Block {
        words: source.into(),
        language: Lang::from_name("rust"),
        ..Default::default()
    };
    block.syntax(Theme::new(true), &mut None);
    assert_eq!(block.words, source);
    assert!(block.spans.len() >= 3);
}

#[test]
fn log_entries_preserve_duplicates_and_only_link_real_unique_notes() {
    use sakina_planner::Note;
    let root = tempfile::tempdir().unwrap();
    let mut s = State::open(root.path()).unwrap();
    let source = "## [2026-04-05] update | Orchard survey\n\nOne.\n\n## [2026-04-05] update | Orchard survey\n\nTwo.\n\n## [2026-04-05] report | Absent.md\n\n## [2026-04-05] report | Duplicate.md\n\n## [2026-04-05] report | Plan.md\n\n## [2026-02-30] invalid | Original\n\n## An ordinary heading";
    s.set_notes(
        ["Log.md", "Plan.md", "A/Duplicate.md", "B/Duplicate.md"]
            .into_iter()
            .map(|path| Note {
                path: path.into(),
                body: if path == "Log.md" {
                    source.into()
                } else {
                    "A new plan".into()
                },
                modified: 0,
            })
            .collect(),
    );
    notes::reader::show(&mut s, &mut Tx::default());
    let mut rt = Runtime::new(s, view, (1120., 1050.), Env::new(true, 1.));
    rt.frame(0.);
    let labels: Vec<_> = rt.elements().into_iter().filter_map(|e| e.text).collect();
    assert_eq!(
        labels
            .iter()
            .filter(|l| l.as_str() == "Orchard survey")
            .count(),
        2
    );
    assert!(
        labels
            .iter()
            .any(|l| l == "[2026-02-30] invalid | Original")
    );
    assert!(labels.iter().any(|l| l == "An ordinary heading"));
    assert!(rt.find("md-link-1").is_none());
    tap(&mut rt, "md-link-0");
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("A new plan"))
    );
    assert_eq!(rt.state.notes[0].body, source);
}

#[test]
fn leading_tags_do_not_duplicate_a_note_title() {
    assert!(has_title("#work/reading #week\n\n# Field notes"));
    assert!(has_title("\n# Field notes"));
    assert!(!has_title("#work/reading\nA thought\n\n# Later"));
    assert!(!has_title("## Section\n\n# Later"));
    assert!(!has_title("#week"));
}

#[test]
fn table_columns_use_the_pane_and_align_across_rows() {
    for width in [268., 400., 508., 760.] {
        let mut rt = Runtime::new(
            (),
            |_, _| {
                render(
                    Theme::new(false),
                    "Topic | Versions\n--- | ---\nService count | A long description of how the previous estimates have changed over time.\nTotal | Summary",
                )
            },
            (width, 780.),
            Env::new(true, 1.),
        );
        rt.frame(0.);
        let elements = rt.elements();
        let rect = |label: &str| {
            elements
                .iter()
                .find(|e| e.text.as_deref() == Some(label))
                .unwrap()
                .rect
        };
        let [x, _, w, _] = rect("Versions");
        assert!(rect("Topic")[2] >= 82., "label too narrow at {width}");
        assert!((x - rect("Summary")[0]).abs() < 1.);
        assert!((x + w - width).abs() < 16., "{width} {x} {w}");
        if width >= 400. {
            assert!(w > rect("Topic")[2] * 1.5, "{width} {x} {w}");
        }
    }
}

#[test]
fn wide_tables_scroll_inside_the_phone_pane() {
    let mut rt = Runtime::new(
        (),
        |_, _| {
            document(
                Theme::new(false),
                "One | Two | Three | Four | Five\n---|---|---|---|---\n1|2|3|4|5",
                Actions {
                    max_width: 276.,
                    ..Default::default()
                },
            )
        },
        (276., 500.),
        Env::new(true, 1.),
    );
    rt.frame(0.);
    let (horizontal, vertical) = rt.scroll_max_f64("md-table-0").unwrap();
    assert!(horizontal >= 320. && vertical == 0.);
}
