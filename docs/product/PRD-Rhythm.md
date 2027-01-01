# Rhythm · Return to a routine that fits today

[All five experiences](README.md) · [Current Daybook behavior](../looks.md) · [Private data and backup](../privacy.md)

**Success.** After a week away I can see what I did last time, choose what fits today and record it once. I can look back at how I felt without turning a missed day into a debt.

## The person and the problem

Someone who walks around the block needs a quick way to remember the walk. Someone halfway through a strength session needs the previous set, the right units and a large target under a tired thumb. A person who only wants to name how the day felt should never have to start a workout. All three are keeping a record of their own life.

**Today.** Daybook supports check-ins, mood history, goals, trends, fasting, weight and imports. Home can show an active fast. Structured walks and set-by-set training with previous values need a first-class place alongside reflection.

## First usable version

### First 30 seconds

**Check in or move** shows “How do you feel?” with named choices already visible. Tap **Good**, then **Save**. Today now reads “Good” with the time. Tap the entry to change it. A person here for movement can instead tap **Log movement → Walk**, enter 20 minutes and save. The walk appears on today’s date. Test each route from an empty workspace. Neither route requires the other, a goal, a health permission or a journal entry.

### A small choice each day

Open with **Check in** and a visible **Log movement**. No survey. After the first activity offer **Keep this routine here**. If chosen, put that routine first on subsequent visits. An unfinished session takes precedence. Keep the other action in reach. Do not reorder based on mood, missed days or guesses about health.

Below the main action show a seven-day strip with actual entries. Choose a day to see or correct its records. A blank day means “No entry.” Rest is an explicit choice. Avoid scores, red gaps, streak resets and catch-up prompts. A missed week opens on today.

### Check in without a journal assignment

Choose one of up to five named feelings. Text labels stay visible alongside the symbols. A selection opens a review with **Save** in the same reach. Energy, activity and a sentence are optional. Keep the keyboard closed until requested. Let people record more than one moment in a day. A later check-in never overwrites the morning.

Offer **How did that feel?** after movement. **Skip** leaves a complete activity. A linked check-in refers to the activity already saved. It never creates a second workout. Someone can remove the mood without touching the workout.

### Walk or log a workout

| Situation | What the person does | What is saved |
| --- | --- | --- |
| Just got home | Choose **Walk**, enter 20 minutes, save. | One finished walk on the chosen day. No location or route required. |
| Starting a walk | Start elapsed time, pause, resume, finish and confirm. | One duration excluding pauses. The timer and manual entry are alternatives. |
| First strength session | Choose **Strength**, name an exercise, enter 8 reps and tap **Log set** twice. Finish. | One workout with two completed sets. Load is optional for bodyweight work. |
| After time away | Open that exercise. See “Last time · 2 sets of 8 · May 4.” Choose 6 reps and log one set. | One new workout with one set of 6. The earlier workout remains unchanged. |
| Need a break | Choose **Rest today**, or simply close the app. | Only an explicit choice saves rest. Neither adds movement or a missed goal. |

For strength, put the exercise name, previous effort and current input above the keyboard. Show each completed set with reps, optional load and unit. Keep **Log set** and **Finish workout** distinct. A previous value is a suggestion until confirmed. **Use last set** fills the fields without logging. Each deliberate press adds a set, while replaying a pending save adds none. Undo the last set or edit an earlier one in place.

Require a positive duration or at least one completed set before finishing. A draft with no work can be discarded. A negative value explains what to fix and keeps the other fields. Use consistent units for comparisons and preserve the entered unit. An unknown load stays unknown.

**Delight.** On the second visit, yesterday’s work sits beside an empty space for today. A single press brings back the values someone wants. Finishing fills exactly one day on the strip. The person can tap it to see the two sets they just entered. Rest receives the same quiet acknowledgment as a workout.

## Rules that make the week believable

- Distinguish workouts, active days and sets. Two workouts on Monday are two sessions, one active day. A walk and a mood about the walk remain one session. List the records behind every total.
- Use the workspace week start and show the dates. Attribute a session to the local day it began and store elapsed duration separately. Editing the start date moves it between weeks. Hide unfinished sessions from totals. An interrupted session offers **Resume**, **Finish at…** or **Discard** on return. Never assume a day-long workout.
- A rest marker can coexist with an earlier walk. It means the person chose to rest. Do not erase the walk or award exercise credit for rest. Changing a goal applies from the chosen date. A gap carries no debt forward.
- Count sessions after corrections. A deleted set changes volume without erasing the workout. Removing the last set asks whether to remove the workout or keep editing. Show the effect on any linked check-in and preserve it unless separately deleted.

## Depth after the first version

- **Training.** Save an ordered routine, add exercises, reuse a previous session, reorder or skip an exercise, and optionally start a rest timer after a set. Empty future sets have no credit. Never increase the suggested load automatically. An interruption returns to the correct exercise.
- **History.** Offer a calendar, a year of days and **On this day**. A day with multiple moods shows multiple entries in time order. Filter by activity, mood and date. Every chart opens the contributing entries. Use labels and accessible summaries alongside color.
- **Explore a question.** For “How did evenings feel on walking days?” take the last evening check-in per day in the chosen range. Compare days with a logged walk to days with a check-in and no logged walk. Label the groups precisely. Show counts, dates and missing days. With fewer than five check-in days in either group, show the entries and “Too few days to compare.” Above that, show distributions and sample sizes without a causal claim or advice. The threshold is a proposed display rule.
- **Imports.** Preview Daylio, Zero or a permitted health source separately. Show date, time zone, units, overlaps and rejected rows. Ask about ambiguous times. Match known source IDs and review possible manual duplicates. Never silently combine two similar sets. A denied connection leaves manual logging intact.

## What to study and offer

Use Daylio for an easy check-in, Finch for kindness on return and **Hevy** for the actual work of logging physical training. Study [Gentler Streak](https://developer.apple.com/news/?id=3m0ht22s) for rest, [How We Feel](https://apps.apple.com/us/iphone/story/id1638393948) for finding words and Streaks for quick actions. Zero and Fabulous inform optional tracking and routine cues.

Offer **Routine reminders**, **Workout rest timer**, **Health import**, **History comparisons** and an optional **Adult fasting log**. Keep weight and fasting out of the default path. Do not offer fasting or weight goals in a child experience. Defer age-dependent prompts until audience safeguards exist. No medical interpretation, calorie targets, competition or coaching based on sensitive information.

## Acceptance and measurement

- **Pilot target.** Log a walk within 15 seconds or two supplied sets within 30 seconds. Return after a simulated week and record a different effort without rebuilding the routine. Ask what changed this week. A correct count and recognition of the prior effort are required.
- **History test.** Log two sets of eight, add a mood and retry save. Expect one workout, two sets, 16 reps and one linked check-in. Change the second set to six. Expect 14 reps. Add a walk that day and verify two sessions on one day.
- **Privacy test.** Schedule time on an approved calendar. Preview “Busy” before writing. Check that exercise, mood, weight and journal details are absent from general search, widgets and unauthorized sessions. Disconnect the source and restart.
- **Surface equivalence.** Log, resume, correct, list a week and inspect a prior effort by ID via CLI and apps. At large text mood choices become full-width rows. A screen reader distinguishes previous values, current inputs and completed sets. A rest timer can be skipped silently.
