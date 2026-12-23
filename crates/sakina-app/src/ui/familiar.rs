//! One address, one mark per local date. Calendar copies and long mail threads
//! cannot manufacture more days. Addresses and day masks stay in memory.
use super::*;
use chrono::NaiveDate;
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
    // Apple invitations, Google invitations, Gmail sent. Bit 0 means today.
    seen: [u32; 3],
}

fn address(value: &str) -> Option<String> {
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
    ) || host.ends_with(".calendar.google.com")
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
    days: [u32; 3],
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

fn rank<'a>(
    today: NaiveDate,
    calendar: bool,
    apple: &[Interaction],
    google: &[Interaction],
    contacts: impl Iterator<Item = (&'a str, &'a str)>,
    owners: impl Iterator<Item = &'a String>,
) -> Vec<Person> {
    let owners: BTreeSet<_> = owners.filter_map(|o| owner_key(o)).collect();
    let mut buckets = BTreeMap::<String, Summary>::new();
    for (provider, rows) in [apple, google].into_iter().enumerate() {
        for row in rows {
            let ago = (today - row.day).num_days();
            if !(0..30).contains(&ago) || (!calendar && !row.sent) || (provider == 0 && row.sent) {
                continue;
            }
            let Some(addr) = address(&row.address) else {
                continue;
            };
            if owner_key(&addr).is_some_and(|key| owners.contains(&key)) {
                continue;
            }
            let b = buckets.entry(addr).or_default();
            b.days[if row.sent { 2 } else { provider }] |= 1 << ago;
            if let Some(name) = label(&row.name) {
                b.names.insert(name);
            }
        }
    }
    for (email, name) in contacts {
        if let Some(b) = address(email).and_then(|addr| buckets.get_mut(&addr))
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
    #[cfg(target_os = "macos")]
    if s.data.apple_calendar
        && s.data.rhythm.calendar
        && !s.apple.interactions(&day, s.zone).is_empty()
    {
        return true;
    }
    s.google
        .interactions(&day, s.zone)
        .iter()
        .any(|row| row.sent || s.data.rhythm.calendar)
}

pub(super) fn people(s: &State) -> Vec<Person> {
    if s.demo || s.scripted || s.blocked || !s.enabled(Page::Sources) || !s.enabled(Page::Knowledge)
    {
        return vec![];
    }
    let day = s.day();
    let Ok(date) = day.parse() else { return vec![] };
    #[cfg(target_os = "macos")]
    let apple = if s.data.apple_calendar {
        s.apple.interactions(&day, s.zone)
    } else {
        &[]
    };
    #[cfg(not(target_os = "macos"))]
    let apple = &[];
    let google = s.google.interactions(&day, s.zone);
    let names = s
        .google
        .contacts()
        .iter()
        .filter_map(|c| Some((c.email.as_deref()?, c.name.as_str())));
    #[cfg(target_os = "macos")]
    let names = names.chain(
        s.apple
            .contact()
            .and_then(|c| Some((c.email.as_deref()?, c.name.as_str()))),
    );
    let owners = s.google.owner_addresses(&day, s.zone).iter();
    #[cfg(target_os = "macos")]
    let owners = owners.chain(if s.data.apple_calendar && s.data.rhythm.calendar {
        s.apple.owner_addresses(&day, s.zone)
    } else {
        &[]
    });
    rank(date, s.data.rhythm.calendar, apple, google, names, owners)
}

impl Person {
    fn invites(&self) -> u32 {
        self.seen[0] | self.seen[1]
    }
    fn mask(&self) -> u32 {
        self.invites() | self.seen[2]
    }
    fn both(&self) -> bool {
        self.invites() != 0 && self.seen[2] != 0
    }
    fn days(&self) -> u32 {
        self.mask().count_ones()
    }

    pub(super) fn counts(&self) -> [u8; 3] {
        self.seen.map(|v| v.count_ones() as u8)
    }
    pub(super) fn evidence(&self) -> String {
        let [apple, google, sent] = self.counts();
        let sources = [
            ("Apple Calendar", apple),
            ("Google Calendar", google),
            ("Gmail Sent", sent),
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
    let people = people
        .iter()
        .filter(|p| !p.name.is_empty())
        .take(3)
        .collect::<Vec<_>>();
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
        let initials = person
            .name
            .split_whitespace()
            .take(2)
            .filter_map(|n| n.chars().next())
            .collect::<String>()
            .to_uppercase();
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
                    person.name,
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
                    labelled(&person.name, 15., if active { 650. } else { 490. }, t.ink)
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
    let sent = top.seen[2].count_ones();
    let overlap = (top.invites() & top.seen[2]).count_ones();
    let insight = if top.both() && overlap > 0 {
        format!(
            "{} appears in both your sent mail and calendar on {} of the last 30 days.",
            top.name, overlap
        )
    } else if top.both() {
        format!(
            "{} appears on invitations and in sent mail on {} separate days, with no overlap.",
            top.name,
            top.days()
        )
    } else if invites > 0 {
        format!(
            "You and {} were invited to events on {} of the last 30 days.",
            top.name, invites
        )
    } else {
        format!("You emailed {} on {} of the last 30 days.", top.name, sent)
    };
    card = card.child(list).child(t.body(insight).wrap_anywhere());
    let mut chart = col().w_full().gap(5.);
    if invites > 0 {
        chart = chart.child(timeline(top.invites(), "Invites", t, t.accent));
    }
    if sent > 0 {
        chart = chart.child(timeline(top.seen[2], "Sent mail", t, t.quiet));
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
    rank(
        date,
        true,
        &cal,
        &mail,
        std::iter::empty(),
        std::iter::empty(),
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
