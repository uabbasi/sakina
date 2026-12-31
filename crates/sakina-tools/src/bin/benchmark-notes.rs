//! Measure note retrieval in a fresh synthetic workspace.
use anyhow::Result;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{fs, process::Command};
fn main() -> Result<()> {
    let png=STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")?;
    let mut wav=b"RIFF\xc4\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\xa0\0\0\0".to_vec();
    wav.resize(204, 0);
    let root = tempfile::tempdir()?;
    for group in 0..100 {
        let folder = root.path().join(format!("Group {group:03}"));
        fs::create_dir(&folder)?;
        for n in group * 1000..(group + 1) * 1000 {
            let mut body = format!(
                "# Entry {n:05}\n\nNext [[Entry {:05}]] and **field notes** for project {}.\n\n",
                (n + 1) % 100000,
                n % 53
            );
            for (interval, ext, data) in [(20, "png", &png), (100, "wav", &wav)] {
                if n % interval == 0 {
                    fs::write(folder.join(format!("{n}.{ext}")), data)?;
                    body += &format!("![[{n}.{ext}]]\n");
                }
            }
            if n % 157 == 0 {
                body += "Summer is a good season for travel. #summer\n";
            }
            if n % 701 == 0 {
                body += "orchard\n";
            }
            body += &format!(
                "\n- [ ] Review report {n}\n\n{}",
                "Bring a map and plan the route. ".repeat(n * 11 % 47)
            );
            fs::write(folder.join(format!("Entry {n:05}.md")), body)?;
        }
    }
    sakina_tools::run(
        Command::new("cargo")
            .args([
                "test",
                "--release",
                "--locked",
                "-p",
                "sakina-app",
                "--lib",
                "benchmark_notebook",
                "--",
                "--ignored",
                "--nocapture",
            ])
            .env("SAKINA_BENCH_VAULT", root.path())
            .env("SAKINA_BENCH_MEANING", "1"),
    )
}
