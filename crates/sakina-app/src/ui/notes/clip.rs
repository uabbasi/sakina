// Fetch only after an explicit Save article. Reuse the public HTTPS resolver
// used for remote images. No cookies, scripts, embeds or external resources.
use super::*;
use scraper::{ElementRef, Html, Selector};

pub(in crate::ui) fn link(text: &str) -> Option<url::Url> {
    let text = text.trim();
    if text.contains(char::is_whitespace) || text.contains(['<', '>']) {
        return None;
    }
    media::web(text)
}

pub(in crate::ui) fn article(url: &url::Url) -> Option<String> {
    let bytes = media::download(url.as_str(), 3_000_000)?;
    extract(url, std::str::from_utf8(&bytes).ok()?)
}

fn prose(el: ElementRef<'_>) -> String {
    let mut text = String::new();
    for node in el.descendants() {
        if let Some(chunk) = node.value().as_text()
            && !node.ancestors().filter_map(ElementRef::wrap).any(|a| {
                matches!(
                    a.value().name(),
                    "script"
                        | "style"
                        | "noscript"
                        | "nav"
                        | "footer"
                        | "aside"
                        | "form"
                        | "template"
                        | "svg"
                        | "button"
                ) || a.attr("hidden").is_some()
                    || a.attr("aria-hidden") == Some("true")
            })
        {
            text.push_str(chunk);
        }
    }
    // Treat web text as prose, including anything that looks like a vault embed.
    let mut escaped = String::new();
    for c in text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
    {
        if "\\[]<>*_~`#|$".contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

fn extract(url: &url::Url, html: &str) -> Option<String> {
    let doc = Html::parse_document(html);
    let first = |selector: &str| doc.select(&Selector::parse(selector).ok()?).next();
    let root = first("article")
        .or_else(|| first("main, [role=main]"))
        .unwrap_or_else(|| doc.root_element());
    let title = root
        .select(&Selector::parse("h1").ok()?)
        .next()
        .or_else(|| first("h1, title"))
        .map(prose)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| url.host_str().unwrap_or("Article").into());
    let mut md = format!("# {title}\n\nSource: <{url}>\n");
    let mut paragraphs = 0;
    for el in root.select(&Selector::parse("h2,h3,h4,p,li").ok()?) {
        if el
            .ancestors()
            .filter_map(ElementRef::wrap)
            .any(|p| p.value().name() == "li")
        {
            continue;
        }
        let line = prose(el);
        if line.is_empty() {
            continue;
        }
        let prefix = match el.value().name() {
            "h2" => "## ",
            "h3" | "h4" => "### ",
            "li" => "- ",
            _ => {
                paragraphs += 1;
                ""
            }
        };
        if md.len() + line.len() + prefix.len() + 2 > 65536 {
            return None;
        }
        md.push_str(&format!("\n{prefix}{line}\n"));
    }
    (paragraphs > 0 && !md.contains('\0')).then_some(md)
}

pub(super) struct Pending {
    url: url::Url,
    revision: u64,
    result: std::sync::mpsc::Receiver<Option<String>>,
}

fn candidate(s: &State) -> Option<url::Url> {
    if s.demo
        || s.blocked
        || s.scripted
        || s.page != Page::Notes
        || !s.notebook.editing()
        || s.notebook.autosave
        || s.notebook.new_target.is_some()
        || s.notebook.grid.is_some()
        || s.notebook.confirming_discard
    {
        return None;
    }
    #[cfg(target_os = "macos")]
    if s.notebook.apple_original.is_some() {
        return None;
    }
    let text = s.body.text.trim();
    if text.len() > 4098 {
        return None;
    }
    let raw = text
        .strip_prefix('<')
        .and_then(|u| u.strip_suffix('>'))
        .unwrap_or(text);
    media::remote(link(raw)?.as_str())
}

pub(super) fn offer(s: &State, t: Theme) -> Option<El> {
    let url = candidate(s)?;
    if s.notebook.article.is_some() {
        return Some(t.small("Getting article…"));
    }
    Some(
        t.action(
            "note-article",
            format!("Get article from {}", url.host_str()?),
            move |s, tx| {
                if s.notebook.article.is_some() || candidate(s).as_ref() != Some(&url) {
                    return Ok(());
                }
                let (send, result) = std::sync::mpsc::channel();
                let source = url.clone();
                rune::task::spawn("Get article", move || {
                    let _ = send.send(article(&source));
                })
                .map_err(message)?;
                s.notebook.article = Some(Pending {
                    url: url.clone(),
                    revision: s.body.content_revision(),
                    result,
                });
                tx.wake_after(std::time::Duration::from_millis(100));
                Ok(())
            },
        )
        .help("Contact this site and insert the article and its link as Markdown"),
    )
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let Some(pending) = &s.notebook.article else {
        return false;
    };
    if pending.revision != s.body.content_revision() || candidate(s).as_ref() != Some(&pending.url)
    {
        s.notebook.article = None;
        return true;
    }
    match pending.result.try_recv() {
        Err(std::sync::mpsc::TryRecvError::Empty) => {
            tx.wake_after(std::time::Duration::from_millis(100));
            return false;
        }
        Ok(Some(md)) => {
            s.body.replace_text_recorded(md);
            s.body.set_caret(0);
            s.notice.clear();
        }
        _ => s.notice = "Couldn’t get the article. Save the link or try again later.".into(),
    }
    s.notebook.article = None;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editor_keeps_links_offline_and_never_overwrites_later_typing() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        let mut tx = Tx::default();
        let original = "https://example.org/page";
        compose(&mut s, "", original).unwrap();
        let url = candidate(&s).unwrap();
        let md = extract(&url, "<p>Saved for later.</p>").unwrap();
        for (answer, edit) in [
            (None, false),
            (Some(md.clone()), true),
            (Some(md.clone()), false),
        ] {
            let (send, result) = std::sync::mpsc::channel();
            s.notebook.article = Some(Pending {
                url: url.clone(),
                revision: s.body.content_revision(),
                result,
            });
            if edit {
                s.body.replace_text_recorded("Keep my edits");
            }
            send.send(answer.clone()).unwrap();
            assert!(poll(&mut s, &mut tx));
            assert!(s.notebook.article.is_none());
            if edit {
                assert_eq!(s.body.text, "Keep my edits");
                s.body.replace_text_recorded(original);
            } else {
                assert_eq!(s.body.text, answer.as_deref().unwrap_or(original));
            }
        }
        save(&mut s).unwrap();
        assert_eq!(
            State::open(dir.path()).unwrap().notes[0].body.trim(),
            md.trim()
        );
    }
    #[test]
    #[ignore = "contacts the public example site"]
    fn live_public_page() {
        let url = link("https://example.org/").unwrap();
        let markdown = article(&url).expect("public content");
        assert!(markdown.contains("Example Domain") && markdown.contains("<https://example.org/>"));
    }

    #[test]
    fn only_a_single_web_link_offers_clipping() {
        for s in [
            "not a URL",
            "file:///secret",
            "https://example.org and text",
            "https://a:b@example.org",
        ] {
            assert!(link(s).is_none());
        }
        assert!(article(&link("https://127.0.0.1/").unwrap()).is_none());
    }
    #[test]
    fn clips_prose_and_source_without_navigation_scripts_or_live_embeds() {
        let url = link("https://example.org/story?q=yes#why").unwrap();
        let md=extract(&url,"<nav><p>Login</p></nav><article><h1>Tea &amp; coffee</h1><h2>Tea</h2><p>Try <em>green</em> tea.<script>bad</script></p><ul><li>![[private]]</li></ul><aside><p>Ads</p></aside></article>").unwrap();
        assert_eq!(
            md,
            "# Tea & coffee\n\nSource: <https://example.org/story?q=yes#why>\n\n## Tea\n\nTry green tea.\n\n- !\\[\\[private\\]\\]\n"
        );
        assert!(extract(&url, "<script>render()</script>").is_none());
        assert!(extract(&url, &format!("<p>{}</p>", "x".repeat(65536))).is_none());
    }
}
