# Sakina · Five ways into one workspace

**Product requirements · Proposed for review · December 2026**

A person can use Learning to study a language, prepare for a certification or keep up with classes. They can switch to Tasks and keep every task, date, source and permission. The work they already did should make the next thing easier.

See [Google setup, search coverage and proposed paid connections](connections.md).

## Read by outcome

| Experience | The moment to design for | What to build first |
| --- | --- | --- |
| [Calm](PRD-Calm.md) | “I remembered why this mattered.” | Bring back an exact passage on a chosen day and write back to it. |
| [Pace](PRD-Pace.md) | “I know where to pick up.” | Keep the next step through interruptions and separate work dates from deadlines. |
| [Folio](PRD-Folio.md) | “I can explain it now.” | Turn a passage into one question and return to it after a miss. |
| [Rhythm](PRD-Rhythm.md) | “I could start again at my own pace.” | Put the last walk or workout beside a new entry and let the person adapt it. |
| [Compass](PRD-Compass.md) | “I know what I’ve already promised.” | Reserve a bill and replace that reservation with the actual payment. |

[Product brief](../../PRODUCT.md) · [Design system](../../DESIGN.md) · [Current Home screens and reference apps](../looks.md) · [Platform limits](../platforms.md) · [First-week study](../first-week.md#test-each-experience-with-ai-off)

**Today** in each spec describes the starting point at revision `8040d06`. The rest sets targets for future behavior. Usman owns product decisions. Design and engineering review each path together with people who actually do that work.

## Who this is for

People in the same household may need very different kinds of help. One has ten seconds and one free hand. Another needs to return after losing the thread. A third wants to check every number before trusting it. A child using a shared device deserves the same privacy as an adult.

Use Notes, Tasks, Learning, Health and Money in the interface. Calm, Pace, Folio, Rhythm and Compass are the internal theme names. Show one line per choice, such as **Money · Track spending**. Tapping a choice opens the working screen immediately. Open Home takes you to Notes Home. No personality test, account, connection or AI setup. Remember the choice on this device. Let people change it from Home in two selections. Keep the previous mode’s place. Never change mode based on behavior.

## The first 30 seconds

Start the clock at first launch on an unlocked device with an empty workspace. Include loading and choosing a mode. For a direct launch into a mode, repeat the exercise from that entry point. Give the person a situation before launch. Leave out product names, buttons and directions. Use fictional details they enter themselves. Keep AI, internet and optional tools off.

| Give the person this situation | First choice on Welcome | What they should have by 30 seconds |
| --- | --- | --- |
| “Remember to ask Maya about the garden.” | Notes · Write in today’s note | The sentence is saved and visible in today’s note. |
| “You want to call the dentist today. Get started.” | Tasks · Get a task done | Call dentist is the active task. They can see how to pause or finish. |
| “You just read that the Spanish word for shade is sombra. You want to remember it.” | Learning · Plan what to study | The question “How do you say shade in Spanish?” is saved with its answer hidden. |
| “You feel good after a walk. Remember how you feel.” | Health · Check in or move | A dated feeling is saved. A separate first-time trial can log the walk alone. |
| “Lunch cost $12.50. Keep track of that purchase.” | Money · Track spending | One $12.50 expense appears in the recorded total. They know what that amount covers. |

**Design for three moments.** By five seconds the person can pick a starting point. By ten seconds they are acting on their own information. By thirty seconds they can see or hear the result. These checkpoints guide design. Never show a countdown or rush someone.

At 30 seconds ask “What just happened?” and “Where would you change it?” Let them answer in their own time. Count a pass when the result was reached unaided within the window, they explain it correctly and they can point to the correction. Check persistence on reopen separately. An account screen, preview, tour or empty dashboard earns no credit. A person who entered a purchase and thinks the amount is a bank balance has not passed.

**Pilot decision.** Use five first-time participants per mode. Each person contributes only one cold start. Record the first choice, elapsed time, wrong turns and result without recording private input. Require at least four of five passes **in each mode** before expanding its feature set. Report failures by surface and assistive technology. Keep accessible paths fully usable at any speed. Diagnose delay in the design, never impose a time limit on the user. Run the longer [return visit study](../first-week.md#test-each-experience-with-ai-off) separately.

Our bet is that people will stay in one mode most of the time. If they keep switching just to finish one job, fix the path that sent them away.

## Five distinct first screens

Test the layouts without color or mode names. A person should still know which job each screen helps them do. Keep the same navigation controls at the edges. Use the center differently.

| Mode | First thing the eye lands on | Main interaction | What remains when finished |
| --- | --- | --- | --- |
| Calm | A line of the writer’s own text, with room to continue | Write in a continuous page. Follow a link and come back to the same line. | Two related passages that can be read together. |
| Pace | A verb and the next small step | Arrange a compact list, then work on one item with the rest out of sight. | A checked row, undo and a stopping point. |
| Folio | One question ready to try | Recall the answer, then reveal the original passage. | The next review date and a link back to the passage. |
| Rhythm | A named feeling or a familiar activity within thumb reach | Tap to record. For training, compare the previous set with one editable row. | A day the person can reopen without a score. |
| Compass | An amount field on day one, then spending recorded this month | Trace the amount down to a charge and correct it in place. | The revised arithmetic and a short explanation. |

## What sharing a foundation buys us

Follow one student through a week. Use this as an integration test with invented data.

1. **Monday in Folio.** Mira adds “Pond report” for Biology, due Friday at 4 pm. She chooses Wednesday to work on it and links her field observations. Folio can start the work right there.
2. **Wednesday in Pace.** The same assignment is in Today. Mira writes “Label the two photos.” An interruption takes her away. On return she sees the step and opens the exact observations. Moving the work to Thursday leaves Friday’s deadline alone.
3. **Thursday in Calm.** She edits a sentence in the observations. A question made from the old sentence now needs a source check in Folio. The original question and its practice history survive. Completing the task in Pace updates Folio once. Submission remains a separate fact.
4. **Private boundaries.** Mira chooses to block 30 minutes for movement. The shared schedule says “Busy” if she approves that calendar. The workout, check-in and spending stay private. Removing calendar access removes its context. She can still use her own work.

One assignment, one editable note, no second filing step. Test the first three steps entirely inside Folio as well. The choice to visit another mode belongs to Mira.

## Common behavior

### Find, act, return

- Keep Home, search, quick capture, mode choice and Privacy and recovery in predictable places. Give the most space to the current job. Show at most one primary action on screen. End completed work with a clear way to leave. Never add a feed below a finished activity.
- Open an item in place with its full content first. Following a link pushes the destination onto a navigation stack. Back restores the prior item, selection, scroll position, filter, date and draft. On desktop, Forward retraces the path until a new branch is taken. A modal has a named exit. An unsaved edit offers **Save**, **Discard changes** and **Keep editing**.
- Search permitted titles, text, tags and source names. Distinguish “No matches” from “Still searching” and “Couldn’t check 2 files.” Results open the relevant passage or record. Keep a list route for every graph action.
- One graph connects approved records. Explain each edge in words and show the evidence. Hide calendar plumbing, meeting instructions and date-only nodes from the overview. A contact needs another approved reference to appear there. Uncertain matches stay separate. A sparse graph can start with a single note and its actual links. Never invent a relationship to fill space.
- Use familiar controls from the design system. A checkbox completes, a row opens, an explicit button starts. Give every gesture a visible equivalent. One quiet change in place is enough to acknowledge a save. Make it just as clear with sound, animation and haptics off.

### Trust the record

| Situation | Required behavior |
| --- | --- |
| New source | Offer it in the relevant lists and search once authorized. Keep the chosen destination for new items of each kind. Local is the first default. Show where a new item will go before save. |
| Existing item | Keep its original source and stable identity. Edits appear in every permitted view. If write access is missing or the format cannot be safely preserved, explain why and offer the original app. Never silently save a second copy. |
| Refresh or retry | Repeating a save or import produces one result. Use source identifiers. Ask about uncertain matches. Show the last successful update and which source failed. A failure cannot erase good local data. |
| Concurrent changes | Check the version before saving. Show both versions and the changed fields. Keep the draft until the person resolves the conflict. A changed deadline and a local work date can coexist. |
| Dates | Keep a date without a time on that calendar day. Preserve the original zone of timed commitments. Show the zone when it affects a decision. Elapsed time survives midnight and clock changes. |
| Delete or restore | Explain affected links before deletion. Offer undo for reversible local changes. Exclude deleted items from search and suggestions. A stale refresh or restore must never silently revive a deletion. |
| Failure | State what was saved, what failed and where to retry. Keep input recoverable. “Your changes are on this device. Reconnect Calendar to update the event.” Only say this after a durable save. |

### Privacy and recovery

Every defining action works locally with AI off. Search and fixed rules can explain why an item appeared. Optional assistance requires a chosen scope and follows [model routing](../model-routing.md). Show what would leave the device before a cloud request. Declining leaves the exact manual path available. No private content in diagnostics, examples or study reports.

A mode is a view, never an identity or an access grant. Keep unfiled captures, health and financial details out of general suggestions, previews and the graph. A link cannot grant access. Hide even counts and titles from an unauthorized session. Recheck access on open and after revocation. Keep disconnected sources disconnected after restart. Switching people requires an isolated workspace. Household sharing and unattended access on shared devices require separate access design before release.

**Privacy and recovery** lists where each kind of record lives, who or what can read it, its last successful backup and exclusions. Show the scope before export. A skipped, oversized or unreadable file prevents a complete success message. Preview additions, conflicts and deletions before restore. Cancel leaves the workspace untouched. Verify a restore in an empty workspace before promising recovery. Current [backup coverage](../privacy.md) is limited. A notebook backup alone cannot recover all five experiences.

### Curated extensions

Each spec proposes three to five optional tools. The essential job belongs to the mode and works with every extension off. Offer extras in one short chooser. Enable a tool only when someone asks. Never require a dashboard builder. Use a saved choice until changed. If a tool is removed, its records remain available through their owner. A disabled source stops contributing data.

Use the existing [module and permission rules](../modules.md). A shortcut can expose existing local functionality. Connecting a school, bank file, calendar or health store requires a source adapter and its own permission. A display card cannot grant access. Keep imports, write-back and cloud processing separate choices.

## Equivalent outcomes on every surface

The five specs name actions, including future ones. The verbs below describe required outcomes, not installed command names. Use the same synthetic examples and compare saved results on all surfaces.

| Surface | What to verify |
| --- | --- |
| iPhone | Start one-handed. Leave space for the keyboard. Restore position on back swipe and after an interrupted gesture. Test VoiceOver, maximum text, Reduce Motion and a real device. |
| Android | Match the result with system Back, TalkBack, large fonts, interrupted activity and process restart. Phone capture remains available outside the main screen. |
| Mac, Windows and Linux | Complete each path by keyboard. Keep focus on the changed row. A wider window may show list and detail together. Closing detail restores the same list. |
| Web | Test a narrow browser and desktop with the local host running and internet off. Browser Back and reload recover the current item safely. Host loss is explicit. Never claim a write succeeded without confirmation. |
| CLI | From the chosen workspace, list the same choices, act by stable ID, inspect the saved record and reverse a mistake. Return readable errors and a failure status on denied or stale writes. Never require a pointer, timer window or background terminal. |

Use the [shared controls](../../DESIGN.md) with minimum targets of 44 logical pixels and 48 on Android. At large sizes stack controls before shortening words. Announce state changes once. Never depend on color, swiping, animation or a ticking clock. Test with light and dark device settings.

Each device currently has its own workspace. Check equivalent outcomes on equivalent data. For a shared file, test changes delivered by its existing provider. For a paired phone, test the narrower grants and an unavailable host. This work does not promise whole-workspace sync.

## Release and evidence

1. **First usable version.** Finish each spec’s first path through save, return and correction. Build Welcome and Notes first, then Tasks, Learning, Health and Money. Check that Tasks and Learning share one assignment with independent due and work dates. Exercise all five with external tools disabled.
2. **Depth.** Add the follow-on workflows after people can finish the first path. Test each extension independently, including permission loss. Carry the same outcomes to every supported surface before claiming parity.
3. **Review.** Run the [first-week scenarios](../first-week.md#test-each-experience-with-ai-off) with fictional records. For each mode recruit five people who regularly face that problem. Give them a goal without naming controls. Include a first visit, restart, return visit and a mistake to correct. Rotate devices and include assistive technology users. Report results separately by mode and surface.

Proposed pilot threshold per mode is four of five people completing both visits unaided. Count abandonments in the denominator. Report raw counts, median time among completions, help needed and what people thought was saved. Ask “What made that easier than last time?” A pleasant surprise counts only if the person can explain what happened and undo it. Treat this as a small usability study, never a population estimate. Run every deterministic acceptance case on every applicable surface. Any data loss, duplicate write, misleading total or privacy leak blocks release regardless of speed.
