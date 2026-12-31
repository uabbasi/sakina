//! Exercise upgrade and rollback in a new, simulator-only application container.
use anyhow::{Context, Result, ensure};
use clap::Parser;
use sakina_tools::{output, run};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use uuid::Uuid;
#[derive(Parser)]
struct Args {
    simulator: Uuid,
    legacy: PathBuf,
    #[arg(long, default_value = "target")]
    target: PathBuf,
}
fn copy(src: &Path, dst: &Path, id: &str) -> Result<()> {
    fs::create_dir(dst)?;
    run(Command::new("rsync")
        .args([
            "-a",
            "--exclude=PlugIns",
            "--exclude=_CodeSignature",
            "--exclude=embedded.mobileprovision",
            "--",
        ])
        .arg(src.join("."))
        .arg(dst))?;
    let file = dst.join("Info.plist");
    ensure!(file.symlink_metadata()?.is_file(), "Unexpected plist");
    let mut plist = plist::Value::from_file(&file)?;
    let info = plist.as_dictionary_mut().context("Invalid app")?;
    let exe = info
        .get("CFBundleExecutable")
        .and_then(plist::Value::as_string)
        .context("No executable")?;
    ensure!(
        !exe.contains('/')
            && String::from_utf8(output(
                Command::new("xcrun")
                    .args(["vtool", "-show-build"])
                    .arg(dst.join(exe))
            )?)?
            .contains("platform IOSSIMULATOR"),
        "Expected simulator app"
    );
    info.insert("CFBundleIdentifier".into(), id.into());
    info.insert("CFBundleDisplayName".into(), "Upgrade rehearsal".into());
    info.remove("CFBundleURLTypes");
    plist.to_file_xml(file)?;
    run(Command::new("codesign")
        .args(["--force", "--sign", "-"])
        .arg(dst))
}
fn main() -> Result<()> {
    let a = Args::parse();
    let device = a.simulator.to_string().to_uppercase();
    let id = format!("org.sakina.rehearsal.run{}", Uuid::new_v4().simple());
    let sim = |verb: &str| {
        let mut cmd = Command::new("xcrun");
        cmd.args(["simctl", verb, &device]);
        cmd
    };
    let mut query = sim("get_app_container");
    query.args([&id, "data"]);
    ensure!(!query.output()?.status.success(), "Rehearsal ID in use");
    let out = a.target.join("rehearsal").join(&id);
    fs::create_dir_all(&out)?;
    let old = out.join("Reference.app");
    let new = out.join("Replacement.app");
    copy(&a.legacy, &old, &id)?;
    copy(&a.target.join("ios/sim/debug/SakinaRune.app"), &new, &id)?;
    let reference = || -> Result<()> {
        run(sim("install").arg(&old))?;
        run(sim("launch").arg(&id))?;
        std::thread::sleep(std::time::Duration::from_secs(3));
        run(sim("terminate").arg(&id))
    };
    reference()?;
    let mut container = || -> Result<PathBuf> {
        let p = PathBuf::from(String::from_utf8(output(&mut query)?)?.trim());
        ensure!(p.is_absolute() && p.is_dir(), "Invalid simulator container");
        Ok(p)
    };
    let files: BTreeMap<String, String> = serde_json::from_str(include_str!("upgrade.json"))?;
    let root = container()?;
    for (name, data) in &files {
        let p = root.join(name);
        fs::create_dir_all(p.parent().unwrap())?;
        fs::write(p, data)?;
    }
    run(sim("install").arg(new))?;
    run(Command::new("cp")
        .args([
            "-R",
            "platforms/ios/smoke/Host",
            "platforms/ios/smoke/project.yml",
        ])
        .arg(&out))?;
    fs::create_dir(out.join("Tests"))?;
    fs::write(
        out.join("Tests/Upgrade.swift"),
        fs::read_to_string("platforms/ios/rehearsal/Upgrade.swift")?
            .replace("__REHEARSAL_ID__", &id),
    )?;
    run(Command::new("xcodegen")
        .args(["generate", "--spec"])
        .arg(out.join("project.yml")))?;
    run(Command::new("xcodebuild")
        .arg("-project")
        .arg(out.join("RuneSmoke.xcodeproj"))
        .args([
            "-scheme",
            "RuneSmoke",
            "-destination",
            &format!("platform=iOS Simulator,id={device}"),
            "-derivedDataPath",
        ])
        .arg(out.join("derived"))
        .args(["-parallel-testing-enabled", "NO", "test"]))?;
    for rollback in [false, true] {
        if rollback {
            reference()?;
        }
        let root = container()?;
        for (name, data) in &files {
            ensure!(
                fs::read(root.join(name))? == data.as_bytes(),
                "Changed original {name}"
            );
        }
        let ws = root.join("Library/Application Support/org.sakina.rune");
        let saved: Value = serde_json::from_slice(&fs::read(ws.join("workspace.json"))?)?;
        for key in [
            "/journal/weights",
            "/finance/transactions",
            "/finance/balances",
        ] {
            ensure!(
                saved
                    .pointer(key)
                    .and_then(Value::as_array)
                    .is_some_and(|v| v.len() == 1),
                "Unexpected {key}"
            );
        }
        for name in ["Classes/Plan.md", "Sakina Tasks.md"] {
            ensure!(
                fs::read_to_string(
                    ws.join(saved["apple_notes"].as_str().context("Missing notes")?)
                        .join(name)
                )? == files[&format!("Documents/Notes/{name}")],
                "Unexpected note copy"
            );
        }
    }
    println!("Verified simulator update, review, restart, rollback and original files.");
    Ok(())
}
