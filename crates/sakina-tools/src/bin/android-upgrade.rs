//! Run only against a new, disposable Android 16 emulator.
use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use serde_json::Value;
use std::{
    fs::File,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};
const APP: &str = "io.abbasi.daybook.dev";
const ROOT: &str = "files/data/org.sakina.rune";
const PENDING: &str = "pending-android-transfer.json";
const WORKSPACE: &str = "workspace.json";
const SERIAL: &str = "emulator-5582";
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn capture(c: &mut Command, seconds: u64) -> Result<Vec<u8>> {
    let mut file = tempfile::tempfile()?;
    let mut child = Process(c.stdout(file.try_clone()?).spawn()?);
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(status) = child.0.try_wait()? {
            ensure!(status.success(), "Command failed: {:?}", c.get_program());
            break;
        }
        ensure!(Instant::now() < end, "Command timed out");
        sleep(Duration::from_millis(30));
    }
    use std::io::{Read, Seek};
    file.rewind()?;
    let mut data = vec![];
    file.read_to_end(&mut data)?;
    Ok(data)
}
fn text(c: &mut Command) -> Result<String> {
    Ok(String::from_utf8(capture(c, 120)?)?.trim().into())
}
fn wait<T>(seconds: u64, desc: &str, mut check: impl FnMut() -> Result<Option<T>>) -> Result<T> {
    let end = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < end {
        if let Some(t) = check()? {
            return Ok(t);
        }
        sleep(Duration::from_millis(350));
    }
    bail!("Timed out waiting for {desc}")
}
fn verify(tools: &Path, dir: &Path) -> Result<()> {
    let mut signer = None;
    let re = Regex::new(r"certificate SHA-256 digest: ([a-fA-F0-9]+)")?;
    for (name, activity, code) in [
        ("legacy", "MainActivity", 13),
        ("rune", "RehearsalActivity", 14),
        ("tests", "", 0),
    ] {
        let apk = dir.join(format!("{name}.apk"));
        let m = text(
            Command::new(tools.join("aapt2"))
                .args(["dump", "badging"])
                .arg(&apk),
        )?;
        let suffix = if code == 0 { ".test" } else { "" };
        ensure!(
            m.contains(&format!("package: name='{APP}{suffix}' ")),
            "Wrong app"
        );
        if code != 0 {
            ensure!(
                m.contains("application-debuggable")
                    && m.contains(&format!("versionCode='{code}'"))
                    && m.contains(&format!(
                        "launchable-activity: name='org.myfastingapp.app.{activity}'"
                    )),
                "Wrong launcher or version"
            );
        }
        let cert = text(
            Command::new(tools.join("apksigner"))
                .args(["verify", "--print-certs"])
                .arg(apk),
        )?;
        let keys: Vec<_> = re.captures_iter(&cert).map(|c| c[1].to_owned()).collect();
        ensure!(
            keys.len() == 1 && *signer.get_or_insert_with(|| keys[0].clone()) == keys[0],
            "Expected a single shared signer"
        );
    }
    Ok(())
}
fn buttons(frame: &[u8], index: usize) -> Option<(usize, usize)> {
    if frame.len() < 16 {
        return None;
    }
    let word = |i| u32::from_le_bytes(frame[i..i + 4].try_into().unwrap()) as usize;
    let (w, h) = (word(0), word(4));
    if w == 0 || !matches!(word(8), 1 | 2) || w.checked_mul(h)?.checked_mul(4)? != frame.len() - 16
    {
        return None;
    }
    let mut start = None;
    let mut bands = vec![];
    for y in 0..=h {
        let green = y < h && {
            let i = 16 + 4 * (w * y + w / 3);
            frame[i + 1] > frame[i].saturating_add(20) && frame[i + 1] > frame[i + 2]
        };
        if green {
            start.get_or_insert(y);
        } else if let Some(a) = start.take()
            && y - a >= 65
        {
            bands.push((a + y) / 2);
        }
    }
    (bands.len() == 2).then(|| (w / 2, bands[index]))
}
fn exercise(dir: &Path, adb: &Path, transport: &str) -> Result<()> {
    let device = || {
        let mut c = Command::new(adb);
        c.args(["-t", transport]);
        c
    };
    let shell = |args: &[&str]| text(device().arg("shell").args(args));
    let read = |name: &str| {
        text(device().args(["exec-out", "run-as", APP, "cat", &format!("{ROOT}/{name}")]))
    };
    let exists = |name: &str| -> Result<bool> {
        Ok(shell(&["run-as", APP, "ls", ROOT])?
            .lines()
            .any(|s| s == name))
    };
    let install = |name: &str, flags: &[&str]| -> Result<()> {
        ensure!(
            text(device().arg("install").args(flags).arg(dir.join(name)))?.contains("Success"),
            "Install failed"
        );
        Ok(())
    };
    let legacy = |stage: &str| -> Result<()> {
        ensure!(
            shell(&[
                "am",
                "instrument",
                "-w",
                "-e",
                "rehearsal",
                stage,
                "-e",
                "class",
                "org.myfastingapp.app.UpgradeRehearsalTest",
                "io.abbasi.daybook.dev.test/androidx.test.runner.AndroidJUnitRunner"
            ])?
            .contains("OK (1 test)"),
            "Legacy test failed at {stage}"
        );
        Ok(())
    };
    let launch = |activity: &str| -> Result<()> {
        ensure!(
            shell(&[
                "am",
                "start",
                "-W",
                "-n",
                &format!("{APP}/org.myfastingapp.app.{activity}")
            ])?
            .contains("Status: ok"),
            "Launch failed"
        );
        Ok(())
    };
    let review = || -> Result<Value> {
        launch("RehearsalActivity")?;
        ensure!(
            !exists(PENDING)? && !exists(WORKSPACE)?,
            "Read before approval"
        );
        let path = "/data/local/tmp/review.xml";
        shell(&["uiautomator", "dump", path])?;
        let xml = text(device().args(["exec-out", "cat", path]))?;
        let ui = roxmltree::Document::parse(&xml)?;
        let bounds = ui
            .descendants()
            .find(|n| {
                n.attribute("text") == Some("Review copy") && n.attribute("package") == Some(APP)
            })
            .and_then(|n| n.attribute("bounds"))
            .context("Missing review dialog")?;
        let b = Regex::new(r"\d+")?
            .find_iter(bounds)
            .map(|m| m.as_str().parse::<usize>())
            .collect::<Result<Vec<_>, _>>()?;
        ensure!(b.len() == 4, "Invalid review bounds");
        shell(&[
            "input",
            "tap",
            &((b[0] + b[2]) / 2).to_string(),
            &((b[1] + b[3]) / 2).to_string(),
        ])?;
        wait(20, "Room snapshot", || Ok(exists(PENDING)?.then_some(())))?;
        ensure!(!exists(WORKSPACE)?, "Saved before confirmation");
        let raw = read(PENDING)?;
        ensure!(!raw.contains("content://private"), "Private URI copied");
        let v: Value = serde_json::from_str(&raw)?;
        let j = &v["journal"];
        ensure!(
            j["schemaVersion"] == 4
                && j["sessions"][0]["startEpochMillis"] == 1791234567000i64
                && j["weights"][0]["weightKg"] == 79.5
                && j["mood"]["entries"][0]["uid"] == "rehearsal"
                && j["settings"]["targetWeightKg"] == 74.25
                && v["statement"][0]["dollars"] == "-10.25"
                && v["tasksMarkdown"]
                    .as_str()
                    .is_some_and(|s| s.contains("Synthetic rehearsal task"))
                && v["notes"][0]["body"] == "Synthetic rehearsal note",
            "Unexpected snapshot"
        );
        Ok(v)
    };
    let choose = |index| -> Result<()> {
        let (x, y) = wait(20, "Review buttons", || {
            if !shell(&["dumpsys", "activity", "activities"])?
                .lines()
                .any(|s| {
                    s.contains("topResumedActivity=")
                        && s.contains("io.abbasi.daybook.dev/dev.rune.RuneActivity")
                })
            {
                return Ok(None);
            }
            Ok(buttons(
                &capture(device().args(["exec-out", "screencap"]), 12)?,
                index,
            ))
        })?;
        shell(&["input", "tap", &x.to_string(), &y.to_string()])?;
        wait(20, "Private snapshot removal", || {
            Ok((!exists(PENDING)?).then_some(()))
        })
    };
    ensure!(
        shell(&["getprop", "ro.boot.qemu"])? == "1"
            && shell(&["pm", "list", "packages", APP])?.is_empty(),
        "A clean emulator is required"
    );
    shell(&["input", "keyevent", "82"])?;
    install("legacy.apk", &[])?;
    install("tests.apk", &[])?;
    let uid = || shell(&["run-as", APP, "id", "-u"]);
    let first = uid()?;
    legacy("seed")?;
    install("rune.apk", &["-r"])?;
    ensure!(uid()? == first, "Sandbox changed");
    review()?;
    choose(1)?;
    ensure!(!exists(WORKSPACE)?, "Cancel saved data");
    shell(&["am", "force-stop", APP])?;
    let before = review()?;
    choose(0)?;
    let saved: Value = serde_json::from_str(&read(WORKSPACE)?)?;
    let j = &saved["journal"];
    for k in ["sessions", "weights"] {
        ensure!(j[k] == before["journal"][k], "Changed {k}");
    }
    ensure!(
        j["settings"]["targetWeightKg"] == 74.25
            && j["mood"]["entries"]
                .as_array()
                .is_some_and(|a| a.len() == 1 && a[0]["uid"] == "rehearsal")
            && saved["finance"]["transactions"]
                .as_array()
                .is_some_and(|a| a.len() == 1 && a[0]["amount"] == "-10.25"),
        "Incorrect import"
    );
    let folder = saved["android_import"]["folder"]
        .as_str()
        .context("Missing folder")?;
    ensure!(
        Regex::new(r"^Android-[a-zA-Z0-9]{20}$")?.is_match(folder),
        "Invalid folder"
    );
    ensure!(
        read(&format!("{folder}/Sakina Tasks.md"))?
            == before["tasksMarkdown"].as_str().unwrap().trim()
            && before["notes"][0]["body"] == read(&format!("{folder}/0001 - Example.md"))?,
        "Files changed"
    );
    shell(&["am", "force-stop", APP])?;
    install("legacy.apk", &["-r", "-d"])?;
    ensure!(uid()? == first, "Lost original identity");
    legacy("rollback")?;
    launch("MainActivity")?;
    ensure!(
        serde_json::from_str::<Value>(&read(WORKSPACE)?)? == saved,
        "Rollback changed the workspace"
    );
    println!("Upgrade and rollback verified.");
    Ok(())
}
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().context("Missing APK directory")?);
    let abi = args.next().context("Missing ABI")?;
    let sdk = PathBuf::from(std::env::var("ANDROID_HOME")?);
    let adb = sdk.join("platform-tools/adb");
    verify(&sdk.join("build-tools/36.0.0"), &dir)?;
    ensure!(
        !text(Command::new(&adb).arg("devices"))?.contains(SERIAL),
        "Emulator port occupied"
    );
    let temp = tempfile::Builder::new()
        .prefix("SakinaUpgrade_")
        .tempdir()?;
    let home = temp.path();
    let name = home
        .file_name()
        .unwrap()
        .to_str()
        .context("Invalid AVD name")?;
    let mut input = tempfile::tempfile()?;
    input.write_all(b"no\n")?;
    std::io::Seek::rewind(&mut input)?;
    capture(
        Command::new(sdk.join("cmdline-tools/latest/bin/avdmanager"))
            .env("ANDROID_AVD_HOME", home)
            .stdin(input)
            .args([
                "create",
                "avd",
                "--name",
                name,
                "--device",
                "pixel_6",
                "--package",
                &format!("system-images;android-36;google_apis;{abi}"),
            ]),
        120,
    )?;
    let log = File::create(home.join("boot.log"))?;
    let mut child = Process(
        Command::new(sdk.join("emulator/emulator"))
            .env("ANDROID_AVD_HOME", home)
            .stdout(log.try_clone()?)
            .stderr(Stdio::from(log))
            .args([
                "-avd",
                name,
                "-port",
                "5582",
                "-read-only",
                "-no-window",
                "-no-snapshot",
                "-noaudio",
                "-gpu",
                "swiftshader_indirect",
                "-no-boot-anim",
            ])
            .spawn()?,
    );
    let re = Regex::new(r"(?m)^emulator-5582\s+device\s+.*transport_id:(\d+)")?;
    let t = wait(180, "isolated emulator", || {
        ensure!(child.0.try_wait()?.is_none(), "Emulator exited");
        let list = text(Command::new(&adb).args(["devices", "-l"]))?;
        let Some(m) = re.captures(&list) else {
            return Ok(None);
        };
        ensure!(
            text(Command::new(&adb).args(["-s", SERIAL, "emu", "avd", "name"]))?
                .lines()
                .next()
                == Some(name),
            "Wrong AVD"
        );
        Ok((text(Command::new(&adb).args([
            "-t",
            &m[1],
            "shell",
            "getprop",
            "sys.boot_completed",
        ]))? == "1")
            .then(|| m[1].to_owned()))
    })?;
    exercise(&dir, &adb, &t)
}
#[test]
fn no_taps_on_incomplete_or_ambiguous_frames() {
    let mut f = vec![0u8; 16 + 4 * 160];
    f[0] = 1;
    f[4] = 160;
    f[8] = 1;
    assert!(buttons(&f, 0).is_none());
    for y in (0..70).chain(80..150) {
        f[17 + 4 * y] = 80;
    }
    assert_eq!(buttons(&f, 1), Some((0, 115)));
    f.pop();
    assert!(buttons(&f, 1).is_none());
}
