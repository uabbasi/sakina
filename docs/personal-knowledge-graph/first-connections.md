# Connecting your personal concierge

For the features available in the Rune preview, see [Set up Sakina](../onboarding.md) and [Chat](../conversation.md). This design also describes future features.

**Phase 6 proposal for review.** Start with [your assistant and its four jobs](concierge.md). This companion proposal covers connecting sources for a specific request or for Today. Open the [connections walkthrough](../../prototype/connections/index.html) in a browser. It runs offline, uses fictional records, and forgets changes on reload. It illustrates the proposed experience. Real accounts, file writes, permission prompts and background refresh are outside the walkthrough.

## The first useful morning

At 8:45, Alex opens Sakina. A 10 AM science night planning meeting is coming up. Robin is invited. A message arrived from Robin with the subject *Science night timetable*. A note says to bring a telescope and maps. A Trello card says *Print the science night maps*. Alex has time to print them before the meeting.

Sakina can show the invitation with just a calendar. Each additional connection makes the same morning more useful. Alex can open any detail to see its source, when Sakina last checked it and why it appears. If Alex chooses a task and the calendar is complete, Sakina can offer a 15-minute block. Planning it leaves the Trello card and calendar untouched.

Robin’s contact card lists Harbor School. Sakina can ask whether Robin works there, with the contact field visible. The email and invitation explain why Robin is relevant today. Neither establishes an employer. If Alex confirms, the saved Markdown in `People/Robin Park.md` reads

```md
# Robin Park

## Connections

- Works at [[Harbor School]]
```

Next time, the invitation can show **Robin Park · Harbor School** if Alex has approved that identity match and allowed Today to show that part of the graph. An invitation to a new address never inherits that approval just because it has the same display name.

**Success means Alex saw something useful and could explain why Sakina showed it.** Connecting every provider is optional.

## Recover the good parts of 0.65

| Existing behavior | Port or change |
| --- | --- |
| [Make Today yours](https://github.com/uabbasi/sakina/blob/61008b3/Native/ViewsSetup.swift#L119-L193), [goal-based help](https://github.com/uabbasi/sakina/blob/61008b3/Native/WelcomeAssistant.swift) and [Revisit welcome](https://github.com/uabbasi/sakina/blob/61008b3/Native/Views.swift#L695-L701) | Restore the sample day, folder choice, a short route to the first useful result, and the ability to come back. Keep a new workspace usable after every denial. |
| [Apple and Google calendar together](https://github.com/uabbasi/sakina/blob/61008b3/Native/FirstConnections.swift#L42-L53) and [inline iPhone actions](https://github.com/uabbasi/sakina/blob/61008b3/iOS/PhoneToday.swift#L70-L100) | Ask about the person's calendar first. Present available ways to read it on this device. Let someone with a Google calendar already on a Mac choose it there. |
| [Google setup](https://github.com/uabbasi/sakina/blob/61008b3/Native/GoogleViews.swift#L44-L205) and [credential lifecycle](https://github.com/uabbasi/sakina/blob/61008b3/Native/GoogleConnection.swift) | Bring back per-source explanations, remembered accounts, reconnect, last successful read and revocation. Distribute app credentials appropriate for installed clients. Keep developer JSON selection in advanced settings. |
| [Trello setup](https://github.com/uabbasi/sakina/blob/61008b3/Native/Trello.swift) | Reuse private feed handling and refresh feedback. Give tasks a first-class provider choice. Show the limits of a dated feed before connecting. |
| [Original planner](https://github.com/uabbasi/sakina/blob/61008b3/Native/RhythmLifecycle.swift#L53-L55) | Restore the requirement that every selected scheduling calendar is covered. The [Rune Apple view](../../crates/sakina-app/src/ui/apple.rs#L27-L59) currently accepts either a saved confirmation or an Apple day. One successful read can mask another missing source. |

## When someone wants to connect a source

1. **Make Today yours.** Offer the most relevant source for the current request. The full list includes Calendar, Contacts, To-dos, Mail and Notes. Explain each in one sentence. Also offer **Try a sample day** and **Open Today**. Keep the sample isolated and restore any setup in progress on exit.
2. **Choose one source.** Explain what the provider permits and the smaller set Sakina will actually use. Let the owner choose an account and a calendar, list, label, folder or selected cards. Show the account on the confirmation screen. Offer **Maybe later** on every path. Never require a Sakina login or an AI account.
3. **Show the result immediately.** Return to the conversation or Today with one useful item, or explain an empty result. Offer **Add another source** and **Change what I share**. After a failed read, distinguish a retry from signing in again. After a denial, offer the local alternative. Keep setup reachable in Settings. On a phone the result comes first, followed by controls.
4. **Ask to remember something when there is evidence.** Offer graph suggestions separately and leave them off by default. At the first save, offer a private local folder or an existing graph, preview the exact files and allow cancel. An empty graph can start with a name. An existing graph opens without rewriting any notes. Offer **Show this connection in Today** separately and let the owner turn it off from the saved note.
5. **Keep Today useful without a calendar or a task list.** A local focus, a note, a person or the latest selected message is enough. Show unscheduled tasks when availability is unknown. Offer a direct way to review calendar coverage in Today, including on the web.

## What each source can contribute

Start with read operations. A checkbox inside Sakina limits what the app uses. Explain separately what the OS or provider grants. A successful sign-in alone never means that records arrived.

| Input | First useful behavior | Scope and limits |
| --- | --- | --- |
| Apple Calendar | Choose calendars already configured on the device. Show time, title and busy state. Invitees are a separate option. | Reuse the [EventKit bridge](../../crates/sakina-apple/src/Bridge.swift#L83-L129). Apple requires [full permission to read events or reminders](https://developer.apple.com/documentation/eventkit/accessing-the-event-store). Restrict operations inside Sakina and request each resource separately. |
| Google Calendar | Show the primary calendar first. Add selection for shared calendars, all-day events, recurring instances and cancellations. | [Rune](../../crates/sakina-google/src/lib.rs#L43-L55) requests owned events. Explain any expansion to [calendar list and events read scopes](https://developers.google.com/workspace/calendar/api/auth). Fetch participant details only for the selected purpose. |
| Apple and Google Contacts | Start with selected people. Offer names and organizations for review. Let a person choose whether addresses can help match invitations. | Use [Apple’s contact picker](https://developer.apple.com/documentation/contactsui/cncontactpickerviewcontroller) where supported or an explicit Contacts grant. [Google People](https://developers.google.com/people/api/rest/v1/people.connections/list) supports read access with a field mask. Keep notes, birthdays, photos and unrelated fields out of the initial request. |
| Gmail | For a selected label, show sender, subject and date. Offer **Make a task** for explicit review. | The [current reader](../../crates/sakina-google/src/reads.rs#L134-L199) samples three inbox items. Even [metadata access is restricted](https://developers.google.com/workspace/gmail/api/auth/scopes). Plan verification before public distribution. Use label filters and bounded local matching because [Gmail search queries are unavailable under metadata access](https://developers.google.com/workspace/gmail/api/reference/rest/v1/users.messages/list). No automatic body, attachment, reply or send access. |
| Apple Mail | Accept an email explicitly [saved or dragged from Mail on Mac](https://support.apple.com/guide/mail/delete-emails-and-manage-storage-mlhlp1001/16.0/mac/26). Preview selected headers. | Label this **Import a message**. A file can contain a full message. Discard unselected content and treat HTML and links as inert. For a Gmail account used in Apple Mail, offer the original Google provider for live updates. |
| Notes | Choose an existing Markdown or Obsidian folder. Offer [Apple Notes Markdown export](https://support.apple.com/guide/notes/import-export-and-print-notes-not201900c07/mac) where supported, and selected Google Docs. | Keep working notes separate from graph notes. [Google Picker with drive.file](https://developers.google.com/workspace/drive/api/guides/api-specific-auth) can allow edits to selected files, so enforce reading in the adapter. [Google Keep’s documented API](https://developers.google.com/workspace/keep/api/guides) targets enterprise administration. Leave consumer Keep and continuous Apple Notes sync out of this release. |
| To-dos | Offer no tasks, local Markdown, Trello and Apple Reminders on supported devices. | Start external reads with [Trello read authorization](https://developer.atlassian.com/cloud/trello/guides/rest-api/authorization/). The board and list selections limit Sakina’s reads. Keep signed feed links private. |

For the Google desktop client, show the selected permissions together before redirecting. [Installed-app OAuth](https://developers.google.com/identity/protocols/oauth2/native-app) does not support incremental authorization. When someone adds a source, review the new permission set, obtain fresh consent and verify returned scopes per source. Preserve working connections if setup is cancelled. Offer **Remember this account on this device**. Keep refresh credentials in OS secret storage. Do not put tokens in the workspace, Markdown, logs, web payloads or backups.

## How connections feed Today and the graph

**One connection can have several independent uses.** Start with **Show in Today**. Offer **Suggest what to remember** separately. A review controls the exact local copy. Using a saved detail in Today, Chat, a paired phone or an external model requires the corresponding grant. A source can never grant itself access through imported text.

| What Alex sees | Where it lives | What disconnect does |
| --- | --- | --- |
| “Robin is invited” with an event and last check time | Revocable local source view | Remove the live view, any dependent match and cached result. |
| “Does Robin work at Harbor School?” with the contact field and evidence date | Private review queue, outside the graph by default | Withdraw the pending question. Invalidate any open preview. |
| “Works at Harbor School” after Alex saves the change | Visible Markdown and a readable decision in History | Keep the owner's copy and explain that the original can no longer be checked. Offer a separate review to remove local copies. |

The [existing graph rules](design.md#4-how-knowledge-grows-without-quietly-changing-its-meaning) still apply. A contact card, a person, a shared address and a mention are distinct. Link a source identity only after the owner confirms a match or creates a person. Multiple plausible matches get **Choose a person**, **Someone new** and **Skip**. Do not silently merge on names, domains or email addresses. Never infer attendance, a family role, medical care or ownership from correspondence. Source matching and reviewing suggestions must work without a model.

Show **From Contacts**, **Suggested by Sakina** and **Confirmed by you** as distinct, compatible labels. Preserve the source even if the owner corrects the wording. **No** suppresses the same proposed fact across refreshes. **Later** leaves it unresolved. Recheck source revisions, grants, person IDs and the Markdown preview before commit. Group new people, missing organization notes, relationship lines and decision records in one recoverable edit. The [current editor](../../crates/sakina-graph/src/edit.rs) needs that new operation. Preserve manual corrections in Obsidian. Never recreate a deleted line from a cache or a source refresh.

## Provider contract

Build on the [trusted adapter rules](../modules.md#contribute-a-trusted-source-adapter) and [identity model](../ontology.md#identity-and-change). Keep data-only card packs limited to granted counts.

- **Host** owns login, OS prompts, file access, credential storage, scheduling and revocation. On the Mac use the existing native shell. Phones can authorize their own sources without a Mac. The web app and CLI should use authorized local views and offer a handoff for native consent. The current standalone web server has no native bridge. Never assume it can see EventKit or Keychain.
- **Provider** declares available operations and returns selected records, scope, evidence revision, coverage, last successful read and any continuation. Use opaque identities scoped to provider, account and collection. Use durable item keys and original occurrence identity for moved meetings. Keep opaque references, addresses and raw event IDs out of general browser responses unless a field is explicitly approved for display. An interrupted refresh never replaces a good snapshot with an incomplete set.
- **Service** exposes availability and permissions before retrieval. A disconnected, denied, expired, incomplete or stale source is distinguishable from a successful empty read. Refresh at launch, on relevant local changes, on return to the app, on day or time zone changes and on request. Respect rate limits and expirations. Fence every in-flight result with the current connection revision. On disconnect, cancel work, invalidate old revisions and purge temporary data. Distinguish removing a local grant from revoking provider access.
- **Today** takes independent inputs. Remove the [hard requirements on Tasks and Sources](../../crates/sakina-modules/src/features.rs#L19-L24). A session granted Today alone can never fetch these inputs. Check access before computing matches, snippets, counts, highlights or notifications. If a calendar appears both through Apple and Google, prefer one path for that calendar. Ask about uncertain overlaps. Never deduplicate solely by title and time. Show known events when only part of the day is available. Require fresh coverage of every selected scheduling calendar plus the owner's confirmation for the current local day before proposing a time.
- **Tasks** exposes read, create, complete and reopen independently. Reuse the planner's source and ID pair. For Trello bind the card to the account and durable card ID. Track board, list and assignee as current scope so moving a card does not create a second task. Default to cards assigned to the owner, include undated cards and let the owner choose lists. The [legacy feed route](../../crates/sakina-app/src/ui/sources.rs#L700-L729) remains a clearly labeled **Dated cards only** option. Offer **Open in Trello** and **Save a local copy** explicitly. A copy cites its source, has a distinct identity and can be completed independently. Never treat list moves, archiving, or due-date completion as interchangeable. Add remote writes only after defining and reviewing each operation.

## Connection milestones and release checks

Build these alongside the [conversation capabilities](concierge.md#four-jobs-in-the-first-experience). Keep local search, questions, creation and comparison available independently of the connector rollout.

1. Restore welcome, sample isolation, revisit, source status and optional tasks. Test fresh setup, denial, restart, an empty list, no providers and switching to no tasks without losing existing records. Today works on a phone with no desktop.
2. Ship one complete Mac path from Apple Calendar and a selected Apple contact to Today and a proposed connection. Repeat with Google Calendar and Google Contacts, then test mixed providers. Test a mirrored calendar, a moved recurring event, a partial read, two people named Robin, a shared address and a revoked grant during review. Prove that disconnect removes live context and a rebuild from Markdown retains the approved line.
3. Add Trello as the first external task plugin. Verify that two identical titles remain distinct, repeated refreshes create no copies, moving a card out of scope removes the live view, and planning or finishing a local copy writes nothing upstream. Preserve Apple Reminders and local tasks.
4. Add meeting preparation from selected notes and mail. Test with only one source, no invitee permission, stale headers, edited evidence and a rejected suggestion. Verify that protected text stays out of search, AI, phone sharing, counts and logs. Ship file imports separately from live connectors.
5. Validate each connector on a real test account and supported device, including reauthorization and revocation. Run the same fixture suite for native, CLI and browser projections. Treat device sign-in, live sync and graph editing on mobile as separate milestones.

## Try the design

Download [index.html](../../prototype/connections/index.html) and open it locally. Choose **Try a sample day → Review a suggestion → Edit → Save in preview**. Disconnect Contacts and inspect the saved Markdown. Exit the sample and choose **To-dos → No tasks**. Add a calendar and leave availability unchecked. The schedule stays visible and time suggestions stay off.

The walkthrough models one selection per category and two fictional people. Its identities are fixed, and a successful read is simulated. It does not implement account authorization, matching, durable consent, provider sync, graph persistence or an assistant. The [browser test](../../prototype/connections/check.mjs) uses the same [Playwright setup](../application-services.md#test-the-browser) as the app. Run `NODE_PATH="$PWD/target/web-test/node_modules" node prototype/connections/check.mjs`.
