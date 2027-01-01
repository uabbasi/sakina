# Choose your Home

Choose a mode on Welcome. On desktop and in a full-access browser workspace, choose **Notes**, **Tasks**, **Learning**, **Health** or **Money** in the sidebar. The selected mode opens its starting page and shows its other pages underneath. On a phone, tap **Modes** on the bottom bar to switch from any page or choose optional tools for your current mode. If an edit needs a decision, Sakina keeps the draft open until you save or discard it. In the [CLI](application-services.md), run `sakina --workspace DIR mode tasks`, then `sakina --workspace DIR home`.

All five modes use the same workspace. A switch changes the starting screen and the shortcut beside Home. The shortcuts open Notes for writing, Tasks for work or study, Daybook for health and Finance for money. It keeps records and permissions intact. Notes, search and tasks have their own destinations.

| Mode | What you can do on Home | Optional native tools |
| --- | --- | --- |
| Notes | Start today’s note or reopen a recent one | Gratitude, Check in, Focus timer |
| Tasks | Add a task, pick one and focus for 25 minutes | Focus buttons, Day plan, Top three only |
| Learning | Test yourself on a question or plan study tasks for the week | Next assignment, Focus timer, Schedule |
| Health | Check in or log movement independently | Goals, Trends, Fasting log |
| Money | Record an expense, reserve a bill and see what’s left this month | Finances, Balances, Holdings |

Choose **+** beside a tool to show it. Select a checked tool to hide it. Tasks starts with Focus buttons and Learning starts with Next assignment and Focus timer. If a page is off, enable it in **Settings → Plugins**. A mode will never re-enable a page for you.

In the native app, **Today** opens your daily note and recent notes. **Day plan** opens the planner. **Search** finds local task titles and practice questions alongside notes and files. Money and Health stay in their own views. Back returns to your query. The app keeps unfinished task and assignment fields separately while it stays open.

In Tasks, type a local task and choose **Start 25 min** to save it and begin. Press Return to save it for later. A running or paused timer keeps its task through a restart. Ending a session leaves the task open. Undoing completion restores the task without restarting the timer.

Use **Plan next step** on a local task to write down where to start. An optional work date leaves the deadline unchanged. Saving writes a continuation line with the task’s ID in the task Markdown file. Edit the line through the same control or clear both fields to remove it. The web and CLI Home views show the saved plan. You can focus on a study task from Learning and return to it in Tasks.

In Learning, enter a question and an answer or passage. Choose **Save and try**, recall the answer, then choose **Show answer**. **Try tomorrow** schedules another attempt the next day. **Got it** spaces reviews by 3, 7 and then 14 days. Use **Undo rating** to correct the last review. Editing the question starts the schedule over.

In a local note, choose **Revisit**, pick a line and select **Practice this passage**. Write a question and choose **Save in Learning**. This copies the answer into the workspace. When you reveal the answer, open the original in the same notebook to compare it. Later edits or deletion of the note leave the saved answer intact.

In Learning, enter a study task like “Practice Spanish greetings” or “Finish the lab report.” Only the title is required. Add a subject, class or due date if useful. Select **Add study task** to save. A dot marks a day with work due. Select the day to filter the list or **All dates** to clear the filter. Imported deadlines come from Sources. Checking off a task never submits coursework.

Learning stores study tasks in Tasks with a **School ·** prefix. Keep that prefix when editing outside Sakina so the task stays visible in Learning.

Health saves check-ins to Daybook. **Log movement** records minutes for a walk, run, ride or strength session without requiring a mood. Open a movement entry to edit it or choose **Remove…** and confirm. Movement lives in the local workspace and is excluded from the separate Daybook export. An active fast shows elapsed time and the target you chose.

In Money, enter a USD amount and choose **Save expense**. The date defaults to today. A category and an earlier date this month are optional. The monthly limit repeats until you edit or remove it. **Left in plan** subtracts recorded spending net of refunds and outstanding reservations from the limit. Your actual bank balance may differ.

**Reserve a bill** sets aside money for this month. **Record payment** replaces the reservation with one full expense. Before saving a statement, confirm which same-month, same-amount payments cover reserved bills or choose **Still due**. One payment can release one reservation. For an expense already recorded, release the reservation from the bill. Undo puts the reservation back and keeps the imported payment. A statement import replaces the local transaction list. Undo applies to the latest local expense or payment in this session. Open Ledger for transactions. If you’re viewing a connected spreadsheet, switch to local finances before entering expenses or setting a budget.

## Two references for each mode

These are design references. The [product specs](product/README.md) describe the proposed interactions. The [return visit tests](first-week.md#test-each-experience-with-ai-off) describe what we want someone to accomplish independently of any third-party app, account or AI model. The Home table above describes what ships today.

| Mode | First reference | Second reference | What the shared workspace adds |
| --- | --- | --- | --- |
| Calm | [Apple Notes](https://support.apple.com/guide/iphone/use-quick-notes-iph5084c0387/ios) for quick capture | [Obsidian](https://obsidian.md/help/plugins/backlinks) for durable links | A date brings back the original thought with earlier reflections attached. |
| Pace | [TickTick](https://help.ticktick.com/articles/7055782010496745472) for focus tied to a task | [Superfocus](https://www.superfocus.me/) for planning around real commitments | A task keeps its next step when a meeting interrupts it. |
| Folio | [Readwise Reader](https://readwise.io/read) for saving passages in context | [Anki](https://apps.ankiweb.net/) for spaced review | A missed question leads back to the relevant passage in a class note. |
| Rhythm | [Daylio](https://daylio.net/) for mood and activities | [Finch](https://finchcare.com/) for gentle encouragement | One workout updates activity history. A private check-in can give it context. |
| Compass | [Monarch](https://www.monarch.com/blog/shared-views) for household finances | [Rocket Money](https://apps.apple.com/us/app/rocket-money-bills-budgets/id1130616675) for recurring expenses | When a payment arrives, the matching bill stops counting against the budget a second time. |

### iPhone design review

On December 30, 2026 we inspected all five Home screens in the iPhone 17e simulator with the same fictional workspace at standard and accessibility extra-large text sizes. These are design priorities from that review.

- **Calm.** A saved daily note shows “Continue” without a hint of what was written. Let the writer recognize the last thought before opening it, as in [Day One](https://apps.apple.com/us/app/day-one-daily-journal-diary/id1044867788). Keep reflection optional, with [Stoic](https://apps.apple.com/us/app/stoic-journal-mental-health/id1312926037) and [Rosebud](https://help.rosebud.app/ai-analysis/weekly-report) as references.
- **Pace.** The expired timer repeats its status in the toolbar across modes. At large sizes the toolbar truncates it and the card breaks “complete” mid-word. Give the next step room, stack controls and keep the end-of-session choice with the task. Study [Things 3](https://apps.apple.com/us/app/things-3/id904237743) for quick entry and Structured for the day’s timeline.
- **Folio.** Let a reader practice one question and jump back to the source. Study [Canvas](https://community.instructure.com/en/instructure/kb/articles/664620-how-do-i-use-the-dashboard) for coursework, Duolingo for short sessions, [Quizlet](https://apps.apple.com/us/app/quizlet-more-than-flashcards/id546473125) for practice and MyStudyLife for school scheduling.
- **Rhythm.** Mood labels break mid-word at large sizes. Reflow them into rows. Give a chosen movement routine as clear a place as an active fasting timer. Borrow [Hevy’s previous values](https://help.hevyapp.com/hc/en-us/articles/36011896355479-How-to-Use-Previous-Workout-Values-to-Improve-Performance-in-Hevy) beside today’s effort and [Streaks’ one-touch logging](https://apps.apple.com/us/app/streaks/id963034692). A walk takes one entry. Sets, reps and load appear only for people tracking strength. Keep rest valid, body measures optional and comparisons descriptive.
- **Compass.** The amount left is easy to find. Show which commitments are still outstanding and when the ledger was updated. Make it possible to explain a change from the relevant transactions, including after a correction.

Find **Privacy and recovery** in Settings. See [privacy](privacy.md) for backup coverage.

## Sample notebooks

In the [native preview](onboarding.md), choose **Setup options → Mode** and [Explore a sample notebook](walkthrough.md). Rhythm and Compass share Calm’s sample. The screenshots below show earlier versions.

| Look | Whose day you try | Reading style |
| --- | --- | --- |
| Calm | Mina Shah is organizing a neighborhood supper. Follow the shopping list into the kitchen timeline. | Relaxed spacing and soft contrast |
| Pace | Rafi Costa leads a product team at Relay. Compare an invitation experiment with the signup results. | Compact lines and bold headings |
| Folio | Iris Bell studies field biology. Follow observations about ants and aphids into a greenhouse survey. | Serif text on paper tones |

The reader takes cues from [Bear’s editor](https://bear.app/faq/how-to-use-bears-editor/) and [Obsidian callouts](https://obsidian.md/help/callouts). Try a quote starting with `> [!TIP]`. The map borrows the focused neighborhood from [Obsidian’s local graph](https://obsidian.md/help/plugins/graph) and the habit of navigating around one active idea from [TheBrain](https://help.thebrain.com/iphone/). Each connection names its relationship. Following a link puts that item in the center.

## Calm

Choose **Explore a sample notebook**. Friends are coming for dinner at six. Fit a grocery run into the 25 minutes before the market closes, then look up Nadia’s tip for the soup.

![Calm opens on a moonlit lake with a choice to connect or try a sample](looks/welcome.jpg)

## Pace

Choose **Explore a sample notebook**. There are 25 minutes before the launch review. Pick **Reserve 15 min** to spend 15 of them on the invite page.

| Welcome | Today |
| --- | --- |
| [![Pace opens on a bright orange horizon](looks/pace.jpg)](looks/pace.jpg) | [![A launch review and a suggested work block](looks/launch-day.jpg)](looks/launch-day.jpg) |

## Folio

Choose **Explore a sample notebook**. Pick a date to see what’s due. Look for time to prepare before biology lab. The planner works without an AI account.

| Welcome | Today |
| --- | --- |
| [![Folio opens on an illustrated campus](looks/folio.jpg)](looks/folio.jpg) | [![The next seven days with dots under dates that have deadlines](looks/campus.jpg)](looks/campus.jpg) |

## Follow a name

On iPhone, Mac or Linux, open the checklist in your tour and scroll down to **Familiar faces**. Pick a name to compare calendar invitations, sent mail and [Messages activity](apple-activity.md). Nadia appears on 11 different days. Four of those dates include both invitations and sent mail. On two dates you and Nadia both sent messages.

![A biology lab checklist with a link to Nadia and a view of recent contacts](looks/people.jpg)

Tap **Nadia Rahman** in the checklist to read a tip. Try **Edit**, review and save your changes, then follow the date back to your day. Changes stay in the sample. To keep your own [Personal Knowledge Graph](personal-knowledge-graph/README.md), leave the example and [connect a source or start with a local note](onboarding.md#make-your-first-day).
