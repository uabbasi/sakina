//! A calendar opt-in can survive a restart. Card, event and reminder reads
//! stay in memory and never enter the personal workspace as a side effect.
#![cfg_attr(
    all(test, not(any(target_os = "macos", target_os = "ios"))),
    allow(dead_code)
)]

mod matching;
mod people;
mod views;
use super::*;
use sakina_apple::{
    Contact, Day, Job, Matches, Read, Records, Reminder, ReminderList, Service, contacts_revision,
};
use sakina_planner::{Event, Task};
use std::time::Duration;

pub(super) use matching::match_names;
pub(super) use people::people;
#[cfg(target_os = "macos")]
pub(super) use views::{calendar_shortcut, calendar_status};
#[cfg(target_os = "macos")]
pub(crate) mod mac;
#[cfg(target_os = "macos")]
mod rich;
#[cfg(target_os = "macos")]
pub(super) use mac::{connect_all, setup, setup as connections};
#[cfg(not(target_os = "macos"))]
pub(super) use views::connections;
pub(super) use views::settings;

#[derive(Default)]
pub(crate) struct Session {
    #[cfg(target_os = "macos")]
    last_permission_check: Option<std::time::Instant>,
    calendars: Option<Vec<ReminderList>>,
    day: Option<Day>,
    people: Option<people::Search>,
    // Stop after a failure or a cancellation. Never loop on permission denial.
    paused: bool,
    lists: Option<Vec<ReminderList>>,
    selected: Option<String>,
    reminders: Vec<Reminder>,
    all_reminders: bool,
    #[cfg(target_os = "macos")]
    link: mac::Link,
    search: TextEdit,
    matches: Option<Matches>,
    labels: Option<matching::Labels>,
    contact: Option<Contact>,
    job: Option<Job>,
}
impl Session {
    // macOS window events can poll many times per second. Only coalesce
    // background revocation checks, never authorization for a data request.
    #[cfg(target_os = "macos")]
    fn permission_delay(&mut self, now: std::time::Instant) -> Option<Duration> {
        if let Some(last) = self.last_permission_check {
            let wait = Duration::from_secs(1).saturating_sub(now.duration_since(last));
            if !wait.is_zero() {
                return Some(wait);
            }
        }
        self.last_permission_check = Some(now);
        None
    }

    #[cfg(target_os = "macos")]
    pub(super) fn permitted(&self) -> bool {
        (self.day.is_none() || Read::Calendar.permitted())
            && ((!self.all_reminders && self.lists.is_none()) || Read::Lists.permitted())
    }

    pub(super) fn connected(&self) -> bool {
        self.day.is_some()
    }

    pub(super) fn contact(&self) -> Option<&Contact> {
        self.contact
            .as_ref()
            .filter(|c| c.revision == contacts_revision())
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub(super) fn graph_events(&self, today: &str) -> Vec<Event> {
        if self.day.is_none() || self.loading(Service::Calendar) || !Read::Calendar.permitted() {
            return vec![];
        }
        self.planning(&[], &[], false, today, true).0
    }

    pub(super) fn selected_reminders(&self) -> impl Iterator<Item = &Reminder> {
        self.reminders
            .iter()
            .filter(|item| self.all_reminders || self.selected.as_ref() == Some(&item.list))
    }

    pub(super) fn reminder_tasks(&self) -> impl Iterator<Item = Task> {
        self.selected_reminders().map(|item| Task {
            id: item.id.clone(),
            title: item.title.clone(),
            source: "Apple Reminders".into(),
            due: item.due,
            all_day: item.all_day,
            done: false,
        })
    }

    pub(crate) fn planning(
        &self,
        events: &[Event],
        tasks: &[Task],
        covered: bool,
        today: &str,
        calendar_required: bool,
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
        tasks.extend(self.reminder_tasks());
        let required = calendar_required || self.connected() || self.loading(Service::Calendar);
        (
            events,
            tasks,
            covered && (!required || (day.is_some() && !self.loading(Service::Calendar))),
        )
    }

    pub(super) fn calendar_status(&self, today: &str, required: bool) -> Option<calendar::Status> {
        if self.loading(Service::Calendar) {
            return Some(calendar::Status::Loading);
        }
        required.then(|| {
            if self.day.as_ref().is_some_and(|d| d.day == today) {
                calendar::Status::Ready
            } else {
                calendar::Status::Reconnect
            }
        })
    }

    fn loading(&self, service: Service) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| job.source().service() == service)
    }

    // The opt-in is only for the current snapshot, including its exact scope.
    fn replace_day(&mut self, day: Option<Day>) {
        self.day = day;
        self.people = None;
    }

    fn reading_phone(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| matches!(job.source(), Read::Phone { .. }))
    }

    fn forget_phone(&mut self) -> bool {
        let pending = self.reading_phone();
        if pending {
            self.job = None;
        }
        self.contact.as_mut().and_then(|c| c.phone.take()).is_some() || pending
    }

    fn clear(&mut self, service: Service) {
        if self.loading(service) {
            self.job = None
        }
        match service {
            Service::Calendar => {
                self.calendars = None;
                self.replace_day(None);
                self.paused = true;
            }
            Service::Reminders => {
                self.all_reminders = false;
                self.lists = None;
                self.selected = None;
                self.reminders.clear();
            }
            Service::Contacts => {
                self.matches = None;
                self.labels = None;
                self.contact = None;
                self.search = Default::default();
            }
        }
    }

    fn apply(&mut self, records: Records) {
        let all = matches!(records, Records::AllReminders(_));
        match records {
            Records::Calendar(mut day) => {
                let mut seen = std::collections::HashSet::new();
                day.events.retain(|v| seen.insert((v.id.clone(), v.start)));
                self.paused = false;
                self.replace_day(Some(day));
            }
            Records::Calendars(rows) => self.calendars = Some(rows),
            Records::Lists(lists) => self.lists = Some(lists),
            Records::Reminders(mut rows) | Records::AllReminders(mut rows) => {
                self.all_reminders = all;
                let mut seen = std::collections::HashSet::new();
                rows.retain(|r| seen.insert(r.id.clone()));
                self.reminders = rows;
            }
            Records::Matches(rows) => self.matches = Some(rows),
            Records::Matched(result) => {
                if let Some(labels) = self.labels.as_mut() {
                    labels.result = Some(result);
                }
            }
            Records::Phone(phone) => {
                if let Some(card) = self.contact.as_mut()
                    && card.id == phone.id
                    && card.revision == phone.revision
                {
                    card.phone = phone.number;
                }
            }
            Records::Contact(card) => {
                self.matches = None;
                self.contact = Some(card);
                self.search = Default::default();
            }
        }
    }

    fn validate(&self, read: &Read) -> Outcome {
        match read {
            Read::CalendarOnly(id) if !listed(&self.calendars, id) => {
                Err("Choose a current calendar.".into())
            }
            Read::Reminders(id) if !listed(&self.lists, id) => {
                Err("Choose a current Reminders list.".into())
            }
            Read::Phone { id, revision }
                if !self.contact().is_some_and(|card| {
                    card.id == *id && card.revision == *revision && card.phone.is_none()
                }) =>
            {
                Err("Select the current card again to match its number.".into())
            }
            Read::Contact { id, revision }
                if !self.matches.as_ref().is_some_and(|m| {
                    m.revision == *revision
                        && m.names.iter().any(|n| n.id == *id)
                        && m.revision == contacts_revision()
                }) =>
            {
                Err("Contacts changed. Search again to select a card.".into())
            }
            _ => Ok(()),
        }
    }

    fn wants_resume(&self, data: &Data, today: &str) -> bool {
        self.job.is_none()
            && !self.paused
            && data.rhythm.calendar
            && data.apple_calendar
            && !data.apple_calendar_scoped
            && self.day.as_ref().is_none_or(|day| day.day != today)
    }
}

fn listed(rows: &Option<Vec<ReminderList>>, id: &str) -> bool {
    rows.as_ref()
        .is_some_and(|rows| rows.iter().any(|r| r.id == id))
}

fn enabled(s: &State) -> bool {
    #[cfg(target_os = "ios")]
    if !sakina_apple::protected_data_available() {
        return false;
    }
    !s.demo && !s.blocked && !s.scripted && s.enabled(Page::Sources)
}

pub(super) fn connect(s: &mut State, tx: &mut Tx) -> Outcome {
    // Re-entering welcome must not turn "one calendar" into "all".
    let read = if s.data.apple_calendar_scoped {
        Read::Calendars
    } else {
        Read::Calendar
    };
    begin(s, tx, read)
}

fn begin(s: &mut State, tx: &mut Tx, read: Read) -> Outcome {
    if !enabled(s) {
        return Err("Turn on Sources to connect Apple services in your workspace.".into());
    }
    if s.apple.job.is_some() {
        return Err("Wait for the current request to finish.".into());
    }
    if matches!(read, Read::Calendar) && s.data.apple_calendar_scoped {
        return Err("Disconnect the selected calendar before connecting all calendars.".into());
    }
    s.apple.validate(&read)?;
    match &read {
        Read::Calendar | Read::Calendars => s.apple.clear(Service::Calendar),
        Read::CalendarOnly(_) => s.apple.replace_day(None),
        Read::Lists | Read::AllReminders => s.apple.clear(Service::Reminders),
        Read::Reminders(_) => {
            s.apple.selected = None;
            s.apple.reminders.clear();
        }
        Read::Contacts(_) => {
            s.apple.matches = None;
            s.apple.contact = None;
        }
        Read::Match(handles) => {
            let labels = matching::approve(s, handles)?;
            s.apple.job = Some(read.start().map_err(message)?);
            s.apple.labels = Some(labels);
            tx.wake_after(Duration::from_millis(100));
            return Ok(());
        }
        Read::Phone { .. } if !s.enabled(Page::Knowledge) => {
            return Err("Turn on Knowledge graph to match a phone number.".into());
        }
        Read::Contact { .. } | Read::Phone { .. } => {}
    }
    s.apple.job = Some(read.start().map_err(message)?);
    tx.wake_after(Duration::from_millis(100));
    s.refresh()
}

fn disconnect(s: &mut State, service: Service) -> Outcome {
    #[cfg(target_os = "macos")]
    {
        if service == Service::Contacts {
            mac::disconnect_contacts(s)?;
        }
        mac::forget(s, service);
    }
    s.apple.clear(service);
    s.refresh()?;
    if service == Service::Calendar && s.data.apple_calendar {
        s.update(|d, _| {
            d.apple_calendar = false;
            d.apple_calendar_scoped = false;
            d.covered_day = None;
            Ok(())
        })?;
    }
    Ok(())
}

fn finish(s: &mut State, records: Records) -> Outcome {
    if let Records::Phone(phone) = &records
        && phone.number.is_none()
    {
        s.notice = "This contact has no phone number.".into();
    }
    if let Records::Calendar(day) = &records {
        if day.day != s.day() {
            return Err("Your day changed. Refresh Calendar.".into());
        }
        let scoped = day.scope.is_some();
        // A scoped account or list identifier never gets written. On restart
        // require the person to choose it again, without widening to all.
        if !s.data.apple_calendar || scoped || s.data.apple_calendar_scoped {
            s.update(|d, _| {
                d.apple_calendar = true;
                d.apple_calendar_scoped = scoped;
                d.covered_day = None;
                Ok(())
            })?;
        }
    }
    #[cfg(target_os = "macos")]
    if matches!(records, Records::AllReminders(_))
        && !s.apple.link.saved.reminders
        && let Err(e) = mac::remember(
            s,
            mac::Access {
                reminders: true,
                ..s.apple.link.saved
            },
        )
    {
        s.notice = e;
    }
    let ready = matches!(
        records,
        Records::Calendar(_)
            | Records::Contact(_)
            | Records::Reminders(_)
            | Records::AllReminders(_)
    );
    s.apple.apply(records);
    if ready && s.page == Page::Welcome {
        s.measure(crate::study::Event::SourceReady);
    }
    Ok(())
}

fn access_message(service: Service) -> &'static str {
    match service {
        Service::Calendar => {
            "Sakina couldn't read Calendar. Check Full Access under Privacy & Security → Calendars, then retry."
        }
        Service::Reminders => {
            "Sakina couldn't read Reminders. Check Privacy & Security → Reminders, then retry."
        }
        Service::Contacts => {
            "Sakina couldn't read Contacts. Check Privacy & Security → Contacts, then retry."
        }
    }
}

fn invalidate(s: &mut State, service: Service, error: Option<String>) {
    #[cfg(target_os = "macos")]
    mac::forget(s, service);
    s.apple.clear(service);
    if let Some(error) = error {
        s.notice = error;
        return;
    }
    // Saved Mac sources report lost access inline, so a successful refresh clears the warning.
    #[cfg(target_os = "macos")]
    if (service == Service::Calendar && s.data.apple_calendar && !s.data.apple_calendar_scoped)
        || (service == Service::Reminders && s.apple.link.saved.reminders)
    {
        return;
    }
    s.notice = access_message(service).into();
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    if !enabled(s) {
        #[cfg(target_os = "macos")]
        let linked = s.apple.link.started;
        #[cfg(not(target_os = "macos"))]
        let linked = false;
        let active = linked
            || s.apple.job.is_some()
            || s.apple.connected()
            || s.apple.calendars.is_some()
            || s.apple.lists.is_some()
            || s.apple.contact.is_some()
            || s.apple.matches.is_some()
            || s.apple.labels.is_some()
            || !s.apple.search.text.is_empty();
        if active {
            #[cfg(target_os = "macos")]
            mac::invalidate(s);
            s.apple = Session::default();
            s.tick();
        }
        return active;
    }
    let mut changed = !s.enabled(Page::Knowledge) && s.apple.forget_phone();
    changed |= matching::expire(s);
    if let Some(job) = &s.apple.job {
        if let Some(result) = job.poll() {
            let service = job.source().service();
            let matching = matches!(job.source(), Read::Match(_));
            let permitted = job.source().permitted();
            if permitted
                && result.is_ok()
                && let Read::Reminders(id) = job.source()
            {
                s.apple.selected = Some(id.clone());
            }
            s.apple.job = None;
            let result = if permitted {
                result
                    .map_err(message)
                    .and_then(|records| finish(s, records))
            } else {
                Err(access_message(service).into())
            };
            if let Err(error) = result {
                if s.page == Page::Welcome {
                    s.measure(crate::study::Event::Retry);
                }
                if matching {
                    s.apple.labels = None;
                    s.notice = error;
                } else {
                    invalidate(s, service, permitted.then_some(error));
                }
            }
            changed = true;
        } else {
            tx.wake_after(Duration::from_millis(100));
        }
    }
    let calendar = s.apple.connected() || s.apple.calendars.is_some();
    let reminders = s.apple.all_reminders || s.apple.lists.is_some();
    #[cfg(target_os = "macos")]
    let delay = if calendar || reminders {
        s.apple.permission_delay(std::time::Instant::now())
    } else {
        None
    };
    #[cfg(not(target_os = "macos"))]
    let delay = None;
    if let Some(wait) = delay {
        tx.wake_after(wait);
    } else {
        if calendar && !Read::Calendar.permitted() {
            invalidate(s, Service::Calendar, None);
            changed = true;
        }
        if reminders && !Read::Lists.permitted() {
            invalidate(s, Service::Reminders, None);
            changed = true;
        }
    }
    let revision = s
        .apple
        .matches
        .as_ref()
        .map(|r| r.revision)
        .or_else(|| s.apple.contact.as_ref().map(|c| c.revision));
    if revision.is_some_and(|r| r != contacts_revision()) {
        invalidate(
            s,
            Service::Contacts,
            Some("Contacts changed. Search again to select a card.".into()),
        );
        changed = true;
    }
    changed |= people::poll(s, tx);
    if s.apple.wants_resume(&s.data, &s.day()) {
        // No automatic request can ask for OS access, even if access changes
        // between this check and the EventKit request.
        s.apple.clear(Service::Calendar);
        if Read::Calendar.permitted() {
            match Read::resume_calendar() {
                Ok(job) => {
                    s.apple.job = Some(job);
                    tx.wake_after(Duration::from_millis(100));
                }
                Err(error) => s.notice = error.into(),
            }
        } else {
            invalidate(s, Service::Calendar, None);
        }
        changed = true;
    }
    #[cfg(target_os = "macos")]
    {
        changed |= mac::poll(s, tx, delay.is_none());
    }
    if changed {
        s.tick()
    }
    changed
}

#[cfg(test)]
mod tests;
