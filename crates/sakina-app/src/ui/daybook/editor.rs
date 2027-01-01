//! Session-only drafts. Saving and deleting compare the original record before
//! changing it. The workspace also compares on-disk bytes before publishing.
use super::*;
use chrono::{NaiveDateTime, TimeZone};
use std::collections::BTreeMap;

#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Tab {
    #[default]
    Today,
    Entries,
    Fasts,
    Weights,
    Goals,
    Trends,
    Transfer,
}

#[derive(Default)]
pub(crate) struct Session {
    pub(super) movement: Option<movement::Draft>,
    pub(super) show_movements: bool,
    pub(super) tab: Tab,
    pub(super) reflection: TextEdit,
    pub(super) plan_open: bool,
    pub(super) custom: TextEdit,
    pub(super) target: TextEdit,
    pub(super) filter: TextEdit,
    pub(super) favorites: bool,
    pub(super) page: usize,
    pub(super) days: Option<u32>,
    pub(super) form: Form,
}

#[derive(Default, Clone)]
pub(super) enum Record {
    #[default]
    None,
    Entry(Option<Entry>),
    Goal(Option<Goal>),
    Fast(Option<Fast>),
    Weight(Option<Weight>),
}

#[derive(Default)]
pub(super) struct Form {
    pub original: Record,
    pub confirm: bool,
    pub name: TextEdit,
    pub start: TextEdit,
    pub end: TextEdit,
    pub value: TextEdit,
    pub note: TextEdit,
    pub entry: Entry,
    pub plain: bool,
    pub choose_mood: bool,
    pub edit_date: bool,
    pub show_title: bool,
    pub search: TextEdit,
    pub extra: Vec<Activity>,
    pub scales: BTreeMap<String, TextEdit>,
    pub goal: Goal,
    pub hidden: bool,
    pub unit: String,
}

pub(super) fn field(
    t: Theme,
    key: impl Into<String>,
    label: impl Into<String>,
    value: &TextEdit,
    multiline: bool,
    edit: impl Fn(&mut State) -> &mut TextEdit + 'static,
) -> El {
    let label = label.into();
    let input = if multiline {
        t.text_area(value, key, &label).h(140.)
    } else {
        t.field(value, key, &label).placeholder("", t.quiet)
    };
    col()
        .w_full()
        .gap(4.)
        .child(t.small(label))
        .child(input.on_edit(edit))
}

pub(super) fn switch(s: &mut State, tab: Tab) -> Outcome {
    s.daybook.plan_open = false;
    s.confirm_fast = None;
    s.daybook.tab = tab;
    s.daybook.page = 0;
    Ok(())
}

pub(super) fn render(s: &State, t: Theme) -> Option<El> {
    let f = &s.daybook.form;
    let (card, remove_label) = match &f.original {
        Record::None => return None,
        Record::Entry(e) => (entry::editor(s, t), e.as_ref().map(|_| "Delete check-in")),
        Record::Goal(g) => (
            goals::editor(s, t),
            g.as_ref().map(|_| "End goal and keep history"),
        ),
        Record::Fast(fast) => (
            records::fast_editor(s, t),
            fast.as_ref().map(|_| "Delete fast"),
        ),
        Record::Weight(w) => (
            records::weight_editor(s, t),
            w.as_ref().map(|_| "Delete weigh-in"),
        ),
    };
    let mut card = card;
    if let Some(action) = remove_label {
        card = if f.confirm {
            card.child(t.body(format!("{action}?"))).child(
                row()
                    .gap(8.)
                    .child(t.button("journal-remove-confirm", "Confirm", remove))
                    .child(t.button("journal-keep", "Keep", |s| {
                        s.daybook.form.confirm = false;
                        Ok(())
                    })),
            )
        } else {
            card.child(t.button("journal-remove", action, |s| {
                s.daybook.form.confirm = true;
                Ok(())
            }))
        };
    }
    Some(card)
}

pub(super) fn actions(t: Theme) -> El {
    row()
        .w_full()
        .gap(8.)
        .padding(10.)
        .child(
            t.button("journal-cancel", "Cancel", |s| {
                s.daybook.form = Form::default();
                Ok(())
            })
            .fill(t.bg),
        )
        .child(
            t.primary("journal-save", "Save", |s, _| save(s))
                .min_h(48.)
                .grow(1.),
        )
}

pub(super) const STAMP: &str = "%F %H:%M";

pub(super) fn instant(s: &State, value: &str, original: Option<i64>) -> Outcome<i64> {
    let value = value.trim();
    if let Some(ms) = original
        && value == s.display(ms, STAMP)
        && !value.is_empty()
    {
        return Ok(ms);
    }
    let clock = NaiveDateTime::parse_from_str(value, STAMP)
        .map_err(|_| "Use YYYY-MM-DD HH:MM in local time.")?;
    s.zone
        .from_local_datetime(&clock)
        .single()
        .map(|d| d.timestamp_millis())
        .ok_or_else(|| "That local time is skipped or repeated. Choose a different time.".into())
}

fn check(s: &State) -> Outcome {
    let j = &s.data.journal;
    let present = match &s.daybook.form.original {
        Record::None => false,
        Record::Entry(Some(e)) => j.mood.entries.contains(e),
        Record::Goal(Some(g)) => j.mood.goals.contains(g),
        Record::Fast(Some(f)) => j.sessions.contains(f),
        Record::Weight(Some(w)) => j.weights.contains(w),
        _ => true,
    };
    if present {
        Ok(())
    } else {
        Err("This record changed. Reopen it before editing.".into())
    }
}

pub(super) fn save(s: &mut State) -> Outcome {
    check(s)?;
    match s.daybook.form.original.clone() {
        Record::None => return Err("Choose a record first.".into()),
        Record::Entry(old) => entry::save(s, old.as_ref())?,
        Record::Goal(_) => goals::save(s)?,
        Record::Fast(old) => records::save_fast(s, old)?,
        Record::Weight(old) => records::save_weight(s, old)?,
    }
    s.daybook.form = Form::default();
    s.notice = "Saved in Daybook.".into();
    Ok(())
}

pub(super) fn remove(s: &mut State) -> Outcome {
    if !s.daybook.form.confirm {
        return Err("Confirm this change first.".into());
    }
    check(s)?;
    let record = s.daybook.form.original.clone();
    let day = s.day();
    s.update(|d, now| {
        let j = &mut d.journal;
        match record {
            Record::Entry(Some(e)) => {
                j.deleted.insert(format!("entry/{}", e.uid));
                j.mood.entries.retain(|a| a.uid != e.uid);
            }
            Record::Goal(Some(mut g)) => {
                g.archived = true;
                g.end_date = Some(day.max(g.start_date.clone()));
                j.save_goal(g, now)?;
            }
            Record::Fast(Some(f)) => {
                j.deleted.insert(format!("fast/{}", f.start_epoch_millis));
                j.sessions.retain(|a| a != &f);
            }
            Record::Weight(Some(w)) => {
                let i = j
                    .weights
                    .iter()
                    .position(|a| a == &w)
                    .ok_or("This weight changed.")?;
                j.deleted.insert(format!(
                    "weight/{}/{}",
                    w.recorded_epoch_millis, w.created_epoch_millis
                ));
                j.weights.remove(i);
            }
            _ => return Err("Choose an existing record.".into()),
        }
        Ok(())
    })?;
    s.daybook.form = Form::default();
    Ok(())
}
