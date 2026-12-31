use super::*;
use std::sync::mpsc;

controls::symbol!(
    PAPER,
    r#"<path d="M19 20H5a2 2 0 0 1-2-2V4h14v14a2 2 0 0 0 4 0V8h-4M6 8h8M6 12h3m3 0h2M6 16h3m3 0h2"/>"#
);

const DEFAULTS: [&str; 4] = ["hacker-news", "techmeme", "brutalist", "lobsters"];
type Results = Vec<(&'static str, Outcome<Vec<Headline>>)>;
#[derive(Default)]
pub(crate) struct Session {
    choosing: bool,
    attempted: Option<i64>,
    pub(super) pending: Option<mpsc::Receiver<Results>>,
    error: String,
}

impl Store {
    pub(super) fn selected(&self, id: &str) -> bool {
        self.published.contains_key(id)
            || (self.published.is_empty()
                && self.news.is_empty()
                && !self.news_custom
                && DEFAULTS.contains(&id))
    }
    fn materialize_defaults(&mut self) {
        if self.published.is_empty() && !self.news_custom && self.news.is_empty() {
            self.default_cache = true;
            for key in DEFAULTS {
                self.published.entry(key.into()).or_default();
            }
        }
        self.news_custom = true;
    }
    pub(super) fn toggle(&mut self, id: &'static str) {
        self.materialize_defaults();
        self.default_cache = false;
        self.news_updated = None;
        if self.published.remove(id).is_none() {
            self.published.insert(id.into(), vec![]);
        }
    }
}

fn load(s: &mut State, tx: &mut Tx) -> Outcome {
    if s.demo
        || s.scripted
        || s.blocked
        || s.page != Page::Today
        || !s.enabled(Page::Sources)
        || s.news.pending.is_some()
    {
        return Ok(());
    }
    let ids: Vec<_> = inputs::PUBLISHERS
        .iter()
        .filter(|p| s.data.sources.selected(p.id))
        .map(|p| p.id)
        .collect();
    s.news.attempted = Some(s.now);
    if ids.is_empty() {
        return Ok(());
    }
    let (send, recv) = mpsc::channel();
    rune::task::spawn("Sakina news", move || {
        // A slow publisher should cost at most one feed timeout for the whole card.
        let rows = std::thread::scope(|scope| {
            let requests = ids
                .into_iter()
                .map(|id| (id, scope.spawn(move || inputs::fetch_news(id))))
                .collect::<Vec<_>>();
            requests
                .into_iter()
                .map(|(id, job)| {
                    (
                        id,
                        job.join()
                            .unwrap_or_else(|_| Err("Feed unavailable.".into())),
                    )
                })
                .collect()
        });
        let _ = send.send(rows);
    })
    .map_err(message)?;
    s.news.choosing = false;
    s.news.pending = Some(recv);
    s.news.error.clear();
    tx.wake_after(std::time::Duration::from_millis(150));
    Ok(())
}

fn finish(s: &mut State, rows: Results) -> Outcome {
    if s.demo || s.page != Page::Today || !s.enabled(Page::Sources) {
        return Ok(());
    }
    let mut missed = vec![];
    let mut fresh = false;
    s.update(|data, now| {
        let store = &mut data.sources;
        store.materialize_defaults();
        for (id, result) in rows {
            let Some(p) = inputs::PUBLISHERS.iter().find(|p| p.id == id) else {
                continue;
            };
            let Some(cached) = store.published.get_mut(id) else {
                continue;
            };
            match result {
                Ok(v) if !v.is_empty() => {
                    *cached = v;
                    fresh = true;
                }
                _ => missed.push(p.name),
            }
        }
        // One feed that stays down must not make every visit fetch them all.
        if fresh {
            store.news_updated = Some(now);
        }
        Ok(())
    })?;
    if !missed.is_empty() {
        s.news.error = format!(
            "Couldn’t refresh {}. Any previous headlines are still shown.",
            missed.join(", ")
        );
    }
    Ok(())
}

fn due(s: &State) -> bool {
    let store = &s.data.sources;
    !s.demo
        && !s.scripted
        && !s.blocked
        && s.page == Page::Today
        && s.enabled(Page::Sources)
        && s.preview.is_none()
        && !has_draft(s)
        && !store.manual_news
        && !s.news.choosing
        && ![store.news_updated, s.news.attempted]
            .into_iter()
            .flatten()
            .any(|at| (0..3_600_000).contains(&s.now.saturating_sub(at)))
        && inputs::PUBLISHERS.iter().any(|p| store.selected(p.id))
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let Some(recv) = &s.news.pending else {
        if !cfg!(test) && due(s) {
            if let Err(e) = load(s, tx) {
                s.news.error = e;
            }
            return true;
        }
        return false;
    };
    if s.preview.is_some() {
        s.news.pending = None;
        return true;
    }
    let result = match recv.try_recv() {
        Err(mpsc::TryRecvError::Empty) => {
            tx.wake_after(std::time::Duration::from_millis(150));
            return false;
        }
        Err(_) => Err("News stopped loading. Try again.".into()),
        Ok(rows) => finish(s, rows),
    };
    s.news.pending = None;
    if let Err(error) = result {
        s.news.error = error;
    }
    true
}

pub(super) fn card(s: &State, t: Theme) -> El {
    let store = &s.data.sources;
    let mut head = t.card_header(&PAPER, "News");
    let loading = s.news.pending.is_some();
    if !loading {
        head = head.child(
            t.button(
                "choose-news",
                if s.news.choosing { "Done" } else { "Sources" },
                |s| {
                    s.news.choosing = !s.news.choosing;
                    Ok(())
                },
            )
            .fill(t.card)
            .px(4.),
        );
    }
    let mut c = t.day_card().key("today-news").child(head);
    let names = inputs::PUBLISHERS
        .iter()
        .filter(|p| store.selected(p.id))
        .map(|p| p.name)
        .collect::<Vec<_>>();
    if s.news.choosing {
        let mut options = row().w_full().gap(6.).flex_wrap();
        for p in inputs::PUBLISHERS {
            let selected = store.selected(p.id);
            options = options.child(
                t.button(
                    format!("news-{}", p.id),
                    if selected {
                        format!("✓ {}", p.name)
                    } else {
                        p.name.into()
                    },
                    move |s| {
                        s.update(|d, _| {
                            d.sources.toggle(p.id);
                            Ok(())
                        })?;
                        s.news.attempted = None;
                        s.news.error.clear();
                        Ok(())
                    },
                )
                .fill(if selected { t.tint } else { t.bg }),
            );
        }
        c = c
            .child(t.small("Choose the publishers to include in News."))
            .child(options)
            .child(t.card_footer().child(t.button(
                "news-mode",
                if store.manual_news {
                    "Enable hourly refresh"
                } else {
                    "Pause automatic refresh"
                },
                |s| {
                    s.update(|d, _| {
                        d.sources.manual_news = !d.sources.manual_news;
                        Ok(())
                    })?;
                    s.news.attempted = None;
                    Ok(())
                },
            )))
            .child(t.small(if store.manual_news {
                "Headlines refresh only when you ask."
            } else {
                "Refreshes hourly while Today is open. Only public feeds are requested."
            }));
    } else if !names.is_empty() {
        if store.published.values().any(Vec::is_empty) || store.published.is_empty() {
            c = c.child(t.small(names.join("  ·  ")));
        }
    } else if store.news.is_empty() {
        c = c.child(t.small("Choose a publisher in Sources to see headlines here."));
    }
    let headlines = inputs::brief(&store.published);
    for (i, (id, h)) in headlines
        .iter()
        .map(|(id, h)| (*id, h))
        .chain(store.news.iter().map(|h| ("", h)))
        .take(names.len().max(3))
        .enumerate()
    {
        let name = inputs::PUBLISHERS
            .iter()
            .find(|p| p.id == id)
            .map_or("Imported feed", |p| p.name);
        let url = h.url.clone();
        c = c.child(
            controls::pressable(
                row()
                    .key(format!("story-{i}"))
                    .w_full()
                    .gap(10.)
                    .center_y()
                    .py(10.)
                    .border_sides([1., 0., 0., 0.], t.line)
                    .hover(t.tint),
                format!("Read article · {name} · {}", h.title),
            )
            .child(
                col()
                    .w(0.)
                    .min_w(0.)
                    .grow(1.)
                    .gap(4.)
                    .child(t.small(name).color(t.accent))
                    .child(t.body(&h.title).wrap_anywhere()),
            )
            .child(rune::icon(&quotes::ORIGINAL, 16.).color(t.quiet))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.news.error = open_link(tx, &url).err().unwrap_or_default()
            }),
        );
    }
    if !s.news.error.is_empty() {
        c = c.child(t.small(&s.news.error).color(t.error));
    }
    if loading {
        c = c.child(t.small("Loading headlines…"));
    } else if !names.is_empty() {
        let mut footer = t.card_footer().child(t.action(
            "load-news",
            if headlines.is_empty() {
                "Load news"
            } else {
                "Refresh news"
            },
            load,
        ));
        if let Some(at) = store.news_updated {
            footer = footer.child(labelled(
                s.display(at, "Updated %b %-d · %-I:%M %p"),
                13.,
                450.,
                t.quiet,
            ));
        }
        c = c.child(footer);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    fn story(title: &str) -> Outcome<Vec<Headline>> {
        Ok(vec![Headline {
            title: title.into(),
            url: format!("https://example.com/{title}"),
            description: String::new(),
        }])
    }
    #[test]
    fn defaults_respect_existing_sources_and_an_empty_selection() {
        let mut store = Store::default();
        assert!(DEFAULTS.iter().all(|key| store.selected(key)));
        for id in DEFAULTS {
            store.toggle(id);
        }
        assert!(!DEFAULTS.iter().any(|id| store.selected(id)));
        let mut custom = Store::default();
        custom.published.insert("nasa".into(), vec![]);
        assert!(!custom.selected("hacker-news"));
        let imported = Store {
            news: story("import").unwrap(),
            ..Store::default()
        };
        assert!(!imported.selected("techmeme"));
    }
    #[test]
    fn automatic_news_respects_the_cache_and_privacy_controls() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Today);
        assert!(due(&s));
        s.news.attempted = Some(s.now);
        assert!(!due(&s));
        finish(&mut s, vec![("techmeme", story("space"))]).unwrap();
        let rows = vec![("techmeme", story("space")), ("nasa", Err("down".into()))];
        s.data.sources.news_updated = None;
        finish(&mut s, rows).unwrap();
        let partial = s.data.sources.news_updated;
        assert!(partial.is_some());
        finish(&mut s, vec![("techmeme", Err("down".into()))]).unwrap();
        assert_eq!(s.data.sources.news_updated, partial);
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Today);
        assert!(!due(&s));
        s.now = s.data.sources.news_updated.unwrap() + 3_600_000;
        assert!(due(&s));
        s.data.sources.manual_news = true;
        assert!(!due(&s));
        s.data.sources.manual_news = false;
        s.scripted = true;
        assert!(!due(&s));
        s.scripted = false;
        s.set_plugin("sources", false).unwrap();
        assert!(!due(&s));
    }
    #[test]
    fn failed_feeds_keep_their_last_stories_and_late_replies_do_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Today);
        finish(
            &mut s,
            vec![("hacker-news", story("one")), ("techmeme", story("two"))],
        )
        .unwrap();
        finish(
            &mut s,
            vec![
                ("hacker-news", Err("offline".into())),
                ("techmeme", story("three")),
            ],
        )
        .unwrap();
        assert!(s.news.error.contains("Hacker News"));
        s.navigate(Page::Tasks);
        finish(&mut s, vec![("techmeme", story("late"))]).unwrap();
        let saved = State::open(dir.path()).unwrap();
        assert_eq!(saved.data.sources.published["hacker-news"][0].title, "one");
        assert_eq!(saved.data.sources.published["techmeme"][0].title, "three");
    }
}
