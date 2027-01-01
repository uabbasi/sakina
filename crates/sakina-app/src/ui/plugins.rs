use super::*;
use sakina_modules::features::{Features, PLUGINS, Plugin};

mod download;
mod markdown;
pub(super) use download::browse;
pub(crate) use download::{Browser, poll};
use sakina_modules::{Integration, Manifest};

pub(super) fn markdown(s: &State) -> Option<&Manifest> {
    if cfg!(target_os = "android") || !s.enabled(Page::Notes) {
        return None;
    }
    s.modules.as_ref()?.active("markdown")
}

pub(crate) fn sync(s: &mut State, previous: bool) {
    #[cfg(not(target_os = "android"))]
    {
        let now = s.vault_plugin_enabled();
        if previous != now {
            markdown::changed(s, now);
        }
    }
    #[cfg(target_os = "android")]
    let _ = (s, previous);
}

#[cfg(not(target_os = "android"))]
pub(super) fn notebook_settings(mut page: El, s: &State, t: Theme) -> El {
    if let Some(m) = markdown(s) {
        page = page.child(markdown::settings(s, t, m));
    }
    page.child(notes::reader::choose(t))
}

pub(super) fn pages(s: &State) -> Vec<(Page, &'static str)> {
    if s.onboarding.look() == Look::Still && s.enabled(Page::Notes) {
        return vec![
            (Page::Home, "Today"),
            (Page::Notes, "All notes"),
            (Page::Settings, "Settings"),
        ];
    }
    let mut pages: Vec<_> = PAGES
        .iter()
        .copied()
        .filter(|(page, _)| {
            s.enabled(*page)
                && *page != Page::Sources
                && !(*page == Page::Ask && s.data.ai.route == sakina_assistant::Route::Paused)
        })
        .collect();
    let look = s.onboarding.look();
    let primary = look.primary();
    for (page, label) in &mut pages {
        if *page == Page::Tasks && look == Look::Pace {
            *label = "All tasks";
        }
        if *page == Page::Finance && look == Look::Compass {
            *label = "Ledger";
        }
        if *page == Page::Home {
            *label = match look {
                Look::Pace => "Tasks",
                Look::Folio => "Learning",
                Look::Rhythm => "Health",
                Look::Compass => "Money",
                Look::Still => "Home",
            };
        }
    }
    pages.sort_by_key(|(page, _)| match *page {
        Page::Home => 0,
        p if p == primary => 1,
        Page::Today => 2,
        Page::Notes | Page::Tasks => 3,
        _ => 4,
    });
    pages
}

pub(super) fn prep_enabled(s: &State) -> bool {
    s.enabled(Page::Notes) && s.data.rhythm.prep
}

pub(super) fn settings(s: &State, t: Theme) -> El {
    let mut list = t
        .card()
        .child(t.small("Hiding a page keeps your files and permissions in place."));
    let features = match &s.features {
        Ok(f) => f,
        Err(error) => {
            return list
                .child(t.body(error))
                .child(t.small("Pages stay hidden until Sakina can read the plugin settings."))
                .child(t.small("Repair features.json and reload local data."));
        }
    };
    list = list.child(t.heading("Built-in pages").key("pages-heading"));
    for plugin in PLUGINS
        .iter()
        .filter(|p| PAGES.iter().any(|(page, _)| page.key() == p.id))
    {
        list = plugin_row(list, t, features, plugin);
    }
    list
}

fn plugin_row(mut list: El, t: Theme, features: &Features, plugin: &Plugin) -> El {
    let id = plugin.id;
    let installed = features.installed(id);
    list = list.child(preference(
        t,
        format!("plugin-{id}"),
        plugin.title,
        installed,
        move |s| s.set_plugin(id, !installed),
    ));
    if installed && !features.enabled(id) {
        let needs = plugin
            .requires
            .iter()
            .filter(|dep| !features.enabled(dep))
            .filter_map(|dep| PLUGINS.iter().find(|p| p.id == *dep))
            .map(|p| p.title)
            .collect::<Vec<_>>()
            .join(" and ");
        list = list.child(
            t.small(format!(
                "{} is paused. Turn on {needs} to use it.",
                plugin.title
            ))
            .key(format!("paused-{id}")),
        );
    }
    list
}

#[cfg(test)]
pub(crate) fn install_fixture(s: &mut State) {
    let m = fixture();
    let request = m.integration.clone();
    s.modules
        .as_mut()
        .unwrap()
        .install_reviewed(m, &[], request)
        .unwrap();
}
#[cfg(test)]
pub(crate) fn fixture() -> Manifest {
    Manifest::read(br#"{"api":2,"id":"test.markdown","title":"Fixture","version":1,"cards":[],"integration":{"kind":"markdown","inbox":"Inbox"}}"#).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn pages_match_installed_plugins_and_settings_always_remains_available() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        assert_eq!(
            pages(&s),
            [
                (Page::Home, "Today"),
                (Page::Notes, "All notes"),
                (Page::Settings, "Settings")
            ]
        );
        s.onboarding.show_look(Look::Pace);
        for &(page, _) in PAGES {
            assert_eq!(pages(&s).iter().any(|p| p.0 == page), page != Page::Sources);
        }
        for plugin in PLUGINS {
            let supported = plugin.id != "knowledge" || cfg!(unix);
            assert_eq!(
                PAGES
                    .iter()
                    .filter(|(page, _)| page.key() == plugin.id)
                    .count(),
                usize::from(supported)
            );
            if supported {
                s.set_plugin(plugin.id, false).unwrap();
            }
        }
        assert_eq!(s.page, Page::Settings);
        assert_eq!(pages(&s), [(Page::Settings, "Settings")]);
        s.navigate(Page::Daybook);
        assert_eq!(s.page, Page::Settings);
        assert!(!s.notice.is_empty());
        s.reload().unwrap();
        assert_eq!(pages(&s), [(Page::Settings, "Settings")]);
        assert_eq!(s.page, Page::Settings);
        s.set_plugin("today", true).unwrap();
        assert!(!s.enabled(Page::Today));
        s.set_plugin("sources", true).unwrap();
        s.set_plugin("tasks", true).unwrap();
        assert!(s.enabled(Page::Today));
    }

    #[test]
    fn changes_from_another_client_cancel_disabled_navigation_and_guard_prep() {
        let dir = tempdir().unwrap();
        let mut other = State::open(dir.path()).unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Ask);
        s.input = TextEdit::new("draft");
        s.opened_prep = Some("meeting".into());
        other.set_plugin("notes", false).unwrap();
        s.tick();
        assert!(s.input.text.is_empty());
        assert!(s.opened_prep.is_none());
        assert_eq!(s.page, Page::Settings);
        assert!(!s.enabled(Page::Ask));
        assert!(s.enabled(Page::Today));
        assert!(!prep_enabled(&s));
        s.navigate(Page::Ask);
        assert_eq!(s.page, Page::Settings);
        other.set_plugin("notes", true).unwrap();
        s.refresh().unwrap();
        assert!(s.enabled(Page::Ask));
        assert!(prep_enabled(&s));
        s.data.rhythm.prep = false;
        assert!(!prep_enabled(&s));
    }

    #[test]
    fn stale_or_invalid_settings_never_overwrite_a_newer_selection() {
        let dir = tempdir().unwrap();
        let mut a = State::open(dir.path()).unwrap();
        let mut b = State::open(dir.path()).unwrap();
        a.set_plugin("tasks", false).unwrap();
        assert!(b.set_plugin("finance", false).is_err());
        assert!(!b.enabled(Page::Tasks));
        assert!(b.enabled(Page::Finance));
        let path = dir.path().join("features.json");
        let before = std::fs::read(&path).unwrap();
        std::fs::write(&path, "{").unwrap();
        b.tick();
        assert!(b.features.is_err());
        assert_eq!(b.page, Page::Settings);
        assert_eq!(pages(&b), [(Page::Settings, "Settings")]);
        assert!(b.set_plugin("tasks", true).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"{");
        let mut c = State::open(dir.path()).unwrap();
        assert!(c.features.is_err());
        assert_eq!(c.page, Page::Settings);
        std::fs::write(path, before).unwrap();
        c.tick();
        assert!(!c.enabled(Page::Today));
        assert!(c.enabled(Page::Finance));
    }

    #[test]
    fn example_plugins_are_separate_from_the_selected_storage() {
        let dir = tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.set_plugin("daybook", false).unwrap();
        s.example();
        assert!(s.enabled(Page::Daybook));
        s.set_plugin("notes", false).unwrap();
        assert!(!s.enabled(Page::Ask));
        s.reload().unwrap();
        assert!(s.enabled(Page::Ask));
        assert!(!s.enabled(Page::Daybook));
    }

    #[cfg(all(feature = "sqlite", not(target_os = "ios")))]
    #[test]
    fn sqlite_preferences_stay_in_the_active_provider() {
        let dir = tempdir().unwrap();
        let mut s = State::open_sqlite(dir.path()).unwrap();
        s.set_plugin("finance", false).unwrap();
        s.reload().unwrap();
        assert!(!s.enabled(Page::Finance));
        assert!(State::open(dir.path()).unwrap().enabled(Page::Finance));
        assert!(!dir.path().join("SQLite/features.json").exists());
    }
}
