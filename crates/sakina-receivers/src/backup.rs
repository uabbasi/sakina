use super::*;
use chrono::Local;
use regex::Regex;
use serde_json::{Value as V, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{LazyLock, Mutex},
    time::UNIX_EPOCH,
};
const MAX: usize = 10 * 1024 * 1024;
static LOGIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_%+-][A-Za-z0-9._%+-]*@[A-Za-z0-9.-]+$").unwrap());
static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}(-[0-9]{6})?$").unwrap());
fn install(id: &str) -> bool {
    uuid::Uuid::parse_str(id).is_ok_and(|u| u.to_string() == id)
}
fn json(code: u16, v: V) -> Response {
    Response {
        data: v.to_string().into_bytes(),
        ..empty(code)
    }
}
fn error(code: u16, msg: &str) -> Response {
    json(code, json!({"error":msg}))
}
fn storage(_: io::Error) -> Response {
    error(507, "server_storage")
}
fn missing() -> Response {
    error(404, "not_found")
}
fn dir(p: &Path) -> bool {
    p.symlink_metadata().is_ok_and(|m| m.is_dir())
}
fn load(p: &Path) -> Option<V> {
    serde_json::from_slice(&read(p, MAX).ok()?).ok()
}
#[derive(Eq, PartialEq, Hash)]
enum Row<'a> {
    Fast(i64),
    Weight(i64, u64),
    Mood(&'static str, &'a str),
}
fn rows(v: &V) -> Option<HashSet<Row<'_>>> {
    let mut set = HashSet::new();
    for s in v["sessions"].as_array()? {
        set.insert(Row::Fast(s["startEpochMillis"].as_i64()?));
    }
    for w in v["weights"].as_array()? {
        set.insert(Row::Weight(
            w["recordedEpochMillis"].as_i64()?,
            w["weightKg"].as_f64()?.to_bits(),
        ));
    }
    if let Some(m) = v.get("mood") {
        for k in [
            "entries",
            "moods",
            "groups",
            "activities",
            "scales",
            "goals",
        ] {
            if k != "entries" && m.get(k).is_none() {
                continue;
            }
            for row in m[k].as_array()? {
                set.insert(Row::Mood(k, row["uid"].as_str()?));
            }
        }
    }
    Some(set)
}
fn order(n: &str) -> (&str, bool, &str) {
    (&n[..10], n.len() == 10, n)
}
fn listing(user: &Path, login: &str) -> io::Result<V> {
    let mut installs = vec![];
    for item in fs::read_dir(user)? {
        let d = item?;
        let id = d.file_name().to_string_lossy().into_owned();
        if !install(&id) || !d.file_type()?.is_dir() {
            continue;
        }
        let mut names = vec![];
        for entry in fs::read_dir(d.path())? {
            let f = entry?;
            if f.file_type()?.is_file()
                && let Some(n) = f.file_name().to_str().and_then(|n| n.strip_suffix(".json"))
                && NAME.is_match(n)
            {
                names.push(n.to_owned());
            }
        }
        names.sort_by(|a, b| order(b).cmp(&order(a)));
        let Some(oldest) = names.last() else { continue };
        let mut backups = vec![];
        for name in names.iter().take(60) {
            let p = d.path().join(format!("{name}.json"));
            let m = p.symlink_metadata()?;
            let v = load(&p).unwrap_or_default();
            let len = |v: &V| v.as_array().map_or(0, Vec::len);
            backups.push(json!({"name":name,"savedAt":m.modified()?.duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64,"bytes":m.len(),"sessions":len(&v["sessions"]),"weights":len(&v["weights"]),"moodEntries":len(&v["mood"]["entries"]),"activities":len(&v["mood"]["activities"]),"groups":len(&v["mood"]["groups"]),"platform":v["platform"],"device":v["device"],"appVersion":v["appVersion"]}));
        }
        installs.push(json!({"id":id,"first":&oldest[..10],"backups":backups}));
    }
    installs.sort_by(|a, b| {
        order(b["backups"][0]["name"].as_str().unwrap())
            .cmp(&order(a["backups"][0]["name"].as_str().unwrap()))
    });
    Ok(json!({"login":login,"installs":installs,"accountBoundUploads":true}))
}
pub struct Store {
    root: PathBuf,
    dev_login: Option<String>,
    lock: Mutex<()>,
}
impl Store {
    pub fn new(root: PathBuf, dev_login: Option<String>) -> io::Result<Self> {
        directory(&root)?;
        if let Some(login) = &dev_login {
            if !LOGIN.is_match(login) {
                return Err(io::Error::other("Invalid dev login"));
            }
            directory(&root.join(login))?;
        }
        Ok(Self {
            root: root.canonicalize()?,
            dev_login,
            lock: Mutex::new(()),
        })
    }
    pub fn serve(&self, stream: TcpStream) -> io::Result<()> {
        connection(stream, 30, |q, r| self.request(q, r))
    }
    fn request(&self, q: &Request, r: &mut dyn Read) -> Reply {
        let (path, query) = q.target.split_once('?').unwrap_or((q.target, ""));
        let sandbox = query.split('&').any(|p| p == "sandbox=1");
        if q.method == "GET" && path == "/v1/health" {
            return Ok(json(200, json!({"ok":true})));
        }
        let mut upload = || {
            q.body(r, MAX, 411).map_err(|e| match e.code {
                411 => error(411, "length_required"),
                413 => json(413, json!({"error":"too_large","max":MAX})),
                _ => e,
            })
        };
        // Legacy clients need their entire payload consumed even for an enrollment refusal.
        let legacy = if q.method == "PUT" && path == "/v1/backup" {
            Some(upload()?)
        } else {
            None
        };
        let login = q
            .header("Tailscale-User-Login")?
            .or(self.dev_login.as_deref())
            .ok_or_else(|| error(401, "no_identity"))?;
        if !LOGIN.is_match(login) {
            return Err(error(400, "bad_login"));
        }
        let user = self.root.join(login);
        if !dir(&user) {
            return Err(json(403, json!({"error":"not_enrolled","login":login})));
        }
        match (q.method, path) {
            ("GET", "/v1/backups") => Ok(json(200, listing(&user, login).map_err(storage)?)),
            ("GET", _) => {
                let (id, name) = path
                    .strip_prefix("/v1/backup/")
                    .and_then(|s| s.split_once('/'))
                    .ok_or_else(missing)?;
                let d = user.join(id);
                if !install(id) || !NAME.is_match(name) || !dir(&d) {
                    return Err(missing());
                }
                Ok(Response {
                    code: 200,
                    data: read(&d.join(format!("{name}.json")), MAX).map_err(|_| missing())?,
                    name: Some(name.to_owned()),
                })
            }
            ("PUT", "/v1/backup" | "/v1/account-backup") => {
                let body = if let Some(b) = legacy {
                    b
                } else {
                    if q.header("X-Daybook-Expected-Login").ok().flatten() != Some(login) {
                        return Err(error(412, "account_changed"));
                    }
                    upload()?
                };
                let id = q
                    .header("X-Daybook-Install")?
                    .filter(|id| install(id))
                    .ok_or_else(|| error(400, "bad_install"))?;
                self.store(login, id, sandbox, &body)
            }
            ("POST", _) => {
                let id = path
                    .strip_prefix("/v1/archive/")
                    .filter(|id| !id.contains('/'))
                    .ok_or_else(missing)?;
                if !install(id) {
                    return Err(error(400, "bad_install"));
                }
                if sandbox {
                    return Err(error(403, "sandbox"));
                }
                self.archive(login, id)
            }
            _ => Err(missing()),
        }
    }
    fn store(&self, login: &str, id: &str, sandbox: bool, body: &[u8]) -> Reply {
        let v: V = serde_json::from_slice(body).map_err(|_| error(400, "bad_json"))?;
        if v["schemaVersion"].as_u64().unwrap_or_default() == 0 {
            return Err(error(400, "bad_schema"));
        }
        let new = rows(&v).ok_or_else(|| error(400, "bad_body"))?;
        if !new
            .iter()
            .any(|r| matches!(r, Row::Fast(_) | Row::Weight(..) | Row::Mood("entries", _)))
        {
            return Err(error(422, "empty"));
        }
        let _guard = self.lock.lock().map_err(|_| empty(503))?;
        let mut d = self.root.join(login);
        if sandbox {
            d.push("sandbox");
            directory(&d).map_err(storage)?;
        } else {
            for entry in fs::read_dir(&self.root).map_err(storage)? {
                let other = entry.map_err(storage)?;
                if other.path() != d
                    && other.file_type().map_err(storage)?.is_dir()
                    && other.path().join(id).try_exists().map_err(storage)?
                {
                    return Err(json(
                        409,
                        json!({"error":"wrong_login","boundTo":other.file_name().to_string_lossy(),"login":login}),
                    ));
                }
            }
        }
        d.push(id);
        directory(&d).map_err(storage)?;
        let now = Local::now();
        let name = now.date_naive().to_string();
        let dest = d.join(format!("{name}.json"));
        let mut tmp = tempfile::NamedTempFile::new_in(&d).map_err(storage)?;
        tmp.write_all(body).map_err(storage)?;
        tmp.as_file().sync_all().map_err(storage)?;
        if dest.try_exists().map_err(storage)? {
            let old = load(&dest).ok_or_else(|| error(507, "server_storage"))?;
            if !rows(&old)
                .ok_or_else(|| error(507, "server_storage"))?
                .is_subset(&new)
            {
                // Preserve the old file without overwriting another snapshot or creating a gap.
                let keep = d.join(format!("{name}-{}.json", now.format("%H%M%S")));
                fs::hard_link(&dest, keep).map_err(|e| {
                    if e.kind() == io::ErrorKind::AlreadyExists {
                        error(503, "busy")
                    } else {
                        storage(e)
                    }
                })?;
            }
        }
        tmp.persist(dest).map_err(|e| storage(e.error))?;
        #[cfg(unix)]
        fs::File::open(&d)
            .and_then(|f| f.sync_all())
            .map_err(storage)?;
        Ok(json(
            200,
            json!({"name":name,"bytes":body.len(),"sha256":format!("{:x}",Sha256::digest(body)),"login":login,"install":id}),
        ))
    }
    fn archive(&self, login: &str, id: &str) -> Reply {
        let _guard = self.lock.lock().map_err(|_| empty(503))?;
        let src = self.root.join(login).join(id);
        let archive = self
            .root
            .parent()
            .ok_or_else(|| empty(507))?
            .join("daybook-imported");
        if archive == self.root {
            return Err(empty(507));
        }
        let dest = archive.join(login).join(id);
        let moved = |m| Ok(json(200, json!({"install":id,"moved":m})));
        if !dir(&src) {
            return if dir(&dest) {
                moved(false)
            } else {
                Err(missing())
            };
        }
        let mut found = false;
        for entry in fs::read_dir(&src).map_err(storage)? {
            let p = entry.map_err(storage)?.path();
            if p.extension().is_some_and(|e| e == "json") {
                if !load(&p).is_some_and(|v| {
                    v.is_object() && (v["platform"].is_null() || v["platform"] == "")
                }) {
                    return Err(error(409, "phone_install"));
                }
                found = true;
            }
        }
        if !found {
            return Err(error(409, "phone_install"));
        }
        directory(&archive).map_err(storage)?;
        directory(&archive.join(login)).map_err(storage)?;
        if dest.try_exists().map_err(storage)? {
            return Err(error(409, "exists"));
        }
        fs::rename(src, dest).map_err(storage)?;
        moved(true)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "abcdefff-0000-4000-8888-123456789012";
    const V4: &[u8] = include_bytes!("../../../Daybook/server/testdata/backup-v4.json");
    #[test]
    fn identity_bound_upload_and_preservation() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path().join("data"), None).unwrap();
        let call = |route: &str, headers: &str, data: &[u8]| {
            let mut raw=format!("{route} HTTP/1.1\r\nX-Daybook-Install: {ID}\r\nContent-Length: {}\r\n{headers}\r\n",data.len()).into_bytes();
            raw.extend(data);
            test_request(&raw, |q, r| store.request(q, r))
        };
        let me = "Tailscale-User-Login: a@b\r\n";
        let other = "Tailscale-User-Login: b@c\r\n";
        for (h, status) in [
            ("", 401),
            ("Tailscale-User-Login: ../a@b\r\n", 400),
            (me, 403),
        ] {
            assert_eq!(call("GET /v1/backups", h, &[]).code, status);
        }
        let user = store.root.join("a@b");
        directory(&user).unwrap();
        directory(&store.root.join("b@c")).unwrap();
        let put = "PUT /v1/account-backup";
        assert_eq!(call(put, me, V4).code, 412);
        assert_eq!(
            call(put, &format!("{me}X-Daybook-Expected-Login: a@b\r\n"), V4).code,
            200
        );
        assert_eq!(call("PUT /v1/backup", other, V4).code, 409);
        assert_eq!(call("PUT /v1/backup?sandbox=1", other, V4).code, 200);
        assert_eq!(
            listing(&store.root.join("b@c"), "b@c").unwrap()["installs"],
            json!([])
        );
        let v: V = serde_json::from_slice(V4).unwrap();
        for bad in [
            json!({}),
            json!({"schemaVersion":1,"sessions":[],"weights":[]}),
            json!({"schemaVersion":1,"sessions":[],"weights":[],"mood":{"entries":[{}]}}),
        ] {
            assert!(call("PUT /v1/backup", me, bad.to_string().as_bytes()).code >= 400);
        }
        let mut changed = v.clone();
        changed["mood"]["entries"] = json!([]);
        changed["sessions"] = json!([{"startEpochMillis":1}]);
        assert_eq!(
            call("PUT /v1/backup", me, changed.to_string().as_bytes()).code,
            200
        );
        let list = listing(&user, "a@b").unwrap();
        let files = list["installs"][0]["backups"].as_array().unwrap();
        assert_eq!(files.len(), 2);
        let name = files[1]["name"].as_str().unwrap();
        assert_eq!(
            call(&format!("GET /v1/backup/{ID}/{name}"), me, &[]).data,
            V4
        );
        let archive = format!("POST /v1/archive/{ID}");
        assert_eq!(call(&archive, me, &[]).code, 409);
        let imported = store.root.join("b@c").join(ID);
        directory(&imported).unwrap();
        fs::write(imported.join("import.json"), "{}").unwrap();
        assert_eq!(call(&format!("{archive}?sandbox=1"), other, &[]).code, 403);
        for expected in [true, false] {
            let res = call(&archive, other, &[]);
            assert_eq!(
                serde_json::from_slice::<V>(&res.data).unwrap()["moved"],
                expected
            );
        }
    }
}
