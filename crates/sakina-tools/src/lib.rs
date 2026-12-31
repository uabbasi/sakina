//! Host-side development tools. Never linked into the installed apps.
use anyhow::{Result, ensure};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

pub fn run(cmd: &mut Command) -> Result<()> {
    ensure!(cmd.status()?.success(), "{:?} failed", cmd.get_program());
    Ok(())
}
pub fn output(cmd: &mut Command) -> Result<Vec<u8>> {
    let result = cmd.output()?;
    ensure!(
        result.status.success(),
        "{:?} failed: {}",
        cmd.get_program(),
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(result.stdout)
}
pub fn metadata(target: &str) -> Result<(PathBuf, PathBuf)> {
    let data: serde_json::Value = serde_json::from_slice(&output(Command::new("cargo").args([
        "metadata",
        "--locked",
        "--format-version",
        "1",
        "--filter-platform",
        target,
    ]))?)?;
    let matches: Vec<_> = data["packages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["name"] == "rune")
        .collect();
    ensure!(matches.len() == 1, "Expected a single Rune dependency");
    Ok((
        Path::new(matches[0]["manifest_path"].as_str().unwrap())
            .parent()
            .unwrap()
            .into(),
        data["target_directory"].as_str().unwrap().into(),
    ))
}
