use super::*;
use chrono::Days;

fn date() -> NaiveDate {
    "2026-12-23".parse().unwrap()
}
fn item(addr: &str, name: &str, ago: u64, sent: bool) -> Interaction {
    Interaction {
        address: addr.into(),
        name: name.into(),
        day: date() - Days::new(ago),
        sent,
    }
}

#[test]
fn threads_and_mirrored_invitations_only_count_once_per_local_date() {
    let mut apple = vec![
        item("J@example.org", "Jordan", 0, false),
        item("j@example.org", "Jordan", 1, false),
    ];
    apple.extend(vec![item("j@example.org", "Jordan", 1, false); 40]);
    let mut google = vec![
        item("j@example.org", "Jordan", 1, false),
        item("j@example.org", "Jordan", 1, true),
    ];
    google.extend(vec![item("j@example.org", "Jordan", 3, true); 19]);
    google.extend([
        item("z@example.org", "Alex", 1, true),
        item("z@example.org", "Alex", 29, true),
        item("z@example.org", "Alex", 30, true),
    ]);
    let ranked = rank(
        date(),
        true,
        &apple,
        &google,
        std::iter::empty(),
        std::iter::empty(),
    );
    assert_eq!(ranked.len(), 2);
    assert_eq!(ranked[0].name, "Jordan");
    assert_eq!(ranked[0].counts(), [2, 1, 2]);
    assert_eq!(ranked[0].days(), 3);
    assert_eq!(ranked[1].days(), 2);
    let sent = rank(
        date(),
        false,
        &apple,
        &google,
        std::iter::empty(),
        std::iter::empty(),
    );
    assert!(sent.iter().all(|p| p.counts() == [0, 0, 2]));
}

#[test]
fn reject_bulk_unsafe_future_and_single_date_addresses() {
    let mut google = vec![];
    for addr in [
        "team@example.org",
        "no-reply+foo@example.org",
        "room@resource.calendar.google.com",
        "not an email",
        "x@@host",
        "n\n@example.org",
    ] {
        google.extend([
            item(addr, "Example", 0, true),
            item(addr, "Example", 1, true),
        ]);
    }
    let mut future = item("a@example.org", "A", 0, true);
    future.day = date() + Days::new(1);
    google.extend([
        future,
        item("a@example.org", "A", 1, true),
        item("a@example.org", "A", 1, true),
    ]);
    assert!(
        rank(
            date(),
            true,
            &[],
            &google,
            std::iter::empty(),
            std::iter::empty()
        )
        .is_empty()
    );
}

#[test]
fn never_guess_people_from_names_or_address_prefixes() {
    let mut mail = vec![];
    for email in ["j@one.example", "j@two.example", "j@three.example"] {
        mail.extend([item(email, "Jamie", 1, true), item(email, "Jamie", 2, true)]);
    }
    mail.push(item("j@one.example", "Jordan", 2, true));
    mail.push(item("j@two.example", "Jordan", 0, true));
    mail.extend([
        item("other@example.org", "other@example.org", 1, true),
        item("other@example.org", "[[secret]]", 0, true),
    ]);
    let rank = rank(
        date(),
        true,
        &[],
        &mail,
        [("j@one.example", "Jo Green")].into_iter(),
        std::iter::empty(),
    );
    assert_eq!(rank.len(), 4);
    let lookup = |addr: &str| {
        rank.iter()
            .find(|p| p.address == addr)
            .unwrap()
            .name
            .as_str()
    };
    assert_eq!(lookup("j@one.example"), "Jo Green");
    assert_eq!(lookup("j@two.example"), "");
    assert_eq!(lookup("j@three.example"), "Jamie");
    assert_eq!(lookup("other@example.org"), "");
}

#[test]
fn an_owner_identified_by_either_active_source_is_excluded_everywhere() {
    let mut apple = vec![];
    let mut google = vec![];
    for ago in [1, 2] {
        apple.push(item(
            "Owner.Name+tag@googlemail.com",
            "My other address",
            ago,
            false,
        ));
        google.push(item("me@icloud.com", "Me", ago, true));
        google.push(item("someone.else@example.org", "Colleague", ago, true));
    }
    let owners = [
        "ownername@gmail.com".to_string(),
        "me@icloud.com".to_string(),
        "someoneelse@example.org".to_string(),
    ];
    let people = rank(
        date(),
        true,
        &apple,
        &google,
        std::iter::empty(),
        owners.iter(),
    );
    assert_eq!(people.len(), 1);
    assert_eq!(people[0].name, "Colleague");
}
