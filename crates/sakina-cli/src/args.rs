use crate::app;
use sakina_graph::{Change, Choice};
use std::{ffi::OsString, path::PathBuf};

pub const HELP: &str = r#"sakina · Local workspace and personal knowledge graph

Usage
  sakina [--json] (--workspace DIR [--vault DIR] | --example) [--read-only] COMMAND
  sakina [--json] [--vault DIR | --example] MARKDOWN_COMMAND

Workspace
  serve [--port PORT]       Run the local browser app on 127.0.0.1 (default random port)
  serve --rune-dir DIR      Serve a trusted Rune WebAssembly build
  serve --allow ID,ID       Limit plugins for this session, include dependencies
  home                      Open the current mode
  mode notes|tasks|learning|health|money
  daily TEXT                Append to today's Markdown note
  focus start [TASK_ID] | focus pause | focus resume | focus stop | focus break
  assignment TITLE          Add a study task, optionally ending in due YYYY-MM-DD
  budget USD|off            Set or remove the monthly spending limit
  expense CATEGORY USD      Record a local expense
  privacy                   Review access and recovery
  history PATH              Preview earlier Markdown edits
  recover PATH VERSION      Save an earlier edit as a new note
  settings                  Show the active source, permissions and plugins
  plugins [list]            List plugins and dependencies
  plugins enable|disable ID Change one plugin
  today                     Show the plan and calendar
  today accept|dismiss [ID START_MS]
  today restore|prepare
  today remove ID
  tasks [add TITLE | done ID | reopen ID]
  notes [create [TITLE] BODY] Use app-notes for the example workspace
  ask QUERY                 Ask about notes, tasks or your schedule
  daybook                   Show entries and available moods and activities
  daybook entry MOOD [NOTE [ACTIVITY ...]]
  daybook goal ACTIVITY [daily|weekly|monthly TIMES [TITLE]]
  daybook weight KG
  daybook start HOURS
  daybook stop [--discard-short]   Confirm discarding a fast under 10 hours
  finance                   Show local balances and transactions
  sources                   List items already saved in the workspace
  knowledge [show ID]       Inspect the explicitly selected graph
  knowledge CHANGE          Preview a Markdown change using note IDs

Workspace changes save immediately. Use --revision REV from --json for a
specific workspace version. Markdown changes always require --confirm.
The example workspace resets on exit. Keep the browser session URL private.

Read Markdown
  people                    List people and their notes
  person NAME               Show a person and their connections
  timeline [NAME]           Show dated entries for a person (default Me)
  notes                     List all notes, including review and history
  show NOTE                 Print a Markdown note
  check                     Inspect links and unresolved issues
  suggestions               Show proposed connections and evidence

Preview a change
  init [--name NAME]        Start a blank vault
  init --sample             Start with the fictional example
  add-person NAME           Create a note under People
  link FROM PHRASE TO       Add one connection
  review NOTE yes|no|later  Decide a suggestion or leave it open
  review NOTE edit PHRASE   Choose a different connection

Use a relative path or an ID from --json when names overlap. Supply --vault DIR
or set SAKINA_VAULT. An explicit source takes precedence. The example
graph is read-only. To save a preview, repeat the command with --confirm DIGEST.
Use --json for machine-readable results on stdout and errors on stderr.

Examples
  sakina --example serve --read-only
  sakina --workspace ./Practice tasks add "Check telescope"
  sakina --json --workspace ./Practice today
  sakina --example person "Sam Rivera"
  sakina --vault ./Notes init --sample
  sakina --vault ./Notes link Me "Friend of" "Nora Lee"
  sakina --json --vault ./Notes suggestions"#;

pub enum Source {
    Example,
    Vault(PathBuf),
}

pub enum Query {
    People,
    Person(String),
    Timeline(Option<String>),
    Notes,
    Show(String),
    Check,
    Suggestions,
}

pub enum Action {
    Help,
    Version,
    App(app::App),
    Read(Source, Query),
    Write(PathBuf, Change, Option<String>),
}

fn once<T>(slot: &mut Option<T>, value: T) -> Result<(), String> {
    if slot.replace(value).is_some() {
        return Err("Choose one source and supply each option only once.".into());
    }
    Ok(())
}

fn text(v: OsString) -> Result<String, String> {
    v.into_string()
        .ok()
        .filter(|s| !s.trim().is_empty() && !s.chars().any(char::is_control))
        .ok_or_else(|| "Expected nonempty UTF-8 text without control characters.".into())
}

fn field(parts: &[String], value: OsString) -> Result<String, String> {
    if let [command, action, ..] = parts
        && matches!(
            (command.as_str(), action.as_str(), parts.len()),
            ("notes" | "app-notes", "create", 2 | 3) | ("daybook", "entry", 3)
        )
    {
        return value
            .into_string()
            .ok()
            .filter(|s| {
                !s.chars()
                    .any(|ch| ch.is_control() && !matches!(ch, '\t' | '\r' | '\n'))
            })
            .ok_or_else(|| "Expected UTF-8 note text.".into());
    }
    text(value)
}

pub fn parse(raw: Vec<OsString>, env_vault: Option<OsString>) -> Result<Action, String> {
    if raw.is_empty() {
        return Ok(Action::Help);
    }
    let mut args = raw.into_iter();
    let mut source = None;
    let mut app = app::Options::default();
    let mut fields = vec![];
    let mut sample = false;
    let mut name = None;
    let mut confirm = None;
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .filter(|s| !s.is_empty() && !s.to_string_lossy().starts_with("--"))
                .ok_or("An option needs a value.")
        };
        match arg.to_str() {
            Some("--help" | "-h") => return Ok(Action::Help),
            Some("--version" | "-V") => return Ok(Action::Version),
            Some("--json") => (),
            Some("--workspace") => once(&mut app.workspace, value()?.into())?,
            Some("--rune-dir") => once(&mut app.rune_dir, value()?.into())?,
            Some("--allow") => {
                let list = args
                    .next()
                    .and_then(|s| s.into_string().ok())
                    .filter(|v| !v.starts_with('-'))
                    .ok_or("Use --allow ID,ID with serve.")?;
                once(&mut app.allow, list)?;
            }
            Some("--read-only") if !app.read_only => app.read_only = true,
            Some("--discard-short") if !app.discard_short => app.discard_short = true,
            Some("--revision") => once(&mut app.revision, text(value()?)?)?,
            Some("--port") => once(
                &mut app.port,
                text(value()?)?
                    .parse()
                    .map_err(|_| "Use a port from 0 to 65535.")?,
            )?,
            Some("--vault") => once(&mut source, Source::Vault(value()?.into()))?,
            Some("--example") => once(&mut source, Source::Example)?,
            Some("--confirm") => once(&mut confirm, text(value()?)?)?,
            Some("--name") => once(&mut name, text(value()?)?)?,
            Some("--sample") if !sample => sample = true,
            Some("--") => {
                for v in args.by_ref() {
                    fields.push(field(&fields, v)?)
                }
            }
            Some(flag) if flag.starts_with('-') => {
                return Err("Unrecognized or repeated option.".into());
            }
            _ => fields.push(field(&fields, arg)?),
        }
    }
    let words = fields.iter().map(String::as_str).collect::<Vec<_>>();
    let Some((&command, params)) = words.split_first() else {
        return Err("Choose a command.".into());
    };
    if command == "help" {
        return Ok(Action::Help);
    }
    let init = command == "init" || words == ["knowledge", "init"];
    if (name.is_some() || sample) && !init || name.is_some() && sample {
        return Err("Use either --name NAME or --sample with init.".into());
    }
    let change = match words.as_slice() {
        ["knowledge", action, rest @ ..] => change(action, rest, sample, name)?,
        _ => change(command, params, sample, name)?,
    };
    if app.workspace.is_some() || app::is_command(command) {
        return app.parse(source, &words, change, confirm).map(Action::App);
    }
    if app != app::Options::default() {
        return Err("That option requires a workspace command.".into());
    }
    let source = source
        .or_else(|| {
            env_vault
                .filter(|p| !p.is_empty())
                .map(|p| Source::Vault(p.into()))
        })
        .ok_or("Choose --example, --vault DIR or set SAKINA_VAULT.")?;
    if let Some(change) = change {
        return match source {
            Source::Vault(path) => Ok(Action::Write(path, change, confirm)),
            Source::Example => Err(
                "The example graph is read-only. Use --vault DIR init --sample to make an editable copy.".into(),
            ),
        };
    }
    let query = match (command, params) {
        ("people", []) => Query::People,
        ("person", [id]) => Query::Person((*id).into()),
        ("timeline", []) => Query::Timeline(None),
        ("timeline", [id]) => Query::Timeline(Some((*id).into())),
        ("notes", []) => Query::Notes,
        ("show", [id]) => Query::Show((*id).into()),
        ("check", []) => Query::Check,
        ("suggestions", []) => Query::Suggestions,
        _ => return Err("Unknown command or wrong number of arguments.".into()),
    };
    if confirm.is_some() {
        return Err("Use --confirm only for a reviewed change.".into());
    }
    Ok(Action::Read(source, query))
}

fn change(
    command: &str,
    params: &[&str],
    sample: bool,
    name: Option<String>,
) -> Result<Option<Change>, String> {
    Ok(Some(match (command, params) {
        ("init", []) => Change::Init {
            sample,
            name: name.unwrap_or_else(|| "Me".into()),
        },
        ("add-person", [label]) => Change::AddPerson {
            name: (*label).into(),
        },
        ("link", [from, phrase, to]) => Change::Link {
            from: (*from).into(),
            relation: (*phrase).into(),
            to: (*to).into(),
        },
        ("review", [note, decision, rest @ ..]) => {
            let choice = match (decision.to_ascii_lowercase().as_str(), rest) {
                ("yes", []) => Choice::Yes,
                ("no", []) => Choice::No,
                ("later", []) => Choice::Later,
                ("edit", [phrase]) => Choice::Edit((*phrase).into()),
                _ => return Err("Use review NOTE yes, no, later or edit PHRASE.".into()),
            };
            Change::Review {
                id: (*note).into(),
                choice,
            }
        }
        _ => return Ok(None),
    }))
}
