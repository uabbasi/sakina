//! Only an explicitly remembered connection can cross a process boundary.
//! Keep the refresh token and its scoped Desktop client together in Keychain.
//! Never put an access token, user data, or caller-selected endpoints here.
use super::{Client, Grant, Login, Result, SOURCES, Source, parse_grant, valid_token};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};

const CHANGED: &str = "The saved Google connection changed. Reopen Sakina to check the account.";

// Each window has its own binding, shared only with its Keychain workers.
// Never revoke or forget a newer login that happens to use the same workspace.
#[derive(Clone, Default)]
struct Binding(Arc<Mutex<Option<[u8; 32]>>>);
impl Binding {
    fn observe(&self, bytes: &[u8]) -> Result<()> {
        *self.0.lock().map_err(|_| CHANGED)? = Some(Sha256::digest(bytes).into());
        Ok(())
    }

    fn check(&self, bytes: &[u8]) -> Result<()> {
        let digest: [u8; 32] = Sha256::digest(bytes).into();
        if *self.0.lock().map_err(|_| CHANGED)? != Some(digest) {
            return Err(CHANGED.into());
        }
        Ok(())
    }
}
use std::collections::BTreeSet;

const INVALID: &str = "The saved Google connection is invalid. Disconnect and sign in again.";

fn encode(grant: &Grant) -> Result<Vec<u8>> {
    let login = grant
        .refresh
        .as_ref()
        .ok_or("Google did not issue a refresh token. This connection will end when you quit.")?;
    let value = serde_json::json!({
        "client": {
            "client_id": login.client.client_id,
            "client_secret": login.client.client_secret,
        },
        "refresh_token": login.token,
        "scopes": grant.allowed.iter().map(|s| s.scope()).collect::<Vec<_>>(),
    });
    serde_json::to_vec(&value).map_err(|_| INVALID.into())
}

fn decode(bytes: &[u8]) -> Result<(Login, BTreeSet<Source>)> {
    #[derive(Deserialize)]
    struct Saved {
        client: Client,
        refresh_token: String,
        scopes: Vec<String>,
    }
    if bytes.len() > 65_536 {
        return Err(INVALID.into());
    }
    let item: Saved = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    let allowed: BTreeSet<_> = SOURCES
        .into_iter()
        .filter(|s| item.scopes.iter().any(|p| p == s.scope()))
        .collect();
    if allowed.is_empty() || !valid_token(&item.refresh_token) {
        return Err(INVALID.into());
    }
    Ok((
        Login {
            client: item.client.validate().map_err(|_| INVALID)?,
            token: item.refresh_token,
        },
        allowed,
    ))
}

fn refresh(
    login: &Login,
    allowed: &BTreeSet<Source>,
    post: impl FnOnce(Vec<(&str, &str)>) -> Result<Vec<u8>>,
) -> Result<Grant> {
    let mut form = vec![
        ("client_id", login.client.client_id.as_str()),
        ("grant_type", "refresh_token"),
        ("refresh_token", login.token.as_str()),
    ];
    if let Some(secret) = &login.client.client_secret {
        form.push(("client_secret", secret));
    }
    parse_grant(
        &post(form)?,
        allowed,
        Some(&login.client),
        Some(&login.token),
    )
}

#[cfg(target_os = "macos")]
pub use mac::Keychain;

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use security_framework::passwords::{
        PasswordOptions, delete_generic_password, generic_password, set_generic_password,
    };

    use std::sync::atomic::{AtomicBool, Ordering};
    static WRITES: Mutex<()> = Mutex::new(());
    const SERVICE: &str = "org.sakina.workspace.rune.google.v1";
    const NOT_FOUND: i32 = -25300;
    const LOCKED: &str = "Could not access the saved Google connection. Unlock Keychain and retry.";

    #[derive(Clone)]
    pub struct Keychain(String, Binding);
    impl Keychain {
        pub fn workspace(id: String) -> Self {
            Self(id, Binding::default())
        }

        fn read(&self) -> Result<Option<Vec<u8>>> {
            match generic_password(PasswordOptions::new_generic_password(SERVICE, &self.0)) {
                Ok(bytes) => Ok(Some(bytes)),
                Err(e) if e.code() == NOT_FOUND => Ok(None),
                Err(_) => Err(LOCKED.into()),
            }
        }
        fn write(&self, grant: &Grant) -> Result<()> {
            let bytes = encode(grant)?;
            set_generic_password(SERVICE, &self.0, &bytes).map_err(|_| LOCKED)?;
            self.1.observe(&bytes)
        }
        pub fn save(&self, grant: &Grant, active: &AtomicBool) -> Result<()> {
            let _write = WRITES.lock().map_err(|_| LOCKED)?;
            if !active.load(Ordering::Acquire) || self.read()?.is_some() {
                return Err(CHANGED.into());
            }
            self.write(grant)
        }
        pub fn restore(&self, active: &AtomicBool) -> Result<Option<Grant>> {
            let Some(bytes) = self.read()? else {
                return Ok(None);
            };
            // Even if refresh fails, a retry can forget this specific item.
            self.1.observe(&bytes)?;
            let (login, allowed) = decode(&bytes)?;
            if !active.load(Ordering::Acquire) {
                return Err(CHANGED.into());
            }
            let grant = refresh(&login, &allowed, crate::exchange)?;
            let _write = WRITES.lock().map_err(|_| LOCKED)?;
            if !active.load(Ordering::Acquire) || self.read()?.as_ref() != Some(&bytes) {
                return Err(CHANGED.into());
            }
            // Keep rotations and reduced permissions for the next refresh.
            if grant.allowed != allowed
                || grant
                    .refresh
                    .as_ref()
                    .is_some_and(|l| l.token != login.token)
            {
                self.write(&grant)?;
            }
            Ok(Some(grant))
        }
        pub fn disconnect(&self, revoke: bool, active: &AtomicBool) -> Result<()> {
            let Some(bytes) = self.read()? else {
                return Ok(());
            };
            if !active.load(Ordering::Acquire) {
                return Err(CHANGED.into());
            }
            self.1.check(&bytes)?;
            if revoke {
                let (login, _) = decode(&bytes)?;
                crate::revoke(&login.token)?;
            }
            let _write = WRITES.lock().map_err(|_| LOCKED)?;
            if self.read()?.as_ref() != Some(&bytes) {
                return Err(CHANGED.into());
            }
            match delete_generic_password(SERVICE, &self.0) {
                Ok(()) => Ok(()),
                Err(e) if e.code() == NOT_FOUND => Ok(()),
                Err(_) => Err(LOCKED.into()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client() -> Client {
        Client::read(br#"{"installed":{"client_id":"demo.apps.googleusercontent.com","client_secret":"fixture"}}"#).unwrap()
    }
    const TOKEN: &[u8] = br#"{"access_token":"SESSION_ONLY","refresh_token":"RENEW","expires_in":3600,"token_type":"Bearer","scope":"https://www.googleapis.com/auth/contacts.readonly https://www.googleapis.com/auth/drive.metadata.readonly"}"#;

    #[test]
    fn disconnect_is_bound_to_the_login_seen_in_this_window() {
        let a = Binding::default();
        let b = Binding::default();
        assert!(a.check(b"first").is_err());
        a.clone().observe(b"first").unwrap();
        b.observe(b"replacement").unwrap();
        assert!(a.check(b"first").is_ok());
        assert!(a.check(b"replacement").is_err());
        assert!(b.check(b"replacement").is_ok());
        b.clone().observe(b"rotated").unwrap();
        assert!(b.check(b"replacement").is_err());
        assert!(b.check(b"rotated").is_ok());
    }

    #[test]
    fn persistence_requires_explicit_opt_in_and_only_saves_granted_sources() {
        let client = client();
        let online = client.begin(&[Source::Contacts]).unwrap();
        assert!(online.browser().contains("access_type=online"));
        assert!(encode(&online.grant(TOKEN).unwrap()).is_err());
        let a = client
            .authorize(&[Source::Contacts, Source::Gmail], true)
            .unwrap();
        assert!(a.browser().contains("access_type=offline"));
        assert!(a.browser().contains("code_challenge_method=S256"));
        assert!(!a.browser().contains("fixture"));
        let bytes = encode(&a.grant(TOKEN).unwrap()).unwrap();
        assert!(
            !std::str::from_utf8(&bytes)
                .unwrap()
                .contains("SESSION_ONLY")
        );
        let (login, allowed) = decode(&bytes).unwrap();
        assert_eq!(allowed, BTreeSet::from([Source::Contacts]));
        let restored = refresh(&login, &allowed, |form| {
            assert!(form.contains(&("grant_type", "refresh_token")));
            assert!(form.contains(&("refresh_token", "RENEW")));
            assert!(form.contains(&("client_secret", "fixture")));
            Ok(br#"{"access_token":"SECOND","token_type":"Bearer","expires_in":3600}"#.to_vec())
        })
        .unwrap();
        assert_eq!(restored.allowed, allowed);
        assert_eq!(encode(&restored).unwrap(), bytes);
    }

    #[test]
    fn refresh_token_rotation_scope_reduction_and_malformed_data() {
        let client = client();
        let a = client
            .authorize(&[Source::Contacts, Source::Drive], true)
            .unwrap();
        let (login, allowed) = decode(&encode(&a.grant(TOKEN).unwrap()).unwrap()).unwrap();
        let updated=refresh(&login,&allowed,|_| Ok(br#"{"access_token":"new","refresh_token":"rotated","token_type":"Bearer","expires_in":3600,"scope":"https://www.googleapis.com/auth/contacts.readonly https://www.googleapis.com/auth/gmail.metadata"}"#.to_vec())).unwrap();
        assert_eq!(updated.allowed, BTreeSet::from([Source::Contacts]));
        assert_eq!(
            decode(&encode(&updated).unwrap()).unwrap().0.token,
            "rotated"
        );
        assert!(refresh(&login,&allowed,|_|Ok(br#"{"access_token":"new","token_type":"Bearer","expires_in":3600,"scope":"other"}"#.to_vec())).is_err());
        assert!(decode(b"{}").is_err());
        assert!(decode(br#"{"client":{"client_id":"bad"},"refresh_token":"RENEW","scopes":["https://www.googleapis.com/auth/contacts.readonly"]}"#).is_err());
    }
}
