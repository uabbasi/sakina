//! Opt-in, read-only sampling. No personal paths, content or images are exported.
use super::*;
use std::{
    path::{Path, PathBuf},
    time::Instant,
};

type Files = Vec<(u64, PathBuf)>;
fn collect(dir: &Path, groups: &mut [Files; 3]) {
    for item in std::fs::read_dir(dir).unwrap().flatten() {
        if item.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = item.path();
        let meta = item.metadata().unwrap();
        if meta.is_dir() {
            collect(&path, groups);
            continue;
        }
        if !meta.is_file() || meta.len() > 32 * 1024 * 1024 {
            continue;
        }
        let i = match path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
            .as_str()
        {
            "md" if meta.len() <= 4 * 1024 * 1024 => 0,
            "pdf" => 1,
            "jpg" | "jpeg" | "webp" | "png" => 2,
            _ => continue,
        };
        groups[i].push((meta.len(), path));
    }
}

#[test]
#[ignore = "Set SAKINA_BENCH_VAULT to an authorized folder. Times in-memory rendering only."]
fn benchmark_render() {
    use rune::{Env, Runtime};
    let root = PathBuf::from(std::env::var_os("SAKINA_BENCH_VAULT").unwrap());
    let mut groups: [Files; 3] = Default::default();
    collect(&root, &mut groups);
    let temp = tempfile::tempdir().unwrap();
    let mut state = State::open(temp.path()).unwrap();
    state.navigate(Page::Notes);
    let mut rt = Runtime::new(state, view, (1120., 780.), Env::new(true, 1.));
    rt.frame(0.);
    for (kind, group) in groups.iter_mut().enumerate() {
        if group.is_empty() {
            continue;
        }
        group.sort();
        println!(
            "{} files={}",
            ["Markdown", "PDF", "Image"][kind],
            group.len()
        );
        for percent in [50, 95, 99, 100] {
            let (size, path) = &group[(group.len() - 1) * percent / 100];
            let bytes = std::fs::read(path).unwrap();
            let start = Instant::now();
            if kind == 0 {
                let Ok(body) = String::from_utf8(bytes) else {
                    continue;
                };
                rt.state.navigate(Page::Notes);
                rt.state.set_notes(vec![Note {
                    path: "Sample.md".into(),
                    body,
                    modified: 0,
                }]);
                rt.state.selected = Some(0);
                rt.invalidate();
                rt.frame(0.02);
                let read = start.elapsed();
                let start = Instant::now();
                edit(&mut rt.state).unwrap();
                rt.invalidate();
                rt.frame(0.02);
                let edit = start.elapsed();
                let mut times = Vec::new();
                for _ in 0..5 {
                    let start = Instant::now();
                    rt.state.body.insert("a");
                    rt.invalidate();
                    rt.frame(0.02);
                    times.push(start.elapsed());
                }
                times.sort();
                println!(
                    "p{percent} bytes={size} reader={read:?} editor={edit:?} insert_frame_median={:?}",
                    times[2]
                );
            } else if kind == 1 {
                let Ok(pdf) = hayro::hayro_syntax::Pdf::new(bytes) else {
                    println!("p{percent} unreadable");
                    continue;
                };
                let cache = hayro::RenderCache::new();
                let Ok(first) = attachment::pdf_frame(&pdf, &cache, 0) else {
                    println!("p{percent} unavailable");
                    continue;
                };
                let initial = start.elapsed();
                let start = Instant::now();
                let next = attachment::pdf_frame(&pdf, &cache, first.pages / 2).unwrap();
                assert_eq!(next.rgba.len(), (next.width * next.height * 4) as usize);
                println!(
                    "p{percent} bytes={size} pages={} first={initial:?} middle={:?}",
                    first.pages,
                    start.elapsed()
                );
            } else {
                let image = attachment::image_frame(bytes);
                println!(
                    "p{percent} bytes={size} decoded={} thumbnail={:?}",
                    image.is_ok(),
                    start.elapsed()
                );
            }
        }
    }
}
