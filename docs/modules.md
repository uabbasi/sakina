# Publish a Sakina module

For a native integration that reads personal context or calls a model, follow the [model routing rules](model-routing.md#how-native-integrations-preserve-privacy). Installing a module does not grant access to a model.

## What ships with Sakina

| Where it belongs | Decision rule | Examples |
| --- | --- | --- |
| Core | A first session, safe access to saved work or recovery depends on it. Works offline without setup. | Capture, Markdown files, editing, search, links, permissions and recovery |
| Built-in connection | A common source needs app-managed credentials or device permissions. Ship the controls with the app and wait for the person to connect. | Google on macOS and Linux under **Settings → Connections**, Apple on supported devices |
| Downloadable plugin | An author can add a workflow with existing permissions and operations, and the user can remove it without losing records. | Obsidian routes quick notes to `Inbox/`. Study overview adds assignment and task counts. |

Keep privileged operations in reviewed app code. A new service that needs credentials requires a reviewed adapter before a plugin can build on its data. Installing a package can never grant account access. A broken plugin list must leave built-in connections available.

Built-in pages can use the internal feature registry for visibility and dependencies. They ship with Sakina. For the meaning of a record, see the [personal information model](ontology.md).

The lifecycle draws on Home Assistant's [integration manifests](https://developers.home-assistant.io/docs/creating_integration_manifest/) and [configuration entries](https://developers.home-assistant.io/docs/config_entries_index/). A module declares its capabilities. The host owns setup, grants, enablement and rendering. Each Sakina workspace keeps its own installation state.

## Publish a downloadable plugin

See the [publisher guide](../plugins/README.md), [schema](../plugins/plugin.schema.json) and [sample catalog](../plugins/catalog.json). Install a package through **Settings → Plugins → From link…** or **Choose plugin file**. Downloads happen on request. The native app validates the JSON and asks for approval before installation. Publisher names are self-reported.

API 2 lets authors combine a Markdown capture folder with optional Today counts. The host owns the folder picker and file operations. A new destination requires fresh setup. Keep device permissions separate from package approval. The web and CLI cannot directly grant these capabilities. API 1 card packs still work.

## Add a built-in page plugin

Use a card pack for a declarative set of counts. To contribute a new page or operation, submit a reviewed Rust change with tests. Sakina compiles built-in plugins into the app. Dropping a manifest into a folder cannot install executable code or create an API method.

1. Choose a stable, unique ID and plain-language title. Register it in [the plugin catalog](../crates/sakina-modules/src/features.rs). Declare required plugins, read methods and write methods separately. Keep dependencies acyclic. Each method belongs to one plugin. Include a read with the same name as the plugin so the service can refresh after a save.
2. Put business rules in a reusable Rust library. Implement the [service adapter](../crates/sakina-service/src/domain.rs) using named parameters and explicit output fields. Keep credentials, private provider identifiers and local paths out of the result. Read optional data only when its plugin is available.
3. Update the [service](../crates/sakina-service/src/lib.rs) for the plugin's storage, revision inputs, authorization and conditional writes. Keep paths and grants under host control. Add a new storage provider through the existing storage traits. Document format changes, migration and how to disable the feature without deleting records.
4. Register the page on supported native platforms, the web view and CLI commands. Use the same ID throughout. Include empty, read-only, error and revoked states. Settings must stay available when every plugin is off. Render user text as text. Require review for changes to the graph.
5. Test denied calls directly, including missing dependencies, read-only writes and stale revisions. Verify that disabled records stay out of other pages, search results and change notices in limited sessions. Test reopen with native and CLI clients. Include synthetic examples, desktop and narrow browser coverage and the supported platforms in the pull request.
6. Run `scripts/rune-check.sh` on a supported desktop test host and the [browser checks](application-services.md#test-the-browser). Update the feature table and command reference with the required data, capabilities and limitations.

The registry stores the workspace's disabled IDs in version 1 of `features.json` through the selected storage provider. Configuration changes use conditional replacement. A session can further narrow access. A plugin preference never supplies a new device, network or phone grant.

## Publish a card pack

1. Copy [the example](../examples/modules/week-in-review.json). Choose a stable reverse-domain ID under a domain you control. Use lowercase ASCII segments starting with a letter, then letters, digits or underscores. Reserve `org.sakina` and its descendants for the host. IDs and labels are limited to 96 UTF-8 bytes. The host checks syntax, without verifying publisher identity.
2. Set `api` to 1 and `version` to a positive 32-bit unsigned integer. Include a plain title and one to eight cards. Use JSON objects for the manifest and each card. A card contains only the string fields `label` and `kind`. Keep the entire UTF-8 JSON file within 16 KiB. Avoid control characters and directional overrides.
3. Validate offline. The [JSON Schema](module.schema.json) helps editors. The Rust validator also enforces byte limits and safe labels.

```sh
cargo run --locked -p sakina-modules --example validate -- examples/modules/week-in-review.json
cargo run --locked -p sakina-app
```

4. In a test workspace, open **Settings → Plugins → Choose plugin file**. Review the ID, version and every count. Select **Install plugin**. Check Today, restart, disable and re-enable the module. The fictional day has no installation authority.
5. Publish the JSON with a short description of each count, version history, supported API and a synthetic example. To update, retain the ID and increase the version. Every new version requires fresh approval of exactly its requested kinds. The registry rejects a downgrade or a repeated version. To roll back a faulty card pack, disable it and publish the previous contents with a higher version.

### Counts available in API 1

| Kind | Meaning |
| --- | --- |
| `task` | All tasks in the current Markdown task file, including completed tasks |
| `calendar_event` | Events saved from imported calendars, across the saved range |
| `fast` | Journal fasting sessions including a running fast |
| `weight` | Recorded weight samples |
| `goal` | Unarchived journal goals |
| `journal_entry` | Journal entries, counted once per entry |
| `assignment` | Saved Canvas assignments across courses, including past deadlines |
| `balance` | Saved local USD account snapshots, one per account and date |

[Course and ledger example](../examples/modules/course-and-ledger.json) shows how linked records work. Assignment and balance projections validate their course and account references privately. The cards receive only counts. A balance count never represents money. Finance uses the account label when an import omits its identifier. Two accounts with the same label can therefore be ambiguous. Supply stable account IDs whenever possible. The graph uses opaque account numbers scoped to a single projection. An empty key after import or duplicate account and date makes the count unknown.

Counts apply to the selected workspace and follow a change of vault. Do not label an all-time count as weekly or an inventory as remaining work. Task counts refresh on focus and the minute tick. An unreadable task file or missing coverage appears as unknown. A covered empty source returns zero. Saving an empty Google Calendar snapshot records zero events even before you confirm availability for scheduling. Counts can be sensitive on a shared screen.

The manifest cannot execute code, fetch a URL, select a file, write a record, receive credentials or read text. Sakina builds an in-memory index of the requested kinds, checks grants and renders the values itself. Disabling an installation stops its cards and requests. Its saved configuration remains available until you select **Remove plugin**. Removing it leaves the source records untouched. A damaged catalog disables module access independently of the journal. API 1 supports one installation per ID per workspace.

## Contribute a trusted source adapter

A compiled adapter runs with application privileges and requires code review. It is a separate Rust crate with a host-owned setup screen. Follow [sakina-sources](../crates/sakina-sources) for parsers and [sakina-google](../crates/sakina-google) for a session-bound connector.

1. Define a provider ID, instance scope, supported kinds, identity mapping, units, clock rules and coverage boundary. Describe read and write authority separately. Distinguish disconnected, empty, partial, stale and failed results. Specify what happens when an account is removed.
2. Parse bounded input into domain values. Keep network and platform permissions in the host. Request only the selected scopes. Keep secrets out of manifests, graph keys, backups, logs and examples. Drop pending work and credentials on disconnect. Never auto-send a draft.
3. Stage a preview. Validate a complete batch and show counts and replacement scope. Apply after confirmation against the previously read version. Leave unrelated providers intact. Never treat a failed fetch as an empty replacement.
4. To expose a count, implement the trusted projection in [ui/modules.rs](../crates/sakina-app/src/ui/modules.rs). Check availability and the requested kinds before accessing records. Validate through `Graph`. Add the kind to `SUPPORTED` only after privacy review. Regenerate the schema. Preserve unknown when projection fails.
5. Test offline with synthetic fixtures for duplicates, edits, stale links, denied access, account changes, empty responses, malformed data, concurrent saves and restart. Add a real host test for each platform-specific capability. Include migration and rollback notes.

## Supply storage

Implement [Storage](../crates/sakina-storage/src/lib.rs) for one namespace per workspace. The host injects `Arc<dyn Storage>`. The workspace, local module catalog and assistant activity use independent keys. Backends treat values as opaque bytes. The folder, SQLite and in-memory implementations share contract tests.

- `read(key)` returns missing, a complete value (including empty bytes), or an error. Reject traversal, hidden names and invalid keys. Apply size bounds before reading untrusted bytes.
- `replace(key, expected, new)` compares exact prior bytes. `None` means create only. A mismatch must leave the existing value intact. Serialize competing writers and publish each complete document atomically. Never silently retry with an updated expectation.
- The transaction boundary is one key. There is no multi-key transaction. For a multi-file import, stage immutable copies in a new folder, verify them, then publish one workspace pointer. Preserve the original data. File locks coordinate cooperating writers. External editors may still race a filesystem rename.
- Implement `Vault` separately to provide task reads, conditional task saves, note enumeration and create-only note writes. Match the folder provider’s exclusions and bounds. A notes folder selection conveys no permission to read the app store or share a vault with a phone. Keep OS folder access and staging in the host.
- The Obsidian integration uses the writable folder provider. A provider can implement `Vault::save_inbox` for one Markdown file per capture. Verify the exact bytes before acknowledging a save and reject conflicts on retry. The optional `file_inbox` moves a checked note without overwriting another file. The default implementations report unsupported operations.
- Implement `VaultProvider` to supply the default notes collection. Give `location` a distinct, stable path for consent checks and have `open_default` reopen that collection. The host injects this provider separately through [State::with_providers](../crates/sakina-app/src/workspace.rs). External folder grants and reviewed imports always open their own folder. The host retains the provider when a user returns from an example or disconnects a folder. A file-based import requires an empty local directory.
- Run `cargo test --locked -p sakina-storage --all-features` and the app tests with the provider injected. Exercise two independently opened handles, an interrupted write, stale expectations, missing versus empty values, corruption and restart. Describe durability, permissions and recovery in the provider documentation.

The desktop and mobile previews use plaintext application storage. A module is never handed either storage trait. Adding a storage backend does not extend a module's grants.

### Try a different provider

The optional SQLite provider stores the same documents in a strict table. It starts an immediate transaction before comparing the previous value. The database lives in a separate SQLite workspace with its own Notes folder. Selecting this option does not convert, copy or supersede your normal workspace. Keep using the flag to reopen the same data.

```sh
cargo run --locked -p sakina-app --features sqlite -- --sqlite
cargo test --locked -p sakina-storage --features sqlite
```

The iOS host refuses this flag even if the feature is compiled. It uses file protection on individual documents. Other builds require the feature to accept the flag. Apple hosts keep the AI activity file in a separate directory excluded from system backups, including in SQLite mode. The Android native widget bridge uses only the default folder workspace.
