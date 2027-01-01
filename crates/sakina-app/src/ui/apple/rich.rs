//! Apple Notes exposes an HTML fragment. Only write back documents whose
//! complete structure is understood. Never replace a native object with text.
use super::*;
use roxmltree::Node;
use sakina_apple::vault::{Item, NativeNote};

fn inline(node: Node<'_, '_>, safe: &mut bool, depth: usize) -> String {
    if depth > 64 {
        *safe = false;
        return String::new();
    }
    if node.is_text() {
        let mut out = String::new();
        for ch in node.text().unwrap_or_default().chars() {
            if "\\*_~[]\x60<>|".contains(ch) {
                out.push('\\');
            }
            out.push(ch);
        }
        if out.contains(r"\[\[") && !out.contains(r"!\[\[") && out.contains(r"\]\]") {
            out = out.replace(r"\[\[", "[[").replace(r"\]\]", "]]");
        }
        return out;
    }
    if !node.is_element() {
        *safe = false;
        return String::new();
    }
    let tag = node.tag_name().name();
    if node
        .attributes()
        .any(|a| !(tag == "a" && a.name() == "href"))
    {
        *safe = false;
    }
    if matches!(tag, "td" | "th" | "li")
        && node.descendants().skip(1).any(|n| {
            // Notes can wrap the entire bullet in a single paragraph.
            if tag == "li"
                && matches!(n.tag_name().name(), "p" | "div")
                && node.first_child() == Some(n)
                && node.last_child() == Some(n)
            {
                return false;
            }
            matches!(
                n.tag_name().name(),
                "br" | "ul" | "ol" | "table" | "p" | "div"
            )
        })
    {
        *safe = false;
    }
    if node.has_tag_name("a") && node.attribute("href").is_some_and(|s| s.contains('|')) {
        *safe = false;
    }
    // Notes writes an indented list as a list directly inside a list. Markdown
    // from here would flatten it on the next save.
    if matches!(tag, "ul" | "ol")
        && node
            .parent_element()
            .is_some_and(|p| matches!(p.tag_name().name(), "ul" | "ol"))
    {
        *safe = false;
    }
    let mut value = node
        .children()
        .map(|n| inline(n, safe, depth + 1))
        .collect::<String>();
    match tag {
        "root" | "tbody" | "thead" | "span" => value,
        "p" | "div" => {
            value.push_str("\n\n");
            value
        }
        "b" | "strong" => format!("**{value}**"),
        "i" | "em" => format!("*{value}*"),
        "strike" | "del" | "s" => format!("~~{value}~~"),
        "br" => "  \n".into(),
        "hr" => "\n\n---\n\n".into(),
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => format!(
            "{} {value}\n\n",
            "#".repeat((tag.as_bytes()[1] - b'0') as usize)
        ),
        "a" if node.attribute("href").is_some_and(web_link) => {
            format!("[{value}](<{}>)", node.attribute("href").unwrap())
        }
        "ul" | "ol" => format!("{value}\n"),
        "li" => {
            let marker = if node.parent_element().is_some_and(|p| p.has_tag_name("ol")) {
                "1."
            } else {
                "-"
            };
            format!("{marker} {}\n", value.trim())
        }
        "blockquote" => format!(
            "{}\n\n",
            value
                .trim()
                .lines()
                .map(|l| format!("> {l}"))
                .collect::<Vec<_>>()
                .join("\n")
        ),
        "td" | "th" => {
            if value.contains('|') {
                *safe = false;
            }
            format!(" {} |", value.trim().replace('\n', " "))
        }
        "tr" => format!("|{value}\n"),
        "table" => {
            let mut rows = value.lines().filter(|r| r.starts_with('|'));
            let Some(first) = rows.next() else {
                *safe = false;
                return String::new();
            };
            let n = first.matches('|').count().saturating_sub(1);
            let rest = rows.collect::<Vec<_>>();
            if rest.is_empty() || n == 0 || rest.iter().any(|r| r.matches('|').count() != n + 1) {
                *safe = false;
            }
            format!(
                "\n\n{first}\n|{}\n{}\n\n",
                " --- |".repeat(n),
                rest.join("\n")
            )
        }
        _ => {
            *safe = false;
            value
        }
    }
}

fn web_link(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://") || url.starts_with("mailto:"))
        && !url.contains(['<', '>', '\n', '\r'])
}

pub(super) fn read(n: NativeNote) -> (Item, String) {
    let mut safe = n.files.is_empty() && !n.html.is_empty() && !n.shared;
    let xml_source = format!(
        "<root>{}</root>",
        n.html
            .replace("<br>", "<br/>")
            .replace("<hr>", "<hr/>")
            .replace("&nbsp;", "&#160;")
    );
    let body = match roxmltree::Document::parse(&xml_source) {
        Ok(doc) => {
            let md = inline(doc.root_element(), &mut safe, 0);
            if md.trim().is_empty() && !n.text.trim().is_empty() {
                safe = false;
                n.text
            } else {
                md.trim().to_owned()
            }
        }
        Err(_) => {
            safe = false;
            n.text
        }
    };
    // Markdown can turn literal text into structure (for example, a list).
    // Allow replacement only if rendering retains the original words.
    if safe {
        safe = html(&body)
            .ok()
            .and_then(|out| {
                let xml = format!("<root>{out}</root>");
                let doc = roxmltree::Document::parse(&xml).ok()?;
                let original = roxmltree::Document::parse(&xml_source).ok()?;
                let plain = |doc: &roxmltree::Document<'_>| {
                    doc.descendants()
                        .filter(|n| n.is_text())
                        .filter_map(|n| n.text())
                        .flat_map(str::chars)
                        .filter(|c| !c.is_whitespace())
                        .collect::<String>()
                };
                Some(plain(&doc) == plain(&original))
            })
            .unwrap_or(false);
    }
    (
        Item {
            kind: "Notes".into(),
            id: n.id,
            title: n.title,
            modified: n.modified,
            html: safe.then_some(n.html),
            files: n.files,
            writable: true,
            ..Default::default()
        },
        body,
    )
}

pub(super) fn html(text: &str) -> Outcome<String> {
    use pulldown_cmark::{Event, Options, Parser, Tag, html};
    if text.trim().is_empty() {
        return Err("Keep at least one line in the note.".into());
    }
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let mut events = vec![];
    for event in Parser::new_ext(text, options) {
        match &event {
            Event::Html(_) | Event::InlineHtml(_) | Event::Start(Tag::Image { .. }) => {
                return Err("Use Apple Notes to add attachments or embedded HTML.".into());
            }
            Event::Start(Tag::Link { dest_url, .. }) if !web_link(dest_url) => {
                return Err("Use a web or email link, or edit this link in Apple Notes.".into());
            }
            _ => {}
        }
        events.push(if event == Event::SoftBreak {
            Event::HardBreak
        } else {
            event
        });
    }
    let mut out = String::new();
    html::push_html(&mut out, events.into_iter());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn table_and_emphasis_survive_both_directions() {
        let raw = "<div>Plan <b>together</b></div><table><tr><th>A</th><th>B</th></tr><tr><td>1</td><td>2</td></tr></table>";
        let (item, md) = read(NativeNote {
            html: raw.into(),
            ..Default::default()
        });
        assert!(item.html.is_some() && md.contains("**together**") && md.contains("| --- | --- |"));
        let body = html(&md).unwrap();
        assert!(body.contains("<strong>together</strong>") && body.contains("<td>2</td>"));
        assert!(html("<script>alert(1)</script>").is_err());
        assert!(html("![file](file:///tmp/secret)").is_err());
    }
    #[test]
    fn links_breaks_and_nested_formatting() {
        let (item,md)=read(NativeNote{html:"<div>Read [[Garden]] and <b>bring <i>flowers</i></b>.</div><div><a href='https://example.org'>Plan</a></div>".into(),..Default::default()});
        assert!(item.html.is_some() && md.contains("[[Garden]]"));
        let h = html(&md).unwrap();
        assert!(h.contains("<strong>bring <em>flowers</em></strong>") && h.contains("href="));
        assert!(
            html(
                "One
Two"
            )
            .unwrap()
            .contains("<br")
        );
        assert!(html("[bad](javascript:alert)").is_err());
    }

    #[test]
    fn single_paragraph_bullets_can_be_edited_without_flattening_lists() {
        let (item, body) = read(NativeNote {
            html: "<ul><li><div>First</div></li><li><p>Buy <b>tea</b></p></li></ul>".into(),
            ..Default::default()
        });
        assert!(item.html.is_some());
        assert_eq!(body, "- First\n- Buy **tea**");
        assert!(
            html(&body)
                .unwrap()
                .contains("<li>Buy <strong>tea</strong></li>")
        );
    }

    #[test]
    fn native_features_block_lossy_replacement() {
        for n in [
            NativeNote {
                html: "<ul><li><div>One</div><div>Two</div></li></ul>".into(),
                ..Default::default()
            },
            NativeNote {
                html: "<div>- this is literal</div>".into(),
                ..Default::default()
            },
            NativeNote {
                html: "<table><tr><td>a<br>b</td></tr></table>".into(),
                ..Default::default()
            },
            NativeNote {
                html: "<div>text</div>".into(),
                files: vec![("id".into(), "a.pdf".into())],
                ..Default::default()
            },
            NativeNote {
                html: "<div style='color:red'>text</div>".into(),
                ..Default::default()
            },
            NativeNote {
                html: "<div>text</div>".into(),
                files: vec![(String::new(), "Attachment 1".into())],
                ..Default::default()
            },
            NativeNote {
                html: "<object/>".into(),
                ..Default::default()
            },
            NativeNote {
                html: "<ul><li>a</li><ul><li>b</li></ul></ul>".into(),
                ..Default::default()
            },
            NativeNote {
                html: "<div>shared</div>".into(),
                shared: true,
                ..Default::default()
            },
        ] {
            assert!(read(n).0.html.is_none());
        }
    }
}
