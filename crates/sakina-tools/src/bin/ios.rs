//! Build the independent Rune preview using the bundler at Cargo's Rune pin.
use anyhow::{Context, Result, ensure};
use clap::Parser;
use plist::{Dictionary as Dict, Value as V};
use sakina_tools::{metadata, output, run};
use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    process::Command,
    time::SystemTime,
};
const ID: &str = "org.sakina.workspace.iphone.rune";
const TIMER: &str = "org.sakina.workspace.iphone.rune.timer";
const TEAM: &str = "com.apple.developer.team-identifier";
const GROUPS: &str = "com.apple.security.application-groups";
const GROUP: &str = "group.org.sakina.rune.daybook";
const BIN: &str = "sakina-app";
const MIN: &str = "17.0";
#[derive(Parser, Debug)]
struct Args {
    #[arg(default_value="sim",value_parser=["sim","device"])]
    mode: String,
    #[arg(long)]
    release: bool,
    #[arg(long)]
    install: bool,
    #[arg(long)]
    sign: Option<String>,
    #[arg(long)]
    profile: Option<PathBuf>,
    #[arg(long)]
    entitlements: Option<PathBuf>,
    #[arg(long)]
    widget: bool,
    #[arg(long)]
    widget_profile: Option<PathBuf>,
    #[arg(long)]
    widget_entitlements: Option<PathBuf>,
}
impl Args {
    fn check(&self) -> Result<()> {
        let sim = self.mode == "sim";
        ensure!(!self.install || sim, "Install requires sim");
        let signed = self.sign.is_some();
        ensure!(
            !(signed && sim)
                && self.sign.as_deref() != Some("")
                && self.profile.is_some() == signed
                && self.entitlements.is_some() == signed,
            "Device signing needs --sign, --profile and --entitlements"
        );
        ensure!(
            !(self.widget && sim)
                && self.widget_profile.is_some() == (self.widget && signed)
                && self.widget_entitlements.is_some() == (self.widget && signed),
            "Signed widgets require both widget files"
        );
        Ok(())
    }
}
fn get<'a>(v: &'a V, key: &str) -> Option<&'a V> {
    v.as_dictionary()?.get(key)
}
fn field<'a>(v: &'a V, key: &str) -> Option<&'a str> {
    get(v, key)?.as_string()
}
fn list<'a>(v: &'a V, key: &str) -> &'a [V] {
    get(v, key).and_then(V::as_array).map_or(&[], Vec::as_slice)
}
fn single(s: &str) -> V {
    V::Array(vec![V::String(s.into())])
}
fn executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}
fn verify(info: &V, privacy: &V) -> Result<()> {
    ensure!(
        field(info, "CFBundleIdentifier") == Some(ID)
            && field(info, "MinimumOSVersion") == Some(MIN)
            && field(info, "CFBundleExecutable") == Some(BIN),
        "Wrong iOS app or deployment target"
    );
    for k in [
        "NSContactsUsageDescription",
        "NSCalendarsFullAccessUsageDescription",
        "NSRemindersFullAccessUsageDescription",
    ] {
        ensure!(
            field(info, k).is_some_and(|s| !s.trim().is_empty()),
            "Missing {k}"
        );
    }
    let scenes = get(info, "UIApplicationSceneManifest")
        .and_then(|m| get(m, "UISceneConfigurations"))
        .context("Missing scenes")?;
    ensure!(
        list(scenes, "UIWindowSceneSessionRoleApplication")
            .iter()
            .any(|s| field(s, "UISceneDelegateClassName") == Some("RuneIosSceneDelegate")),
        "Missing Rune delegate"
    );
    ensure!(
        get(privacy, "NSPrivacyTracking") == Some(&V::Boolean(false))
            && list(privacy, "NSPrivacyAccessedAPITypes")
                .iter()
                .any(|item| field(item, "NSPrivacyAccessedAPIType")
                    == Some("NSPrivacyAccessedAPICategoryFileTimestamp")
                    && ["C617.1", "3B52.1"].iter().all(|s| list(
                        item,
                        "NSPrivacyAccessedAPITypeReasons"
                    )
                    .contains(&V::String((*s).into())))),
        "Missing file metadata reasons or tracking declaration"
    );
    Ok(())
}
fn verify_widget(host: &V, w: &V, sim: bool) -> Result<()> {
    ensure!(
        field(w, "CFBundleIdentifier") == Some(TIMER)
            && get(w, "CFBundleSupportedPlatforms")
                == Some(&single(if sim { "iPhoneSimulator" } else { "iPhoneOS" }))
            && get(w, "NSExtension").and_then(|e| field(e, "NSExtensionPointIdentifier"))
                == Some("com.apple.widgetkit-extension")
            && field(w, "CFBundleExecutable") == Some("DaybookWidget-iPhone")
            && [
                "CFBundleVersion",
                "CFBundleShortVersionString",
                "MinimumOSVersion"
            ]
            .iter()
            .all(|k| get(host, k).is_some() && get(host, k) == get(w, k)),
        "Mismatched widget"
    );
    Ok(())
}
fn validate(p: &V, c: &V, id: &str, key: &str) -> Result<(String, Vec<String>)> {
    let team = field(c, TEAM).context("Missing team")?;
    ensure!(
        team.len() == 10
            && team
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            && ["TeamIdentifier", "ApplicationIdentifierPrefix"]
                .iter()
                .all(|k| get(p, k) == Some(&single(team))),
        "Team mismatch"
    );
    let allowed = get(p, "Entitlements").context("Missing entitlements")?;
    ensure!(
        c.as_dictionary().unwrap().keys().all(|k| matches!(
            k.as_str(),
            TEAM | GROUPS | "application-identifier" | "get-task-allow"
        )),
        "Unexpected entitlements"
    );
    for v in [c, allowed] {
        ensure!(
            field(v, TEAM) == Some(team)
                && field(v, "application-identifier") == Some(&*format!("{team}.{id}"))
                && get(v, GROUPS) == Some(&single(GROUP)),
            "Wrong identity or app group"
        );
    }
    ensure!(
        get(allowed, "get-task-allow") == Some(&V::Boolean(true))
            && get(c, "get-task-allow").is_none_or(|x| x == &V::Boolean(true)),
        "Expected development profile"
    );
    let devices = list(p, "ProvisionedDevices")
        .iter()
        .map(|d| d.as_string().filter(|s| !s.is_empty()).map(str::to_owned))
        .collect::<Option<Vec<_>>>()
        .context("Invalid devices")?;
    ensure!(
        !devices.is_empty()
            && list(p, "Platform").contains(&V::String("iOS".into()))
            && get(p, "ExpirationDate")
                .and_then(V::as_date)
                .is_some_and(|d| SystemTime::from(d) > SystemTime::now()),
        "Expired or invalid device profile"
    );
    // codesign identifies a certificate by its SHA-1 fingerprint.
    ensure!(
        list(p, "DeveloperCertificates")
            .iter()
            .filter_map(V::as_data)
            .any(|cert| fingerprint(cert) == key),
        "Missing certificate"
    );
    Ok((team.into(), devices))
}
fn fingerprint(cert: &[u8]) -> String {
    use ring::digest::{SHA1_FOR_LEGACY_USE_ONLY, digest};
    digest(&SHA1_FOR_LEGACY_USE_ONLY, cert)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect()
}
fn sign(path: &Path, key: &str, profile: Option<&[u8]>, claims: &V) -> Result<()> {
    if let Some(p) = profile {
        fs::write(path.join("embedded.mobileprovision"), p)?;
    }
    let tmp = tempfile::tempdir()?;
    let file = tmp.path().join("entitlements.plist");
    claims.to_file_xml(&file)?;
    run(Command::new("codesign")
        .args(["--force", "--sign", key, "--entitlements"])
        .arg(file)
        .arg(path))?;
    run(Command::new("codesign")
        .args(["--verify", "--strict", "--deep"])
        .arg(path))?;
    let actual = output(
        Command::new("codesign")
            .args(["-d", "--entitlements", "-", "--xml"])
            .arg(path),
    )?;
    ensure!(
        &V::from_reader(Cursor::new(actual))? == claims,
        "Signed entitlements changed"
    );
    Ok(())
}
fn sign_pair(args: &Args, app: &Path, widget: &Path, key: &str) -> Result<()> {
    let key = key.to_ascii_uppercase();
    ensure!(
        key.len() == 40 && key.bytes().all(|c| c.is_ascii_hexdigit()),
        "Use a 40-digit fingerprint"
    );
    let prepare = |id: &str, profile: &Option<PathBuf>, claims: &Option<PathBuf>| -> Result<_> {
        let data = fs::read(profile.as_ref().unwrap())?;
        let tmp = tempfile::tempdir()?;
        let input = tmp.path().join("input");
        fs::write(&input, &data)?;
        let p = V::from_reader(Cursor::new(output(
            Command::new("security")
                .args(["cms", "-D", "-i"])
                .arg(input),
        )?))?;
        let c = V::from_file(claims.as_ref().unwrap())?;
        let (team, devices) = validate(&p, &c, id, &key)?;
        Ok((team, devices, data, c))
    };
    let h = prepare(ID, &args.profile, &args.entitlements)?;
    let w = prepare(TIMER, &args.widget_profile, &args.widget_entitlements)?;
    ensure!(
        h.0 == w.0 && h.1.iter().any(|d| w.1.contains(d)),
        "Profiles must share a team and device"
    );
    sign(widget, &key, Some(&w.2), &w.3)?;
    sign(app, &key, Some(&h.2), &h.3)
}
fn main() -> Result<()> {
    let a = Args::parse();
    a.check()?;
    ensure!(
        cfg!(all(target_os = "macos", target_arch = "aarch64")),
        "Use Apple silicon and Xcode"
    );
    let sim = a.mode == "sim";
    let (target, sdk) = if sim {
        ("aarch64-apple-ios-sim", "iphonesimulator")
    } else {
        ("aarch64-apple-ios", "iphoneos")
    };
    let (rune, root) = metadata(target)?;
    let script = rune
        .ancestors()
        .nth(2)
        .context("Missing Rune root")?
        .join("scripts/ios-app");
    ensure!(script.is_file(), "Missing Rune iOS bundler");
    let sdkroot = String::from_utf8(output(Command::new("xcrun").args([
        "--sdk",
        sdk,
        "--show-sdk-path",
    ]))?)?;
    let mut build = Command::new("cargo");
    build
        .args([
            "build", "--locked", "-p", BIN, "--bin", BIN, "--target", target,
        ])
        .env_remove("MACOSX_DEPLOYMENT_TARGET")
        .env("SDKROOT", sdkroot.trim())
        .env("IPHONEOS_DEPLOYMENT_TARGET", MIN);
    let profile = if a.release {
        build.arg("--release");
        "release"
    } else {
        "debug"
    };
    run(&mut build)?;
    let out = root.join("ios").join(&a.mode).join(profile);
    fs::create_dir_all(&out)?;
    let app = out.join("SakinaRune.app");
    let mut cmd = Command::new("bash");
    cmd.arg(script)
        .args(["--target", &a.mode, "--name", "SakinaRune", "--binary"])
        .arg(root.join(target).join(profile).join(BIN))
        .args([
            "--bin",
            BIN,
            "--display-name",
            "Sakina Rune",
            "--bundle-id",
            ID,
            "--version",
            "0.70",
            "--deployment-target",
            MIN,
            "--info-plist",
            "platforms/ios/Info.plist",
            "--privacy-manifest",
            "platforms/ios/PrivacyInfo.xcprivacy",
            "--icon",
            "platforms/ios/Icon.png",
            "--out",
        ])
        .arg(&out);
    if let Some(key) = &a.sign
        && !a.widget
    {
        cmd.args(["--sign", key, "--provisioning-profile"])
            .arg(a.profile.as_ref().unwrap())
            .arg("--entitlements")
            .arg(a.entitlements.as_ref().unwrap());
    }
    run(&mut cmd)?;
    let host = V::from_file(app.join("Info.plist"))?;
    verify(&host, &V::from_file(app.join("PrivacyInfo.xcprivacy"))?)?;
    ensure!(
        executable(&app.join(BIN)) && app.join("AppIcon60x60@3x.png").is_file(),
        "Missing executable or icon"
    );
    if sim || a.widget {
        run(Command::new("scripts/rune-widget.sh")
            .arg(&a.mode)
            .arg(&app)
            .arg(if a.release { "Release" } else { "Debug" }))?;
        let ext = app.join("PlugIns/DaybookWidget-iPhone.appex");
        verify_widget(&host, &V::from_file(ext.join("Info.plist"))?, sim)?;
        ensure!(
            executable(&ext.join("DaybookWidget-iPhone")),
            "Missing widget"
        );
        if let Some(key) = &a.sign {
            sign_pair(&a, &app, &ext, key)?;
        }
    }
    if sim {
        let mut c = Dict::new();
        c.insert(GROUPS.into(), single(GROUP));
        sign(&app, "-", None, &V::Dictionary(c))?;
    }
    if a.install {
        run(Command::new("xcrun")
            .args(["simctl", "install", "booted"])
            .arg(app))?;
        run(Command::new("xcrun").args(["simctl", "launch", "booted", ID]))?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity_and_privacy() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../platforms/ios");
        let h = V::from_file(root.join("Info.plist")).unwrap();
        let p = V::from_file(root.join("PrivacyInfo.xcprivacy")).unwrap();
        verify(&h, &p).unwrap();
        for key in [
            "CFBundleIdentifier",
            "MinimumOSVersion",
            "NSContactsUsageDescription",
            "NSCalendarsFullAccessUsageDescription",
            "NSRemindersFullAccessUsageDescription",
            "UIApplicationSceneManifest",
            "CFBundleExecutable",
        ] {
            let mut bad = h.clone();
            bad.as_dictionary_mut().unwrap().remove(key);
            assert!(verify(&bad, &p).is_err());
        }
        assert!(verify(&h, &h).is_err());
        for args in [
            "sim --widget",
            "device --install",
            "device --sign a",
            "device --widget --profile x --entitlements y --sign z",
            "sim --widget-profile x",
        ] {
            assert!(
                Args::parse_from(std::iter::once("ios").chain(args.split_whitespace()))
                    .check()
                    .is_err()
            );
        }
    }
    #[test]
    fn development_profile() {
        let team = "123456ABCD";
        let key = fingerprint(b"example");
        let mut c = Dict::new();
        c.insert(TEAM.into(), team.into());
        c.insert(GROUPS.into(), single(GROUP));
        c.insert(
            "application-identifier".into(),
            format!("{team}.{ID}").into(),
        );
        c.insert("get-task-allow".into(), true.into());
        let claims = V::Dictionary(c.clone());
        let mut p = Dict::new();
        for k in ["ApplicationIdentifierPrefix", "TeamIdentifier"] {
            p.insert(k.into(), single(team));
        }
        p.insert("Entitlements".into(), claims.clone());
        p.insert("Platform".into(), single("iOS"));
        p.insert("ProvisionedDevices".into(), single("device"));
        p.insert(
            "ExpirationDate".into(),
            V::Date((SystemTime::now() + std::time::Duration::from_secs(600)).into()),
        );
        p.insert(
            "DeveloperCertificates".into(),
            V::Array(vec![V::Data(b"example".to_vec())]),
        );
        let profile = V::Dictionary(p);
        validate(&profile, &claims, ID, &key).unwrap();
        assert!(validate(&profile, &claims, TIMER, &key).is_err());
        assert!(validate(&profile, &claims, ID, "wrong").is_err());
        c.insert("other".into(), true.into());
        assert!(validate(&profile, &V::Dictionary(c), ID, &key).is_err());
    }
}
