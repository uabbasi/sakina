//! One address, one mark per local date. Calendar copies and long mail threads
//! cannot manufacture more days. Addresses and day masks stay in memory.
use super::*;
use chrono::NaiveDate;
use conversations::{Channel, Sample};
use sakina_graph::Correspondence;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Interaction {
    pub(super) address: String,
    pub(super) name: String,
    pub(super) day: NaiveDate,
    pub(super) sent: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Person {
    pub(super) address: String,
    pub(super) name: String,
    // Two calendars, Gmail sent, Apple Mail sent, incoming mail,
    // outgoing and incoming Messages. Bit zero means today.
    seen: [u32; 7],
}

// Only collapse punctuation. Inferring a country code can combine strangers.
pub(super) fn handle(value: &str) -> Option<String> {
    if value.contains('@') {
        return email(value);
    }
    let value = value.trim();
    let rest = value.strip_prefix('+').unwrap_or(value);
    if !rest
        .chars()
        .all(|c| c.is_ascii_digit() || " ()-.".contains(c))
    {
        return None;
    }
    let digits: String = rest.chars().filter(char::is_ascii_digit).collect();
    if !(7..=15).contains(&digits.len()) {
        return None;
    }
    Some(if value.starts_with('+') {
        format!("+{digits}")
    } else {
        digits
    })
}

fn email(value: &str) -> Option<String> {
    let addr = value.trim().to_ascii_lowercase();
    let (local, host) = addr.split_once('@')?;
    if local.is_empty()
        || host.is_empty()
        || host.contains('@')
        || addr.len() > 254
        || addr
            .chars()
            .any(|c| !c.is_ascii_graphic() || "<>,;[]".contains(c))
    {
        return None;
    }
    Some(addr)
}

fn address(value: &str) -> Option<String> {
    let addr = email(value)?;
    let (local, host) = addr.split_once('@')?;
    let local = local.split('+').next()?;
    let role = local.replace(['.', '-', '_'], "");
    if matches!(
        role.as_str(),
        "noreply"
            | "donotreply"
            | "notifications"
            | "info"
            | "support"
            | "team"
            | "hello"
            | "admin"
            | "events"
            | "all"
            | "everyone"
            | "newsletter"
            | "sales"
            | "help"
            | "calendar"
            | "contact"
            | "service"
            | "alerts"
            | "updates"
            | "billing"
            | "automated"
            | "office"
            | "staff"
    ) || matches!(host, "googlegroups.com" | "groups.google.com")
        || host.ends_with(".calendar.google.com")
        || host == "calendar.google.com"
    {
        return None;
    }
    Some(addr)
}

fn label(name: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() || name.len()>160 || name.contains(['@','[',']','<','>','/','\\',':','|']) || name.chars().any(|c|
        c.is_control()||matches!(c,'\u{200b}'..='\u{200f}'|'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}')){return None}
    Some(name.split_whitespace().collect::<Vec<_>>().join(" "))
}

#[derive(Default)]
struct Summary {
    days: [u32; 7],
    names: BTreeSet<String>,
    contacts: BTreeSet<String>,
}

// An invitation on one service may list the owner's address from the other.
// Only use Gmail's dot rules for Gmail. Keep suggested people separate even
// when two addresses differ only by a tag.
fn owner_key(value: &str) -> Option<String> {
    let normalized = value.trim().to_ascii_lowercase();
    let (local, domain) = normalized.split_once('@')?;
    let base = local.split('+').next()?;
    Some(if matches!(domain, "gmail.com" | "googlemail.com") {
        format!("{}@gmail.com", base.replace('.', ""))
    } else {
        format!("{base}@{domain}")
    })
}

#[cfg(test)]
fn rank<'a>(
    today: NaiveDate,
    calendar: bool,
    apple: &[Interaction],
    google: &[Interaction],
    contacts: impl Iterator<Item = (&'a str, &'a str)>,
    owners: impl Iterator<Item = &'a String>,
) -> Vec<Person> {
    combine(
        today,
        calendar,
        apple,
        google,
        contacts,
        owners,
        std::iter::empty(),
    )
}

fn combine<'a>(
    today: NaiveDate,
    calendar: bool,
    apple: &[Interaction],
    google: &[Interaction],
    contacts: impl Iterator<Item = (&'a str, &'a str)>,
    owners: impl Iterator<Item = &'a String>,
    samples: impl Iterator<Item = &'a Sample> + Clone,
) -> Vec<Person> {
    let owners: BTreeSet<_> = owners
        .chain(samples.clone().flat_map(|s| &s.owners))
        .filter_map(|o| owner_key(o))
        .collect();
    let mut buckets = BTreeMap::<String, Summary>::new();
    let mut include = |row: &Interaction, index: usize| {
        let ago = (today - row.day).num_days();
        if !(0..30).contains(&ago) {
            return;
        }
        let Some(addr) = (if index >= 5 && !row.address.contains('@') {
            handle(&row.address)
        } else {
            address(&row.address)
        }) else {
            return;
        };
        if owner_key(&addr).is_some_and(|key| owners.contains(&key)) {
            return;
        }
        let b = buckets.entry(addr).or_default();
        b.days[index] |= 1 << ago;
        if let Some(name) = label(&row.name) {
            b.names.insert(name);
        }
    };
    if calendar {
        for row in apple.iter().filter(|row| !row.sent) {
            include(row, 0)
        }
    }
    for row in google {
        if row.sent || calendar {
            include(row, if row.sent { 2 } else { 1 })
        }
    }
    for sample in samples {
        for row in &sample.rows {
            let index = match (sample.channel, row.sent) {
                (Channel::Mail, true) => 3,
                (Channel::Mail, false) => 4,
                (Channel::Messages, true) => 5,
                (Channel::Messages, false) => 6,
            };
            include(row, index);
        }
    }
    for (email, name) in contacts {
        if let Some(b) = handle(email).and_then(|addr| buckets.get_mut(&addr))
            && let Some(name) = label(name)
        {
            b.contacts.insert(name);
        }
    }
    let mut people = buckets
        .into_iter()
        .filter_map(|(address, b)| {
            let names = if b.contacts.is_empty() {
                b.names
            } else {
                b.contacts
            };
            // A conflicting display name needs a human. Never combine different
            // addresses because two names look alike.
            let name = if names.len() == 1 {
                names.into_iter().next().unwrap_or_default()
            } else {
                String::new()
            };
            let p = Person {
                address,
                name,
                seen: b.days,
            };
            (p.days() >= 2).then_some(p)
        })
        .collect::<Vec<_>>();
    people.sort_by_key(|p| {
        (
            std::cmp::Reverse(p.days()),
            std::cmp::Reverse(p.both()),
            p.mask().trailing_zeros(),
        )
    });
    people
}

pub(super) fn has_activity(s: &State) -> bool {
    let day = s.day();
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    if s.data.apple_calendar
        && s.data.rhythm.calendar
        && !s.apple.interactions(&day, s.zone).is_empty()
    {
        return true;
    }
    #[cfg(not(target_os = "ios"))]
    if s.google
        .interactions(&day, s.zone)
        .iter()
        .any(|row| row.sent || s.data.rhythm.calendar)
    {
        return true;
    }
    conversations::samples(s).any(|sample| !sample.rows.is_empty())
}

pub(super) fn people(s: &State) -> Vec<Person> {
    if s.demo || s.scripted || s.blocked || !s.enabled(Page::Sources) || !s.enabled(Page::Knowledge)
    {
        return vec![];
    }
    let day = s.day();
    let Ok(date) = day.parse() else { return vec![] };
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let apple = if s.data.apple_calendar {
        s.apple.interactions(&day, s.zone)
    } else {
        &[]
    };
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    let apple = &[];
    #[cfg(target_os = "ios")]
    let (google, names, owners): (&[Interaction], _, _) =
        (&[], std::iter::empty(), std::iter::empty());
    #[cfg(not(target_os = "ios"))]
    let google = s.google.interactions(&day, s.zone);
    #[cfg(not(target_os = "ios"))]
    let names = s
        .google
        .contacts()
        .iter()
        .filter_map(|c| Some((c.email.as_deref()?, c.name.as_str())));
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let names = names.chain(s.apple.contact().into_iter().flat_map(|c| {
        [c.email.as_deref(), c.phone.as_deref()]
            .into_iter()
            .flatten()
            .map(|key| (key, c.name.as_str()))
    }));
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let names = names.chain(s.apple.matched_names());
    #[cfg(not(target_os = "ios"))]
    let owners = s.google.owner_addresses(&day, s.zone).iter();
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let owners = owners.chain(if s.data.apple_calendar && s.data.rhythm.calendar {
        s.apple.owner_addresses(&day, s.zone)
    } else {
        &[]
    });
    combine(
        date,
        s.data.rhythm.calendar,
        apple,
        google,
        names,
        owners,
        conversations::samples(s),
    )
}

impl Person {
    fn invites(&self) -> u32 {
        self.seen[0] | self.seen[1]
    }
    fn mask(&self) -> u32 {
        self.seen.iter().fold(0, |a, b| a | b)
    }
    fn both(&self) -> bool {
        [self.invites(), self.mail(), self.messages()]
            .iter()
            .filter(|v| **v != 0)
            .count()
            >= 2
    }
    fn mail(&self) -> u32 {
        self.seen[2] | self.seen[3] | self.seen[4]
    }
    fn messages(&self) -> u32 {
        self.seen[5] | self.seen[6]
    }
    fn display(&self) -> &str {
        if self.name.is_empty() {
            &self.address
        } else {
            &self.name
        }
    }
    pub(super) fn correspondence(&self) -> Correspondence {
        let [
            _,
            _,
            _,
            sent_mail,
            received_mail,
            sent_messages,
            received_messages,
        ] = self.seen.map(|v| v.count_ones() as u8);
        Correspondence {
            sent_mail,
            received_mail,
            sent_messages,
            received_messages,
        }
    }
    fn days(&self) -> u32 {
        self.mask().count_ones()
    }

    pub(super) fn counts(&self) -> [u8; 3] {
        std::array::from_fn(|i| self.seen[i].count_ones() as u8)
    }
    pub(super) fn evidence(&self) -> String {
        let [apple, google, sent] = self.counts();
        let more = self.correspondence();
        let sources = [
            ("Apple Calendar", apple),
            ("Google Calendar", google),
            ("Gmail Sent", sent),
            ("Apple Mail sent", more.sent_mail),
            ("Mail received", more.received_mail),
            ("Messages sent", more.sent_messages),
            ("Messages received", more.received_messages),
        ]
        .into_iter()
        .filter(|(_, days)| *days > 0)
        .map(|(label, days)| {
            format!(
                "{label} · {days} {}",
                if days == 1 { "day" } else { "days" }
            )
        })
        .collect::<Vec<_>>()
        .join("    ");
        format!("{} distinct days in 30\n{sources}", self.days())
    }
    pub(super) fn strip(&self, t: Theme) -> El {
        let mut strip = row().w_full().h(20.).gap(3.);
        for i in (0..30).rev() {
            let hit = self.mask() & (1 << i) != 0;
            strip = strip.child(el().w(0.).grow(1.).h(20.).radius(2.).fill(if hit {
                t.accent
            } else {
                t.line
            }));
        }
        strip
    }
}

fn timeline(bits: u32, label: &str, t: Theme, accent: Color) -> El {
    let mut track = row()
        .w_full()
        .center_y()
        .h(19.)
        .gap(3.)
        .child(labelled(label, 12., 540., t.quiet).w(67.));
    for i in (0..30).rev() {
        let color = if bits & (1 << i) != 0 { accent } else { t.line };
        track = track.child(el().w(0.).grow(1.).h(18.).radius(2.).fill(color));
    }
    track
}

pub(super) fn highlights(s: &State, people: &[Person], t: Theme) -> El {
    let people = people.iter().take(3).collect::<Vec<_>>();
    let mut card = t
        .card()
        .key("recent-people")
        .child(t.heading("Who keeps coming up?"));
    let Some(top) = people
        .get(s.onboarding.selected_person)
        .or_else(|| people.first())
    else {
        return card.child(t.body("Some addresses appear on several days. Give them a name before adding them to your graph."));
    };
    let mut list = col().gap(4.).w_full();
    for (i, person) in people.iter().enumerate() {
        let active = person.address == top.address;
        let initials = if person.name.is_empty() {
            "?".into()
        } else {
            person
                .name
                .split_whitespace()
                .take(2)
                .filter_map(|n| n.chars().next())
                .collect::<String>()
                .to_uppercase()
        };
        let badge = row()
            .w(30.)
            .h(30.)
            .center()
            .radius(15.)
            .fill(if active { t.accent } else { t.line })
            .child(labelled(
                initials,
                12.,
                640.,
                if active { t.bg } else { t.ink },
            ));
        list = list.child(
            row()
                .key(format!("recent-{i}"))
                .role("button")
                .focusable(true)
                .label(format!(
                    "See activity for {}, {} distinct days",
                    person.display(),
                    person.days()
                ))
                .w_full()
                .min_h(46.)
                .center_y()
                .px(9.)
                .gap(10.)
                .radius(t.look.rounding() * 0.66)
                .fill(if active { t.tint } else { t.card })
                .hover(t.line)
                .press(t.accent.alpha(0.16))
                .child(badge)
                .child(
                    labelled(
                        person.display(),
                        15.,
                        if active { 650. } else { 490. },
                        t.ink,
                    )
                    .w(0.)
                    .grow(1.)
                    .wrap_anywhere(),
                )
                .child(labelled(
                    format!("{} days", person.days()),
                    14.,
                    600.,
                    t.accent,
                ))
                .on_press(move |s: &mut State, _: &mut Tx| s.onboarding.selected_person = i),
        );
    }
    let invites = top.invites().count_ones();
    let sent = top.seen[2] | top.seen[3];
    let overlap = (top.invites() & sent).count_ones();
    let who = top.display();
    let mutual = (top.seen[5] & top.seen[6]).count_ones();
    let insight = if mutual > 0 {
        format!("You and {who} both sent messages on {mutual} of the last 30 days.")
    } else if overlap > 0 {
        format!(
            "{who} appears in both your sent mail and calendar on {overlap} of the last 30 days."
        )
    } else if top.messages() != 0 || top.seen[4] != 0 {
        format!(
            "{who} appears on {} distinct days. {}",
            top.days(),
            if top.name.is_empty() {
                "Choose a name before saving."
            } else {
                "Review the activity below."
            }
        )
    } else if top.both() {
        format!(
            "{who} appears on invitations and in sent mail on {} separate days, with no overlap.",
            top.days()
        )
    } else if invites > 0 {
        format!("You and {who} were invited to events on {invites} of the last 30 days.")
    } else {
        format!(
            "You emailed {who} on {} of the last 30 days.",
            sent.count_ones()
        )
    };
    card = card.child(list).child(t.body(insight).wrap_anywhere());
    let mut chart = col().w_full().gap(5.);
    if invites > 0 {
        chart = chart.child(timeline(top.invites(), "Invites", t, t.accent));
    }
    if sent > 0 {
        chart = chart.child(timeline(sent, "Sent mail", t, t.quiet));
    }
    for (label, bits) in [
        ("Mail in", top.seen[4]),
        ("Msgs out", top.seen[5]),
        ("Msgs in", top.seen[6]),
    ] {
        if bits != 0 {
            chart = chart.child(timeline(bits, label, t, t.accent));
        }
    }
    card.child(
        chart.child(
            row()
                .w_full()
                .pl(70.)
                .justify_between()
                .child(labelled("29 days ago", 12., 500., t.quiet))
                .child(labelled("Today", 12., 500., t.quiet)),
        ),
    )
    .child(t.small("Each date counts once. Invitations don’t confirm attendance."))
}

// The isolated example uses the same day counting and graph writer as a
// connected calendar. It never opens the person's folders or accounts.
pub(super) fn example_people(s: &State) -> Vec<Person> {
    if !s.demo {
        return vec![];
    }
    let date = s.day().parse::<NaiveDate>().expect("sample date");
    let mut cal = vec![];
    let mut mail = vec![];
    for (name, address, invites, sent) in [
        (
            "Jamie Lee",
            "jamie@example.org",
            &[0, 4, 7, 13, 14, 21, 28][..],
            &[0, 3, 4, 5, 7, 15, 21, 25][..],
        ),
        (
            "Amir Diaz",
            "amir@example.org",
            &[1, 4, 8, 11, 15, 18][..],
            &[1, 10][..],
        ),
        (
            "Sam Nguyen",
            "sam@example.org",
            &[0, 7, 14, 21][..],
            &[][..],
        ),
    ] {
        for (dest, days, sent) in [(&mut cal, invites, false), (&mut mail, sent, true)] {
            dest.extend(days.iter().map(|i| Interaction {
                address: address.into(),
                name: name.into(),
                day: date - chrono::Days::new(*i),
                sent,
            }));
        }
    }
    let messages = Sample {
        channel: Channel::Messages,
        detail: String::new(),
        owners: vec![],
        rows: [
            (0, false),
            (0, true),
            (4, false),
            (14, true),
            (21, false),
            (21, true),
        ]
        .into_iter()
        .map(|(ago, sent)| Interaction {
            address: "jamie@example.org".into(),
            name: "Jamie Lee".into(),
            day: date - chrono::Days::new(ago),
            sent,
        })
        .collect(),
    };
    combine(
        date,
        true,
        &cal,
        &mail,
        std::iter::empty(),
        std::iter::empty(),
        std::iter::once(&messages),
    )
}

pub(super) fn example(s: &State, t: Theme) -> El {
    col()
        .w_full()
        .max_w(740.)
        .gap(14.)
        .child(t.heading("Your Personal Knowledge Graph"))
        .child(highlights(s, &example_people(s), t))
        .child(t.button(
            "sample-look",
            "Explore the linked notes",
            knowledge::start::sample_day,
        ))
        .child(t.small("Try opening a name and adding a line. Changes stay in this example."))
        .child(t.button("sample-back", "Back to the day", |s| {
            s.onboarding.preview_people = false;
            Ok(())
        }))
}
pub(crate) fn scene(s: &mut State) {
    s.onboarding.show_look(Look::Folio);
    s.example();
    s.onboarding.preview_people = true;
}

#[cfg(test)]
mod tests;
