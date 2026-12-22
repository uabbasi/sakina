use sakina_graph::{Change, Choice};
use std::{ffi::OsString, path::PathBuf};

pub const HELP: &str = r#"sakina · Local personal knowledge graph

Usage
  sakina [--json] [--vault DIR | --example] COMMAND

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
is read-only. To save a preview, repeat the command with --confirm DIGEST.
Use --json for machine-readable results on stdout and errors on stderr.

Examples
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

pub fn parse(raw: Vec<OsString>, workspace: Option<OsString>) -> Result<Action, String> {
    if raw.is_empty() {
        return Ok(Action::Help);
    }
    let mut args = raw.into_iter();
    let mut source = None;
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
            Some("--vault") => once(&mut source, Source::Vault(value()?.into()))?,
            Some("--example") => once(&mut source, Source::Example)?,
            Some("--confirm") => once(&mut confirm, text(value()?)?)?,
            Some("--name") => once(&mut name, text(value()?)?)?,
            Some("--sample") if !sample => sample = true,
            Some("--") => {
                for v in args.by_ref() {
                    fields.push(text(v)?)
                }
            }
            Some(flag) if flag.starts_with('-') => {
                return Err("Unrecognized or repeated option.".into());
            }
            _ => fields.push(text(arg)?),
        }
    }
    let words = fields.iter().map(String::as_str).collect::<Vec<_>>();
    let Some((&command, params)) = words.split_first() else {
        return Err("Choose a command.".into());
    };
    if command == "help" {
        return Ok(Action::Help);
    }
    if (name.is_some() || sample) && command != "init" || name.is_some() && sample {
        return Err("Use either --name NAME or --sample with init.".into());
    }
    let source = source
        .or_else(|| {
            workspace
                .filter(|p| !p.is_empty())
                .map(|p| Source::Vault(p.into()))
        })
        .ok_or("Choose --example, --vault DIR or set SAKINA_VAULT.")?;
    let write = |change| match &source {
        Source::Vault(path) => Ok(Action::Write(path.clone(), change, confirm.clone())),
        Source::Example => Err(
            "The example is read-only. Use --vault DIR init --sample to make an editable copy."
                .into(),
        ),
    };
    let query = match (command, params) {
        ("people", []) => Query::People,
        ("person", [id]) => Query::Person((*id).into()),
        ("timeline", []) => Query::Timeline(None),
        ("timeline", [id]) => Query::Timeline(Some((*id).into())),
        ("notes", []) => Query::Notes,
        ("show", [id]) => Query::Show((*id).into()),
        ("check", []) => Query::Check,
        ("suggestions", []) => Query::Suggestions,
        ("init", []) => {
            return write(Change::Init {
                sample,
                name: name.unwrap_or_else(|| "Me".into()),
            });
        }
        ("add-person", [label]) => {
            return write(Change::AddPerson {
                name: (*label).into(),
            });
        }
        ("link", [from, phrase, to]) => {
            return write(Change::Link {
                from: (*from).into(),
                relation: (*phrase).into(),
                to: (*to).into(),
            });
        }
        ("review", [note, decision, rest @ ..]) => {
            let choice = match (decision.to_ascii_lowercase().as_str(), rest) {
                ("yes", []) => Choice::Yes,
                ("no", []) => Choice::No,
                ("later", []) => Choice::Later,
                ("edit", [phrase]) => Choice::Edit((*phrase).into()),
                _ => return Err("Use review NOTE yes, no, later or edit PHRASE.".into()),
            };
            return write(Change::Review {
                id: (*note).into(),
                choice,
            });
        }
        _ => return Err("Unknown command or wrong number of arguments.".into()),
    };
    if confirm.is_some() {
        return Err("Use --confirm only for a reviewed change.".into());
    }
    Ok(Action::Read(source, query))
}
