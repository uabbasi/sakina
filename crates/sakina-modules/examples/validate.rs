use sakina_modules::{MAX_BYTES, Manifest};
use std::{env, fs::File, io::Read, process::ExitCode};

fn run() -> Result<(), String> {
    let mut files = env::args_os().skip(1).peekable();
    if files.peek().is_none() {
        return Err("Usage: validate FILE.json …".into());
    }
    for path in files {
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|f| f.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes))
            .map_err(|e| e.to_string())?;
        let m = Manifest::read(&bytes)?;
        println!("{} v{} requests {:?}", m.id, m.version, m.reads());
    }
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
