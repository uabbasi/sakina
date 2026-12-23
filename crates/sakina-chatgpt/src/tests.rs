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
fn desktop_session_shares_only_an_opaque_host_id_on_disk() {
    let temp = tempfile::tempdir().unwrap();
    let a = Accounts::open(temp.path()).unwrap();
    let profile = add(&a, "oaiapp_A");
    let b = Accounts::open(temp.path()).unwrap();
    assert_eq!(b.snapshot().unwrap().selected, Some(profile.id));
    drop((a, b));
    let new = Accounts::open(temp.path()).unwrap();
    assert!(new.snapshot().unwrap().profiles.is_empty());
    let files = std::fs::read_dir(temp.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    assert_eq!(files.len(), 1);
    assert_eq!(
        std::fs::read(files.first().unwrap()).unwrap(),
        serde_json::to_vec(&new.vault.host).unwrap()
    );
}
