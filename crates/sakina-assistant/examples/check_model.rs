//! Optional, explicit network smoke test using a synthetic passage.
//! On macOS place a copy of the binary in MacOS beside the Helpers directory.
#[cfg(all(feature = "https", any(target_os = "macos", target_os = "linux")))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use sakina_assistant::{Engine, LocalInput, Outcome, evidence};
    let engine = match std::env::args().nth(1).as_deref() {
        Some("gemma") => Engine::Gemma,
        Some("qwen") => Engine::Qwen,
        _ => return Err("Pass gemma or qwen. This downloads the selected weights.".into()),
    };
    let path = std::env::args_os()
        .nth(2)
        .ok_or("Supply a scratch model directory.")?;
    let scratch;
    let models = if path == "--temporary" {
        scratch = tempfile::tempdir()?;
        scratch.path()
    } else {
        std::path::Path::new(&path)
    };
    engine.download(models, || true)?;
    println!("Verified {} weights", engine.label());
    let input = LocalInput::question(
        engine,
        "What color is the lighthouse?",
        &evidence("The harbor", "The lighthouse is blue."),
    )?;
    let mut events = vec![];
    let answer = input.desktop(
        models,
        || true,
        |a| {
            events.push(a.outcome.clone());
            Ok(())
        },
    )?;
    assert_eq!(events, vec![Outcome::Unconfirmed, Outcome::Completed]);
    if !answer.text.to_lowercase().contains("blue") {
        return Err("The reply did not contain the expected fact.".into());
    }
    println!("Verified local answer and activity lifecycle");
    Ok(())
}
#[cfg(not(all(feature = "https", any(target_os = "macos", target_os = "linux"))))]
fn main() {
    eprintln!("Requires --features https on macOS or Linux.");
    std::process::exit(2)
}
