# Building on the Personal Knowledge Graph

The [reader and editor](../../crates/sakina-graph/src/lib.rs) operate on a complete set of Markdown files. The desktop app and [CLI](../../crates/sakina-cli/README.md) are clients. Both reopen files on refresh. No database, model, network or account is needed. Keep a new provider independent of the UI. Use [Sakina modules](../modules.md) for module registration.

## Current scope

The preview reads one folder at a time on Mac and Linux. A user can inspect notes, people, connections, mentions, dates, a question and its evidence. Changes cover initialization, creating people, linking notes and deciding suggestions. A user can change or remove a line in an ordinary editor. This preview does not perform renames, merge people, import live sources, reverse prior decisions, resolve sync conflicts or send graph data to an assistant.

- `Me.md` marks the owner. An adopted owner can also carry `<!-- sakina-owner -->` immediately above the ID. `People/` contains other people. A missing ID means the identity lasts only at that path. Reading never adopts a note. Existing notes with copied IDs require manual resolution.
- Use a first-level heading for display. For optional properties, use lists of text for `aliases` and `tags`, and an ISO date for `date`. The reader never serializes these properties over the original file. Wiki links use a unique filename or an explicit path from the root. Inline Markdown links resolve relative to the note. Headings and nicknames can help find a note in the UI or CLI. They cannot silently redirect a written link.
- Use one unordered list item per relationship in **Connections**. See [the phrases](design.md#what-counts-as-a-relationship). Lower headings can group items. Quotes, code, embeds and nested lists cannot assert a connection. Ordinary prose links are mentions. Keep the technical vocabulary and inverse mapping in Rust.
- A dated **Check-in** can record mood, comma-separated activities and decimal weight in kg, lb or lbs. **Balances** accepts a date, exact decimal text and a three-letter uppercase currency code. The reader preserves the entered precision. It computes no diagnosis, currency conversions, transactions or combined totals. Keep another person's measurements out of the owner's daily check-ins.
- **Review** holds [questions](example/Review/Robin%20and%20Sam.md). **History** holds decisions. **Conflicts** is excluded from relationship resolution. These folders cannot establish a current relationship. A reviewed connection must have a visible line in its source note.

## Add a storage provider

Implement [`MarkdownStore`](../../crates/sakina-graph/src/store.rs). Pass a shared instance to `Graph::from_store`. The [in-memory provider test](../../crates/sakina-graph/tests/store.rs) shows the minimum interface. The local provider adds directory handles, locks, conditional replacement and recovery copies.

1. Bind one instance to one authorized folder. Return a stable, opaque identity unique to the provider, account and folder. Keep credentials and permission grants outside the notes. Revocation must stop future loads and commits.
2. Return every readable UTF-8 Markdown file as an exact string keyed by slash-separated relative path. Reject unsafe paths, incomplete downloads, unreadable notes and ambiguous versions. Never report missing coverage as an empty collection. Current local limits are 4 MiB per file, 32 MiB of Markdown, 16 nested folders and 8,192 directory entries including temporary files. Leave room for staging. Hidden files and symlinks are skipped. Hard-linked notes are rejected.
3. Preview the typed change with `Graph::preview`. The digest covers the provider identity, exact sorted snapshot, choice and any sample content. The caller must show the proposed change and pass back the digest with the same choice. A digest detects changes. It cannot authenticate the person requesting the write.
4. For `commit`, compare the entire base and any provider revision tokens before publication. Use an atomic transaction or keep recoverable before and after copies. Never overwrite an unexpected version or treat an incomplete listing as a deletion request. Return success only when the complete saved set is available. Sakina reads it again and verifies the result.
5. Test a fresh rebuild, revocation, two concurrent clients, missing files, equivalent names, changed evidence, interrupted writes and failed verification. Providers with weaker guarantees should offer explicit import or export only.

## Decision history

A decision is a readable Markdown note under `History/` with an opaque filename. A trailing `<!-- sakina-decision-v1: HEX -->` contains lowercase hexadecimal bytes of compact UTF-8 JSON. [Decision and Record](../../crates/sakina-graph/src/edit.rs) define the field order. Revision maps sort by ID. The digest is lowercase SHA-256 of compact JSON for the pair of visible Markdown including the note ID and the decision fields. Those fields include the action, time, IDs, proposed and accepted phrases, origin, item, revisions, previous decision when known, path hashes and accepted line hash. This format detects edits. Anyone able to write the folder can change its contents.

A valid decision suppresses repeat proposals in either direction. **Later** leaves the question unchanged. A missing or changed line stays missing or changed. Replacing a linked file with a different note cannot transfer the recorded approval. A damaged generated decision pauses connections and reviews until repaired. The historical example without a binding is illustrative and never verifies an import. Review evidence belongs to the owner. A note cannot authorize AI access, exports or external actions.

## Recover an interrupted save

1. Close other editors. Make a private backup of the entire folder, including **Sakina Recovery**.
2. Read `Sakina Recovery/Plan.json`. Each entry lists the destination, an original copy when one existed and the proposed copy. A failure during staging may leave only some copies. Compare the actual notes with every available copy. Keep any other editor's changes.
3. Reconcile the notes and history together in a text editor. Preserve uncertain versions in the private backup. Restore a damaged decision from an intact backup. You can move the complete plan out of the folder once the comparison is finished. Sakina never executes paths from a recovery file.
4. Reopen the folder and run `sakina --vault DIR check`. Review every issue before editing again. Keep the backup until you have checked the result. Local locks coordinate Sakina clients. Other editors may ignore them. Avoid simultaneous writes.

## Extend the language

Supply a small hand-written example, a plain-language phrase, the inverse view, a duplicate rule, a date and unit policy when relevant, the evidence needed for review and the permission boundary. Show how an older reader preserves the new wording. Test both successful resolution and misleading lookalikes. Keep imported guesses separate from accepted lines. Run `cargo test --locked -p sakina-graph -p sakina-cli` and `scripts/rune-check.sh` before publishing.
