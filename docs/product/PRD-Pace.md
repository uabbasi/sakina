# Pace · Know what to do next

[All five experiences](README.md) · [Current Home and task behavior](../looks.md) · [Shared assignment with Folio](PRD-Folio.md)

**Success.** I can put down my work in a hurry, come back tomorrow and start with the exact next step. I can finish it once and trust every list to agree.

## The person and the problem

A parent with 12 minutes between appointments, a student with a Friday deadline and someone who loses their place after a call all need help deciding where to start. A timer measures time. The expensive part is reconstructing the work. The first screen should answer “What was I doing?” before asking for another decision.

**Today.** People can add tasks, choose one from a grouped list and keep a 25-minute focus session tied to it through restart. An expired timer can compete with other work across modes. The first gap is preserving the next meaningful action independently of the clock.

## First usable version

### First 30 seconds

**Get a task done** opens Today with one field, “What do you want to get done?” Type “Call dentist.” **Start** saves it for today and puts it in progress in one action. **Save for later** puts it in Inbox instead. The active view shows “Call dentist” with **Pause** and **Mark task done** visible. Tap the title to fix it. No timer length, project, permission or planning step. Opening a task never places a call.

### Get something off your mind

For subsequent entry, **Add task** focuses a single title field. Return saves. A second Return on an empty field closes entry. Offer **When**, **Deadline** and **Project** without making any required. From a project inherit the project. From Today inherit today as the work date and show that choice. Global quick add lands in Inbox. Keep one-tap access to unplanned tasks.

On iPhone the add control stays reachable above the keyboard. Drag it between two tasks to open an empty row there. A tap plus **Move** offers the same result. Give a visible insertion line before a drop. A cancelled drag changes nothing. Opening a row shows its details. Only an explicit completion action checks it off.

### Plan a real day

On the first visit offer one task entry. Once there is work, lead with the paused task if any, then the next calendar commitment if enabled, then **Today** and **This evening**. Put open deadlines at risk in a compact, explicit list. Let people decide what to do about them. Show a task once per view, with its deadline on the same row. Keep completed rows behind **Done today** after the immediate undo opportunity.

| Choice | Meaning | What changes |
| --- | --- | --- |
| Inbox | I captured it quickly. | No date or project required. |
| Today or This evening | I want to work on it today. | Changes placement and work date only. Evening has no implied due time. |
| Upcoming | I chose a future day. | Returns on that day. A separate deadline stays visible. |
| Anytime | I can start whenever I choose. | Available to pick, without a daily reminder. |
| Someday | I’m setting this aside. | Hidden from the daily plan. Any hard deadline still appears when due. |

Moving a Folio report to Thursday never moves Friday’s school deadline. If someone plans it after the deadline, show both dates together and offer **Pick an earlier day**. A missed work date stays visible under **Still open** until rescheduled or completed. Preserve its original date. Never manufacture overdue status for a task with no deadline.

### Start, interrupt and finish

1. Choose the second task, “Pond report.” Its details open in place. **Next step** accepts “Label the two photos.” A short task can use its title alone. Keep a source link alongside it. **Start** works immediately. A countdown is optional.
2. The working view shows the task, the step in the largest text and a direct way to the material. Offer **Pause**, **Finish step** and a separate task checkbox. Hide the backlog. If a timer is chosen, offer 25 minutes and a custom duration. Work can continue without it.
3. On pause, save the current step immediately. Offer an optional **Pick up with…** field. Closing the screen does not require a reason. On return show “Pond report · Label the two photos” and **Resume** above other tasks. Restore the passage, checklist position and remaining paused time.
4. A running timer keeps its end time across backgrounding and restart. A paused timer stays paused. When time runs out, show **Keep going**, **Pause here** and **Mark task done** beside the task. Announce expiry once. No persistent “Focus complete” in the app toolbar or other modes.
5. **Finish step** checks that step and reveals the next unfinished one. After the last step, offer **Mark task done**. Only an explicit task completion closes the assignment. Keep the row in place long enough to see the result. **Undo** restores its position and linked status.

**Delight.** Opening Pace after lunch should feel like finding a finger holding the right page. The saved step is already visible. One press returns to the linked material. On completion, the check appears under the finger and the next row waits until the person is ready. No automatic next session.

## Depth after the first version

- **Projects.** Group related tasks under named headings, reorder by hand and show finished work in a log. Turn a large task into editable steps without losing its deadline, source or history. Show one concrete starting step. No model required.
- **Time planning.** Display actual events and proposed work in chronological order. A 15-minute gap can fit a 10-minute task. A longer task offers **Work for 10 minutes** without changing its estimate. Preview conflicts and the calendar destination before reserving time. A disconnected or partial calendar can still show known events. Indicate unknown coverage before suggesting free time.
- **Change of plan.** Move or remove a work block independently of the task. Never edit an appointment when rescheduling a task. If another event fills the gap, name the overlap and offer to move the block. Keep planning optional.
- **Recurring work.** Separate “every Monday” from “seven days after I finish.” Show the next date before saving. Completing one occurrence once creates at most one next instance. Undo removes an untouched generated instance. Preserve later edits and explain them if undo needs review.

## Interruptions and limits

One active focus session per workspace. Starting a different task offers **Pause Pond report and start** or **Stay here**. Retain the previous step. If another view finishes the active task, show the result and stop its timer. If a source disappears, hide protected details and allow dismissal of a stale session. Never re-create a deleted task from the timer. A notification denial affects alerts only.

## What to study and offer

**Things 3** leads interaction design. Study its [insertion gesture](https://culturedcode.com/things/support/articles/2803582/) and [two kinds of dates](https://culturedcode.com/things/support/articles/2803579/). Use Structured for reading the day at a glance. TickTick and Superfocus inform focused work and planning. Look to Goblin Tools for breaking work down, Fantastical for legible time and Due for reminders a person deliberately sets.

Offer **Focus timer**, **Calendar and day plan**, **Top three** and **Reminders**. A shortened list always says how many tasks are hidden. Hiding a timer keeps the step and gives the person a way to end any active session.

## Acceptance and measurement

- **Pilot target.** After a surprise interruption and restart, resume the correct second task and step within ten seconds without retyping. Count success only if the person can say when it is due and finish it deliberately.
- **Date test.** Move Wednesday’s work to Thursday and then Anytime. Friday’s deadline persists in Folio and Pace. Complete in either view, retry, then undo. Both views agree throughout.
- **Clock test.** Pause a 25-minute session after ten minutes. Reopen an hour later with 15 minutes left. Resume and let it expire in another mode. The task remains open. Returning to Pace reveals one choice beside it.
- **Surface equivalence.** Start, pause, inspect, resume and complete by task ID using CLI and keyboard. On phones test one hand, touch cancellation and largest text. Keep “Mark task done” readable in full. A screen reader announces the selected task and step without reading every second.
