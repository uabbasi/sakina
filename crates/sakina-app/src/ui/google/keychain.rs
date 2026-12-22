//! Remembered sign-in is specific to this Mac and workspace. Keep every
//! Keychain call on a worker, outside rendering and workspace serialization.
use super::*;
use sakina_google::Keychain;
use sha2::{Digest, Sha256};

#[derive(Default)]
enum StateOfLogin {
    #[default]
    Check,
    Session,
    Saved,
    Retry,
}

#[derive(Default)]
pub(super) struct Storage {
    state: StateOfLogin,
    vault: Option<Keychain>,
    pub(super) remember: bool,
    warning: Option<String>,
}

fn vault(s: &mut State) -> Keychain {
    s.google
        .keychain
        .vault
        .get_or_insert_with(|| {
            Keychain::workspace(format!(
                "{:x}",
                Sha256::digest(s.root.as_os_str().as_encoded_bytes())
            ))
        })
        .clone()
}

impl Storage {
    pub(super) fn saved(&self) -> bool {
        matches!(self.state, StateOfLogin::Saved)
    }
    pub(super) fn retry_needed(&self) -> bool {
        matches!(self.state, StateOfLogin::Retry)
    }
    pub(super) fn invalidated(&mut self, previous: Self) {
        self.state = if previous.saved() {
            self.vault = previous.vault;
            StateOfLogin::Retry
        } else {
            StateOfLogin::Session
        };
    }
    pub(super) fn session_only(&mut self) {
        self.state = StateOfLogin::Session
    }
    pub(super) fn completed(&mut self, job: Job, result: &Outcome<Reply>) {
        match (job, result) {
            (Job::Restore, Ok(Reply::NoLogin)) => self.session_only(),
            (Job::Restore, Err(_)) => self.state = StateOfLogin::Retry,
            (Job::Save, Err(e)) => {
                self.session_only();
                self.warning = Some(format!("{e} Sign-in is only for this session."));
            }
            (Job::Restore | Job::Save, Ok(_)) => self.state = StateOfLogin::Saved,
            _ => {}
        }
    }
    pub(super) fn summary(&self) -> &str {
        if self.saved() {
            "Sign-in saved in Keychain. Disconnect to forget it on this Mac."
        } else {
            self.warning
                .as_deref()
                .unwrap_or("This sign-in ends when you quit.")
        }
    }
}

pub(super) fn restore(s: &mut State, tx: &mut Tx) -> Outcome {
    let key = vault(s);
    run(
        s,
        tx,
        "Checking saved Google sign-in…",
        Job::Restore,
        move |active| {
            Ok(key
                .restore(&active)?
                .map_or(Reply::NoLogin, Reply::SignedIn))
        },
    )
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    if matches!(s.google.keychain.state, StateOfLogin::Check) && s.google.grant.is_none() {
        if let Err(error) = restore(s, tx) {
            s.google.keychain.state = StateOfLogin::Retry;
            s.google.status = error;
        }
        return true;
    }
    if let Some(grant) = s.google.grant.clone()
        && s.google.keychain.remember
    {
        s.google.keychain.remember = false;
        let key = vault(s);
        if let Err(error) = run(
            s,
            tx,
            "Saving sign-in in Keychain…",
            Job::Save,
            move |active| {
                key.save(&grant, &active)?;
                Ok(Reply::Saved)
            },
        ) {
            s.google.keychain.completed(Job::Save, &Err(error));
            tx.wake_after(POLL);
        }
        return true;
    }
    false
}

pub(super) fn disconnect(s: &mut State, tx: &mut Tx, revoke: bool) -> Outcome {
    let key = vault(s);
    run(
        s,
        tx,
        if revoke {
            "Revoking Google access…"
        } else {
            "Forgetting saved sign-in…"
        },
        Job::Disconnect,
        move |active| {
            key.disconnect(revoke, &active)?;
            if revoke {
                Ok(Reply::Revoked)
            } else {
                Ok(Reply::Disconnected)
            }
        },
    )
}
