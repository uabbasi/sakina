# Personal Knowledge Graph · Engineering specification

**Design and roadmap** · Mac first, local by default. The [implementation guide](providers.md) lists the supported subset and the decision format. The remaining sections describe design goals. [Read the notes first.](README.md) The linked [fictional folder](example/Me.md) illustrates the authoring format. The preview opens a separate folder.

## 1. Contract

The test of ownership is simple. With Sakina uninstalled, someone can open the folder in Obsidian, read a relationship, correct it, add another person and carry on working. A fresh install can reconstruct the same current knowledge from the changed Markdown without a database, account, AI model, network connection or Obsidian plugin.

The authoritative record of **what Sakina has kept** is ordinary UTF-8 Markdown. An upstream calendar, journal or bank still owns its original records. Connecting a source, seeing a suggestion and keeping a copy are separate operations. Editing a local copy never changes the provider silently. Photos and original attachments may remain in their native formats. Every retained assertion must be intelligible without one.

| Layer | Owns | Rebuild or recovery rule |
| --- | --- | --- |
| Notes | People, other subjects, authored text, confirmed connections, kept events and readings, review decisions and their sources | Back up the Markdown and any attachments. The files travel independently of Sakina. |
| Rust reader and index | Parsing, identity resolution, incoming links, time ranges, searchable text, computed counts, optional embeddings and change detection | Disposable per device. Rebuild from files, including history and unresolved decisions. |
| Access and intelligence | Allowed people, fields, purposes and actions, evidence selection and proposals | Reauthorize on a new device. Never derive permission from a note. |
| Experiences | Mac app and CLI first, mobile clients later | Use one interpretation of the files. A visual explorer is optional. |

The prior [record vocabulary](../ontology.md) describes a projection for modules. It can consume this model. Its JSON and the existing workspace database cannot become the only place a personal connection lives. Existing app data stays untouched until an explicitly reviewed migration.

## 2. The writing surface

### The smallest complete note

A file named `People/Nora Lee.md` with just `# Nora Lee` works. A person can add prose, photos, checklists, ordinary Markdown links and `[[short links]]` wherever they like. The only special section needed for a structured relationship is **Connections**.

```md
## Connections

- Friend of [[Me|Alex Rivera]]
- Works at [[Harbor School]]
```

The owner file is identified by its role in the folder, initially `Me.md`. Link it as `[[Me]]` or use an ordinary display alias as above. A heading alone never establishes a link target. After adoption, store the owner role in that file’s footer so renaming it can preserve ownership. Multiple owner declarations require a choice.

- Start with **Me** and **People**. Create **Groups**, **Days**, **Health**, **Money** or other folders when there is something to put in them. A folder gives a default context. A person can be both a parent and a clinician. Neither a role nor a folder changes that person’s identity.
- The first level-one heading supplies the display name, with the filename as fallback. Optional properties at the top are ordinary Obsidian properties, initially `aliases` (list of text), `date` (local date) and `tags` (list). Require no front matter. Preserve unknown properties, spelling, comments, whitespace, ordering and the user's line endings. [Obsidian’s property editor](https://obsidian.md/help/properties) favors simple values and lists.
- In written Markdown, one first-level bullet under `## Connections` carries one recognizable phrase and one link. A phrase is matched as a whole, ignoring capitalization and surplus spaces. Both `[[Robin Park]]` and `[Robin Park](../People/Robin%20Park.md)` can resolve to the same note. Inline aliases change presentation only. A missing or ambiguous destination opens a choice. No guessing by first name, email, birthday, frequency or household.
- Headings end at the next heading of the same or higher level. Only direct list items in the named section count. Ignore examples in code blocks, comments, quotes, nested lists and embedded notes. References outside the section are mentions. Preserve unfamiliar phrases as text and optionally offer an interpretation. Never silently rewrite them. No action runs because a note describes one.
- The app edits only the affected line or inserts a missing section after preview. It may not reserialize the rest of an authored file. An ordinary edit remains valid even if the author never opens Sakina. Where a field cannot be interpreted, show the exact file and line privately and leave it intact.

### Identity below the writing area

On the first authorized save Sakina can append one HTML comment after the body. It is a random UUID for this note, never a name, account number or source ID. It is optional for reading. An example follows.

```md
<!-- sakina-id: c6448384-6adc-40b5-b76d-60ccb5592789 -->
```

A new or read-only file without a footer has provisional identity by local path. Propose the footer before durable cross-file tracking, import matching or sync. Reading a folder never adds footers. A copied ID on two files requires review. Preserve both, stop resolving dependent links and offer **Same note** or **Make a separate copy**. Multiple conflicting footers are an error. Never mint a second identity to resolve ambiguity without the owner's decision.

Resolve an explicit local path first, then a unique filename in the selected folder. Never follow a link outside it. Use ordinary Obsidian link updating on rename where available. For a rename initiated by Sakina, preview every affected link, recheck the original bytes and update links together or leave a recoverable pending change. A moved file with a broken link remains unresolved. A saved binding to the old ID prevents a new occupant of an old path from inheriting a reviewed relationship. Without a retained binding a fresh reader can only interpret the current text. It cannot reconstruct a lost rename history.

### What counts as a relationship

The source is the note being edited. The destination is the linked note. A connection is identified by the two note IDs, its meaning and any explicitly recorded period. A note's position on disk or list order never distinguishes two relationships. Preserve repeated lines, count a fact once and show all its supporting sources. Display the reverse view on demand. A change to either end must not create conflicting duplicate lines.

| A person writes | Meaning when reading the other end |
| --- | --- |
| Parent of, Guardian of | Child of, Under the care of. Neither implies the other or grants access. |
| Sibling of, Partner of, Friend of, Colleague of | The same connection in either direction |
| Works at, Goes to, Member of | Employer, school or group can show the people connected to it |
| Reports to, Teaches | Manager of, Taught by |
| Lives in, Works on | Residents of a place, contributors to a project |
| Doctor is, Therapist is | A care relationship, with separate health or mental health access |
| Appointment with | A scheduled visit from a dated note, with no evidence of attendance |

An authored `Parent of` line is enough for **Child of**. Derive no gender, custody, biological relation, address, permission or secondary family relationship from it. For a symmetrical relationship use the same pair regardless of direction. Mutual friendships and recurring connections are valid. Reject a self-parent or ancestry loop for review without damaging unrelated notes. Evidence dependencies cannot form cycles.

For v1, list lines describe the owner's current understanding. Removing a line removes it from the current view. When someone explicitly records a past period, retain a dated history note stating the connection and its start and end. Unspecified dates remain unknown. A past appointment, task, meeting or message cannot establish a current role by itself.

### What belongs on a page

The app can show the same note with extra context. For Sam the authored page comes first. Then show **Family** from the incoming parent connection, **School** from the outgoing link and, only if authorized, **Upcoming** from saved events. Follow any item to its original note. A mention of Sam in a day note can appear under **Mentions**. It does not prove participation. Never append an automatically generated dossier, relationship score or computed timeline to the person’s note. Derived sections disappear cleanly when the permission or evidence disappears.

The native Obsidian graph will also draw links from suggestions and history. It cannot enforce Sakina’s review rules. Keep these notes visibly separate. The owner can omit these folders from graph view, or keep pending suggestions entirely outside the vault until review. Obsidian links and search results are useful for navigation and never proof of acceptance.

## 3. What the graph can know

Start with the seven Weeklies categories for people, places, organizations, things, activities, concepts and projects. Keep these internal. Distinguish the thing itself, its role at a time, a note about it, an observation and a conclusion. A provider connection and an AI assistant belong to the system operating on this information. Each person is addressable in their own right. Their profile is the permitted view of incoming and outgoing links, dated records and evidence across one personal graph. A child's profile is never a copy of a parent's profile.

| Area | Durable knowledge and limits |
| --- | --- |
| Identity and relationships | Names, aliases, communication addresses, languages, family, friends, care and household ties. Distinguish a person, a contact card, a shared address and a mention. |
| Life, education and work | Milestones, moves, organizations, schools, courses, teams, jobs, managers and projects. Roles can overlap, end and recur. A school and its street address are separate. |
| Health and care | Reported symptoms, care teams, medications, lab results, appointments and encounters. Keep reporter, patient and practitioner distinct. Never promote a symptom or informal observation to a diagnosis. |
| Mood, activities and fitness | Daylio or Daybook check-ins, activities, scales, fasts, meals, workouts, weight, heart rate, sleep and steps. Separate a mood label from its scale, a tagged activity from a measured workout, a reading from a daily total. |
| Time and communication | Calendar occurrences, invitees, participation, email threads, messages, calls and promises. A recipient may be a group. An invitation does not establish attendance or a personal relationship. |
| Money and possessions | Institutions, accounts, owners, instruments, positions, lots, balances, transactions, debts, goals, homes, devices and vehicles. Tracking an account confers no ownership. |
| Intention and reflection | Goals, tasks, deadlines, decisions, values, preferences, interests, beliefs and memories. A plan is distinct from the act, and an inferred preference remains tentative. |

These are coverage targets. Only the forms illustrated here are candidates for the first Mac reader. Each extension proposes a familiar phrase or note, type and units, participants, source identity, date interpretation, permission requirements and a lossless example before shipping. New terms must coexist with older readers that preserve unfamiliar text. Module installation remains a separate [extensibility concern](../modules.md).

### Time and measurements

A date-only heading or filename represents a civil day. A check-in on `Days/2026-10-08.md` belongs to the owner unless the person is explicitly identified. A dated line about someone else never transfers the owner’s readings to them. A file naming one person in prose does not identify a patient. Keep third-party measurements out of the owner’s totals. Require explicit subject selection for a separate person's record.

For the [sample check-in](example/Days/2026-10-08.md), plain or bold labels under **Check-in** introduce one mood, a comma-separated list of simple activity names and a decimal weight with unit. Ambiguous lists stay unresolved. Multiple check-ins can use separate dated notes with explicit time. The [sample balance history](example/Money/Travel%20fund.md) contains dated decimal amounts and currency codes. Never add successive balances, mix currencies or count holdings twice. Use exact decimal amounts. Do not interpret differences between balances as transactions.

A source with thousands of measurements can store them in dated Markdown tables grouped by person, device and metric. Keep one row per reading with stable source identity when available, observed time with offset, value and unit. Identify the person, named time zone, provider instance, coverage and capture time once per batch. Keep raw attachments optional. Never require thousands of tiny notes or an opaque series file to reconstruct a retained measurement. No bulk ingestion until size, duplicate handling, time zones, interruption and the editor experience have been tested.

Distinguish effective time from when Sakina learned a fact. Keep original precision. Intervals have an inclusive start and exclusive end. Preserve recurring occurrence IDs across moves. Never infer a day boundary by adding 24 hours. Fitbit and Apple Watch may describe the same walk. Count once only with a shared durable event identity or a reviewed match. Otherwise surface overlap. Missing coverage means unknown. A confirmed complete period with no workouts means zero.

## 4. How knowledge grows without quietly changing its meaning

Keep three independent questions for every item.

| Question | Possible answers |
| --- | --- |
| Where did this come from? | A line in a note, a named source field, a measurement, a provider's guess, Sakina's inference |
| What did the owner decide? | Nothing yet, confirmed, corrected, declined, withdrawn |
| Can we still rely on it? | Current, historical, incomplete, conflicting, missing evidence, no longer authorized |

A person can confirm a suggestion without erasing its inferred origin. A directly imported field may be wrong. **From Contacts** means the field was present there. It cannot prove who entered it. When the provider's basis is unclear, say **Source unclear**. Treat a derived conclusion with any inferred premise as inferred. Never show a numerical confidence as a substitute for the source or for human judgment.

### Review flow

1. **Observe locally.** The owner chooses a source, subset and purpose. Preview connections in memory or temporary private storage. No copying candidates to a shared folder just because it is open.
2. **Offer a small, useful change.** Show both people, the proposed sentence, the source, evidence date, any contradictory material and the exact destination. A batch of direct imports may be reviewed together. Confirm family, children, care, identity merges and financial ownership individually. Unresolved guesses stay outside profiles, counts, agent context and automatic actions.
3. **Record the choice.** A kept connection lives in the relevant note. If the owner opts to keep a suggestion for later, a plain [Review note](example/Review/Robin%20and%20Sam.md) keeps it separate. A decision can be read in [History](example/History/Robin%20at%20Harbor%20School.md). A rejection suppresses the same normalized proposal across retries and providers, including the inverse spelling. A materially different proposal can be shown separately. Offer **Reconsider** and **Forget this decision**. Explain that forgetting removes suppression.
4. **Recheck before applying.** Bind a review to the exact people, proposed change, evidence revisions and destination version. If any changed, ask for review again. Confirmation must not write back to Contacts, send mail or authorize an assistant.
5. **Respect later edits.** Replacing or removing a reviewed line in Obsidian takes effect locally. Mark dependent material stale and preserve the correction. Do not let a connector restore the previous version. A changed source can prompt a comparison. A missing, disconnected or partially downloaded source cannot remove locally kept material. Show independent conflicting reports side by side.
6. **Keep an honest history.** Owner edits made through Sakina can retain the previous value, effective dates and reason in History. External edits seen between scans may be reconciled if an earlier copy exists. Never claim to know who edited a file, when a past change occurred or what was deleted if no such record survived.

### What must survive a rebuild

The written line controls the current assertion. A decision note records the reason for the change. A review note is a question, even when it contains links. Neither is a second assertion. A read-only first scan after an external edit must never silently recreate a missing connection from History.

In production, a decision must also bind the subject, normalized meaning, destination or exact value, source instance plus stable item key, evidence version, prior decision when applicable and recorded time. Persist that binding in the decision’s own Markdown. Keep the visible part readable. Any machine details belong after the prose in a trailing comment on the decision note, never in the person's opening properties. Use opaque references and a digest of the reviewed content. Do not copy emails, health values or contact dumps into filenames, IDs or log messages. A digest alone cannot recover a person or a deleted value. The visible decision and its referenced notes must explain it.

The sample demonstrates the **visible copy** of a decision. Its ID alone cannot authenticate a previous approval. Generated decisions use the [versioned binding](providers.md#decision-history). Where the binding is missing, changed or ambiguous, keep the history readable, withhold automatic confirmation and block replay until reviewed. If a recorded line vanishes, keep the old binding as a suppression for reimport. Removing a whole note outside the app never authorizes an upstream deletion.

### Apple sources and other connectors

The Mac manuals for `knowledgeconstructiond` and `intelligenceplatformd` describe a device and user graph. [Independent analysis of Apple’s graph](https://8rank.ai/game/apple-intelligence-personal-knowledge-graph) describes inferred connections. The first-party interfaces reviewed here do not establish a supported API for enumerating the private graph. Apple’s [App Intents guidance](https://developer.apple.com/documentation/appintents/apple-intelligence-and-siri-ai) describes making app content available to the system. [Core Spotlight search](https://developer.apple.com/documentation/corespotlight/cssearchquery) covers an app’s own indexed content.

| Proposed input | What Sakina may learn | Review boundary |
| --- | --- | --- |
| [Apple Contacts](https://developer.apple.com/documentation/contacts/accessing-the-contact-store) | Names, aliases, employer labels and user-selected fields | A [related contact name](https://developer.apple.com/documentation/contacts/cncontactrelation/name) is a string. Where two people match, let the owner choose or skip. |
| [Calendar via EventKit](https://developer.apple.com/documentation/eventkit/accessing-the-event-store) | Selected events and invitees with read access | A repeated invitation can support a question. It never proves family ties, work, treatment or attendance. |
| A file the owner explicitly provides from an Apple graph inspection tool | Recognized records and the tool’s description of their origin, when available | Future optional importer. Inspect format and version offline, preview minimal fields, mark guesses as guesses, withhold unknown fields. No dependency on private databases, broad disk access or a particular exporter. |
| [HealthKit](https://developer.apple.com/documentation/healthkit/authorizing-access-to-health-data), Fitbit or a Daylio export | Authorized samples, check-ins and activity definitions | Start with a local, health-specific destination. HealthKit can conceal read denial. Empty results do not establish absence. |
| [Google People](https://developers.google.com/people), email, financial exports | Contact fields, correspondents, accounts and dated amounts | Keep source-specific identities. An address, frequent exchange or shared surname cannot merge two people. |

For example, a contact lists “Sam” as a child and two Sams match. Ask **Which Sam, if either?** Show the card field separately from Sakina’s proposed match. If the owner picks one, preview the actual line in Me. If the matching contact changes tomorrow, preserve the owner’s connection and show what changed. No connection is required to use local notes.

## 5. Access, AI and interfaces

- Start with the owner and a local folder. A role such as parent, therapist, chief of staff or assistant grants nothing on its own. Separate reading, proposing, editing, exporting, sending to a model and acting outside Sakina. Narrow each grant by person, area, source, purpose and duration.
- Authorize both endpoints and all supporting evidence before retrieval, traversal, ranking, counts or explanations. A calendar assistant can see a permitted busy interval without seeing a clinician, diagnosis or child’s name. A denied link must not leak through a count, search result, cached summary, log or filename.
- An agent can submit a proposal only within its grant. Provide the evidence and limitations with its answer. No text inside a note, imported file or synchronized review can grant access, prove who wrote it, trigger a command or authorize transmission. Clear affected caches and pending work on revocation. A fresh device starts without connector or AI permissions.
- These controls apply inside Sakina. A person or plugin with filesystem access can read the folder. Use separate locations for material requiring a different trust boundary. A hidden comment provides no secrecy. Keep credentials and device permissions in protected OS storage. Never put a secret in a note.
- The Mac app is the primary experience. The planned `sakina` CLI will use the same reader, checks and change previews. Example questions map to `sakina people`, `sakina person "Sam Rivera"`, `sakina timeline "Sam Rivera"` and `sakina check`. Resolve ambiguity explicitly. Provide stable IDs and optional JSON for automation. Machine output is derived from the notes. Ordinary CLI reads must work offline and never initiate an import.

## 6. Local storage and synchronization

**Recommendation for the first release** — use one ordinary local folder and a private, replaceable Rust index per device. No server is required. Keep paths, hashes, parsed links, text search and graph traversal in the index. A binary change log may accelerate refresh. Losing every cache must leave relationships, corrections and kept review decisions reconstructible. Keep caches, credentials, temporary candidates and model files outside the folder and out of folder sync.

| Choice | Behavior and limits |
| --- | --- |
| This device only | Default. Works without an account, desktop computer or network. Allow multiple independent folders. |
| iCloud Drive | Future choice for compatible Apple folders. Validate the Obsidian folder location on iOS, file availability and conflicts. Never automatically place health information there. |
| Google Drive | Future choice for a tested desktop mirrored folder or a dedicated adapter. Do not promise native Obsidian folder sync on iOS. Daybook’s existing Drive backups are independent. |
| Other providers | Require the same contract for listing, partial availability, conditional writes, conflicts, offline use and recovery. Defer server replication and peer-to-peer transport until a demonstrated need. |

[Obsidian’s sync guide](https://obsidian.md/help/sync-notes) describes platform-specific limits. One provider should manage a folder at a time. A synchronized folder is a readable copy with the provider’s sharing and security settings. Never claim end-to-end encryption just because the index is local. Sync does not replace a versioned backup.

**Health boundary.** Apple’s [App Review Guidelines §5.1.3(ii)](https://developer.apple.com/app-store/review/guidelines/#health-and-health-research) prohibit apps from storing personal health information in iCloud. Keep real health records, related decisions and identifiable derived material in a separate device-local location by default. Exclude it from cloud backup where required. Do not offer iCloud for that material. Leave every health upload disabled pending a separate platform and privacy review. The fictional example combines areas for illustration only. A cross-folder view needs independent local authorization for both locations and cannot write sensitive backlinks to a synchronized folder.

### Rules for the future engine

1. Scan only a selected root. Ignore editor configuration, symlinks escaping the root, temporary files and unrelated attachments. Detect moves by stable ID. Track file bytes and provider versions. A placeholder, revoked permission, unavailable volume or interrupted enumeration means incomplete coverage.
2. Parse externally changed files before using affected answers. Invalidate links, search entries, derived answers and evidence transitively. An unreadable file is unavailable. Keep recovery copies separate. Do not publish a stale value as current or infer an empty result.
3. Save against the exact version reviewed. Use an atomic replacement or provider equivalent. For multiple notes, stage a recoverable operation, verify the whole set and retain both sides on conflict. Other editors may ignore local locks. If safe publication is unavailable, keep a proposed copy and ask for reconciliation.
4. Merge disjoint edits only with a verified common base and no semantic conflict. If two devices change Sam’s school differently, keep both versions, mark the connection unresolved and show the two lines with their sources. Never choose by file timestamp. Without a trustworthy base, ask. A conflict note is excluded from ordinary answers.
5. A provider-created duplicate, simultaneous rename, missing file or delete-versus-edit requires explicit reconciliation. Retain a readable record of an intentional withdrawal to prevent reappearance. Never infer global deletion from one failed read. A confirmed permanent removal must explain what earlier backups and remote copies may still contain.
6. An incremental rebuild and a clean scan of the same complete folder must yield identical accepted relationships, quantities, provenance and unresolved questions. No binary delta can be the sole record of an edit. A provider that cannot preserve this behavior stays import/export only.

## 7. Acceptance before implementation can be called complete

| Exercise | Required result |
| --- | --- |
| Open the example on a fresh Mac without Sakina | An Obsidian reader can start at Me, follow Sam to Harbor School and read the notes without a plugin. |
| Type one new person and connection by hand | The app and CLI agree after a rescan. A blank note or a note with no ID remains editable. Reading never rewrites it. |
| Rename Sam, copy the note, introduce a second Sam | Correct links survive a coordinated rename. Duplicate IDs and ambiguous names require a choice. No silent merges. |
| Inspect Robin, accept or decline the question, refresh twice | Employer and teaching role remain separate. Confirming creates one connection. Declining prevents repeat suggestions. Edited evidence invalidates pending approval. |
| Change a single line in Obsidian during an app save | Preserve both versions, custom properties, comments and unrelated paragraphs. A failed write cannot truncate a file. |
| Change a weight and remove a connection, then discard the index | Corrected value and removal survive. An old summary cannot reintroduce either previous value. |
| Grant an assistant access to the calendar only | No leakage of family, care, journal or money data through text, counts, links or evidence. A malicious note cannot grant itself access. |
| Replay a source import after a manual correction | No duplicate people or readings. The correction survives. A changed source is visible for review. |
| Simulate a phone with no Mac and a disconnected provider | Local information remains usable. Incomplete sources are clearly identified. Nothing is deleted or uploaded. |
| Simulate edits on two devices plus an interrupted download | No silent winner, no loss, no propagation of private data. A complete rescan converges after the owner resolves conflicts. |

**First decision to test with people** — can someone add a friend, change a school and tell a guess from a fact using only the sample notes? Decide that before freezing phrase translations, history bindings, the high-volume measurement table format, index technology or sync providers.
