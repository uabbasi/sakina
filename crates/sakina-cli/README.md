# Sakina CLI

Read and update a [personal knowledge graph](../../docs/personal-knowledge-graph/README.md) in a local Markdown folder. The desktop app and the CLI use the same Rust reader and editor. Each invocation reads the current files. You can edit a note in Obsidian between commands.

## Try the fictional example

From the repository root, run the following commands. The first command builds the standalone binary without launching the app.

```sh
cargo build --locked -p sakina-cli
./target/debug/sakina --example people
./target/debug/sakina --example person "Sam Rivera"
./target/debug/sakina --example timeline "Sam Rivera"
./target/debug/sakina --example suggestions
```

Sam's profile shows the school connection and the incoming parent connection. The question about Robin teaching Sam appears under suggestions and stays out of the profile until you confirm it. Sam's timeline lists mentions without attributing the owner's measurements to Sam.

To use `sakina` from your shell, run `cargo install --locked --path crates/sakina-cli`. The remaining examples assume the installed binary is on your path.

## Choose a folder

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

Every write follows the same two steps. Run the command to review it. Repeat it with `--confirm DIGEST` only if you accept that preview. An intervening edit can invalidate a digest. Read the new preview before confirming again.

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

```sh
sakina --json --example people
sakina --json --vault ./practice check
```

`--json` writes a single object with `version` set to 1 and a `command` field. Lists use the command name as the array key. A profile returns `person` and `connections`. Each connection includes the target note summary, source and line. A timeline returns `person` and `timeline`. The `show` command returns `note`. A change returns `vault`, `summary`, `digest` and `applied`. A review also includes the suggestion and its supporting references. Always present the summary to the person making the decision before using a digest.

Exit code 0 means success. Code 1 means an operation failed or `check` found issues. Code 2 means invalid usage. A completed check writes its report, including `valid` and `issues`, to stdout even when issues exist. Other failures write an error to stderr and leave stdout empty.
