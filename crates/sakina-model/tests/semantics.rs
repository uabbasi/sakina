use sakina_model::*;
fn record(id: &str, kind: Kind) -> Record {
    Record::new(id, kind, Source::new("device", "local", id), 123)
}
#[test]
fn studying_is_distinct_from_submitting() {
    let mut g = Graph::default();
    let assignment = record("a", Kind::Assignment);
    let task = record("b", Kind::Task).link(Relation::Supports, &assignment);
    g.insert(assignment.clone()).unwrap();
    g.insert(task).unwrap();
    assert_eq!(g.get("a").unwrap(), &assignment);
    assert!(
        g.insert(record("c", Kind::Task).link(Relation::Schedules, &assignment))
            .is_err()
    );
}
#[test]
fn only_revocable_revision_specific_evidence_can_support_a_claim() {
    let mut g = Graph::default();
    let mut note = record("note", Kind::Note);
    g.insert(note.clone()).unwrap();
    assert!(g.insert(record("bad", Kind::Answer)).is_err());
    let claim = record("summary", Kind::Answer).cite(&note, "lines 8-9");
    g.insert(claim).unwrap();
    assert!(g.current("summary"));
    note.revision += 1;
    g.insert(note.clone()).unwrap();
    assert!(!g.current("summary"));
    assert!(g.insert(note).is_err());
}
#[test]
fn two_sources_can_share_native_id_but_not_a_binding() {
    let mut g = Graph::default();
    let first = record("one", Kind::Note);
    g.insert(first.clone()).unwrap();
    let mut other = first;
    other.id = "two".into();
    assert!(g.insert(other.clone()).is_err());
    other.source.instance = "second".into();
    g.insert(other).unwrap();
}
#[test]
fn time_and_measurements_are_not_interchangeable() {
    let mut g = Graph::default();
    let mut w = record("w", Kind::Weight);
    assert!(g.insert(w.clone()).is_err());
    w.effective = Some(Time::Civil {
        day: "2026-03-08".parse().unwrap(),
        minute: Some(1440),
    });
    w.quantity = Some(Quantity::new("74.00", "kg"));
    assert!(g.insert(w.clone()).is_err());
    w.effective = Some(Time::Instant { millis: 12 });
    g.insert(w.clone()).unwrap();
    let mut wrong = record("w2", Kind::Weight);
    wrong.effective = w.effective;
    wrong.quantity = Some(Quantity::new("74.00", "USD"));
    assert!(g.insert(wrong).is_err());
    let mut meeting = record("m", Kind::CalendarEvent);
    meeting.effective = Some(Time::Interval {
        start: 44,
        end: Some(40),
    });
    assert!(g.insert(meeting).is_err());
}
#[test]
fn snapshots_are_not_flows() {
    let mut g = Graph::default();
    let account = record("account", Kind::Account);
    g.insert(account.clone()).unwrap();
    let mut balance = record("b", Kind::Balance);
    balance.quantity = Some(Quantity::new("100.00", "USD"));
    balance.effective = Some(Time::Instant { millis: 10 });
    assert!(g.insert(balance.clone()).is_err());
    g.insert(balance.link(Relation::OfAccount, &account))
        .unwrap();
    assert_eq!(Kind::Balance.family(), Family::Observation);
    assert_eq!(Kind::Transaction.family(), Family::Occurrence);
    assert_eq!(Kind::Position.family(), Family::Observation);
}

#[test]
fn source_cannot_derive_from_its_own_summary() {
    let mut g = Graph::default();
    let mut note = record("a", Kind::Note);
    let summary = record("b", Kind::Brief).cite(&note, "paragraph 1");
    g.insert(note.clone()).unwrap();
    g.insert(summary.clone()).unwrap();
    note.revision += 1;
    assert!(g.insert(note.cite(&summary, "summary")).is_err());
    assert!(g.current("b"));
}

#[test]
fn retiring_an_input_invalidates_its_entire_evidence_chain() {
    let mut g = Graph::default();
    let mut source = record("a", Kind::Note);
    let summary = record("b", Kind::Brief).cite(&source, "paragraph 1");
    let proposal = record("c", Kind::Suggestion).cite(&summary, "item 2");
    g.insert(source.clone()).unwrap();
    g.insert(summary).unwrap();
    g.insert(proposal).unwrap();
    source.retired = true;
    source.revision += 1;
    g.insert(source).unwrap();
    assert!(!g.current("c"));
}

#[test]
fn parent_position_and_lot_must_share_account_and_instrument() {
    let mut g = Graph::default();
    let a = record("a", Kind::Account);
    let b = record("b", Kind::Account);
    let x = record("x", Kind::Instrument);
    let y = record("y", Kind::Instrument);
    for r in [&a, &b, &x, &y] {
        g.insert(r.clone()).unwrap();
    }
    let mut p = record("p", Kind::Position)
        .link(Relation::OfAccount, &a)
        .link(Relation::OfInstrument, &x);
    p.effective = Some(Time::Instant { millis: 20 });
    p.quantity = Some(Quantity::new("20.00", "USD"));
    g.insert(p.clone()).unwrap();
    let lot = |account: &Record, instrument: &Record| {
        record("l", Kind::Lot)
            .link(Relation::OfAccount, account)
            .link(Relation::OfInstrument, instrument)
            .link(Relation::PartOf, &p)
    };
    assert!(g.insert(lot(&b, &x)).is_err());
    assert!(g.insert(lot(&a, &y)).is_err());
    g.insert(lot(&a, &x)).unwrap();
}

#[test]
fn calendar_source_keys_fit_native_limits_without_enlarging_canonical_ids() {
    let mut g = Graph::default();
    let event = |id: &str, n| {
        Record::new(
            id,
            Kind::CalendarEvent,
            Source::new("calendar", "local", &"A".repeat(n)),
            123,
        )
    };
    assert!(g.insert(event("one", 2049)).is_err());
    assert!(g.insert(event(&"e".repeat(1025), 2048)).is_err());
    g.insert(event("one", 2048)).unwrap();
}

#[test]
fn exported_vocabulary_contains_every_family_and_no_unused_relation() {
    for family in Family::ALL {
        assert!(Kind::ALL.iter().any(|kind| kind.family() == *family));
    }
    for kind in Kind::ALL {
        assert!(Family::ALL.contains(&kind.family()));
    }
    for relation in Relation::ALL {
        assert!(
            Kind::ALL
                .iter()
                .any(|from| Kind::ALL.iter().any(|to| relation.permits(*from, *to)))
        );
    }
}
