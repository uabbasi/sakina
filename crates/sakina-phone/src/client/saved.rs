//! Only the private link's origin and cookie are stored. Never put a pairing
//! code, answer, task snapshot or bearer token in a settings file.
use super::*;

pub(super) trait Storage {
    fn read(&self) -> Result<Option<Vec<u8>>>;
    fn write(&mut self, bytes: &[u8]) -> Result<()>;
    fn remove(&mut self) -> Result<()>;
}

pub(super) fn read(store: &impl Storage) -> Result<Option<Connection>> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Saved {
        origin: String,
        cookie: String,
    }
    let Some(bytes) = store.read()? else {
        return Ok(None);
    };
    let Saved { origin, cookie } = serde_json::from_slice(&bytes).map_err(|_| Failure::Keychain)?;
    if crate::address(&origin).as_ref() != Some(&origin) {
        return Err(Failure::Keychain);
    }
    validate_cookie(&cookie).map_err(|_| Failure::Keychain)?;
    Ok(Some(Connection { origin, cookie }))
}
pub(super) fn store(store: &mut impl Storage, pair: &Connection) -> Result<()> {
    if read(store)?.is_some() {
        return Err(Failure::AlreadyPaired);
    }
    store.write(
        json!({"origin":pair.origin,"cookie":pair.cookie})
            .to_string()
            .as_bytes(),
    )
}
pub(super) fn forget(store: &mut impl Storage, pair: &Connection) -> Result<()> {
    if let Some(saved) = read(store)? {
        if saved.cookie != pair.cookie || saved.origin != pair.origin {
            return Err(Failure::AlreadyPaired);
        }
        store.remove()?
    }
    Ok(())
}

#[cfg(target_os = "ios")]
mod ios {
    use super::*;
    use core_foundation::{bundle::CFBundle, string::CFString};
    use security_framework::{
        access_control::{ProtectionMode, SecAccessControl},
        passwords::{
            PasswordOptions, delete_generic_password, generic_password,
            set_generic_password_options,
        },
    };
    use security_framework_sys::base::errSecItemNotFound;
    use std::sync::{Mutex, MutexGuard};

    // Never reuse the legacy app's service, account, or a shared access group.
    const BUNDLE: &str = "org.sakina.workspace.iphone.rune";
    const SERVICE: &str = "org.sakina.workspace.iphone.rune.private-link";
    const ACCOUNT: &str = "paired-computer-v1";
    static LOCK: Mutex<()> = Mutex::new(());
    struct Keychain {
        _guard: MutexGuard<'static, ()>,
    }
    impl Keychain {
        fn preview() -> Result<Self> {
            if CFBundle::bundle_with_identifier(CFString::new(BUNDLE))
                != Some(CFBundle::main_bundle())
            {
                return Err(Failure::Keychain);
            }
            Ok(Self {
                _guard: LOCK.lock().map_err(|_| Failure::Keychain)?,
            })
        }
    }
    impl Storage for Keychain {
        fn read(&self) -> Result<Option<Vec<u8>>> {
            match generic_password(PasswordOptions::new_generic_password(SERVICE, ACCOUNT)) {
                Ok(data) => Ok(Some(data)),
                Err(e) if e.code() == errSecItemNotFound => Ok(None),
                Err(_) => Err(Failure::Keychain),
            }
        }
        fn write(&mut self, bytes: &[u8]) -> Result<()> {
            let mut options = PasswordOptions::new_generic_password(SERVICE, ACCOUNT);
            let protection = ProtectionMode::AccessibleWhenUnlockedThisDeviceOnly;
            let control = SecAccessControl::create_with_protection(Some(protection), 0)
                .map_err(|_| Failure::Keychain)?;
            options.set_access_control(control);
            set_generic_password_options(bytes, options).map_err(|_| Failure::Keychain)
        }
        fn remove(&mut self) -> Result<()> {
            match delete_generic_password(SERVICE, ACCOUNT) {
                Ok(()) => Ok(()),
                Err(e) if e.code() == errSecItemNotFound => Ok(()),
                Err(_) => Err(Failure::Keychain),
            }
        }
    }
    impl Connection {
        pub fn saved() -> Result<Option<Self>> {
            read(&Keychain::preview()?)
        }
        pub(in crate::client) fn remember(&self) -> Result<()> {
            store(&mut Keychain::preview()?, self)
        }
        pub fn forget(&self) -> Result<()> {
            forget(&mut Keychain::preview()?, self)
        }
    }
}
