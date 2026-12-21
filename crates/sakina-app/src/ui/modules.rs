//! Only the trusted host can project domain data. The index is transient,
//! local to this workspace, never persisted or returned to a manifest.
use super::*;
use sakina_model::{Kind, Quantity, Record, Source, Time};
use sakina_modules::{Index, MAX_BYTES, Manifest};
use std::io::Read;

pub(crate) fn project(s: &State) -> Outcome<Index> {
    let registry = s.modules.as_ref().ok_or("Modules unavailable")?;
    let mut index = Index::default();
    let j = &s.data.journal;
    for kind in registry.requested() {
        let record = |key: &str| {
            let provider = match kind {
                Kind::Task => "vault",
                Kind::CalendarEvent => "calendar",
                _ => "daybook",
            };
            Record::new(
                &format!("{kind:?}/{key}"),
                kind,
                Source::new(provider, &format!("{kind:?}"), key),
                s.now,
            )
        };
        match kind {
            Kind::Task if s.vault_ready() => {
                for task in &s.tasks {
                    index.insert(record(&task.id))?;
                }
            }
            Kind::CalendarEvent
                if !s.data.events.is_empty() || s.data.covered_day.as_deref() == Some(&s.day()) =>
            {
                for event in &s.data.events {
                    let mut r = record(&event.id);
                    r.effective = Some(if event.all_day {
                        Time::Civil {
                            day: s.display(event.start, "%F").parse().map_err(message)?,
                            minute: None,
                        }
                    } else {
                        Time::Interval {
                            start: event.start,
                            end: event.end,
                        }
                    });
                    index.insert(r)?;
                }
            }
            Kind::Weight => {
                for w in &j.weights {
                    let mut r = record(&format!(
                        "{}/{}",
                        w.recorded_epoch_millis,
                        w.weight_kg.to_bits()
                    ));
                    r.effective = Some(Time::Instant {
                        millis: w.recorded_epoch_millis,
                    });
                    r.quantity = Some(Quantity::new(&w.weight_kg.to_string(), "kg"));
                    index.insert(r)?;
                }
            }
            Kind::Fast => {
                for f in &j.sessions {
                    let mut r = record(&f.start_epoch_millis.to_string());
                    r.effective = Some(Time::Interval {
                        start: f.start_epoch_millis,
                        end: f.end_epoch_millis,
                    });
                    index.insert(r)?;
                }
            }
            Kind::Goal => {
                for g in j.mood.goals.iter().filter(|g| !g.archived) {
                    index.insert(record(&g.uid))?;
                }
            }
            Kind::JournalEntry => {
                for e in &j.mood.entries {
                    let mut r = record(&e.uid);
                    r.effective = Some(Time::Civil {
                        day: e.date.parse().map_err(message)?,
                        minute: e.minute_of_day.try_into().ok(),
                    });
                    index.insert(r)?;
                }
            }
            _ => continue,
        }
        index.cover(kind);
    }
    Ok(index)
}
pub(super) fn today(s: &State, t: Theme) -> El {
    let mut c = col().gap(8.).w_full();
    let Some(registry) = &s.modules else { return c };
    if registry.requested().is_empty() {
        return c;
    }
    let Ok(index) = project(s) else {
        return c.child(t.small("Module counts unavailable. Check source records."));
    };
    for card in registry.render(&index) {
        c = c.child(
            t.card()
                .child(t.small(format!("{}   ·   {:?}", card.title, card.kind)))
                .child(t.heading(format!(
                        "{}    {}",
                        card.label,
                        card.count
                            .map_or_else(|| "Unknown".into(), |n| n.to_string())
                    ))),
        );
    }
    c
}
pub(super) fn settings(s: &State, t: Theme) -> El {
    let mut c = t.card().child(t.heading("Local modules"));
    let Some(registry) = &s.modules else {
        return c.child(t.small("Module catalog unavailable. No module has access."));
    };
    if let Some(draft) = &s.module_draft {
        c=c.child(t.body(format!("{}  ·  v{}",draft.title,draft.version))).child(t.small(&draft.id))
            .child(t.small("This version will show these counts on Today, including after you change folders. It receives no record text or network access."));
        for card in &draft.cards {
            c = c.child(t.body(format!("{:?}   ·   {}", card.kind, card.label)));
        }
        return c
            .child(t.button("allow-module", "Allow counts and install", |s| {
                let m = s.module_draft.take().ok_or("Choose a module")?;
                let grants = m.reads();
                s.modules
                    .as_mut()
                    .ok_or("Catalog unavailable")?
                    .install(m, &grants.into_iter().collect::<Vec<_>>())
            }))
            .child(t.button("no-module", "Cancel", |s| {
                s.module_draft = None;
                Ok(())
            }));
    }
    for (i, item) in registry.installed().enumerate() {
        let id = item.manifest.id.clone();
        let on = item.enabled;
        c = c
            .child(t.body(format!(
                "{}  ·  v{}",
                item.manifest.title, item.manifest.version
            )))
            .child(t.small(format!("{}   ·   {:?}", id, item.manifest.reads())))
            .child(t.button(
                format!("module-{i}"),
                if on { "Disable" } else { "Enable" },
                move |s| {
                    s.modules
                        .as_mut()
                        .ok_or("Catalog unavailable")?
                        .enable(&id, !on)
                },
            ));
    }
    c.child(t.button("module-sample", "Review example module", |s| {
        s.module_draft = Some(Manifest::read(include_bytes!(
            "../../../../examples/modules/week-in-review.json"
        ))?);
        Ok(())
    }))
    .child(t.action("pick-module", "Choose module JSON", |_, tx| {
        tx.pick_file(FileDialogOptions::default(), |s: &mut State, file, _| {
            if s.demo || s.page != Page::Settings {
                return;
            }
            s.module_draft = None;
            let result = (|| -> Outcome {
                let Some(f) = file.map_err(message)? else {
                    return Ok(());
                };
                let mut bytes = Vec::new();
                f.reader()
                    .map_err(message)?
                    .take(MAX_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(message)?;
                s.module_draft = Some(Manifest::read(&bytes)?);
                Ok(())
            })();
            if let Err(error) = result {
                s.notice = error;
            }
        });
        Ok(())
    }))
}
