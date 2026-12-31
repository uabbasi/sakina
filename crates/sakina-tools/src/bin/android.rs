use anyhow::{Result, bail, ensure};
use sakina_tools::{metadata, output, run};
use std::{io::Read, path::Path, process::Command};
fn manifest_ok(m: &str, sandbox: bool) -> Result<()> {
    let suffix = if sandbox { ".sandbox" } else { "" };
    for field in [
        &format!("package: name='io.abbasi.sakina.rune.dev{suffix}'"),
        "provides-component:'app-widget'",
        "launchable-activity: name='dev.rune.RuneActivity'",
        "minSdkVersion:'36'",
        "targetSdkVersion:'36'",
    ] {
        ensure!(m.contains(field), "Missing {field}");
    }
    for p in [
        "POST_NOTIFICATIONS",
        "READ_CALENDAR",
        "RECEIVE_BOOT_COMPLETED",
        "USE_EXACT_ALARM",
    ] {
        ensure!(
            m.contains(&format!("uses-permission: name='android.permission.{p}'")),
            "Missing {p}"
        );
    }
    ensure!(
        !m.contains("android.permission.WRITE_CALENDAR"),
        "Calendar must stay read-only"
    );
    Ok(())
}
fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [cmd, target] if cmd == "host" => println!(
            "{}",
            metadata(target)?.0.join("android/src/main/java").display()
        ),
        [cmd, apk, tools, abi, mode] if cmd == "verify" => {
            let tool = |name: &str| Command::new(Path::new(tools).join(name));
            run(tool("apksigner").args(["verify", apk]))?;
            run(tool("zipalign").args(["-c", "-P", "16", "4", apk]))?;
            manifest_ok(
                &String::from_utf8(output(tool("aapt2").args(["dump", "badging", apk]))?)?,
                mode == "--timer-tests",
            )?;
            let mut zip = zip::ZipArchive::new(std::fs::File::open(apk)?)?;
            let library = format!("lib/{abi}/libsakina_app.so");
            ensure!(
                zip.file_names()
                    .filter(|p| p.ends_with("/libsakina_app.so"))
                    .eq([library.as_str()]),
                "Expected only {library}"
            );
            let mut header = [0; 20];
            zip.by_name(&library)?.read_exact(&mut header)?;
            let arch = match abi.as_str() {
                "arm64-v8a" => 183,
                "x86_64" => 62,
                _ => bail!("Unsupported ABI"),
            };
            ensure!(
                &header[..6] == b"\x7fELF\x02\x01" && header[18..] == [arch, 0],
                "Invalid library for {abi}"
            );
            println!("Verified {apk}");
        }
        _ => bail!("Expected host TRIPLE or verify APK TOOLS ABI MODE"),
    }
    Ok(())
}
#[test]
fn sandbox_identity_and_read_only_calendar() {
    let mut m="package: name='io.abbasi.sakina.rune.dev.sandbox' provides-component:'app-widget' launchable-activity: name='dev.rune.RuneActivity' minSdkVersion:'36' targetSdkVersion:'36'".to_owned();
    for p in [
        "POST_NOTIFICATIONS",
        "READ_CALENDAR",
        "RECEIVE_BOOT_COMPLETED",
        "USE_EXACT_ALARM",
    ] {
        m += &format!(" uses-permission: name='android.permission.{p}'");
    }
    assert!(manifest_ok(&m, true).is_ok());
    assert!(manifest_ok(&m, false).is_err());
    assert!(manifest_ok(&(m + " android.permission.WRITE_CALENDAR"), true).is_err());
}
