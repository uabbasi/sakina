use super::*;
use serde_json::json;
use std::collections::HashMap;

fn now() -> i64 {
    // 30 days cover Feb 28 through Mar 29 in California, including the DST change.
    DateTime::parse_from_rfc3339("2026-03-29T09:10:00-07:00")
        .unwrap()
        .timestamp_millis()
}

const ZONE: Tz = chrono_tz::America::Los_Angeles;
const BOTH: PeopleSources = PeopleSources {
    calendar: true,
    mail: true,
};

#[test]
fn calendar_uses_local_dates_and_only_people_metadata() {
    let mut count = 0;
    let mut rows = vec![];
    let self_row = json!({"self":true, "email":"me@gmail.com","responseStatus":"accepted"});
    let other = json!({"email":"friend@example.org","displayName":"A Friend"});
    for (id, date) in [
        ("before", "2026-02-28T07:59:59Z"),
        ("first", "2026-02-28T08:00:00Z"),
        ("first", "2026-02-28T08:00:00Z"),
        ("last", "2026-03-29T16:10:00Z"),
        ("future", "2026-03-29T16:10:01Z"),
    ] {
        rows.push(json!({"id":id,"start":{"dateTime":date},
            "attendees":[self_row,other,other,{"email":"room@resource.calendar.google.com","resource":true},
              {"email":"m.e+tag@googlemail.com"},{"email":"skip@example.org","responseStatus":"declined"}]}));
    }
    for (id, change) in [
        ("cancelled", json!({"status":"cancelled"})),
        ("bulk", json!({"attendeesOmitted":true})),
        (
            "declined",
            json!({"attendees":[{"self":true,"responseStatus":"declined"},other]}),
        ),
        ("group", json!({"attendees":vec![other.clone();13]})),
    ] {
        let mut event = json!({"id":id,"start":{"date":"2026-03-12"},"attendees":[self_row,other]});
        event
            .as_object_mut()
            .unwrap()
            .extend(change.as_object().unwrap().clone());
        rows.push(event);
    }
    rows.push(json!({"id":"host","start":{"date":"2026-03-12"},"organizer":{"self":true},"attendees":[other]}));
    let result = sample(
        PeopleSources {
            mail: false,
            ..BOTH
        },
        now(),
        ZONE,
        |source, url| {
            count += 1;
            assert_eq!(source, Source::Calendar);
            assert_eq!(url.path(), "/calendar/v3/calendars/primary/events");
            let q = url.query_pairs().collect::<HashMap<_, _>>();
            assert_eq!(q["timeMin"], "2026-02-28T00:00:00-08:00");
            assert_eq!(q["timeMax"], "2026-03-29T09:10:01-07:00");
            assert_eq!(q["maxAttendees"], "12");
            assert_eq!(q["maxResults"], EVENT_LIMIT.to_string());
            assert!(!q["fields"].contains("summary") && !q["fields"].contains("description"));
            Ok(json!({"items":rows,"nextPageToken":"another"})
                .to_string()
                .into_bytes())
        },
    )
    .unwrap();
    assert_eq!(count, 1);
    assert!(result.limited);
    assert_eq!(result.interactions.len(), 3);
    assert_eq!(result.interactions[0].day.to_string(), "2026-02-28");
    assert!(
        result
            .interactions
            .iter()
            .all(|r| !r.sent && r.name == "A Friend" && r.address == "friend@example.org")
    );
}

fn sent(to: &str) -> serde_json::Value {
    json!({"internalDate":now().to_string(),"labelIds":["SENT"],"payload":{"headers":[
        {"name":"From","value":"Me <writer@example.org>"},{"name":"TO","value":to}]}})
}

#[test]
fn mail_is_bounded_sent_metadata_with_no_query_or_bodies() {
    let mut calls = 0;
    let to = concat!(
        "=?UTF-8?Q?Zo=C3=AB?= <zoe@example.org>, me@gmail.com, ",
        "m.e+trip@googlemail.com, writer@example.org, zoe@example.org"
    );
    let preview = sample(
        PeopleSources {
            calendar: false,
            ..BOTH
        },
        now(),
        ZONE,
        |source, url| {
            calls += 1;
            assert_eq!(source, Source::Gmail);
            assert!(super::super::allowed_endpoint(Source::Gmail, url));
            let q = url.query_pairs().collect::<HashMap<_, _>>();
            assert!(!q.contains_key("q"));
            match url.path() {
                "/gmail/v1/users/me/profile" => {
                    assert_eq!(q["fields"], "emailAddress");
                    Ok(br#"{"emailAddress":"Me@gmail.com"}"#.to_vec())
                }
                "/gmail/v1/users/me/messages" => {
                    assert_eq!(q["labelIds"], "SENT");
                    assert_eq!(q["maxResults"], MAIL_LIMIT.to_string());
                    let ids = (0..MAIL_LIMIT + 2)
                        .map(|i| json!({"id":format!("id{i}")}))
                        .collect::<Vec<_>>();
                    Ok(json!({"messages":ids}).to_string().into_bytes())
                }
                path => {
                    assert!(path.starts_with("/gmail/v1/users/me/messages/id"));
                    assert_eq!(q["format"], "metadata");
                    assert!(!q["fields"].contains("body") && !q["fields"].contains("snippet"));
                    let headers = url
                        .query_pairs()
                        .filter_map(|(k, v)| (k == "metadataHeaders").then_some(v))
                        .collect::<Vec<_>>();
                    assert!(headers.iter().any(|h| h == "To"));
                    assert!(
                        headers
                            .iter()
                            .all(|h| !matches!(h.as_ref(), "Subject" | "Cc" | "Bcc"))
                    );
                    Ok(sent(to).to_string().into_bytes())
                }
            }
        },
    )
    .unwrap();
    assert_eq!(calls, MAIL_LIMIT + 2);
    assert!(preview.limited);
    assert_eq!(preview.interactions.len(), MAIL_LIMIT);
    assert!(
        preview
            .interactions
            .iter()
            .all(|r| r.sent && r.address == "zoe@example.org" && r.name == "Zoë")
    );
}

#[test]
fn invalidation_cancel_and_missing_scopes_stop_before_io() {
    let grant = crate::Grant {
        access: "fixture".into(),
        expires: Instant::now() + Duration::from_secs(5),
        allowed: [Source::Calendar].into_iter().collect(),
        refresh: None,
    };
    let active = std::sync::atomic::AtomicBool::new(false);
    let reader = grant.while_active(&active);
    let denied = reader.people(BOTH, now(), ZONE).err().unwrap();
    assert!(crate::access_lost(&denied));
    let stopped = reader
        .people(
            PeopleSources {
                mail: false,
                ..BOTH
            },
            now(),
            ZONE,
        )
        .err()
        .unwrap();
    assert!(stopped.contains("cancelled"));
    let mut reads = 0;
    let failed = sample(BOTH, now(), ZONE, |source, _| {
        reads += 1;
        if source == Source::Calendar {
            return Ok(br#"{"items":[{"id":"valid","start":{"date":"2026-03-12"},"organizer":{"self":true},"attendees":[{"email":"a@example.org"}]}]}"#.to_vec());
        }
        Err(DENIED.into())
    });
    assert_eq!(reads, 2);
    assert_eq!(failed.err().as_deref(), Some(DENIED));
}

#[test]
fn filter_time_sender_lists_groups_duplicates_and_injected_ids() {
    let mut messages = vec![
        sent("Group: one@example.org, two@example.org;"),
        sent("club@googlegroups.com"),
        sent("a@ex.co, b@ex.co, c@ex.co, d@ex.co, e@ex.co, f@ex.co"),
        sent("a@example.org\r\nCc: hidden@example.org"),
        sent("account+tag@gmail.com"),
        sent("alias@example.org"),
    ];
    for (key, value) in [
        ("List-Id", "List"),
        ("LIST-unsubscribe", "List"),
        ("Precedence", "bulk"),
        ("Auto-Submitted", "auto-generated"),
        ("To", "duplicate@example.org"),
    ] {
        let mut message = sent("skip@example.org");
        message["payload"]["headers"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name":key,"value":value}));
        messages.push(message);
    }
    let min = DateTime::parse_from_rfc3339("2026-02-28T08:00:00Z")
        .unwrap()
        .timestamp_millis();
    for ts in [min - 1, now() + 1] {
        let mut message = sent("skip@example.org");
        message["internalDate"] = json!(ts.to_string());
        messages.push(message);
    }
    let mut draft = sent("skip@example.org");
    draft["labelIds"] = json!(["DRAFT"]);
    messages.push(draft);
    let mut good = sent("\"Jones, Alex\" <Alex@example.org>, plain@example.org");
    good["internalDate"] = json!(min.to_string());
    good["payload"]["headers"][0]["value"] = json!("alias@example.org");
    good["payload"]["headers"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"Cc","value":"skip@example.org"}));
    messages.push(good);
    let sample = sample(
        PeopleSources {
            calendar: false,
            ..BOTH
        },
        now(),
        ZONE,
        |_, url| {
            let body = match url.path().rsplit('/').next().unwrap() {
                "profile" => json!({"emailAddress":"account@gmail.com"}),
                "messages" => {
                    let mut ids = (0..messages.len())
                        .map(|id| json!({"id":id.to_string()}))
                        .collect::<Vec<_>>();
                    ids.push(json!({"id":"../injected"}));
                    ids.push(json!({"id":(messages.len()-1).to_string()}));
                    json!({"messages":ids})
                }
                id => messages[id.parse::<usize>().unwrap()].clone(),
            };
            Ok(body.to_string().into_bytes())
        },
    )
    .unwrap();
    assert_eq!(sample.messages_checked, messages.len());
    assert_eq!(sample.interactions.len(), 2);
    let first = &sample.interactions[0];
    assert_eq!(first.name, "Jones, Alex");
    assert_eq!(first.address, "alex@example.org");
    assert_eq!(first.day.to_string(), "2026-02-28");
    assert_eq!(sample.interactions[1].name, "");
}

#[test]
fn only_the_exact_profile_and_message_paths_can_receive_gmail_credentials() {
    for tail in [
        "profile/extra",
        "messages-suffix",
        "messages/id/attachments",
        "settings/sendAs",
        "labels",
        "messages/id%2fextra",
    ] {
        let url = Url::parse(&format!(
            "https://gmail.googleapis.com/gmail/v1/users/me/{tail}"
        ))
        .unwrap();
        assert!(!super::super::allowed_endpoint(Source::Gmail, &url));
    }
}

#[test]
fn calendar_keeps_the_first_day_across_skipped_and_repeated_midnights() {
    for (zone, now, date, first) in [
        (
            chrono_tz::Africa::Cairo,
            "2026-05-23T12:00:00+03:00",
            "2026-04-24",
            "2026-04-24T01:00:00+03:00",
        ),
        (
            chrono_tz::America::Havana,
            "2026-11-30T12:00:00-05:00",
            "2026-11-01",
            "2026-11-01T00:00:00-04:00",
        ),
    ] {
        let now = DateTime::parse_from_rfc3339(now)
            .unwrap()
            .timestamp_millis();
        let result=sample(PeopleSources{mail:false,..BOTH},now,zone,|_,url|{
            let q=url.query_pairs().collect::<HashMap<_,_>>();
            assert_eq!(q["timeMin"],first);
            let people=json!([{"self":true,"email":"Me+event@example.org"},{"email":"person@example.org"}]);
            Ok(json!({"items":[
                {"id":"all","start":{"date":date},"attendees":people},
                {"id":"timed","start":{"dateTime":first},"attendees":people}
            ]}).to_string().into_bytes())
        }).unwrap();
        assert_eq!(result.owner_addresses, ["Me+event@example.org"]);
        assert_eq!(result.interactions.len(), 2);
        assert!(
            result
                .interactions
                .iter()
                .all(|row| row.day.to_string() == date)
        );
    }
}

#[test]
fn gmail_only_filter_does_not_require_a_local_midnight() {
    let now = DateTime::parse_from_rfc3339("2026-05-23T12:00:00+03:00")
        .unwrap()
        .timestamp_millis();
    let first = DateTime::parse_from_rfc3339("2026-04-24T01:00:00+03:00")
        .unwrap()
        .timestamp_millis();
    let result = sample(
        PeopleSources {
            calendar: false,
            ..BOTH
        },
        now,
        chrono_tz::Africa::Cairo,
        |source, url| {
            assert_eq!(source, Source::Gmail);
            let data = match url.path().rsplit('/').next().unwrap() {
                "profile" => json!({"emailAddress":"My.Name@gmail.com"}),
                "messages" => json!({"messages":[{"id":"before"},{"id":"first"}]}),
                id => {
                    let mut msg = sent("myname@gmail.com, guest@example.org");
                    msg["internalDate"] =
                        json!((if id == "first" { first } else { first - 1 }).to_string());
                    msg
                }
            };
            Ok(data.to_string().into_bytes())
        },
    )
    .unwrap();
    assert_eq!(
        result.owner_addresses,
        ["My.Name@gmail.com", "writer@example.org"]
    );
    assert_eq!(result.interactions.len(), 1);
    assert_eq!(result.interactions[0].address, "guest@example.org");
    assert_eq!(result.interactions[0].day.to_string(), "2026-04-24");
}

#[test]
fn calendar_counts_unlisted_hosts_once_and_respects_invitation_limits() {
    let me = json!({"self":true,"email":"me@example.org","responseStatus":"accepted"});
    let host = json!({"email":"host@example.org","displayName":"A Host"});
    let listed = json!({"email":"HOST@example.org","displayName":"Listed Host"});
    let mut full = vec![me.clone()];
    full.extend((0..11).map(|i| json!({"email":format!("guest{i}@example.org")})));
    let mut items = vec![];
    for (id, organizer, attendees) in [
        ("unlisted", host.clone(), json!([me])),
        ("listed", host.clone(), json!([me, listed])),
        (
            "declined",
            host.clone(),
            json!([me,{"email":"HOST@example.org","responseStatus":"declined"}]),
        ),
        (
            "room",
            host.clone(),
            json!([me,{"email":"HOST@example.org","resource":true}]),
        ),
        (
            "resource",
            json!({"email":"lobby@resource.calendar.google.com"}),
            json!([me]),
        ),
        ("no-self", host.clone(), json!([])),
        (
            "rejected",
            host.clone(),
            json!([{"self":true,"responseStatus":"declined"}]),
        ),
        ("too-many", host.clone(), json!(full)),
        (
            "self-too-many",
            json!({"self":true,"email":"organizer@example.org"}),
            json!(full),
        ),
        ("no-address-too-many", json!({"self":true}), json!(full)),
    ] {
        items.push(json!({"id":id,"start":{"date":"2026-03-12"},"organizer":organizer,"attendees":attendees}));
    }
    // Twelve listed attendees with the organizer already present still fit.
    full[1] = listed;
    items.push(
        json!({"id":"twelve","start":{"date":"2026-03-13"},"organizer":host,"attendees":full}),
    );
    let result = sample(
        PeopleSources {
            mail: false,
            ..BOTH
        },
        now(),
        ZONE,
        |_, url| {
            let q = url.query_pairs().collect::<HashMap<_, _>>();
            assert!(q["fields"].contains("organizer(self,email,displayName)"));
            Ok(json!({"items":items}).to_string().into_bytes())
        },
    )
    .unwrap();
    let rows = &result.interactions;
    assert_eq!(rows.len(), 13);
    assert_eq!(rows[0].name, "A Host");
    assert_eq!(rows[1].name, "Listed Host");
    assert_eq!(
        rows.iter()
            .filter(|r| r.address == "host@example.org")
            .count(),
        3
    );
}
