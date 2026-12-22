//! Session-only EventKit views. The task file, phone and export paths keep
//! using their own records. Native access is requested by a button press.
use super::*;
use sakina_apple::{Day, Job, Read, Records, Reminder, ReminderList};
use sakina_planner::{Event, Task};
use std::time::Duration;

#[derive(Default)]
pub(crate) struct Session {
    day: Option<Day>,
    lists: Option<Vec<ReminderList>>,
    selected: Option<String>,
    reminders: Vec<Reminder>,
    job: Option<Job>,
}
impl Session {
    #[cfg(target_os = "macos")]
    pub(super) fn permitted(&self) -> bool {
        (self.day.is_none() || Read::Calendar.permitted())
            && (self.lists.is_none() || Read::Lists.permitted())
    }
    pub(super) fn selected_reminders(&self) -> impl Iterator<Item = &Reminder> {
        self.reminders
            .iter()
            .filter(|item| self.selected.as_ref() == Some(&item.list))
    }
    pub(crate) fn planning(
        &self,
        events: &[Event],
        tasks: &[Task],
        covered: bool,
        today: &str,
    ) -> (Vec<Event>, Vec<Task>, bool) {
        let mut events = events.to_vec();
        let mut tasks = tasks.to_vec();
        let day = self.day.as_ref().filter(|day| day.day == today);
        if let Some(day) = day {
            events.extend(day.events.iter().map(|item| Event {
                id: item.id.clone(),
                title: item.title.clone(),
                source: "Apple Calendar".into(),
                start: item.start,
                end: Some(item.end),
                all_day: item.all_day,
                busy: item.busy,
            }));
        }
        tasks.extend(self.selected_reminders().map(|item| Task {
            id: item.id.clone(),
            title: item.title.clone(),
            source: "Apple Reminders".into(),
            due: item.due,
            all_day: item.all_day,
            done: false,
        }));
        (events, tasks, covered || day.is_some())
    }
    fn disconnect(&mut self, calendar: bool) {
        if self
            .job
            .as_ref()
            .is_some_and(|job| matches!(job.source(), Read::Calendar) == calendar)
        {
            self.job = None
        }
        if calendar {
            self.day = None
        } else {
            self.lists = None;
            self.selected = None;
            self.reminders.clear();
        }
    }
    fn apply(&mut self, records: Records) {
        match records {
            Records::Calendar(day) => self.day = Some(day),
            Records::Lists(lists) => self.lists = Some(lists),
            Records::Reminders(rows) => self.reminders = rows,
        }
    }
}

fn begin(s: &mut State, tx: &mut Tx, read: Read) -> Outcome {
    if s.demo || s.blocked || s.apple.job.is_some() {
        return Err("Wait for the current request to finish.".into());
    }
    match &read {
        Read::Calendar => s.apple.disconnect(true),
        Read::Lists => s.apple.disconnect(false),
        Read::Reminders(id) => {
            if !s
                .apple
                .lists
                .as_ref()
                .is_some_and(|lists| lists.iter().any(|list| &list.id == id))
            {
                return Err("Choose a list from Reminders.".into());
            }
            s.apple.selected = Some(id.clone());
            s.apple.reminders.clear();
        }
    }
    s.refresh()?;
    s.apple.job = Some(read.start().map_err(message)?);
    tx.wake_after(Duration::from_millis(100));
    Ok(())
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let mut changed = false;
    if let Some(job) = &s.apple.job {
        if let Some(result) = job.poll() {
            let calendar = matches!(job.source(), Read::Calendar);
            s.apple.job = None;
            match result {
                Ok(rows) => s.apple.apply(rows),
                Err(error) => {
                    s.apple.disconnect(calendar);
                    s.notice = error.into();
                }
            }
            changed = true;
        } else {
            tx.wake_after(Duration::from_millis(100));
        }
    }
    // Only check authorization after successful explicit access. Never
    // prompt from a timer, focus change or restored workspace.
    if s.apple.day.is_some() && !Read::Calendar.permitted() {
        s.apple.disconnect(true);
        s.notice = "Calendar access changed. Connect again to read events.".into();
        changed = true;
    }
    if s.apple.lists.is_some() && !Read::Lists.permitted() {
        s.apple.disconnect(false);
        s.notice = "Reminders access changed. Connect again to choose a list.".into();
        changed = true;
    }
    if changed {
        s.tick()
    }
    changed
}

pub(super) fn settings(s: &State, t: Theme) -> El {
    let mut card=t.card().child(t.heading("Apple Calendar and Reminders"))
        .child(t.small("Apple asks for full access. Sakina reads today’s events and unfinished reminders from one list. These records stay in memory until you disconnect or quit."));
    if let Some(job) = &s.apple.job {
        let calendar = matches!(job.source(), Read::Calendar);
        return card
            .child(t.body(if calendar {
                "Reading Calendar…"
            } else {
                "Reading Reminders…"
            }))
            .child(t.button("apple-cancel", "Cancel", move |s| {
                s.apple.disconnect(calendar);
                s.refresh()
            }));
    }
    if let Some(day) = &s.apple.day {
        card = card.child(t.small(format!("{} · {} events", day.day, day.events.len())));
        for event in day.events.iter().take(12) {
            let time = if event.all_day {
                "All day".into()
            } else {
                s.time(event.start)
            };
            card = card.child(t.body(format!("{time}  ·  {}", event.title)));
        }
        card = card.child(t.button("apple-calendar-off", "Disconnect Calendar", |s| {
            s.apple.disconnect(true);
            s.refresh()
        }));
    }
    card = card.child(t.action(
        "apple-calendar",
        if s.apple.day.is_some() {
            "Refresh Calendar"
        } else {
            "Read today’s calendar"
        },
        |s, tx| begin(s, tx, Read::Calendar),
    ));
    if let Some(lists) = &s.apple.lists {
        if lists.is_empty() {
            card = card.child(t.small("No Reminders lists were found."));
        } else {
            card = card.child(t.small("Choose one list. Select it again to refresh."));
        }
        for (i, list) in lists.iter().enumerate() {
            let mut label = list.name.clone();
            if let Some(account) = &list.account {
                label.push_str(&format!(" · {account}"))
            }
            if s.apple.selected.as_ref() == Some(&list.id) {
                label.push_str(" ✓")
            }
            let id = list.id.clone();
            card = card.child(t.action(format!("apple-list-{i}"), label, move |s, tx| {
                begin(s, tx, Read::Reminders(id.clone()))
            }));
        }
        if s.apple.selected.is_some() {
            card = card.child(t.small(format!("{} unfinished reminders", s.apple.reminders.len())));
            for row in s.apple.reminders.iter().take(12) {
                card = card.child(t.body(&row.title))
            }
        }
        card = card.child(
            t.button("apple-reminders-off", "Disconnect Reminders", |s| {
                s.apple.disconnect(false);
                s.refresh()
            }),
        );
    } else {
        card = card.child(t.action("apple-lists", "Choose a Reminders list", |s, tx| {
            begin(s, tx, Read::Lists)
        }));
    }
    card
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_apple_sources_are_scoped_to_day_and_list() {
        let mut session = Session {
            selected: Some("approved".into()),
            ..Session::default()
        };
        session.apply(Read::Calendar.decode(br#"{"calendar":{"day":"2030-06-01","events":[{"id":"a","title":"Library","busy":false,"allDay":true,"start":100,"end":200}]}}"#).unwrap());
        for list in ["approved", "other"] {
            session.reminders.push(Reminder {
                id: "r".into(),
                list: list.into(),
                title: "Bring card".into(),
                all_day: true,
                due: Some(300),
            });
        }
        let local = [Task::new("a", "Local")];
        let (events, tasks, covered) = session.planning(&[], &local, false, "2030-06-01");
        assert!(covered);
        assert!(!events[0].busy);
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[1].source, "Apple Reminders");
        assert_eq!(tasks[1].due, Some(300));
        let (events, _, covered) = session.planning(&[], &local, false, "2030-06-02");
        assert!(!covered);
        assert!(events.is_empty());
        session.disconnect(false);
        session.disconnect(true);
        let (events, tasks, covered) = session.planning(&[], &local, true, "2030-06-01");
        assert!(events.is_empty());
        assert_eq!(tasks, local);
        assert!(covered);
    }
}
