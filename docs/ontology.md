# Sakina personal information model · schema 1

Sakina helps a person answer four questions. What did I intend to do? What happened? How do I know? Which source can I change? A calendar invitation, a meeting, notes about the meeting and a proposed follow-up have different answers. Keep their identities separate even if they have identical titles.

This is a local exchange vocabulary. The journal, planner, Markdown vault and financial ledger own their payloads and write rules. A projection builds a graph for one workspace. The [Rust validator](../crates/sakina-model/src/lib.rs) defines structural validity. The [module guide](modules.md) describes which projections exist in the app. The graph neither grants access nor replaces native backups.

## What influenced the design

- [PIMO](https://www.semanticdesktop.org/ontologies/2007/11/01/pimo/) separates things in a person's world from documents that describe them. Several notes may refer to one course. Editing a note leaves the course intact.
- [Valueflows](https://www.valueflo.ws/concepts/processes/) distinguishes plans, commitments and actual events. Sakina splits a task, a scheduled block and time spent. A missed block cannot complete a task.
- [W3C OWL-Time](https://www.w3.org/TR/owl-time/) informs the instant and interval distinction. [RFC 5545](https://www.rfc-editor.org/rfc/rfc5545.html) supplies calendar date, exclusive end and recurrence semantics.
- [W3C SOSA/SSN](https://www.w3.org/TR/vocab-ssn/) informs the distinction between a measurement, the property being observed, its result and the time it describes. A journal entry may contain several distinct observations.
- [FIBO Clients and Accounts](https://spec.edmcouncil.org/fibo/ontology/FBC/ProductsAndServices/ClientsAndAccounts/) helps separate an account from its statements. Sakina also distinguishes a snapshot from a flow.
- [W3C PROV-O](https://www.w3.org/TR/prov-o/) informs attribution, derivation and generation. A source record, an import run and the software that performed it can all be addressed independently.

These are design references. Sakina does not implement RDF inference or claim conformance to those vocabularies.

## Taxonomy and unit of identity

Each record has one kind. The kind determines one family. Additional classifications use links. A provider, page, privacy setting, folder and display label are independent of the taxonomy.

| Family | Kinds | What one record identifies |
| --- | --- | --- |
| agent | `person`, `organization`, `software`, `device` | One actor, including a reporter or device that supplied a reading |
| context | `project`, `course`, `topic`, `place`, `activity_type`, `mood_type`, `scale` | A durable grouping or a definition used to interpret a value |
| intention | `goal`, `task`, `assignment`, `plan_block`, `calendar_event` | An objective, an actionable item, an external requirement, a reserved slot or one calendar occurrence |
| occurrence | `meeting`, `fast`, `focus_session`, `transaction`, `import_run` | One actual episode, posting or execution |
| observation | `weight`, `mood`, `scale_reading`, `balance`, `position`, `price` | One result for a specified subject at a given time |
| resource | `account`, `instrument`, `lot` | A financial container, a security or a specific acquisition |
| content | `note`, `passage`, `journal_entry`, `message`, `statement`, `article`, `quote`, `source_record` | An authored or supplied artifact, fragment or original provider record |
| assertion | `suggestion`, `answer`, `brief` | A derived recommendation, response or synthesis that must cite evidence |

Use `source_record` for the original artifact when a separate source identity matters. A Trello card used as a task can be a task directly. If the user creates an independent task from a card, give it a new ID and cite the source. Retain provider-specific status, completion, currency basis, quantities of shares and calculation rules in the owning domain.

## Identity and change

1. Scope every graph to one workspace. Bind an opaque `id` to one immutable `(provider, instance, key)` and one kind. Distinguish two configured accounts at the same provider. Keep credentials and personal display names out of keys.
2. Use the provider's durable identifier. For recurring events include calendar, UID and original occurrence identity, even after a reschedule. Never merge by title, clock time, amount or ticker alone. Where a backup lacks durable IDs, scope a synthetic key to the snapshot and rebuild the projection on refresh. Never treat an ordinal as a cross-import identity.
3. Insert targets before dependents. Start at revision 1. Every update increments by exactly one. A link pins its target revision. The graph stores only the latest version. A reader must call `Graph::current` before using a record because `get` also returns stale records and tombstones.
4. To retire an identity, advance its revision with `retired: true`, no links, effective time or quantity. Preserve the binding. A later explicit revision can restore the same identity. Loss of coverage, revoked access and an incomplete page of results do not imply deletion.
5. Reject unknown schema versions, kinds and relations. Retain the source for a newer reader. Neither a title change nor an import should grant permission. Catalog API, exchange schema, storage format and backup versions evolve independently.

## Directed links and constraints

The [generated matrix](vocabulary.json) lists legal target kinds. `Graph::insert` also rejects self-links, cycles, unknown targets, stale revisions and incompatible endpoints.

| Link | Interpretation and cardinality |
| --- | --- |
| `supports` | A task, focus session or fast may support several goals, projects or assignments. |
| `schedules` | Each plan block reserves a finite interval for exactly one task. A task can have several blocks. |
| `realizes` | A meeting may realize a calendar event. A focus session may realize a plan block. Neither edge proves completion. |
| `part_of` | A passage belongs to exactly one note. Assignments can belong to courses, tasks to projects, mood or scale results to entries and lots to position snapshots. |
| `classified_by` | Each mood references one mood definition. Each scale result references one scale. Entries and goals can reference activity types. Preserve definition identity through renames. |
| `of_account` | Each balance, position, transaction and lot names exactly one account. A statement may identify its account. |
| `of_instrument` | Each position, lot and price names exactly one instrument. A lot in a position must agree on account and instrument. |
| `about` | Content or an assertion may refer to a subject outside the assertion family. This describes subject matter without claiming evidence. |
| `derived_from` | An assertion requires at least one direct citation. Each citation includes a nonblank locator such as a line range or statement row. |
| `generated_by`, `reported_by` | Identify the import run and the reporting agent independently. |

When a note changes, a cited passage becomes stale and so does an answer citing it. Re-extract the passage and rebuild the answer against the new revisions. The adapter must verify that a locator really identifies supporting text. Structural validation alone cannot establish truth.

## Time, units and missing data

- `recorded_ms` is capture time in this representation. `edited_ms` is optional. `effective` describes when the record applies. Occurrences and observations require effective time. A weight entered on Friday for Tuesday belongs to Tuesday.
- `instant` uses UTC epoch milliseconds. `interval` includes the start and excludes the end. A null end represents an open interval such as a running fast. A plan block requires an end. Use elapsed instants for durations across daylight-saving transitions.
- `civil` preserves a local date and optional minute 0–1439. `days` uses the first date and exclusive `until` date. A Friday-only event ends on Saturday. Preserve the source zone in the adapter. A floating date cannot safely be converted to UTC midnight. Resolve a repeated or skipped wall time using the source's rules before emitting an instant.
- `quantity.decimal` uses plain decimal text. Weight requires a positive value in kg. A transaction, balance, position market value or price requires a three-letter uppercase currency code. The owning adapter verifies the actual currency, sign convention, scale range, exchange rate and as-of date. The validator checks syntax. Keep the original source precision.
- Compute net worth using one valuation per account at the chosen cutoff. Holdings explain the account total. Lots explain holdings. Adding all three counts the same value repeatedly. Keep transactions separate from snapshots. Avoid combining currencies without explicit conversion evidence.
- An unavailable source yields unknown. A covered source with no matching records yields zero. Truncated imports, disabled sources and failed projections must never silently erase history. A calendar count describes saved events. Only confirmed coverage can establish free time.

## Try a complete graph

[Study example](../examples/ontology/study.json) links a Canvas assignment to its course, a local task to that assignment, a reserved block to the task, and actual focus time to the block. A separate answer cites a passage from a note about the course. Completing the local task has no authority to submit the assignment.

```sh
cargo run --locked -p sakina-model --example check_records -- examples/ontology/study.json
cargo run --locked -p sakina-model --example vocabulary
cargo test --locked -p sakina-model
```

For a new domain, first document the unit of identity, source of truth, edit authority, time precision, permitted links, lifecycle, privacy scope and coverage rule. Show two records with similar labels that must remain separate and one correction that must preserve identity. Reuse an existing kind when these semantics match. A new core kind needs a compatibility decision, validator, fixtures, edge tests, projection tests and updated vocabulary before a module can request it.
