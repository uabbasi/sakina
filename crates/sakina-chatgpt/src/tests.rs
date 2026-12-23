use super::*;
use std::sync::{Barrier, atomic::AtomicUsize};

fn registration(a: &Accounts, client: &str) -> Registration {
    Registration {
        host_id: a.vault.host.clone(),
        client_id: client.into(),
        subject: "subject-fixture".into(),
        email: Some("user@example.test".into()),
        access_token: "original-access".into(),
        refresh_token: Some("original-refresh".into()),
        id_token: Some("original-identity".into()),
        nonce: Some("fixture".into()),
        expires: i64::MAX,
        scopes: vec!["chatgpt.tokens.use.direct".into()],
    }
}
fn empty() -> Accounts {
    Accounts::load(Vault::test_session()).unwrap()
}
fn add(a: &Accounts, client: &str) -> Profile {
    assert!(
        a.connect(
            true,
            || true,
            |previous, pending, issued| {
                assert!(previous.is_none() && pending.is_none());
                issued(client)?;
                Ok(registration(a, client))
            }
        )
        .unwrap()
    );
    a.snapshot().unwrap().profiles.pop().unwrap()
}

#[test]
fn reauthorization_keeps_distinct_registrations_with_the_same_email() {
    let a = empty();
    let one = add(&a, "oaiapp_A");
    let two = add(&a, "oaiapp_B");
    assert_ne!(one.label, two.label);
    assert_ne!(one.id, two.id);
    assert!(!one.id.contains("subject") && !one.id.contains("oaiapp"));
    a.select(&one.id).unwrap();
    let rev = a.snapshot().unwrap().revision;
    assert!(a.current(&one.id, rev));
    assert!(!a.current(&two.id, rev));
    for (client, user) in [("oaiapp_A", "other"), ("oaiapp_B", "subject-fixture")] {
        let result = a.connect(
            false,
            || true,
            |previous, pending, _| {
                assert_eq!(previous.unwrap().client_id, "oaiapp_A");
                assert!(pending.is_none());
                Ok(Registration {
                    subject: user.into(),
                    ..registration(&a, client)
                })
            },
        );
        assert_eq!(result, Err(Error::WrongAccount));
    }
    assert!(a.current(&one.id, rev));
    assert!(
        !a.connect(false, || true, |old, _, _| Ok(old.unwrap().clone()))
            .unwrap()
    );
    assert!(!a.current(&one.id, rev));
    assert_eq!(
        a.snapshot().unwrap().selected.as_deref(),
        Some(one.id.as_str())
    );
    assert_eq!(a.select("other"), Err(Error::WrongAccount));
}

#[test]
fn interrupted_sign_in_resumes_the_issued_id_without_changing_the_selected_profile() {
    let a = empty();
    let old = add(&a, "oaiapp_A");
    let before = a.snapshot().unwrap().revision;
    let result = a.connect(
        true,
        || true,
        |_, _, issued| {
            issued("oaiapp_B")?;
            Err(Error::Unavailable)
        },
    );
    assert_eq!(result, Err(Error::Unavailable));
    assert_eq!(a.revision(), before);
    let next = Accounts::load(a.vault.clone()).unwrap();
    let state = next.snapshot().unwrap();
    assert_eq!(state.profiles.len(), 1);
    assert!(next.current(&old.id, before));
    assert_eq!(state.selected, Some(old.id));
    assert!(
        next.connect(
            true,
            || true,
            |_, pending, _| {
                assert_eq!(pending, Some("oaiapp_B"));
                Ok(registration(&next, "oaiapp_B"))
            }
        )
        .unwrap()
    );
    assert_eq!(next.revision(), before + 1);
    assert_eq!(a.revision(), before);
    let state = next.snapshot().unwrap();
    assert_eq!(state.profiles.len(), 2);
    assert_eq!(state.revision, a.snapshot().unwrap().revision);
    assert_eq!(state.revision, a.revision());
    let cancelled = next.connect(
        true,
        || false,
        |_, _, issued| {
            issued("oaiapp_C")?;
            Ok(registration(&next, "oaiapp_C"))
        },
    );
    assert_eq!(cancelled, Err(Error::Cancelled));
    assert!(next.snapshot().unwrap() == state);
}

#[test]
fn concurrent_new_sign_ins_cannot_overwrite_an_issued_id() {
    let a = empty();
    let first = add(&a, "oaiapp_A");
    let b = Accounts::load(a.vault.clone()).unwrap();
    let result = b.connect(
        true,
        || true,
        |_, _, issued| {
            let interrupted = a.connect(
                true,
                || true,
                |_, _, save| {
                    save("oaiapp_B")?;
                    Err(Error::Unavailable)
                },
            );
            assert_eq!(interrupted, Err(Error::Unavailable));
            issued("oaiapp_C")?;
            Ok(registration(&b, "oaiapp_C"))
        },
    );
    assert_eq!(result, Err(Error::Reconnect));
    let state = b.snapshot().unwrap();
    assert_eq!(state.selected, Some(first.id));
    assert!(
        b.connect(
            true,
            || true,
            |_, pending, _| {
                assert_eq!(pending, Some("oaiapp_B"));
                Ok(registration(&b, "oaiapp_B"))
            },
        )
        .unwrap()
    );
}

#[test]
fn identity_without_permission_never_yields_a_token() {
    let a = empty();
    let welcome = a
        .connect(
            false,
            || true,
            |_, _, issued| {
                issued("oaiapp_A")?;
                Ok(Registration {
                    scopes: vec!["openid".into()],
                    ..registration(&a, "oaiapp_A")
                })
            },
        )
        .unwrap();
    assert!(!welcome);
    let state = a.snapshot().unwrap();
    let profile = &state.profiles[0];
    assert!(profile.signed_in && !profile.can_use_plan);
    assert!(!a.current(&profile.id, state.revision));
    assert_eq!(
        a.token(&profile.id, state.revision, None),
        Err(Error::Reconnect)
    );
    assert!(
        a.connect(
            false,
            || true,
            |old, _, _| Ok(registration(&a, &old.unwrap().client_id))
        )
        .unwrap()
    );
    let state = a.snapshot().unwrap();
    assert_eq!(
        a.token(&profile.id, state.revision, None).unwrap(),
        "original-access"
    );
}

#[test]
fn unauthorized_requests_share_one_refresh_and_one_rotated_credential() {
    let a = empty();
    let id = add(&a, "oaiapp_A").id;
    let rev = a.snapshot().unwrap().revision;
    let start = Barrier::new(8);
    let calls = AtomicUsize::new(0);
    std::thread::scope(|threads| {
        for _ in 0..8 {
            threads.spawn(|| {
                start.wait();
                let token = a
                    .renew(&id, rev, Some("original-access"), |old| {
                        calls.fetch_add(1, Ordering::Relaxed);
                        Ok(Registration {
                            access_token: "renewed".into(),
                            refresh_token: Some("rotated".into()),
                            ..old.clone()
                        })
                    })
                    .unwrap();
                assert_eq!(token, "renewed");
            });
        }
    });
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    let next = Accounts::load(a.vault.clone()).unwrap();
    assert!(next.current(&id, rev));
    assert_eq!(next.token(&id, rev, None).unwrap(), "renewed");
    let result = next.renew(&id, rev, Some("renewed"), |old| {
        assert_eq!(old.refresh_token.as_deref(), Some("rotated"));
        Err(Error::Unavailable)
    });
    assert_eq!(result, Err(Error::Unavailable));
    assert!(next.current(&id, rev));
}

#[test]
fn expiration_refreshes_and_terminal_errors_clear_tokens() {
    for lost_scope in [true, false] {
        let a = empty();
        a.connect(
            true,
            || true,
            |_, _, issued| {
                issued("oaiapp_A")?;
                Ok(Registration {
                    expires: 0,
                    ..registration(&a, "oaiapp_A")
                })
            },
        )
        .unwrap();
        let state = a.snapshot().unwrap();
        let id = state.selected.unwrap();
        let result = a.renew(&id, state.revision, None, |old| {
            if lost_scope {
                Ok(Registration {
                    scopes: vec![],
                    ..old.clone()
                })
            } else {
                Err(Error::Reconnect)
            }
        });
        assert_eq!(result, Err(Error::Reconnect));
        assert_eq!(a.revision(), state.revision + 1);
        let next = a.snapshot().unwrap();
        assert!(next.revision > state.revision);
        assert_eq!(next.profiles[0].signed_in, lost_scope);
        assert!(!next.profiles[0].can_use_plan);
        assert!(!a.current(&id, state.revision));
    }
}

#[test]
fn stale_windows_cannot_sign_out_or_overwrite_the_new_selection() {
    let a = empty();
    let first = add(&a, "oaiapp_A");
    let second = add(&a, "oaiapp_B");
    let b = Accounts::load(a.vault.clone()).unwrap();
    let before = b.snapshot().unwrap().revision;
    let stale = b.connect(
        false,
        || true,
        |prev, _, _| {
            a.select(&first.id).unwrap();
            Ok(prev.unwrap().clone())
        },
    );
    assert_eq!(stale, Err(Error::Reconnect));
    assert!(!b.current(&second.id, before));
    assert_eq!(b.revoke(|_| panic!("wrong user")), Err(Error::Reconnect));
    assert_eq!(b.snapshot().unwrap().selected, Some(first.id));
}

#[test]
fn even_unconfirmed_sign_out_forgets_all_credentials_and_keeps_the_client() {
    let a = empty();
    let id = add(&a, "oaiapp_A").id;
    let old = a.snapshot().unwrap().revision;
    assert!(
        !a.revoke(|account| {
            assert_eq!(account.refresh_token.as_deref(), Some("original-refresh"));
            Err(Error::Unavailable)
        })
        .unwrap()
    );
    let state = a.snapshot().unwrap();
    assert!(state.revision > old);
    assert!(!a.current(&id, old));
    assert!(!state.profiles[0].signed_in);
    assert!(
        !a.connect(
            false,
            || true,
            |prev, _, _| {
                let prev = prev.unwrap();
                assert_eq!(prev.client_id, "oaiapp_A");
                assert!(
                    prev.access_token.is_empty()
                        && prev.id_token.is_none()
                        && prev.refresh_token.is_none()
                        && prev.nonce.is_none()
                );
                Ok(registration(&a, &prev.client_id))
            }
        )
        .unwrap()
    );
    assert_eq!(a.snapshot().unwrap().selected, Some(id));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn restart_remembers_profile_bindings_but_no_credentials_or_raw_identity() {
    let temp = tempfile::tempdir().unwrap();
    let a = Accounts::open(temp.path()).unwrap();
    let one = add(&a, "oaiapp_A");
    let two = add(&a, "oaiapp_B");
    a.select(&one.id).unwrap();
    let b = Accounts::open(temp.path()).unwrap();
    assert!(b.current(&one.id, a.revision()));
    let revision = a.revision();
    drop((a, b));

    for entry in std::fs::read_dir(temp.path()).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        for private in [
            "user@example.test",
            "subject-fixture",
            "original-",
            "fixture",
            "chatgpt.tokens",
            "nonce",
            "email",
            "access_token",
            "refresh_token",
            "subject",
            "id_token",
        ] {
            assert!(!text.contains(private));
        }
    }

    let next = Accounts::open(temp.path()).unwrap();
    let state = next.snapshot().unwrap();
    assert_eq!(state.revision, revision);
    assert_eq!(state.selected.as_ref(), Some(&one.id));
    assert_eq!(state.profiles.len(), 2);
    assert_eq!(state.profiles[1].id, two.id);
    assert!(
        state
            .profiles
            .iter()
            .all(|p| !p.signed_in && !p.can_use_plan && !p.label.contains('@'))
    );
    assert_eq!(next.token(&one.id, revision, None), Err(Error::Reconnect));

    for (client, subject) in [("oaiapp_A", "another"), ("oaiapp_B", "subject-fixture")] {
        let wrong = next.connect(
            false,
            || true,
            |previous, issued, _| {
                assert!(previous.is_none());
                assert_eq!(issued, Some("oaiapp_A"));
                Ok(Registration {
                    subject: subject.into(),
                    ..registration(&next, client)
                })
            },
        );
        assert_eq!(wrong, Err(Error::WrongAccount));
    }
    assert!(next.snapshot().unwrap() == state);
    let welcome = next
        .connect(
            false,
            || true,
            |previous, issued, _| {
                assert!(previous.is_none());
                assert_eq!(issued, Some("oaiapp_A"));
                Ok(registration(&next, "oaiapp_A"))
            },
        )
        .unwrap();
    assert!(!welcome);
    assert!(next.current(&one.id, next.revision()));
    assert!(!next.current(&one.id, revision));
    assert_eq!(next.snapshot().unwrap().profiles[0].label, one.label);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn restart_reuses_pending_client_and_keeps_it_separate_from_older_profiles() {
    let temp = tempfile::tempdir().unwrap();
    let a = Accounts::open(temp.path()).unwrap();
    let old = add(&a, "oaiapp_A");
    let fail = a.connect(
        true,
        || true,
        |_, _, issued| {
            issued("oaiapp_B")?;
            Err(Error::Unavailable)
        },
    );
    assert_eq!(fail, Err(Error::Unavailable));
    drop(a);

    let next = Accounts::open(temp.path()).unwrap();
    assert_eq!(next.snapshot().unwrap().selected, Some(old.id));
    let restored = next
        .connect(
            false,
            || true,
            |_, pending, _| {
                assert_eq!(pending, Some("oaiapp_A"));
                Ok(registration(&next, "oaiapp_A"))
            },
        )
        .unwrap();
    assert!(!restored);
    let added = next
        .connect(
            true,
            || true,
            |_, pending, _| {
                assert_eq!(pending, Some("oaiapp_B"));
                Ok(registration(&next, "oaiapp_B"))
            },
        )
        .unwrap();
    assert!(added);
    assert_eq!(next.snapshot().unwrap().profiles.len(), 2);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn desktop_rejects_replaced_hosts_and_foreign_profile_mappings() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let a = Accounts::open(first.path()).unwrap();
    let id = add(&a, "oaiapp_A").id;
    let b = Accounts::open(second.path()).unwrap();
    let profiles = "chatgpt-profiles.json";
    std::fs::copy(first.path().join(profiles), second.path().join(profiles)).unwrap();
    assert!(matches!(b.snapshot(), Err(Error::Storage)));
    std::fs::write(
        first.path().join("chatgpt-host.json"),
        serde_json::to_vec(&b.vault.host).unwrap(),
    )
    .unwrap();
    assert!(!a.current(&id, a.revision()));
    assert!(matches!(Accounts::open(first.path()), Err(Error::Storage)));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn desktop_cannot_overwrite_a_registration_changed_during_a_transaction() {
    let temp = tempfile::tempdir().unwrap();
    let a = Accounts::open(temp.path()).unwrap();
    let id = add(&a, "oaiapp_A").id;
    let file = temp.path().join("chatgpt-profiles.json");
    let mut external =
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(&file).unwrap()).unwrap();
    external["pending"] = "oaiapp_B".into();
    let result = a.vault.transaction(|mut book, save| {
        std::fs::write(&file, serde_json::to_vec(&external).unwrap()).unwrap();
        book.pending = Some("oaiapp_C".into());
        save(&book)
    });
    assert_eq!(result, Err(Error::Storage));
    assert!(a.current(&id, a.revision()));
    assert!(
        a.connect(
            true,
            || true,
            |_, pending, _| {
                assert_eq!(pending, Some("oaiapp_B"));
                Ok(registration(&a, "oaiapp_B"))
            }
        )
        .unwrap()
    );
}

#[test]
fn starting_over_only_resets_the_unfinished_registration_the_user_saw() {
    let accounts = empty();
    let original = add(&accounts, "oaiapp_A");
    let revision = accounts.revision();
    let interrupted = |client| {
        assert_eq!(
            accounts.connect(
                true,
                || true,
                |_, _, issued| {
                    issued(client)?;
                    Err(Error::Cancelled)
                }
            ),
            Err(Error::Cancelled)
        );
        accounts.snapshot().unwrap().pending.unwrap()
    };
    let old = interrupted("oaiapp_B");
    accounts.reset_unfinished(&old).unwrap();
    assert!(accounts.snapshot().unwrap().pending.is_none());
    let newer = interrupted("oaiapp_C");
    assert_eq!(accounts.reset_unfinished(&old), Err(Error::Reconnect));
    assert!(accounts.snapshot().unwrap().pending == Some(newer));
    assert!(accounts.current(&original.id, revision));
}
