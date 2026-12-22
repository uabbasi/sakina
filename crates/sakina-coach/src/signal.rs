//! A session-specific linked device. The signed macOS helper only receives
//! a fresh temporary profile and communicates over private JSON-RPC pipes.
use crate::{
    Result,
    messenger::{BAD, Batch, DELIVERY, Incoming},
};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};
use uuid::Uuid;
const OFF: &str = "Signal requires the bundled Apple Silicon helper.";
fn paths() -> Option<(PathBuf, PathBuf)> {
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let root = exe.parent()?.parent()?.to_owned();
    let java = root.join("PlugIns/SakinaSignal.jre/Contents/Home/bin/java");
    (java.is_file() && !java.is_symlink()).then_some((root, java))
}
pub fn available() -> bool {
    paths().is_some()
}
pub(crate) struct Signal {
    pub owner: String,
    aci: String,
    process: Child,
    io: Mutex<Pipe>,
    _home: tempfile::TempDir,
}
struct Pipe {
    stdin: ChildStdin,
    receiver: mpsc::Receiver<Value>,
    buffer: Vec<Value>,
}
impl Drop for Signal {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}
impl Pipe {
    fn call(
        &mut self,
        method: &str,
        params: Value,
        timeout: u64,
        active: &impl Fn() -> bool,
    ) -> Result<Value> {
        let id = Uuid::new_v4().to_string();
        let body = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
        writeln!(self.stdin, "{body}").map_err(|_| BAD)?;
        let deadline = Instant::now() + Duration::from_secs(timeout);
        while Instant::now() < deadline && active() {
            match self.receiver.recv_timeout(Duration::from_millis(250)) {
                Ok(v) if v["id"] == id => {
                    return v
                        .get("result")
                        .filter(|_| v.get("error").is_none())
                        .cloned()
                        .ok_or_else(|| BAD.into());
                }
                Ok(v) if v["method"] == "receive" && self.buffer.len() < 100 => self.buffer.push(v),
                Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => break,
            }
        }
        Err(BAD.into())
    }
}
impl Signal {
    pub fn connect(
        qr: impl FnOnce(u32, Vec<u8>) -> Result<()>,
        active: impl Fn() -> bool,
    ) -> Result<Self> {
        let (root, java) = paths().ok_or(OFF)?;
        let home = tempfile::tempdir().map_err(|_| OFF)?;
        let native = root.join("Frameworks/Signal");
        let mut child = Command::new(java)
            .env_clear()
            .env("LANG", "en_US.UTF-8")
            .env("HOME", home.path())
            .env("TMPDIR", home.path())
            .arg(format!("-Djava.library.path={}", native.display()))
            .arg(format!("-Dorg.sqlite.lib.path={}", native.display()))
            .args([
                "-XX:-UsePerfData",
                "-Xmx256m",
                "--enable-native-access=ALL-UNNAMED",
                "-cp",
            ])
            .arg(root.join("Resources/Signal/lib/*"))
            .args(["org.asamk.signal.Main", "--data-dir"])
            .arg(home.path())
            .args([
                "jsonRpc",
                "--ignore-attachments",
                "--ignore-avatars",
                "--ignore-stickers",
                "--ignore-stories",
                "--receive-mode",
                "manual",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| OFF)?;
        let stdin = child.stdin.take().ok_or(OFF)?;
        let mut output = BufReader::new(child.stdout.take().ok_or(OFF)?);
        let (send, receiver) = mpsc::sync_channel(32);
        let mut client = Self {
            owner: String::new(),
            aci: String::new(),
            process: child,
            io: Mutex::new(Pipe {
                stdin,
                receiver,
                buffer: vec![],
            }),
            _home: home,
        };
        std::thread::Builder::new()
            .name("Signal reader".into())
            .spawn(move || {
                loop {
                    let mut line = Vec::new();
                    if output
                        .by_ref()
                        .take(2_097_153)
                        .read_until(b'\n', &mut line)
                        .is_err()
                        || line.last() != Some(&b'\n')
                        || line.len() > 2_097_152
                    {
                        break;
                    }
                    let Ok(value) = serde_json::from_slice(&line) else {
                        break;
                    };
                    if send.send(value).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| BAD)?;
        let io = client.io.get_mut().map_err(|_| BAD)?;
        let start = io.call("startLink", json!({}), 40, &active)?;
        let link = start["deviceLinkUri"]
            .as_str()
            .filter(|s| s.starts_with("sgnl://linkdevice?"))
            .ok_or(BAD)?;
        let (width, pixels) = image(link)?;
        qr(width, pixels)?;
        let end = io.call(
            "finishLink",
            json!({"deviceLinkUri":link,"deviceName":"Sakina"}),
            150,
            &active,
        )?;
        client.owner = end["number"]
            .as_str()
            .or(end["aci"].as_str())
            .filter(|s| !s.is_empty())
            .ok_or(BAD)?
            .into();
        client.aci = end["aci"].as_str().unwrap_or("").to_owned();
        io.call("subscribeReceive", json!({}), 40, &active)?;
        Ok(client)
    }
    pub fn send(&self, body: Value) -> Result<()> {
        let value = self
            .io
            .lock()
            .map_err(|_| BAD)?
            .call("send", body, 40, &|| true)?;
        value["timestamp"].as_i64().ok_or(DELIVERY)?;
        Ok(())
    }
    pub fn read(&self) -> Result<Value> {
        let mut pipe = self.io.lock().map_err(|_| BAD)?;
        let mut rows = std::mem::take(&mut pipe.buffer);
        while rows.len() < 100 {
            match pipe.receiver.try_recv() {
                Ok(v) => rows.push(v),
                Err(mpsc::TryRecvError::Disconnected) if rows.is_empty() => return Err(BAD.into()),
                Err(_) => break,
            }
        }
        Ok(Value::Array(rows))
    }
    pub fn parse(&self, data: &Value) -> Result<Batch> {
        let rows = data
            .as_array()
            .ok_or(BAD)?
            .iter()
            .filter_map(|v| note(v, &self.owner, &self.aci))
            .collect();
        Ok(Batch { rows, next: None })
    }
}
fn image(link: &str) -> Result<(u32, Vec<u8>)> {
    let qr = qrcode::QrCode::new(link).map_err(|_| BAD)?;
    let width = (qr.width() + 8) * 4;
    let mut bytes = vec![255; width * width * 4];
    for row in 0..qr.width() {
        for col in 0..qr.width() {
            if qr[(col, row)] == qrcode::Color::Dark {
                for y in (row + 4) * 4..(row + 5) * 4 {
                    for x in (col + 4) * 4..(col + 5) * 4 {
                        let pos = (y * width + x) * 4;
                        bytes[pos..pos + 3].fill(0)
                    }
                }
            }
        }
    }
    Ok((width as u32, bytes))
}
fn note(v: &Value, owner: &str, aci: &str) -> Option<Incoming> {
    if v["method"] != "receive" {
        return None;
    }
    let params = &v["params"];
    let data = params.get("result").unwrap_or(params);
    let envelope = &data["envelope"];
    let sent = &envelope["syncMessage"]["sentMessage"];
    let own = |v: &Value, keys: &[&str]| {
        keys.iter().filter_map(|k| v[*k].as_str()).any(|s| {
            !s.is_empty() && (s.eq_ignore_ascii_case(owner) || s.eq_ignore_ascii_case(aci))
        })
    };
    if !own(data, &["account"])
        || !own(envelope, &["sourceUuid", "sourceNumber", "source"])
        || !own(
            sent,
            &["destinationUuid", "destinationNumber", "destination"],
        )
        || ["groupInfo", "groupV2", "storyContext"]
            .iter()
            .any(|k| sent.get(*k).is_some())
    {
        return None;
    }
    let raw = sent["message"].as_str().filter(|s| s.len() <= 16384)?;
    let text = raw
        .strip_prefix("/ask ")
        .or_else(|| raw.strip_prefix("/coach "))?
        .trim();
    if text.is_empty() {
        return None;
    }
    Some(Incoming {
        id: sent["timestamp"].as_i64()?.to_string(),
        sender: owner.into(),
        recipient: "Signal Note to Self".into(),
        text: text.into(),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_owner_note_commands_are_inbound() {
        let mut event = json!({"method":"receive","params":{"account":"owner","envelope":{"sourceUuid":"abc","syncMessage":{"sentMessage":{"destinationNumber":"owner","message":"/ask plan","timestamp":11}}}}});
        assert_eq!(note(&event, "owner", "abc").unwrap().text, "plan");
        assert!(note(&event, "other", "abc").is_none());
        let path = "/params/envelope/syncMessage/sentMessage";
        event.pointer_mut(path).unwrap()["message"] = json!("personal");
        assert!(note(&event, "owner", "abc").is_none());
        event.pointer_mut(path).unwrap()["message"] = json!("/coach plan");
        event.pointer_mut(path).unwrap()["groupInfo"] = json!({});
        assert!(note(&event, "owner", "abc").is_none());
    }
    #[test]
    fn qr_pixels_include_white_quiet_zone() {
        let (w, rgba) = image("sgnl://linkdevice?uuid=fake").unwrap();
        assert_eq!(rgba.len(), (w * w * 4) as usize);
        assert!(rgba[..(w * 16 * 4) as usize].iter().all(|b| *b == 255));
        assert!(rgba.contains(&0));
    }
}
