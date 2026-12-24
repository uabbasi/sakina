//! Match a bounded prefix of the current preview, never the whole directory.
//! Keep labels separate from searches and the one manually selected card.
use super::*;
use sakina_apple::{MAX_HANDLES, Matched};

pub(super) struct Labels {
    day: String,
    zone: chrono_tz::Tz,
    handles: Vec<String>,
    pub(super) result: Option<Matched>,
}

impl Labels {
    fn current(&self, revision: u64) -> Option<&Matched> {
        self.result.as_ref().filter(|r| {
            revision != 0 && r.revision == revision && r.names.len() == self.handles.len()
        })
    }

    fn pairs(&self, revision: u64) -> impl Iterator<Item = (&str, &str)> {
        self.current(revision).into_iter().flat_map(|result| {
            self.handles
                .iter()
                .zip(&result.names)
                .flat_map(|(key, names)| {
                    // Two names for one handle make familiar::people require a choice.
                    names.iter().map(move |name| (key.as_str(), name.as_str()))
                })
        })
    }
}

impl Session {
    pub(in crate::ui) fn matched_names(&self) -> impl Iterator<Item = (&str, &str)> {
        self.labels
            .iter()
            .flat_map(|labels| labels.pairs(contacts_revision()))
    }

    pub(super) fn matching(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|j| matches!(j.source(), Read::Match(_)))
    }

    pub(super) fn forget_names(&mut self) {
        self.labels = None;
        if self.matching() {
            self.job = None;
        }
    }
}

fn active(s: &State, handles: &[String]) -> bool {
    enabled(s)
        && s.enabled(Page::Knowledge)
        && !handles.is_empty()
        && familiar::people(s)
            .iter()
            .take(MAX_HANDLES)
            .map(|p| &p.address)
            .eq(handles)
}

pub(super) fn approve(s: &State, handles: &[String]) -> Outcome<Labels> {
    if !active(s, handles) {
        return Err("Your suggestions changed. Review them before matching names.".into());
    }
    Ok(Labels {
        day: s.day(),
        zone: s.zone,
        handles: handles.to_owned(),
        result: None,
    })
}

pub(super) fn expire(s: &mut State) -> bool {
    let Some(labels) = &s.apple.labels else {
        return false;
    };
    if labels.zone == s.zone
        && labels.day == s.day()
        && (s.apple.matching() || labels.current(contacts_revision()).is_some())
        && active(s, &labels.handles)
    {
        return false;
    }
    s.apple.forget_names();
    true
}

pub(in crate::ui) fn match_names(s: &State, t: Theme, mut handles: Vec<String>) -> El {
    if !enabled(s) || !s.enabled(Page::Knowledge) || handles.is_empty() {
        return col();
    }
    handles.truncate(MAX_HANDLES);
    let mut section = col().w_full().gap(8.);
    if s.apple.matching() {
        return section
            .child(t.small("Checking names in Contacts on this device…"))
            .child(t.button("apple-match-cancel", "Cancel", clear));
    }
    if let Some(result) = s
        .apple
        .labels
        .as_ref()
        .filter(|labels| labels.handles == handles)
        .and_then(|labels| labels.current(contacts_revision()))
    {
        let found = result.names.iter().filter(|names| names.len() == 1).count();
        let conflicts = result.names.iter().filter(|names| names.len() > 1).count();
        section = section.child(t.small(format!(
            "Contacts found a single name for {found} of {}. Review each suggestion before saving.",
            handles.len()
        )));
        if conflicts > 0 {
            section = section.child(
                t.small("Some matches have conflicting names. Enter the name you want to use."),
            );
        }
        return section.child(t.button("apple-match-clear", "Forget matched names", clear));
    }
    if s.apple.job.is_some() {
        return section
            .child(t.small("You can match names when the current Apple request finishes."));
    }
    section
        .child(t.small(format!("Check up to {MAX_HANDLES} frequent email addresses or phone numbers against the contacts you allow. Names stay on this device until you choose to save them.")))
        .child(t.action("apple-match-names", "Match names with Contacts", move |s, tx| {
            begin(s, tx, Read::Match(handles.clone()))
        }))
}

fn clear(s: &mut State) -> Outcome {
    s.apple.forget_names();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(s: &State) -> Labels {
        Labels {
            day: s.day(),
            zone: s.zone,
            handles: vec!["sample@example.org".into(), "+12025550123".into()],
            result: Some(Matched {
                revision: 7,
                names: vec![vec!["Robin".into()], vec!["Jo".into(), "Lee".into()]],
            }),
        }
    }

    #[test]
    fn labels_are_scoped_to_approved_rows_and_the_current_revision() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        let mut labels = labels(&s);
        assert_eq!(
            labels.pairs(7).collect::<Vec<_>>(),
            [
                ("sample@example.org", "Robin"),
                ("+12025550123", "Jo"),
                ("+12025550123", "Lee")
            ]
        );
        assert_eq!(labels.pairs(0).count(), 0);
        assert_eq!(labels.pairs(8).count(), 0);
        assert!(
            approve(&s, &labels.handles).is_err(),
            "never query arbitrary addresses"
        );
        assert!(approve(&s, &[]).is_err());
        labels.handles.pop();
        assert_eq!(labels.pairs(7).count(), 0);
        s.apple.labels = Some(labels);
        assert!(expire(&mut s));
        assert!(s.apple.labels.is_none());
    }

    #[test]
    fn labels_stay_out_of_workspace_and_clear_independently_of_the_selected_contact() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.apple.labels = Some(labels(&s));
        s.apple.contact = Some(Contact {
            id: "manual".into(),
            revision: 7,
            name: "Jordan".into(),
            phone: None,
            email: None,
            organization: None,
        });
        s.update(|_, _| Ok(())).unwrap();
        let bytes = std::fs::read_to_string(root.path().join("workspace.json")).unwrap();
        for sensitive in ["sample@example.org", "+12025550123", "Robin", "Jordan"] {
            assert!(!bytes.contains(sensitive));
        }
        assert!(s.reopen().unwrap().apple.labels.is_none());
        clear(&mut s).unwrap();
        assert!(s.apple.labels.is_none());
        assert!(s.apple.contact.is_some());
        s.apple.labels = Some(labels(&s));
        s.apple.clear(Service::Contacts);
        assert!(s.apple.labels.is_none());
        assert!(s.apple.contact.is_none());
    }
}
