# Sakina CLI

Use Sakina from a terminal, run the local browser app, or read and update a [personal knowledge graph](../../docs/personal-knowledge-graph/README.md) in a local Markdown folder. The desktop app and the CLI use the same Rust reader and editor. Each invocation reads the current files. You can edit a note in Obsidian between commands.

## Try the fictional example

From the repository root, run the following commands. The first command builds the standalone binary without launching the app.

```sh
cargo build --locked -p sakina-cli
./target/debug/sakina --example today
./target/debug/sakina --example tasks
./target/debug/sakina --example people
./target/debug/sakina --example person "Sam Rivera"
./target/debug/sakina --example timeline "Sam Rivera"
./target/debug/sakina --example suggestions
```

Sam's profile shows the school connection and the incoming parent connection. The question about Robin teaching Sam appears under suggestions and stays out of the profile until you confirm it. Sam's timeline lists mentions without attributing the owner's measurements to Sam.

To use `sakina` from your shell, run `cargo install --locked --path crates/sakina-cli`. The remaining examples assume the installed binary is on your path.

## Open the browser app locally

```sh
sakina --example serve
sakina --example serve --read-only --allow tasks,notes,ask
```

Run one command at a time. Open the private URL printed in your terminal. The server listens on 127.0.0.1 and asks the OS for an available port. Use `--port 8765` to choose a fixed port. Keep the session URL out of logs, screenshots and shared messages. Stop the server with Ctrl+C. The example starts fresh with each invocation. Use one running server session to try several edits to that example.

To keep your changes, choose an existing local folder. The following commands create and use a practice workspace.

```sh
mkdir ./Workspace
sakina --workspace ./Workspace tasks add "Prepare a map"
sakina --workspace ./Workspace notes create "Map" "Compare the two routes."
sakina --workspace ./Workspace ask "routes"
sakina --workspace ./Workspace serve
```

`--workspace` selects the directory for Sakina's file-backed workspace. It uses local `workspace.json`, plugin settings and the default `Notes` folder. Use the native app for SQLite workspaces or notes stored in a separately configured location. Choose a private directory. Shell history can include command arguments, and output can include private notes.

`--read-only` prevents changes. `serve --allow ID,ID` limits the server session to the listed plugins and disables plugin management for that session. Include each dependency explicitly. For example, `--allow today,tasks,sources` grants the dependencies of Today. `--allow ""` exposes no plugins. Omitting `--allow` uses the workspace's enabled plugins. To change persistent settings, use `plugins enable ID` or `plugins disable ID`. Disabling a dependency also blocks the plugins that need it.

## Use workspace commands

Each command below follows `sakina --workspace ./Workspace`. Use `--example` instead to try a command on disposable data. Workspace edits save immediately except for knowledge graph changes, which require a separate confirmation.

| Command | Result |
| --- | --- |
| `settings` or `plugins list` | See the enabled plugins, required dependencies and permissions |
| `today` | See the proposed plan, coverage, calendar and relevant notes |
| `today accept ID START_MS` or `today dismiss ID START_MS` | Act on the displayed task and time. Omitting both arguments uses the current suggestion. |
| `today remove ID`, `today restore`, `today prepare` | Remove a scheduled block, restore dismissed choices or prepare the daily brief |
| `today hide-prep`, `today show-prep` | Hide or restore meeting passages for the next event |
| `tasks`, `tasks add TITLE`, `tasks done ID`, `tasks reopen ID` | Manage local tasks using IDs from the task list |
| `notes` or `notes create TITLE BODY` | Read or create local notes. Use `--example app-notes` for the example workspace since `--example notes` lists Markdown graph notes. |
| `ask QUERY` | Search local passages |
| `daybook` | See journal entries and available mood and activity names |
| `daybook entry MOOD [NOTE [ACTIVITY ...]]` | Record a check-in with optional activities |
| `daybook goal ACTIVITY [weekly TIMES [TITLE]]` | Add a goal. The default is daily. A schedule can use daily, weekly or monthly. |
| `daybook weight KG`, `daybook start HOURS`, `daybook stop` | Log weight or manage a fast. Stopping a fast under 10 hours discards it and requires `--discard-short`. |
| `finance`, `sources` | Read local financial records or saved events, coursework and reading |
| `knowledge`, `knowledge show ID` | Inspect a separately selected Markdown graph |

For a workspace or server session, attach a Markdown graph explicitly with `--vault`. Choose two independent folders. The service ignores `SAKINA_VAULT`. Graph edits follow the preview and confirmation rules below. Use the note IDs from `knowledge` when specifying connections or reviews.

```sh
mkdir ./Graph
sakina --workspace ./Workspace --vault ./Graph knowledge init --sample
sakina --workspace ./Workspace --vault ./Graph knowledge init --sample --confirm DIGEST
sakina --workspace ./Workspace --vault ./Graph knowledge
sakina --workspace ./Workspace --vault ./Graph serve --read-only
```

## Choose a standalone Markdown folder

Select a directory with `--vault DIR` or set `SAKINA_VAULT`. The explicit option wins. `--example` reads only the built-in sample. Commands never default to your working directory or a previously opened app folder.

Markdown and review history are readable by anyone with folder access. Choose a local, private folder outside sync services for sensitive information. The CLI runs offline. Avoid putting sensitive names or output into shared shell history or logs.

To try edits in a new folder, start with an empty directory.

```sh
mkdir ./practice
export SAKINA_VAULT="$PWD/practice"
sakina init --sample
```

The last command **only previews** the change. Check the destination and summary. To save, replace `DIGEST` below with the value printed by that preview.

```sh
sakina init --sample --confirm DIGEST
sakina check
sakina notes
```

For a blank graph, use `sakina init --name "Alex"` in a separate empty folder. Omitting the name uses Me. Existing Markdown folders can be read directly without running init.

## Find a note or connection

| Command | Result |
| --- | --- |
| `sakina people` | Names and paths for people. Use `--json` for IDs. |
| `sakina person "Sam Rivera"` | Authored text and relationships in both directions with source lines |
| `sakina timeline` | Dated notes for the owner |
| `sakina timeline "Sam Rivera"` | Dated references to Sam. A mention alone does not imply participation. |
| `sakina notes` | Note list, including history and open reviews |
| `sakina show "Harbor School"` | The school note with incoming connections to Robin and Sam |
| `sakina show "Travel fund"` | One note, including its visible balance history |
| `sakina suggestions` | Pending questions and supporting evidence |
| `sakina check` | Counts and issues with file and line locations |

Use a name, unique alias, relative note path or note ID. If a name is ambiguous, choose a path or ID from `sakina --json notes`. An ID based on a path can change after a rename. Reading a note never adds an ID.

## Preview and save one change

Every Markdown graph write follows the same two steps. Run the command to review it. Repeat it with `--confirm DIGEST` only if you accept that preview. An intervening edit can invalidate a digest. Read the new preview before confirming again.

```sh
sakina add-person "Nora Lee"
sakina add-person "Nora Lee" --confirm DIGEST
sakina link Me "Friend of" "Nora Lee"
sakina link Me "Friend of" "Nora Lee" --confirm NEW_DIGEST
```

Write each connection once. Sakina derives the reverse view. Run `sakina --help` for supported phrases.

For a suggestion, use the review note's ID from `sakina suggestions`. Pick **one** of these alternatives. Each command previews the choice.

| Command | Meaning |
| --- | --- |
| `sakina review ID yes` | Accept the proposed connection |
| `sakina review ID edit "Friend of"` | Replace the proposed phrase before accepting |
| `sakina review ID no` | Decline and suppress the same proposal |
| `sakina review ID later` | Leave the question open |

## Machine output

Workspace requests return `version`, `command` (the service method), `revision` and `data`. For example, `sakina --json --workspace ./Workspace tasks` returns a task array in `data`. Supply the returned `revision` as `--revision REV` on a write to reject changes since that read. When omitted, the CLI checks against a fresh snapshot. If the workspace changes, read it again before retrying. Times use Unix milliseconds and currency values use decimal strings.

`sakina --json --example serve` writes a startup object with `version` and the private `url`. The process then serves requests until stopped.

Standalone Markdown commands retain their own output format.

```sh
sakina --json --example people
sakina --json --vault ./practice check
```

`--json` writes a single object with `version` set to 1 and a `command` field. Lists use the command name as the array key. A profile returns `person` and `connections`. Each connection includes the target note summary, source and line. A timeline returns `person` and `timeline`. The `show` command returns `note`. A standalone Markdown change returns `vault`, `summary`, `digest` and `applied`. A review also includes the suggestion and its supporting references. Always present the summary to the person making the decision before using a digest.

Exit code 0 means success. Code 1 means an operation failed or `check` found issues. Code 2 means invalid usage. A completed check writes its report, including `valid` and `issues`, to stdout even when issues exist. Other failures write an error to stderr and leave stdout empty.
