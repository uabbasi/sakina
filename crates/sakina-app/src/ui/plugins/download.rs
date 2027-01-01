use super::*;
use std::{sync::mpsc, time::Duration};

const CATALOG: &str =
    "https://raw.githubusercontent.com/uabbasi/sakina/main/examples/modules/week-in-review.json";

#[derive(Default)]
pub(crate) struct Browser {
    pending: Option<mpsc::Receiver<Outcome<Vec<Manifest>>>>,
    pub(in crate::ui) list: Vec<Manifest>,
    link: Option<TextEdit>,
}

fn fetch(address: &str) -> Outcome<Vec<Manifest>> {
    let bytes = notes::media::download(address, sakina_modules::MAX_CATALOG as u64)
        .ok_or("Couldn’t download plugins. Check the public HTTPS link or choose a file.")?;
    Manifest::packages(&bytes)
}

fn request(s: &mut State, tx: &mut Tx) -> Outcome {
    let address = s
        .plugin_browser
        .link
        .as_ref()
        .map_or(CATALOG, |input| input.text.trim());
    let url = notes::media::remote(address)
        .filter(|u| u.query().is_none() && u.fragment().is_none())
        .ok_or("Enter a direct public HTTPS link without credentials or a query string.")?;
    let (send, recv) = mpsc::channel();
    std::thread::Builder::new()
        .spawn(move || {
            let _ = send.send(fetch(url.as_str()));
        })
        .map_err(message)?;
    s.plugin_browser.pending = Some(recv);
    tx.blur();
    tx.wake_after(Duration::from_millis(50));
    Ok(())
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let Some(rx) = &s.plugin_browser.pending else {
        return false;
    };
    if s.page != Page::Settings || s.settings != Settings::Pages || s.demo || s.blocked {
        s.plugin_browser = Browser::default();
        return false;
    }
    match rx.try_recv() {
        Err(mpsc::TryRecvError::Empty) => {
            tx.wake_after(Duration::from_millis(100));
            return false;
        }
        Ok(Ok(list)) if !list.is_empty() => s.plugin_browser.list = list,
        Ok(Err(e)) => s.notice = e,
        _ => s.notice = "No plugins available. Try again later.".into(),
    }
    s.plugin_browser.pending = None;
    true
}

pub(in crate::ui) fn browse(mut c: El, s: &State, t: Theme) -> El {
    if s.plugin_browser.pending.is_some() {
        return c.child(t.small("Downloading plugins…")).child(t.button(
            "cancel-catalog",
            "Cancel",
            |s| {
                s.plugin_browser = Browser::default();
                Ok(())
            },
        ));
    }
    if s.plugin_browser.list.is_empty() {
        if let Some(input) = &s.plugin_browser.link {
            return c
                .child(
                    t.field(
                        input,
                        "plugin-url",
                        "Direct HTTPS link to a plugin or catalog",
                    )
                    .placeholder("https://…/plugin.json", t.quiet)
                    .on_edit(|s: &mut State| s.plugin_browser.link.get_or_insert_default()),
                )
                .child(t.action("download-link", "Download for review", request))
                .child(t.button("cancel-link", "Cancel", |s| {
                    s.plugin_browser = Browser::default();
                    Ok(())
                }));
        }
        return c.child(
            row()
                .flex_wrap()
                .gap(8.)
                .child(t.action("browse-plugins", "Browse plugins", request))
                .child(t.button("link-plugin", "From link…", |s| {
                    s.plugin_browser.link = Some(TextEdit::default());
                    Ok(())
                })),
        );
    }
    let mut found = false;
    c = c.child(t.button("close-catalog", "Close catalog", |s| {
        s.plugin_browser = Browser::default();
        Ok(())
    }));
    for (i, m) in s.plugin_browser.list.iter().enumerate() {
        let installed = s
            .modules
            .as_ref()
            .and_then(|r| r.installed().find(|p| p.manifest.id == m.id));
        if installed.is_some_and(|p| p.manifest.version >= m.version) {
            continue;
        }
        found = true;
        let action = if installed.is_some() {
            "Review update for"
        } else {
            "Review"
        };
        let package = m.clone();
        c = c.child(t.action(
            format!("review-plugin-{i}"),
            format!("{action} {} · v{}", m.title, m.version),
            move |s, tx| {
                s.module_draft = Some(package.clone());
                tx.scroll_to_instant(scroll_key(s), 0., 0.);
                Ok(())
            },
        ));
    }
    if !found {
        c = c.child(t.small("Your installed plugins are up to date for this catalog."))
    }
    c
}

#[cfg(test)]
#[test]
#[ignore = "explicit network smoke test using public plugin JSON"]
fn download_public_plugin() {
    let url = std::env::var("SAKINA_TEST_PLUGIN_URL").unwrap_or_else(|_| CATALOG.into());
    let packages = fetch(&url).unwrap();
    assert!(!packages.is_empty());
    let store = std::sync::Arc::new(sakina_storage::Memory::default());
    let mut registry = sakina_modules::Registry::load(store.clone()).unwrap();
    for package in packages {
        let grants = package.reads().into_iter().collect::<Vec<_>>();
        let integration = package.integration.clone();
        registry
            .install_reviewed(package, &grants, integration)
            .unwrap();
        let reopened = sakina_modules::Registry::load(store.clone()).unwrap();
        assert!(registry.same_revision(&reopened));
    }
}
