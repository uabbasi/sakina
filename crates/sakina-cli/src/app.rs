//! Translate the owner's explicit commands to the same API as the browser.
use crate::{Output, args::Source, display};
use sakina_graph::{Change, Result};
use sakina_service::Service;
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Default, PartialEq)]
pub struct Options {
    pub workspace: Option<PathBuf>,
    pub port: Option<u16>,
    pub rune_dir: Option<PathBuf>,
    pub allow: Option<String>,
    pub read_only: bool,
    pub revision: Option<String>,
    pub discard_short: bool,
}

pub struct App {
    options: Options,
    graph: Option<PathBuf>,
    command: Command,
}

enum Command {
    Serve,
    Read(&'static str, Value),
    Write(&'static str, Value),
}

// "notes" without --workspace remains the original graph command.
pub fn is_command(word: &str) -> bool {
    matches!(
        word,
        "serve"
            | "home"
            | "mode"
            | "focus"
            | "daily"
            | "assignment"
            | "budget"
            | "expense"
            | "privacy"
            | "history"
            | "recover"
            | "settings"
            | "plugins"
            | "today"
            | "tasks"
            | "app-notes"
            | "ask"
            | "daybook"
            | "finance"
            | "sources"
            | "knowledge"
    )
}

fn number(arg: &str) -> Result<f64> {
    arg.parse()
        .ok()
        .filter(|n: &f64| n.is_finite())
        .ok_or("Expected a finite number.".into())
}

impl Options {
    pub fn parse(
        self,
        source: Option<Source>,
        words: &[&str],
        change: Option<Change>,
        confirm: Option<String>,
    ) -> Result<App> {
        use Command::*;
        let graph = match (&self.workspace, source) {
            (Some(_), Some(Source::Vault(path))) => Some(path),
            (Some(_), None) | (None, Some(Source::Example)) => None,
            _ => return Err("Choose --workspace DIR [--vault DIR] or --example.".into()),
        };
        if (self.port.is_some() || self.allow.is_some() || self.rune_dir.is_some())
            && words != ["serve"]
        {
            return Err("Use --port, --allow and --rune-dir only with serve.".into());
        }
        if self.discard_short && words != ["daybook", "stop"] {
            return Err("Use --discard-short only with daybook stop.".into());
        }
        if confirm.is_some() && (change.is_none() || words[0] != "knowledge") {
            return Err("Use --confirm only for a reviewed change.".into());
        }
        let command = match words {
            ["serve"] => Serve,
            ["home"] => Read("home", json!({})),
            ["privacy"] => Read("privacy", json!({})),
            ["mode", name] => Write("mode.set", json!({"mode":name})),
            ["daily", body] => Write("daily", json!({"body":body})),
            ["focus", "start", id] => Write("focus.set", json!({"action":"start","id":id})),
            [
                "focus",
                action @ ("start" | "pause" | "resume" | "break" | "stop"),
            ] => Write("focus.set", json!({"action":action})),
            ["assignment", title] => Write("school.add", json!({"title":title})),
            ["budget", amount] => Write("finance.budget", json!({"amount":amount})),
            ["expense", category, amount] => Write(
                "finance.expense",
                json!({"category":category,"amount":amount}),
            ),
            ["history", path] => Read("notes.history", json!({"path":path})),
            ["recover", path, version] => Write(
                "recover",
                json!({"path":path,"version":version.parse::<usize>().map_err(|_|"Choose a version number from history.")?}),
            ),
            ["settings"] | ["plugins"] | ["plugins", "list"] => Read("settings", json!({})),
            ["plugins", op @ ("enable" | "disable"), id] => {
                Write("plugin.set", json!({"id":id,"enabled":*op=="enable"}))
            }
            ["today"] => Read("today", json!({})),
            [
                "today",
                choice @ ("accept" | "dismiss" | "restore" | "prepare" | "hide-prep" | "show-prep"),
            ] => Write("today.plan", json!({"choice":choice})),
            ["today", choice @ ("accept" | "dismiss"), id, start] => {
                let start = start
                    .parse::<i64>()
                    .map_err(|_| "Use the proposed start in Unix milliseconds.")?;
                Write("today.plan", json!({"choice":choice,"id":id,"start":start}))
            }
            ["today", "remove", id] => Write("today.plan", json!({"choice":"remove","id":id})),
            ["tasks"] => Read("tasks", json!({})),
            ["tasks", "add", title] => Write("tasks.add", json!({"title":title})),
            ["tasks", op @ ("done" | "reopen"), id] => {
                Write("tasks.set", json!({"id":id,"done":*op=="done"}))
            }
            ["notes" | "app-notes"] => Read("notes", json!({})),
            ["notes" | "app-notes", "create", body] => Write("notes.create", json!({"body":body})),
            ["notes" | "app-notes", "create", title, body] => {
                Write("notes.create", json!({"title":title,"body":body}))
            }
            ["ask", query] => Read("ask", json!({"query":query,"grounded":true})),
            ["daybook"] => Read("daybook", json!({})),
            ["daybook", "entry", mood] => Write("daybook.entry", json!({"mood":mood})),
            ["daybook", "entry", mood, note, activities @ ..] => Write(
                "daybook.entry",
                json!({"mood":mood,"note":note,"activities":activities}),
            ),
            ["daybook", "goal", activity] => Write("daybook.goal", json!({"activity":activity})),
            [
                "daybook",
                "goal",
                activity,
                repeat @ ("daily" | "weekly" | "monthly"),
                times,
                title @ ..,
            ] if title.len() <= 1 => {
                let times = times
                    .parse::<u32>()
                    .map_err(|_| "Use a whole number of repetitions.")?;
                let mut goal = json!({"activity":activity,"repeat":repeat,"times":times});
                if let Some(title) = title.first() {
                    goal["title"] = json!(title);
                }
                Write("daybook.goal", goal)
            }
            ["daybook", "weight", kg] => Write("daybook.weight", json!({"kg":number(kg)?})),
            ["daybook", "start", hours] => Write("daybook.start", json!({"hours":number(hours)?})),
            ["daybook", "stop"] => Write("daybook.stop", json!({})),
            ["finance"] => Read("finance", json!({})),
            ["sources"] => Read("sources", json!({})),
            ["knowledge"] => Read("knowledge", json!({})),
            ["knowledge", "show", id] => Read("knowledge.show", json!({"id":id})),
            ["knowledge", ..] if change.is_some() => match confirm {
                Some(digest) => Write("knowledge.apply", json!({"change":change,"digest":digest})),
                None => Read("knowledge.preview", json!({"change":change})),
            },
            _ => return Err("Unknown workspace command or wrong number of arguments.".into()),
        };
        if !matches!(command, Write(..)) && self.revision.is_some() {
            return Err("Use --revision only when saving a workspace change.".into());
        }
        if matches!(command, Write(..)) && self.read_only {
            return Err("This action would change a read-only workspace.".into());
        }
        Ok(App {
            options: self,
            graph,
            command,
        })
    }
}

impl App {
    pub fn run(self, json_mode: bool) -> Result<Output> {
        let options = self.options;
        let service = match options.workspace {
            Some(path) => Service::open(&path, self.graph.as_deref(), options.read_only)?,
            None => Service::example(options.read_only)?,
        };
        let (method, reply) = match self.command {
            Command::Serve => {
                let service = if let Some(list) = options.allow {
                    let ids: Vec<_> = list.split_terminator(',').map(str::trim).collect();
                    service.restrict(&ids)?
                } else {
                    service
                };
                let port = options.port.unwrap_or(0);
                sakina_web::serve(service, port, json_mode, options.rune_dir.as_deref())?;
                // The server emits its startup line and blocks until shutdown.
                return Ok(Output::new(
                    "serve",
                    "Stopped.".into(),
                    json!({"stopped":true}),
                ));
            }
            Command::Read("privacy", params) => {
                ("privacy", service.call("settings", params, None)?)
            }
            Command::Read(method, params) => (method, service.call(method, params, None)?),
            Command::Write(method, params) => {
                let check_fast = method == "daybook.stop" && !options.discard_short;
                let snapshot = if check_fast {
                    let snapshot = service.call("daybook", json!({}), None)?;
                    confirm_stop(&snapshot["data"])?;
                    snapshot
                } else if options.revision.is_none() {
                    service.call("settings", json!({}), None)?
                } else {
                    Value::Null
                };
                let revision = options
                    .revision
                    .as_deref()
                    .or_else(|| snapshot["revision"].as_str())
                    .ok_or("No workspace revision was available.")?;
                let reply = match method {
                    "daily" => {
                        let config = service.call("settings", json!({}), None)?;
                        let name = format!(
                            "Day {}",
                            config["data"]["day"]
                                .as_str()
                                .ok_or("Cannot read the day.")?
                        );
                        let path = format!("{name}.md");
                        let notes = service.call("notes", json!({}), None)?;
                        let value = params["body"].as_str().unwrap_or_default();
                        let saved = if let Some(note) = notes["data"]
                            .as_array()
                            .and_then(|list| list.iter().find(|n| n["path"] == path))
                        {
                            let old = note["body"].as_str().ok_or("Cannot read the daily note.")?;
                            let line = if old.contains("\r\n") { "\r\n" } else { "\n" };
                            let sep = if old.ends_with('\n') { "" } else { line };
                            service.call(
                                "notes.edit",
                                json!({"path":path,"body":format!("{old}{sep}{value}{line}")}),
                                Some(revision),
                            )?
                        } else {
                            service.call(
                                "notes.create",
                                json!({"title":name,"body":value}),
                                Some(revision),
                            )?
                        };
                        json!({"data":{"path":path},"revision":saved["revision"]})
                    }
                    "recover" => {
                        let history =
                            service.call("notes.history", json!({"path":params["path"]}), None)?;
                        let index = params["version"]
                            .as_u64()
                            .and_then(|v| v.checked_sub(1))
                            .ok_or("Versions start at 1.")?
                            as usize;
                        let body = history["data"][index]["body"]
                            .as_str()
                            .ok_or("Choose a version from history.")?;
                        let saved =
                            service.call("notes.create", json!({"body":body}), Some(revision))?;
                        json!({"data":{"path":saved["created"]},"revision":saved["revision"]})
                    }
                    _ => service.call(method, params, Some(revision))?,
                };
                (method, reply)
            }
        };
        let text = if json_mode {
            String::new()
        } else {
            display::render(method, &reply["data"])
        };
        Ok(Output::new(method, text, reply))
    }
}

fn confirm_stop(daybook: &Value) -> Result<()> {
    let now = daybook["now"]
        .as_i64()
        .ok_or("Cannot check the fast duration.")?;
    for fast in daybook["fasts"]
        .as_array()
        .ok_or("Cannot check active fasts.")?
    {
        if fast["end"].is_null() {
            let start = fast["start"]
                .as_i64()
                .ok_or("Cannot check the start of this fast.")?;
            if now.saturating_sub(start) < 10 * 60 * 60 * 1000 {
                return Err("Stopping now will discard this fast because it is under 10 hours. To confirm, repeat daybook stop with --discard-short.".into());
            }
        }
    }
    Ok(())
}
