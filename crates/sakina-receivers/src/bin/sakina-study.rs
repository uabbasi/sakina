//! Collect approved study reports on loopback or analyze files without exposing IDs.
use anyhow::{Context, Result, ensure};
use clap::Parser;
use sakina_receivers::{connection, empty, listen, read};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{Error, MapAccess, Visitor},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};
const LIMIT: usize = 8192;
const ACTIONS: [&str; 17] = [
    "welcome",
    "look_preview",
    "sample_opened",
    "quick_start",
    "connect",
    "source_review",
    "source_ready",
    "graph_review",
    "graph_preview",
    "graph_saved",
    "graph_opened",
    "ready",
    "setup_complete",
    "first_use",
    "follow_up",
    "retry",
    "skip",
];
const USEFUL: [&str; 3] = ["first_use", "follow_up", "graph_saved"];
const BOUNDS: [&str; 10] = [
    "5s",
    "15s",
    "30s",
    "60s",
    "120s",
    "300s",
    "600s",
    "900s",
    "under_24h",
    "24h_or_later",
];
#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Step {
    count: u8,
    first: String,
    dwell: Value,
}
type Steps = BTreeMap<String, Step>;
fn unique<'de, D: Deserializer<'de>>(de: D) -> Result<Steps, D::Error> {
    struct Unique;
    impl<'de> Visitor<'de> for Unique {
        type Value = Steps;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("unique actions")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Steps, A::Error> {
            let mut steps = Steps::new();
            while let Some((key, value)) = map.next_entry()? {
                if steps.insert(key, value).is_some() {
                    return Err(A::Error::custom("Repeated step"));
                }
            }
            Ok(steps)
        }
    }
    de.deserialize_map(Unique)
}
#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Report {
    version: u8,
    pilot_id: String,
    revision: u32,
    through_days: u8,
    through_seconds: u16,
    returned_day_1: bool,
    returned_day_7: bool,
    last: String,
    #[serde(deserialize_with = "unique")]
    steps: Steps,
}
impl Report {
    fn cohort(&self) -> bool {
        USEFUL.iter().any(|k| {
            self.steps
                .get(*k)
                .is_some_and(|s| s.first != "24h_or_later")
        })
    }
    fn parse(raw: &[u8]) -> Result<Self> {
        ensure!(raw.len() <= LIMIT, "Oversized report");
        // Serde also accepts positional arrays for structs. Only named fields are allowed here.
        let shape: Value = serde_json::from_slice(raw)?;
        ensure!(
            shape["steps"]
                .as_object()
                .is_some_and(|m| m.values().all(Value::is_object)),
            "Expected step objects"
        );
        let r: Self = serde_json::from_slice(raw)?;
        let id = uuid::Uuid::parse_str(&r.pilot_id)?;
        ensure!(
            id.get_version_num() == 4
                && id.get_variant() == uuid::Variant::RFC4122
                && id.to_string() == r.pilot_id
                && r.version == 1,
            "Invalid study ID or version"
        );
        let days = r.through_days;
        ensure!(
            days <= 8
                && (days == 0 || r.through_seconds == 900)
                && r.steps.get("welcome").is_some_and(|s| s.first == "5s")
                && r.steps.contains_key(&r.last),
            "Invalid window"
        );
        let bound = match r.through_seconds {
            0 => 2,
            30 => 5,
            300 => 7,
            900 if days == 0 => 8,
            900 => 9,
            _ => anyhow::bail!("Unknown milestone"),
        };
        let valid = |s: &str| BOUNDS[..=bound].contains(&s);
        let mut count = 0;
        let mut useful = 0;
        for (k, v) in &r.steps {
            ensure!(
                ACTIONS.contains(&k.as_str())
                    && v.count > 0
                    && valid(&v.first)
                    && (v.dwell.is_null() || v.dwell.as_str().is_some_and(valid)),
                "Invalid action"
            );
            count += u32::from(v.count);
            if USEFUL.contains(&k.as_str()) {
                useful += u32::from(v.count);
            }
        }
        let returns = u32::from(r.returned_day_1) + u32::from(r.returned_day_7);
        ensure!(
            count <= r.revision
                && (!r.returned_day_1 || days >= 1)
                && (!r.returned_day_7 || days >= 7)
                && (returns == 0 || r.cohort() && useful > returns),
            "Inconsistent report"
        );
        Ok(r)
    }
}
fn collect(paths: &[PathBuf]) -> Result<Vec<Report>> {
    let mut unique = BTreeMap::new();
    for path in paths {
        let ty = path.symlink_metadata()?.file_type();
        ensure!(!ty.is_symlink(), "Unexpected link");
        let mut files = vec![];
        if ty.is_dir() {
            for entry in fs::read_dir(path)? {
                let p = entry?.path();
                if p.extension().is_some_and(|s| s == "json") {
                    files.push(p);
                }
            }
        } else {
            files.push(path.clone());
        }
        for p in files {
            let r = Report::parse(&read(&p, LIMIT)?)?;
            let key = (r.pilot_id.clone(), r.revision);
            ensure!(
                unique.get(&key).is_none_or(|old| old == &r),
                "Conflicting revision"
            );
            unique.insert(key, r);
        }
    }
    let mut latest = BTreeMap::new();
    for ((id, _), r) in unique {
        latest.insert(id, r);
    }
    Ok(latest.into_values().collect())
}
fn outcomes(windows: impl Iterator<Item = (bool, bool)>, label: &str) -> Value {
    let (mut eligible, mut hits, mut observed, mut pending, mut unknown) = (0, 0, 0, 0, 0);
    for (mature, hit) in windows {
        observed += i32::from(hit);
        if mature {
            eligible += 1;
            hits += i32::from(hit);
        } else {
            pending += 1;
            unknown += i32::from(!hit);
        }
    }
    json!({"eligible":eligible,(label):hits,"pending":pending,"observed_hits":observed,"known_misses":eligible-hits,"unknown":unknown})
}
fn count<'a>(keys: impl Iterator<Item = &'a str>) -> BTreeMap<&'a str, usize> {
    let mut map = BTreeMap::new();
    for k in keys {
        *map.entry(k).or_default() += 1;
    }
    map
}
fn analyze(reports: &[Report]) -> Value {
    let skipped = reports
        .iter()
        .filter(|r| r.steps.contains_key("skip"))
        .count();
    let incomplete = reports
        .iter()
        .filter(|r| !r.steps.contains_key("skip") && !r.steps.contains_key("setup_complete"))
        .collect::<Vec<_>>();
    let mut out = json!({"reports":reports.len(),"setup":{"skipped":skipped,"completed":reports.len()-skipped-incomplete.len(),"incomplete":incomplete.len()},"last_before_completion":count(incomplete.iter().map(|r|r.last.as_str())),"actions":{},"milestones":{}});
    for event in ACTIONS {
        let steps = reports
            .iter()
            .filter_map(|r| r.steps.get(event))
            .collect::<Vec<_>>();
        out["actions"][event] = json!({"participants":steps.len(),"count":steps.iter().map(|s|usize::from(s.count)).sum::<usize>(),"first":count(steps.iter().map(|s|s.first.as_str())),"dwell":count(steps.iter().map(|s|s.dwell.as_str().unwrap_or("unknown")))});
    }
    for (secs, max) in [(30, 2), (300, 5), (900, 7)] {
        let mut actions = BTreeMap::from(ACTIONS.map(|a| (a, 0)));
        let mut observed = actions.clone();
        let mut result = outcomes(
            reports.iter().map(|r| {
                let mature = r.through_seconds >= secs;
                let has = |key: &str| {
                    r.steps
                        .get(key)
                        .is_some_and(|s| BOUNDS[..=max].contains(&s.first.as_str()))
                };
                for event in ACTIONS.into_iter().filter(|k| has(k)) {
                    *observed.get_mut(event).unwrap() += 1;
                    if mature {
                        *actions.get_mut(event).unwrap() += 1;
                    }
                }
                (
                    mature,
                    match secs {
                        30 => has("look_preview") || has("sample_opened") || has("connect"),
                        300 => has("setup_complete") && (has("graph_saved") || has("first_use")),
                        _ => has("follow_up") || has("graph_saved") && has("graph_opened"),
                    },
                )
            }),
            "reached",
        );
        result["actions"] = json!(actions);
        result["observed_actions"] = json!(observed);
        out["milestones"][format!("{secs}s")] = result;
    }
    for day in [1, 7] {
        out[format!("day_{day}")] = outcomes(
            reports.iter().filter(|r| r.cohort()).map(|r| {
                (
                    r.through_days > day,
                    if day == 1 {
                        r.returned_day_1
                    } else {
                        r.returned_day_7
                    },
                )
            }),
            "returned",
        );
    }
    out
}
fn save(dir: &Path, report: &Report) -> Result<u16> {
    let path = dir.join(format!("{}-{}.json", report.pilot_id, report.revision));
    if path.try_exists()? {
        return Ok(if Report::parse(&read(&path, LIMIT)?)? == *report {
            204
        } else {
            409
        });
    }
    if fs::read_dir(dir)?.take(2048).count() >= 2048 {
        return Ok(507);
    }
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(&serde_json::to_vec(report)?)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path)?;
    Ok(204)
}
fn private(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt};
        if !dir.try_exists()? {
            fs::DirBuilder::new().mode(0o700).create(dir)?;
        }
        let m = dir.symlink_metadata()?;
        ensure!(
            m.is_dir() && m.uid() == rustix::process::getuid().as_raw() && m.mode() & 0o077 == 0,
            "Private owner-only folder required"
        );
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        anyhow::bail!("Use a POSIX host for collection")
    }
}
fn receive(
    dir: &Path,
    q: &sakina_receivers::Request,
    r: &mut dyn std::io::Read,
) -> sakina_receivers::Reply {
    if q.method != "POST" || q.target != "/v1/study" {
        return Err(empty(404));
    }
    if q.header("Origin")?.is_some() {
        return Err(empty(403));
    }
    if !q.header("Content-Type").ok().flatten().is_some_and(|v| {
        v.split(';')
            .next()
            .unwrap()
            .trim()
            .eq_ignore_ascii_case("application/json")
    }) {
        return Err(empty(415));
    }
    let report = Report::parse(&q.body(r, LIMIT, 400)?).map_err(|_| empty(400))?;
    Ok(empty(save(dir, &report).unwrap_or(503)))
}
#[derive(Parser)]
enum Args {
    Analyze {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
    Serve {
        private_dir: PathBuf,
        #[arg(long, default_value_t = 8765)]
        port: u16,
    },
}
fn main() -> Result<()> {
    match Args::parse() {
        Args::Analyze { paths } => {
            let reports = collect(&paths)
                .ok()
                .context("Check study files. No partial analysis was produced.")?;
            println!("{}", serde_json::to_string_pretty(&analyze(&reports))?);
        }
        Args::Serve { private_dir, port } => {
            private(&private_dir)?;
            let server = listen(port)?;
            println!("Accepting POST at http://{}/v1/study", server.local_addr()?);
            for s in server.incoming() {
                let _ = connection(s?, 5, |q, r| receive(&private_dir, q, r));
            }
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Value {
        json!({"version":1,"pilot_id":"12345678-0000-4000-8000-000000000000","revision":3,"through_days":0,"through_seconds":30,"returned_day_1":false,"returned_day_7":false,"last":"first_use","steps":{"welcome":{"first":"5s","count":1,"dwell":null},"first_use":{"first":"30s","count":1,"dwell":null},"setup_complete":{"first":"30s","count":1,"dwell":"5s"}}})
    }
    #[test]
    #[cfg(unix)]
    fn only_accept_valid_private_posts() {
        use std::io::{Read, Write};
        use std::net::{Shutdown, TcpStream};
        use std::os::unix::fs::{PermissionsExt, symlink};
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("pilot");
        private(&folder).unwrap();
        let link = tmp.path().join("link");
        symlink(&folder, &link).unwrap();
        assert!(private(&link).is_err());
        let listener = listen(0).unwrap();
        let post = |extra: &str, body: &str| {
            let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            write!(client,"POST /v1/study HTTP/1.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{extra}\r\n{body}",body.len()).unwrap();
            client.shutdown(Shutdown::Write).unwrap();
            connection(listener.accept().unwrap().0, 5, |q, r| {
                receive(&folder, q, r)
            })
            .unwrap();
            let mut resp = String::new();
            client.read_to_string(&mut resp).unwrap();
            assert!(resp.ends_with("\r\n\r\n"));
            resp.split_whitespace()
                .nth(1)
                .unwrap()
                .parse::<u16>()
                .unwrap()
        };
        let data = sample().to_string();
        for (extra, code) in [
            ("Origin: example\r\n", 403),
            ("Content-Type: application/json\r\n", 415),
            ("Content-Length: 0\r\n", 400),
            ("Transfer-Encoding: chunked\r\n", 400),
        ] {
            assert_eq!(post(extra, &data), code);
        }
        assert_eq!(post("", "{}"), 400);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        assert_eq!(post("", &data), 204);
        assert_eq!(post("", &data), 204);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(private(&folder).is_err());
    }

    #[test]
    fn immutable_revisions_and_partial_windows() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let mut v = sample();
        let first = Report::parse(v.to_string().as_bytes()).unwrap();
        assert_eq!(save(dir, &first).unwrap(), 204);
        assert_eq!(save(dir, &first).unwrap(), 204);
        v["last"] = json!("welcome");
        let mut r = Report::parse(v.to_string().as_bytes()).unwrap();
        assert_eq!(save(dir, &r).unwrap(), 409);
        let out = analyze(&[first]);
        assert_eq!(out["milestones"]["300s"]["observed_hits"], 1);
        assert_eq!(out["milestones"]["300s"]["eligible"], 0);
        r.revision += 1;
        r.through_seconds = 900;
        r.through_days = 2;
        r.returned_day_1 = true;
        r.steps.get_mut("first_use").unwrap().count = 2;
        save(dir, &r).unwrap();
        let out = analyze(&collect(&[dir.into()]).unwrap());
        assert_eq!(out["reports"], 1);
        assert_eq!(out["day_1"]["returned"], 1);
        assert_eq!(out["day_7"]["unknown"], 1);
        assert!(!out.to_string().contains("12345678"));
    }
    #[test]
    fn reject_sensitive_or_impossible_fields() {
        let v = sample().to_string();
        for bad in [
            v.replace("\"version\":1", "\"version\":1,\"version\":1"),
            v.replace("\"welcome\":{", "\"private\":{"),
            v.replace("\"5s\"", "\"900s\""),
            v.replace("\"revision\":3", "\"revision\":2"),
            v.replace("\"dwell\":null", "\"extra\":1"),
            v.replace("\"returned_day_1\":false", "\"returned_day_1\":true"),
        ] {
            assert!(Report::parse(bad.as_bytes()).is_err());
        }
    }
}
