//! Session-scoped Daybook private receiver. Only a checked listing can
//! authorize a request, and the receiver binds each PUT to its reviewed login.
#![forbid(unsafe_code)]

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    io::Read,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use uuid::Uuid;

pub mod encrypted;
mod schedule;
pub use schedule::Schedule;

#[cfg(test)]
mod tests;

const LIMIT: usize = 10 * 1024 * 1024;
const OVERSIZED: &str = "The receiver supports backups up to 10 MiB.";
const CHANGED: &str = "Your Tailscale account changed. Check the server again.";
const UPDATE: &str =
    "Update the Daybook receiver before sending a backup. Existing copies remain available.";
const OFFLINE: &str =
    "Could not reach your backup server. Check the address and Tailscale connection.";
const INVALID: &str = "The server returned an invalid Daybook listing.";
const STALE: &str = "This copy has changed or is unavailable. Refresh and choose a backup again.";
const RECEIPT: &str =
    "The server receipt did not match this backup. Check your server before retrying.";
type Result<T> = std::result::Result<T, String>;

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    pub name: String,
    pub platform: Option<String>,
    pub sessions: usize,
    pub weights: usize,
    #[serde(default)]
    pub mood_entries: usize,
    #[serde(default)]
    pub activities: usize,
    #[serde(default)]
    pub groups: usize,
    pub bytes: Option<u64>,
    pub saved_at: Option<i64>,
}

#[derive(Deserialize)]
pub struct Install {
    pub id: Uuid,
    pub backups: Vec<Backup>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Catalog {
    login: String,
    installs: Vec<Install>,
    #[serde(default)]
    account_bound_uploads: bool,
}

#[derive(Deserialize)]
struct Receipt {
    bytes: usize,
    sha256: String,
    login: String,
    install: String,
}

pub struct Listing {
    receiver: Receiver,
    catalog: Catalog,
}

#[derive(Clone)]
pub struct Receiver {
    origin: String,
    agent: ureq::Agent,
}

impl Receiver {
    pub fn new(address: &str) -> Result<Self> {
        let origin = sakina_phone::address(address.trim())
            .ok_or("Enter the private HTTPS ts.net address for your Daybook server.")?;
        Ok(Self {
            origin,
            agent: agent(true),
        })
    }

    #[cfg(test)]
    fn local(port: u16) -> Self {
        Self {
            origin: format!("http://127.0.0.1:{port}"),
            agent: agent(false),
        }
    }

    pub fn check(&self) -> Result<Listing> {
        let bytes = self.get("/v1/backups")?;
        let catalog: Catalog = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
        let mut ids = HashSet::new();
        if !valid_login(&catalog.login)
            || catalog.installs.iter().any(|install| {
                let mut names = HashSet::new();
                !ids.insert(install.id)
                    || install
                        .backups
                        .iter()
                        .any(|copy| !valid_name(&copy.name) || !names.insert(&copy.name))
            })
        {
            return Err(INVALID.into());
        }
        Ok(Listing {
            receiver: self.clone(),
            catalog,
        })
    }

    fn get(&self, path: &str) -> Result<Vec<u8>> {
        let response = self
            .agent
            .get(format!("{}{path}", self.origin))
            .call()
            .map_err(|_| OFFLINE)?;
        read(response)
    }
}

fn agent(https_only: bool) -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(https_only)
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into()
}

fn valid_name(name: &str) -> bool {
    matches!(name.len(), 10 | 17)
        && name.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 | 10 => b == b'-',
            _ => b.is_ascii_digit(),
        })
}

fn valid_login(login: &str) -> bool {
    let Some((user, host)) = login.split_once('@') else {
        return false;
    };
    login.len() <= 254
        && !user.is_empty()
        && !user.starts_with('.')
        && !host.is_empty()
        && user
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._%+-".contains(&b))
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
}

fn read(response: ureq::http::Response<ureq::Body>) -> Result<Vec<u8>> {
    match response.status().as_u16() {
        200 => (),
        401 | 403 => {
            return Err(
                "Connect to Tailscale and enroll this account on your backup server.".into(),
            );
        }
        404 => return Err("The receiver or backup could not be found.".into()),
        409 => {
            return Err(
                "This installation is already linked to a different backup account.".into(),
            );
        }
        412 => return Err(CHANGED.into()),
        413 => return Err(OVERSIZED.into()),
        422 => return Err("Add a journal entry before making your first backup.".into()),
        code => return Err(format!("The backup server returned HTTP {code}.")),
    }
    let len = response
        .headers()
        .get("Content-Length")
        .and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
    if len.is_some_and(|n| n > LIMIT as u64) {
        return Err(OVERSIZED.into());
    }
    let mut data = Vec::new();
    response
        .into_body()
        .into_reader()
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut data)
        .map_err(|_| "The backup response was interrupted. Check the server before retrying.")?;
    if data.len() > LIMIT {
        return Err(OVERSIZED.into());
    }
    if len.is_some_and(|n| n != data.len() as u64) {
        return Err("Incomplete backup response.".into());
    }
    Ok(data)
}

impl Listing {
    pub fn origin(&self) -> &str {
        &self.receiver.origin
    }
    pub fn login(&self) -> &str {
        &self.catalog.login
    }
    pub fn installs(&self) -> &[Install] {
        &self.catalog.installs
    }
    pub fn can_upload(&self) -> bool {
        self.catalog.account_bound_uploads
    }

    pub fn refresh(&self) -> Result<Self> {
        let fresh = self.receiver.check()?;
        if self.login() != fresh.login() {
            return Err(CHANGED.into());
        }
        Ok(fresh)
    }

    fn copy(&self, id: Uuid, name: &str) -> Option<&Backup> {
        self.installs()
            .iter()
            .find(|i| i.id == id)?
            .backups
            .iter()
            .find(|c| c.name == name)
    }

    pub fn download(&self, id: Uuid, name: &str) -> Result<Vec<u8>> {
        let selected = self.copy(id, name).ok_or(STALE)?;
        if selected.bytes.is_some_and(|n| n > LIMIT as u64) {
            return Err(OVERSIZED.into());
        }
        // Legacy GET has no account-binding header. Compare the selected
        // installation and copy across both sides of the read.
        if self.refresh()?.copy(id, name) != Some(selected) {
            return Err(STALE.into());
        }
        let bytes = self.receiver.get(&format!("/v1/backup/{id}/{name}"))?;
        if selected.bytes.is_some_and(|n| n != bytes.len() as u64)
            || self.refresh()?.copy(id, name) != Some(selected)
        {
            return Err(STALE.into());
        }
        Ok(bytes)
    }

    pub fn upload(&self, id: Uuid, bytes: &[u8], active: &AtomicBool) -> Result<()> {
        self.upload_checked(id, bytes, active, || Ok(()))
    }

    /// Check the host's source and installation after the network preflight,
    /// immediately before releasing any journal bytes.
    pub fn upload_checked(
        &self,
        id: Uuid,
        bytes: &[u8],
        active: &AtomicBool,
        verify: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let check_session = || {
            active
                .load(Ordering::Acquire)
                .then_some(())
                .ok_or("The backup session closed.")
        };
        check_session()?;
        if bytes.len() > LIMIT {
            return Err(OVERSIZED.into());
        }
        if !self.can_upload() || !self.refresh()?.can_upload() {
            return Err(UPDATE.into());
        }
        let install = id.to_string();
        let request = self
            .receiver
            .agent
            .put(format!("{}/v1/account-backup", self.origin()))
            .header("Content-Type", "application/json")
            .header("X-Daybook-Install", &install)
            .header("X-Daybook-Expected-Login", self.login());
        verify()?;
        check_session()?;
        let response = request
            .send(bytes)
            .map_err(|_| "Could not confirm the upload. Check your server before retrying.")?;
        let receipt: Receipt = serde_json::from_slice(&read(response)?).map_err(|_| RECEIPT)?;
        if receipt.install != install
            || receipt.login != self.login()
            || receipt.bytes != bytes.len()
            || receipt.sha256 != format!("{:x}", Sha256::digest(bytes))
        {
            return Err(RECEIPT.into());
        }
        Ok(())
    }
}
