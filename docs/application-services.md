# Sakina on the web and in a terminal

## Rune in the browser

In the packaged Mac app, choose **Settings → General → Open in browser**. Sakina opens your default browser on this Mac. You can quit the desktop app once the tab is open. While that app is running, **Stop browser access** ends its session. Closing the tab or suspending it for three minutes lets the local helper shut down. A disconnected tab may still display data. Save your work first.

Rune WebAssembly draws the interface and handles the cursor, selection and typing in the browser. A separate Rust process reads and writes the same local files as the native app. The tab starts in the saved mode and uses the workspace appearance setting. Switching tabs within Sakina leaves the saved default alone.

| Mode | Browser preview |
|---|---|
| Notes | Search across local Markdown and connected Apple Notes, filter by source, create local notes and edit supported originals |
| Tasks | Add, complete and reopen tasks |
| Learning | Add and complete study tasks, see saved upcoming assignments |
| Health | Record a mood and optional reflection, see recent check-ins |
| Money | Record expenses by category and set a monthly budget |

Choose **Refresh** for changes from another client. Writes check the workspace revision. If a note changed elsewhere, refresh with the draft open and choose **Save a copy** to keep both. Drafts are local to each client and do not survive closing or reloading the tab. A tab in the sample tour gets disposable sample data.

Opening or refreshing Notes loads the local notebook. On the signed Mac build, Sakina also reads Apple Notes in the background if you already connected it. Local files remain available during the read. Locked and deleted notes are excluded. Supported edits go back to the original. Use **Open in Apple Notes** for complex formatting, shared notes or attachments. If the Mac cannot read Notes, open Apple Notes and choose **Retry Notes**. Manage the connection in Sakina’s Mac settings.

Use the native app for external vaults, other provider connections, rich editing and device actions. No account tokens go to the tab. Only use trusted browsers and build products. The host listens on this computer only and checks a private session key stored in the tab for reloads. Anyone with the link and local access can use the session. The server also checks enabled plugins and read-only grants.

### Run from source

Install Bun and run `rustup target add wasm32-unknown-unknown`. The build installs wasm-bindgen CLI 0.2.130 under the build directory if missing. Press Ctrl+C to stop a CLI server started with `--workspace` or `--example`.

- `scripts/rune-web.sh --mac` uses the signed build installed in `~/Applications` and opens the Mac workspace without a desktop window. Requires jq. Close the tab to let the server expire. Rebuild and install the Mac package to try source changes.
- `scripts/rune-web.sh --workspace /absolute/path` prints a private link. Add `--read-only` to disable writes, or `--allow notes` to grant only Notes.
- `scripts/rune-web.sh --example` uses temporary sample data.

## Standalone CLI and its file server

The remaining sections describe the CLI and the HTML client served by `sakina serve` without `--rune-dir`. Both clients use the same Rust service.

For the proposed invite-only hosted version, see the [GCP launch plan](gcp-launch.md).

## Home and recovery

Start with `sakina --workspace DIR home` or open Home in the browser. Choose a primary activity with `sakina --workspace DIR mode notes` (or `tasks`, `learning`, `health`, `money`). The native app, local web app and CLI remember the choice in the same workspace. Separate devices keep their own preferences and records.

| Mode | Commands after `sakina --workspace DIR` |
| --- | --- |
| Notes | `daily "What mattered today"` appends to today’s Markdown note |
| Tasks | `tasks add "Book train"`, `focus start TASK_ID`, `focus pause`, `focus resume`, `focus stop`, `tasks done TASK_ID` |
| Learning | `assignment "Practice Spanish greetings"` saves a study task. Append `due 2027-01-08` for a deadline. |
| Health | `daybook entry good "A quiet evening" reading` saves a mood and activity |
| Money | `budget 1200` sets the monthly limit in USD. `expense Groceries 42.75` records an expense. `home` shows the remaining budget, `finance` shows the ledger and `budget off` removes the limit. |

Open **Privacy and recovery** or run `privacy` to review access. Plugin changes affect the whole workspace. Restricted web sessions open an allowed page and cannot load Home, switch modes or read private history. Read-only sessions cannot change data.

For a note in the built-in Markdown folder, open **Version history** or run `history "Garden.md"`. Choose **Recover as new note** and save, or run `recover "Garden.md" 1`. The newest previous edit is version 1. The original file stays in place. Up to ten earlier edits stay in local workspace files, subject to size limits. This requires the original note to still exist. Use the native app for [encrypted backups and restore](privacy.md).

## Daybook

Open **Daybook** in the sidebar or **More → Daybook** on a phone. **Timer** shows your fasting plan and week. Use **Mood** for check-ins and goals, **Log** for fasts and weight, and **Trends** for summaries.

In the native app, open the sliders at the top right of Daybook. **Daybook settings** previews Daylio CSV, Zero CSV or a Daybook JSON backup before saving on this device. Select a matching Daylio ZIP alongside the CSV to include supported backup metadata.

The legacy Zero importer uses the device time zone. It reads the start date as month/day/year, uses the exact start and end clocks, and uses whole hours to resolve overnight fasts. It skips overlapping, future, ambiguous or inconsistent intervals. Zero omits goals, so these fasts use the Daybook target selected at import for comparison. Your source files stay unchanged.

## Ask about your day

In Rune on Mac, iPhone and Android, type a question in Chat or Search and choose **Answer on this device**. In the browser open **Chat**. In the CLI try `sakina --example ask "What should I prepare for today?"`. These lookups use the same rules and run locally. They do not call a model or add to AI activity. Model conversations still use the explicitly reviewed source.

Day questions show up to five events starting on that local date, five open tasks due that day and relevant passages for the first event when prep is enabled. Live provider data is only available to connected native apps. The separate paired browser can read a single shared note excerpt with permission. Its note grant does not include the calendar.

Note answers quote the matching text and show its line and file edit date when available. Different explicit values for fields such as deadline, time or room prompt you to compare the entries. An edit date cannot establish which entry is correct. Unstructured disagreements may go undetected.

The `ask` service returns the original passage array unless the caller requests `"grounded": true`. CLI `ask` requests the structured answer with `summary`, `scope` and `sources`.

## Try the standalone file server

From the Sakina repository, run

```sh
cargo run --locked -p sakina-cli -- --example serve
```

Open the private link in your browser on the same computer. Try **Today → Add to plan**, create a note, find a passage in **Chat**, or open **Knowledge graph → Review**. The fictional day uses a fixed time. The example writes to a temporary directory and removes it on normal shutdown. Use fictional data only. A crash or forced exit can leave temporary files behind. Press Ctrl+C to stop.

To keep changes, start with two new private directories. A workspace holds your app data. The optional second directory holds your Personal Knowledge Graph.

```sh
cargo build --locked -p sakina-cli
mkdir -m 700 Workspace Graph
./target/debug/sakina --workspace Workspace --vault Graph serve
```

In a second terminal, run

```sh
./target/debug/sakina --workspace Workspace tasks add "Print a map"
./target/debug/sakina --workspace Workspace plugins disable notes
./target/debug/sakina --workspace Workspace plugins enable notes
```

Watch the browser for changes. If you are editing when a change arrives, Sakina warns you before refreshing. Copy any draft you want to keep before choosing **Refresh now**. A revoked page closes even if you have a draft. See the [full CLI guide](../crates/sakina-cli/README.md) for the commands and JSON output.

Today puts current and upcoming events in local time before the task list on a phone. It shows saved headlines only when available. Use **View sources** for the full list. The web app never fetches publisher pages or exposes article links. In the Mac app, choose **Settings → Sources → Headlines** to review an RSS file or choose a publisher. Saving a file replaces the previous file import.

## What each plugin does

| Page | Available in the browser and CLI | Needs |
| --- | --- | --- |
| Today | Choose **Open guide** for a single planning decision and an optional prep note. **Reserve 15 min** saves a block to the Sakina plan. **Only 5 min** can find a matching unchecked item in the prep note using local search when Chat is enabled. It leaves the plan unchanged. With no planned block or upcoming event, choose a five-minute start from up to three open tasks. **End guide** returns to Today. See the day plan, remaining schedule, due tasks, meeting passages and up to three saved headlines. Accept, remove, dismiss and restore proposed blocks. | Tasks and Sources. Meeting passages also require Notes. |
| Tasks | Add tasks, include due dates, complete or reopen them. | Local task file |
| Notes | Browse and create Markdown notes. Edit existing files in your preferred editor. | Local Notes folder |
| Chat | Read answers with file and line references. Ask what to prepare today or tomorrow. | Notes, plus Today when enabled |
| Daybook | Record mood, activities, goals, weight and fasts. Review entries and history. | Local journal |
| Finance | Inspect spending, transactions, balances, holdings and lots. | Saved financial records |
| Sources | View saved calendar, assignments, cards, news and reading. | Saved source records |
| Knowledge graph | Browse people, notes, connections and suggestions. Preview Markdown changes, then decide whether to save. | Explicitly selected separate folder |
| Settings | Change plugin preferences. Browser appearance is local to the tab. | Always available |

**Settings → Plugins** controls the pages available in the workspace. Turning off a plugin leaves its records intact. Dependent plugins pause and resume when their requirements return. The native apps show controls for pages they support. The native graph editor is on macOS and Linux. The preview keeps existing native device permissions, backup jobs, phone grants and integrations separate from these choices.

The browser reads saved information. Use the native app for provider sign-in and refresh, imports, backup, paired phones, AI model settings, richer journal editing and device features. Chat on the web searches local passages. It sends no prompts to a model. This release adds no device sync or background assistant.

## Choose what a tab can do

- The default session can use every enabled plugin and change plugin preferences. Run `serve --read-only` to block all writes.
- Run `serve --allow tasks,notes,ask` to allow only those plugins. An allowlist also blocks plugin management. Add `--read-only` to prevent changes. Include every dependency. For example, `--allow today,tasks,sources` excludes meeting passages.
- The private link works until the server stops. Anyone who gets it and can reach the listener has the session's access. Avoid sharing terminal output, screenshots, history or the link. The browser removes the token from the address bar and stores it in the tab for reloads. Stop the server to invalidate existing links. Close the tabs to clear the displayed data.
- The server listens only on IPv4 loopback. Keep it there. No remote access, proxy or hosting configuration is needed. This is separate from the native paired phone service.

## Files and edits

Use a copy of a Rune file workspace for evaluation. The service reads `workspace.json`, `features.json`, `Notes/Sakina Tasks.md` and ordinary notes under `Notes/`. Empty directories work. Use the native app for SQLite or a separately configured notes location. A path or bookmark stored in a workspace cannot grant the browser access to an external folder. The graph lives in a separate Markdown tree selected with `--vault`. Graph content stays out of ordinary Notes and Chat. See the [graph guide](personal-knowledge-graph/README.md).

Reads return a revision. Edits require the revision the client saw. If a file changes first, reload and check the latest data. A graph edit also requires the digest from its preview. These checks help clients take turns. They cannot merge simultaneous edits by independent filesystem tools. In the native app use **Reload local data** after another client changes your workspace.

## Application interface v1

The CLI and HTTP host call `sakina_service::Service` in process. The host chooses paths and maximum permissions at startup. A browser cannot supply either. `sakina --json --example serve` prints a JSON startup line containing the private URL and protocol version. Protect it like a password.

Use `POST /api` with `Authorization: Bearer <token>` and `Content-Type: application/json`. The body must have a known length up to 1 MiB. Read `settings` first for plugin metadata, method names, effective availability, graph presence, time zone and read-only status.

```json
{"method":"settings"}
```

Successful calls return `{"data":…,"revision":"…"}`. Pass the returned revision for each edit. For example,

```json
{"method":"tasks.add","params":{"title":"Print a map"},"revision":"<last revision>"}
```

A successful edit returns the updated view. An error returns `{"error":"…"}`. On HTTP 401 open the current private link. On HTTP 409 inspect the message, reload and review the change. If the connection drops during an edit, inspect the workspace before retrying. Never automatically repeat a write.

An authenticated `GET /events` streams only revision notices and keepalives. The web app uses streaming fetch to send the authorization header. An update prompts a fresh authorized read. Reconnecting can skip intermediate states. Clients should treat revisions as opaque strings.

For adding a feature, see the [plugin and module guide](modules.md).

## Test the browser

The web client uses plain HTML, CSS and JavaScript embedded in the binary. Only the browser tests need Node, Playwright Core and Chrome. From the repository root on Linux, run

```sh
cargo build --locked -p sakina-cli
npm install --ignore-scripts --prefix target/web-test playwright-core@1.66.1
NODE_PATH="$PWD/target/web-test/node_modules" node scripts/test-web.mjs
```

Set `CHROME` for a different browser executable or `SAKINA_CLI` for a different build. The tests launch headless Chrome, use fictional data and exercise desktop and phone layouts, edits, access limits and concurrent CLI changes.
