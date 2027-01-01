//! A card is a temporary source. Only save fields that the owner previewed.
//! Never send a provider ID or private email address into graph storage.
use super::*;
use sakina_graph::{Affiliation, ContactSource};

#[derive(Clone, PartialEq)]
pub(super) struct Card {
    source: ContactSource,
    id: String,
    revision: Option<u64>,
    name: String,
    organization: Option<String>,
    email: Option<String>,
}

fn available(s: &State) -> bool {
    !s.demo && !s.blocked && !s.scripted && s.enabled(Page::Sources) && s.enabled(Page::Knowledge)
}

pub(super) fn starters(s: &State) -> impl Iterator<Item = (String, sakina_graph::Starter)> {
    cards(s).into_iter().map(|card| {
        (
            format!("{}:{:?}", card.id, card.revision),
            sakina_graph::Starter::Contact {
                name: card.name,
                source: card.source,
            },
        )
    })
}

fn cards(s: &State) -> Vec<Card> {
    let records = vec![];
    #[cfg(not(target_os = "android"))]
    let mut records = records;
    if !available(s) {
        return records;
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    if let Some(c) = s.apple.contact() {
        records.push(Card {
            source: ContactSource::Apple,
            revision: Some(c.revision),
            id: c.id.clone(),
            name: c.name.clone(),
            organization: c.organization.clone(),
            email: c.email.clone(),
        });
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if s.google.connected() {
        records.extend(s.google.contacts().iter().map(|c| Card {
            source: ContactSource::Google,
            revision: None,
            id: c.id.clone(),
            name: c.name.clone(),
            organization: c.organization.clone(),
            email: c.email.clone(),
        }));
    }
    records
}

pub(super) fn current(s: &State, c: &Card) -> bool {
    s.page == Page::Knowledge
        && s.knowledge
            .folder
            .as_ref()
            .is_some_and(|folder| folder.example.is_none())
        && cards(s).contains(c)
}

pub(in crate::ui) fn contact_entry(s: &State, t: Theme) -> El {
    if cards(s).is_empty() {
        return col();
    }
    t.card()
        .child(t.heading("Export a contact"))
        .child(t.small("Save a contact as a Markdown note. You can review the copy before saving."))
        .child(t.button("welcome-contact", "Review export", |s| {
            if cards(s).is_empty() {
                return Err("Choose a contact again.".into());
            }
            if s.knowledge
                .folder
                .as_ref()
                .is_some_and(|folder| folder.example.is_some())
            {
                return Err(
                    "Close the example in Knowledge graph before adding personal contacts.".into(),
                );
            }
            if s.page == Page::Welcome {
                onboarding::finish(s, Page::Knowledge)?
            } else {
                s.navigate(Page::Knowledge)
            }
            s.knowledge.show(Pane::Contacts);
            Ok(())
        }))
}

fn propose(s: &mut State, card: &Card, relation: Option<Affiliation>) -> Outcome {
    if !current(s, card) {
        return Err("Choose this contact again before saving.".into());
    }
    let change = Change::AddContact {
        name: card.name.clone(),
        source: card.source.clone(),
        affiliation: relation.zip(
            card.organization
                .clone()
                .filter(|text| !text.trim().is_empty()),
        ),
    };
    s.knowledge.preview(change)?;
    s.knowledge.draft.as_mut().unwrap().contact = Some(card.clone());
    Ok(())
}

pub(super) fn button_for_cards(s: &State, t: Theme) -> El {
    if cards(s).is_empty()
        || s.knowledge
            .folder
            .as_ref()
            .is_none_or(|folder| folder.example.is_some())
    {
        return col();
    }
    t.button("graph-contacts", "Review connected contacts", |s| {
        s.knowledge.show(Pane::Contacts);
        Ok(())
    })
}

pub(super) fn review(s: &State, t: Theme) -> El {
    let records = cards(s);
    if records.is_empty()
        || s.knowledge
            .folder
            .as_ref()
            .is_none_or(|folder| folder.example.is_some())
    {
        return t.body("Choose a contact in Settings to export.");
    }
    let mut body=col().gap(12.).w_full()
        .child(t.heading("Who would you like to remember?"))
        .child(t.small("Only the name and source are copied unless you confirm a relationship. The original contact stays unchanged."));
    for (i, card) in records.into_iter().enumerate() {
        let mut item = t
            .card()
            .child(t.small(card.source.label()))
            .child(t.heading(&card.name).wrap_anywhere());
        if let Some(email) = &card.email {
            item = item.child(t.small(email).wrap_anywhere());
        }
        if let Some(org) = &card.organization {
            item=item.child(t.body(format!("Listed organization · {org}")).wrap_anywhere())
                .child(t.small("A contact card doesn’t establish a role. Choose a connection only if you know it’s correct."));
            for (j, relation) in [
                Affiliation::WorksAt,
                Affiliation::GoesTo,
                Affiliation::MemberOf,
            ]
            .into_iter()
            .enumerate()
            {
                let snapshot = card.clone();
                item = item.child(t.button(
                    format!("contact-{i}-role-{j}"),
                    format!("Preview “{}”", relation.label()),
                    move |s| propose(s, &snapshot, Some(relation.clone())),
                ));
            }
        }
        body = body.child(item.child(t.button(
            format!("contact-{i}-name"),
            "Preview name only",
            move |s| propose(s, &card, None),
        )));
    }
    body
}
