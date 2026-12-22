//! Owner-operated, local command line for Sakina and Markdown personal knowledge graphs.
#![forbid(unsafe_code)]
mod app;
mod args;
mod display;
mod read;
mod source;
mod write;

use args::{Action, Source};
use sakina_graph::{Graph, Result};
use serde_json::{Value, json};
use std::{
    env,
    io::{self, Write},
    process::ExitCode,
};

struct Output {
    text: String,
    record: Value,
    issues: bool,
}

impl Output {
    fn new(command: &str, text: String, mut record: Value) -> Self {
        record["version"] = 1.into();
        record["command"] = command.into();
        Self {
            text,
            record,
            issues: false,
        }
    }
}

fn run(action: Action, json_mode: bool) -> Result<Output> {
    match action {
        Action::Help => {
            let help = format!(
                "{}\n\nConnection phrases\n  {}",
                args::HELP,
                sakina_graph::RELATIONS.join(", ")
            );
            Ok(Output::new("help", help.clone(), json!({"help":help})))
        }
        Action::Version => {
            let version = env!("CARGO_PKG_VERSION");
            Ok(Output::new(
                "version",
                format!("sakina {version}"),
                json!({"cli_version":version}),
            ))
        }
        Action::App(app) => app.run(json_mode),
        Action::Read(source, query) => {
            let graph = match source {
                Source::Vault(path) => Graph::open(&path)?,
                Source::Example => Graph::example(),
            };
            read::run(&graph, query)
        }
        Action::Write(path, change, confirm) => write::run(&path, change, confirm.as_deref()),
    }
}

fn main() -> ExitCode {
    let raw = env::args_os().skip(1).collect::<Vec<_>>();
    let json_mode = raw.iter().take_while(|v| *v != "--").any(|v| v == "--json");
    let result = args::parse(raw, env::var_os("SAKINA_VAULT"))
        .map_err(|e| (2, e))
        .and_then(|action| run(action, json_mode).map_err(|e| (1, e)));
    match result {
        Ok(output) => {
            let text = if json_mode {
                output.record.to_string()
            } else {
                source::terminal(&output.text)
            };
            let status = ExitCode::from(u8::from(output.issues));
            match writeln!(io::stdout().lock(), "{text}") {
                Ok(()) => status,
                Err(e) if e.kind() == io::ErrorKind::BrokenPipe => status,
                Err(_) => ExitCode::FAILURE,
            }
        }
        Err((status, reason)) => {
            let message = if json_mode {
                json!({"version":1,"error":reason}).to_string()
            } else {
                format!(
                    "sakina: {}\nRun sakina --help for usage.",
                    source::terminal(&reason)
                )
            };
            let _ = writeln!(io::stderr().lock(), "{message}");
            ExitCode::from(status)
        }
    }
}
