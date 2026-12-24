use super::*;

pub(in crate::ui) fn connections(s: &State, t: Theme) -> El {
    let card = t.card().child(t.heading("Apple"));
    if !enabled(s) {
        return card.child(t.small("Turn on Sources in your workspace to connect Apple services."));
    }
    if let Some(job) = &s.apple.job {
        let service = job.source().service();
        return card
            .child(t.body(match service {
                Service::Calendar => "Reading Calendar…",
                Service::Reminders => "Reading Reminders…",
                Service::Contacts => "Reading Contacts…",
            }))
            .child(t.button("apple-cancel", "Cancel", move |s| {
                if s.apple.reading_phone() {
                    s.apple.forget_phone();
                } else if s.apple.matching() {
                    s.apple.forget_names();
                } else {
                    s.apple.clear(service);
                }
                s.refresh()
            }));
    }
    card.child(calendar(s,t))
        .child(reminders(s,t))
        .child(contacts(s,t))
        .child(t.small("Disconnect here to stop using a source. To remove system access, open Privacy & Security in Settings."))
}

pub(in crate::ui) fn settings(s: &State, t: Theme) -> El {
    connections(s, t)
}

fn calendar(s: &State, t: Theme) -> El {
    let mut section = col().w_full().gap(10.).child(t.body("Calendar"));
    if let Some(lists) = &s.apple.calendars {
        section = section.child(t.small(if lists.is_empty() {
            "No calendars found. Check the accounts in Calendar or try again later."
        } else {
            "Choose one calendar. Choose again to refresh. This choice lasts until you quit."
        }));
        for (i, list) in lists.iter().enumerate() {
            let id = list.id.clone();
            let selected = s.apple.day.as_ref().and_then(|d| d.scope.as_ref());
            section = section.child(t.action(
                format!("apple-scope-{i}"),
                label(list, selected),
                move |s, tx| begin(s, tx, Read::CalendarOnly(id.clone())),
            ));
        }
    } else {
        let scoped = s.data.apple_calendar_scoped;
        if !scoped {
            section = section.child(t.small("Apple asks for full access. Sakina reads today’s events across your calendars and checks again each day. Only the connection choice is saved."))
                .child(t.action("apple-calendar", if s.apple.connected() {"Refresh Calendar"} else {"Connect Apple Calendar"},connect));
        }
        if !s.apple.connected() && (!s.data.apple_calendar || scoped) {
            section = section.child(t.small(if scoped {
                "Choose your calendar again to resume. Disconnect to switch to all calendars."
            } else {
                "Prefer one calendar? Choose it before reading events. Apple still asks for full access."
            })).child(t.action("apple-calendars","Choose one calendar", |s,tx| begin(s,tx,Read::Calendars)));
        }
    }
    if let Some(day) = &s.apple.day {
        section = section.child(t.small(format!("{} · {} events", day.day, day.events.len())));
        if day.day != s.day() {
            section = section.child(t.small("Refresh Calendar to see today’s events."));
        } else {
            for event in day.events.iter().take(6) {
                let when = if event.all_day {
                    "All day".into()
                } else {
                    s.time(event.start)
                };
                section = section.child(t.body(format!("{when}  ·  {}", event.title)));
            }
            if !s.data.rhythm.calendar {
                section = section
                    .child(t.small("To see these events in Today, turn on Calendar in Settings."));
            } else if s.data.covered_day.as_deref() != Some(&day.day) {
                section = section.child(t.small("You can see your day now. To schedule tasks, check all your commitments in Sources and confirm today’s coverage."));
            }
        }
    } else if s.data.apple_calendar && s.apple.calendars.is_none() && !s.data.apple_calendar_scoped
    {
        section = section.child(t.small("Calendar is paused. Reconnect to check today’s events."));
    }
    if s.apple.calendars.is_some() || s.data.apple_calendar {
        section = section.child(t.button("apple-calendar-off", "Disconnect Calendar", |s| {
            disconnect(s, Service::Calendar)
        }));
    }
    section
}

fn label(list: &ReminderList, selected: Option<&String>) -> String {
    let mut name = list.name.clone();
    if let Some(account) = &list.account {
        name.push_str(&format!(" · {account}"))
    }
    if selected == Some(&list.id) {
        name.push_str(" ✓")
    }
    name
}

fn reminders(s: &State, t: Theme) -> El {
    let mut section = col().w_full().gap(10.).child(t.body("Reminders"));
    let Some(lists) = &s.apple.lists else {
        return section.child(t.small("Apple asks for full access. Show unfinished reminders from one list until you disconnect or quit."))
            .child(t.action("apple-lists","Choose a Reminders list",|s,tx|begin(s,tx,Read::Lists)));
    };
    section = section.child(t.small(if lists.is_empty() {
        "No Reminders lists were found."
    } else {
        "Choose one list. Select it again to refresh."
    }));
    for (i, list) in lists.iter().enumerate() {
        let id = list.id.clone();
        section = section.child(t.action(
            format!("apple-list-{i}"),
            label(list, s.apple.selected.as_ref()),
            move |s, tx| begin(s, tx, Read::Reminders(id.clone())),
        ));
    }
    if s.apple.selected.is_some() {
        section =
            section.child(t.small(format!("{} unfinished reminders", s.apple.reminders.len())));
        for row in s.apple.reminders.iter().take(6) {
            section = section.child(t.body(&row.title));
        }
    }
    section.child(
        t.button("apple-reminders-off", "Disconnect Reminders", |s| {
            disconnect(s, Service::Reminders)
        }),
    )
}

fn contacts(s: &State, t: Theme) -> El {
    let mut section = col().w_full().gap(10.).child(t.body("Contacts"))
        .child(t.small("Search for a name in the contacts you allow. Choose one match to see the organization and first email address. This stays in memory unless you choose to save it."));
    if let Some(card) = s.apple.contact() {
        section = section.child(t.body(&card.name));
        for detail in [&card.organization, &card.email].into_iter().flatten() {
            section = section.child(t.small(detail).wrap_anywhere());
        }
        if s.enabled(Page::Knowledge) {
            if let Some(number) = &card.phone {
                section = section
                    .child(
                        t.small(format!("Matching on this device · {number}"))
                            .wrap_anywhere(),
                    )
                    .child(t.button("apple-phone-clear", "Forget phone number", |s| {
                        s.apple.forget_phone();
                        Ok(())
                    }));
            } else {
                let id = card.id.clone();
                let revision = card.revision;
                section = section
                    .child(t.small("You can also match this contact’s first phone number on this device. The number stays out of your graph."))
                    .child(t.action("apple-phone-match", "Use first phone number", move |s, tx| {
                        begin(s, tx, Read::Phone { id: id.clone(), revision })
                    }));
            }
        }
    }
    section = section
        .child(
            text_input(&s.apple.search, TextStyle::new(16., 450.))
                .key("apple-contact-search")
                .label("Contact name")
                .placeholder("Contact name", t.quiet)
                .h(46.)
                .px(12.)
                .w_full()
                .radius(10.)
                .fill(t.bg)
                .color(t.ink)
                .on_edit(|s: &mut State| &mut s.apple.search),
        )
        .child(
            t.action("apple-contacts", "Search Apple Contacts", |s, tx| {
                let query = s.apple.search.text.trim().to_owned();
                begin(s, tx, Read::Contacts(query))
            }),
        );
    if let Some(results) = &s.apple.matches
        && results.revision == contacts_revision()
    {
        section = section.child(t.small(match results.names.len() {
            0 => {
                "No matches. Try another name or review which contacts Sakina can see in Settings."
            }
            20 => "Showing the first 20 matches. Refine your search to narrow the list.",
            _ => "Select a name to check the card.",
        }));
        for (i, person) in results.names.iter().enumerate() {
            let id = person.id.clone();
            let revision = results.revision;
            section =
                section.child(
                    t.action(format!("apple-person-{i}"), &person.name, move |s, tx| {
                        begin(
                            s,
                            tx,
                            Read::Contact {
                                id: id.clone(),
                                revision,
                            },
                        )
                    }),
                );
        }
    }
    if s.apple.matches.is_some() || s.apple.contact.is_some() || s.apple.labels.is_some() {
        section = section.child(t.button("apple-contacts-off", "Disconnect Contacts", |s| {
            disconnect(s, Service::Contacts)
        }));
    }
    section
}
