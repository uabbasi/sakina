# The first week with Sakina

## What we want to learn

Can someone get something useful done before granting access, see their day come together after connecting a calendar, and later find a reason to return? These time targets are product hypotheses. The study measures actions. Only the person can say whether the experience felt delightful or useful.

## First use in each mode

Use the [30-second task for each experience](product/README.md#the-first-30-seconds) to judge first use. Include the time to choose a mode. Test Compass with no bank connection, budget or transaction history. Verify that the person can tell a recorded expense from money left to spend. Report each mode separately.

## What the existing setup report measures

The report below measures exploration after study consent. It cannot establish that someone completed the first-use task.

| Time after joining | What someone can do | Evidence in the report |
| --- | --- | --- |
| 30 seconds | [Try another look](looks.md), [take the tour](walkthrough.md) or go straight to setup. | At least one of `look_preview`, `sample_opened` or `connect`. The study omits the chosen look. |
| 5 minutes | Finish setup and use Sakina. A calendar or an account is optional. On iPhone, Mac and Linux, discover a familiar name, see why it came up and follow it from today’s note. | Setup complete plus a useful action or a graph save. |
| 15 minutes | Return to the thought with **How did it go?** or open the new day in the Personal Knowledge Graph and follow a link. | A saved follow-up or a saved graph followed by opening its day. Opening the day gives no evidence that someone followed a link. |
| Tomorrow and next week | Bring yesterday’s focus forward, make a fresh plan, or check in again. | Another useful action in the day 1 or day 7 window among people with one in their first day. |

Time starts at study consent. A person can explore before joining. The 30-second measure captures early exploration. The five-minute measure includes other useful actions, so look separately at graph reviews, saves and opens. In moderated sessions, ask which look someone wanted to explore and whether they could explain a suggestion, follow a name and edit a note. Keep the contents private. Keep reports from older builds with the previous 30-second goal separate.

Each window has its own measure. To understand the sequence, look at the actions and their first time ranges too. Someone can discover the graph after skipping the journal.

## Test each experience with AI off

These are proposed product tests. The setup report above cannot tell us whether someone succeeded. Use a fictional workspace, a first visit and a return visit with the app restarted. Turn off AI and network access. Start with no connected accounts. Let participants use their preferred mode throughout.

| Mode | First visit | On return, what counts as success? |
| --- | --- | --- |
| Calm | Write “I want to make time for drawing.” Choose Friday to revisit it. | On Friday, find the exact thought without searching, add a reflection and reopen both from the original note. Dismissal leaves the note intact. |
| Pace | Pick the second task, write the next step and start work. Interrupt the session. | Resume that step without retyping it. Let the timer expire. Only an explicit check marks the original task done, including in any linked plan. |
| Folio | Make a question from a passage you read. Miss it once. Close the app. | Find the same question due for review, attempt it before revealing the passage and explain the answer. Count correct unaided recalls separately from reviews completed. |
| Rhythm | Pick a walk or a strength routine. Log 20 minutes or two sets of eight, then optionally record how it felt. | After a week away, see the previous effort beside the new entry, adapt it and save once. Verify the weekly activity count changes once. Rest and missed days leave the history intact. |
| Compass | Set a $120 limit, record $77.75 of spending and reserve $20 for a bill. | Explain why $42.25 remains in the budget and $22.25 is uncommitted. Match the payment to the bill. The uncommitted amount stays $22.25. Open the records behind both totals. |

For each mode report unaided successes out of attempts, time to resume, and where people retyped information or needed help. Ask what they could now do or decide. Record no private content. A duplicate, a change to an unrelated record or a privacy leak fails the test even if the person finished.

Repeat on iPhone with large text and VoiceOver. Check the keyboard, a cancelled edit, interruption and a back swipe. The person should return to the same item, date and scroll position. Check the equivalent paths on Android, desktop, web and CLI with the same example data.

## Why these paths

A person can want relief from a busy day, a quiet place to think and a reminder to reach out to a friend, all in one week. Let their next action express what they need. Ask no personality questions and assign no roles or inferred relationships. This design takes a cue from [Ryan and Deci's work on autonomy, competence and relatedness](https://pubmed.ncbi.nlm.nih.gov/11392867/). The assistant offers choices, shows the result immediately and lets the person decide which connections matter.

Pair a tiny action with a familiar cue such as opening Today before the first appointment. The next day, offer yesterday's line as an editable starting point. [Lally and colleagues studied repetition in a consistent context](https://doi.org/10.1002/ejsp.674). Keep returning easy after a pause. There is no broken streak to repair. [Epstein and colleagues describe how people lapse and resume personal tracking](https://courses.cs.washington.edu/courses/cse440/20wi/assets/readings/PersonalInformatics-Epstein2015.pdf).

## Pilot with 10 to 20 volunteers

1. Pick a single build and write down the three targets before starting. Include people who normally plan their day, journal and do neither. Keep separate cohorts in separate directories. Reports deliberately omit build and device details.
2. Before writing anything, choose **Setup options → Help improve setup · Optional**. Choose **Join and keep my report here** for a local study. Participation is optional. Counts start at consent. A moderator can separately time launch to consent with a stopwatch, with permission. Do not collect screen recordings, names, note contents or credentials.
3. Let the participant explore unaided. For a moderated session, ask afterward what they expected to happen, which moment helped, what felt intrusive and what they would open tomorrow. Record friction by step. Avoid asking them to reveal what they wrote.
4. After 15 minutes, and again after eight days if willing, use **Settings → Setup study → Review my report → Save a copy of this report**. Share only that reviewed JSON file privately with the study operator. Give each file a unique filename. Never request the workspace, the internal study file or the Markdown folder.
5. Store the files privately outside source control. Analyze them locally with Cargo. This path needs no server, model or paid service.

```sh
cargo run --locked -p sakina-receivers --bin sakina-study -- analyze "$HOME/sakina-pilot"
```

Use counts and denominators. Report the number invited, voluntary opt-ins and reports received separately. Volunteers who leave without sending a report are invisible. Small samples and self-selection make these observations directional. Inspect repeated delays, retries and debriefs before changing one part of setup and repeating the pilot. Avoid attributing motives to a long gap.

## Read the numbers

- The analyzer keeps the highest revision per random study ID. Duplicate submissions count once. Conflicting revisions with the same ID and number fail validation.
- `observed_hits`, `known_misses` and `unknown` cover everyone who submitted a report in the cohort. A short report with a success counts immediately. A short report without one is unknown. `eligible` counts only reports covering the entire window. `reached` or `returned` uses that denominator. `pending` includes every shorter report, even one with a success.
- `setup` separates **Skip setup**, completion including **Finish**, and incomplete reports. `last_before_completion` gives the last recorded action for incomplete reports. A last action alone cannot tell us why a person stopped.
- `actions` shows participants, total actions and distributions of first occurrence and time spent. Time is measured from joining. Dwell sums gaps of at most 60 seconds between recorded actions in the same session. It is an estimate. A background pause may count and longer reading can be missed. Unknown time is distinct from zero. Durations are rounded up through 15 minutes and grouped more broadly thereafter. Individual counts saturate at 255.
- `first_use` groups saving a focus, note, task or Daybook entry, accepting a plan and receiving an assistant result. `source_review` groups connection screens and `source_ready` signals a successful supported preview read, even an empty one. `retry` covers preview and save failures at instrumented steps. These events omit content, provider and error text.
- Day zero covers the first 24 hours. Day 1 covers hours 24 to 48 and day 7 covers hours 168 to 192, each excluding the end. Useful actions for this measure include first-use actions, graph saves and follow-ups. Measuring stops at eight days. The participant can clear the locally retained report in Settings at any time.

## Optional live collection

Use a receiver only when participants agree and an existing operator-controlled HTTPS endpoint is available. Ordinary builds have no configured destination. On a trusted POSIX machine, start the local receiver with a new, private directory.

```sh
cargo run --locked -p sakina-receivers --bin sakina-study -- serve "$HOME/sakina-pilot" --port 8765
```

The receiver binds to `127.0.0.1`. It accepts only JSON submissions to `POST /v1/study` up to 8192 bytes and stores up to 2048 immutable snapshots. The receiver has no participant authentication. Keep it behind an access-controlled, rate-limited HTTPS proxy on a private pilot network. Expose only that route, disable request and body logging, and omit forwarded client addresses. Never publish the directory. Before enrolling anyone, explain who runs the endpoint, who can read the reports, how to withdraw and the date raw snapshots will be removed. Retain only aggregate counts after analysis.

Build the Mac preview with the actual endpoint in place of the example.

```sh
SAKINA_STUDY_URL=https://pilot.example.org/v1/study scripts/rune-mac.sh
```

**Join and share this session** sends progress after actions and at the first three time boundaries while the app is running. The host can see network addresses and arrival times. **Stop sharing** ends future automatic submissions. Closing the app ends session sharing. A later launch continues local measurement through day 8. **Send this report once** sends a reviewed snapshot when available. A failed delivery can be handled by exporting locally. Clearing local data cannot recall submissions in transit or copies already shared.

For a dry run, `cargo test --locked -p sakina-receivers` exercises the analyzer and loopback receiver with synthetic reports. Test the actual HTTPS path with synthetic data before inviting participants.
