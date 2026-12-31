# Quick notes: Mac capture, voice nudge and filing the inbox

Status: approved by Usman on 2026-12-30 (second version, with ⌘' as the default key). The voice recorder is a separate design that follows this one.

## Why

The December 2026 research on note apps found one pattern ahead of the rest: people keep the app that lets them write a thought down before the app is open. Sakina has this on the phone (landed on `main` on 2026-12-30: an iPhone "Save quick note" action, an Android quick-note widget, and a Notes inbox). The Mac has nothing. On the Mac you must bring Sakina forward, which costs your place in whatever you were doing. The inbox also files one capture at a time, so the more you capture, the more taps it takes to clear. And speaking is often faster than typing, but nothing in Sakina points you to it.

## Goals

1. On the Mac, save a thought from any app in under five seconds without Sakina's window coming forward.
2. Make speaking the obvious alternative to typing wherever you capture, on the Mac, iPhone and Android, using the voice typing each device already has.
3. Clear the whole inbox in one action.

## Decisions from Usman (2026-12-30)

- Mac capture is a shortcut and a small box inside Sakina. The inbox stays, with an "Add all" button.
- The shortcut is two keys, not three, and you can change it.
- No Swift. Sakina is on Rune and stays on one stack.
- Voice typing is offered with a gentle nudge on all three platforms and uses each device’s own dictation service.
- Voice recording is to be a first-class way to capture. That is the next design.

## Not in this design

- Sakina's own record button with a live transcript (the voice recorder design, next).
- Keeping audio.
- iPhone Control Center and share sheet.
- A new menu bar icon.
- Keeping Sakina running after you quit it, or starting it at login. The shortcut works while Sakina is running.
- Any AI feature.

## What must never happen

- A capture is lost. A failed save keeps your text in the box. Filing checks the day's note before deleting the inbox copy, as it does today.
- A capture reaches search or the assistant before you file it. The inbox stays the holding place.
- Capturing moves you. The box must not bring Sakina's main window forward, and closing it returns you to the app you were in.
- Sakina listens without being asked. Voice starts only when you press a mic button or your device's own dictation key.
- Text arrives through a link. The existing rule stays: `sakina-rune://` links open a blank editor and never carry text.

## Part 1: Mac quick capture

```
┌ Quick note ─────────────────────────┐
│ call dentist about the crown    🎤  │
└────────────── Return saves · Esc ───┘
```

- **Key:** ⌘' (command, apostrophe) by default, from any app, while Sakina is running.
- **Closing and reopening:** Closing the main Mac window leaves Sakina running. The shortcut still opens just the capture box. Click Sakina’s Dock icon to reopen the main window. Quit Sakina (⌘Q) to stop the shortcut.
- **Changing the key:** Settings shows "Quick note shortcut: ⌘'" with **Change** and an on/off switch. Change waits for your next key press and saves it. A shortcut needs ⌘, ⌥ or ⌃ plus one key. Sakina refuses a short list that would break the Mac (such as ⌘Q, ⌘W, ⌘Tab, ⌘Space, ⌘C, ⌘V) and says why.
- **Box:** a small floating panel in the upper middle of the main display, with one text field and a mic button. Return saves. Shift+Return adds a line. Esc closes the box and keeps what you typed for the next time it opens.
- **Save:** the text is trimmed and written to the inbox folder the app already reads on the Mac (`QuickNotes` in Sakina's data folder), as one Markdown file named with a new UUID. The rules match the phone apps: not empty, at most 65,536 bytes, no NUL bytes. An empty box just closes. Text that is too long stays in the box with a one-line reason.
- **After saving:** the box closes. The inbox count in Notes updates without Sakina coming forward.
- **If the key is taken:** when macOS reports the clash, Sakina shows one notice naming the key and turns the switch off until you pick another. macOS reports it for its own shortcuts and for apps that claimed the key exclusively. It says nothing about most other apps, so a clash with one of those can go unnoticed. (Corrected 2026-12-30 after reading the toolkit.)
- **Does nothing when:** Sakina is locked, in the sample (demo) workspace, or Notes is turned off. These are the conditions under which the inbox is hidden today.
- **Inbox reload:** the Mac reloads the inbox when Sakina regains focus, as the phone apps already do.

Why ⌘' and not ⌘/: a system-wide shortcut takes the key away from every other app while Sakina runs. ⌘/ comments out a line in code editors and opens the shortcut list in Slack and Google Docs. ⌘' is used by very few apps. On Usman's Mac, ⌘Space (Raycast), ⌃Space (Spotlight) and ⌘⌥Space (Finder search) are taken, and Option combinations act as Meta in his terminal. Anyone who wants ⌘/ can set it with Change.

## Part 2: voice nudge

Voice here means the voice typing the device already provides. Processing depends on the device and speech service. Android asks for offline recognition but cannot require it. Sakina adds no speech code of its own in this design. Rune's text fields already accept dictated text.

- **Mac:** the mic button in the quick note box starts the Mac's dictation into the box. The Mac's own dictation key works there too.
- **Android:** the quick-note screen already starts the phone's speech recogniser, preferring the offline model, when opened for speaking. It gains a mic button so you can also start speaking after it opens.
- **iPhone:** iOS does not let an app start the keyboard's dictation. So the blank note opened by the "New note" widget shows the hint below, and `docs/notes.md` gives a two-step Shortcut for the Action Button: "Dictate text", then "Save quick note". One press, speak, saved, without opening Sakina.
- **The nudge:** a single grey line under the field, "Press 🎤 to speak" on the Mac and Android, "Tap 🎤 on the keyboard to speak" on iPhone. It shows the first three times the box opens on that device, then never again. The mic button stays.
- **If voice is unavailable** (dictation turned off, no recogniser): the mic button shows one line saying how to turn it on, and typing works as before.

## Part 3: filing the inbox

```
Quick notes · 3 in inbox
  14:02   call dentist about the crown      Add
  11:40   idea: random-note button          Add
  Dec 29  book flights                      Add
[ Add all to their days ]
```

- The card lists captures newest first: the time (or the date when it is not today), the first line, and an **Add** button for that capture. It shows at most five, then "and N more".
- **Add** files that one capture into its day's note and opens the note, as today.
- **Add all to their days** appears when there are two or more. It files every capture, oldest first, so a day's entries land in time order. It then stays on the Notes list and says what happened, for example "Added 3 quick notes to 2 days."
- Each capture is filed exactly as today: appended to `Day YYYY-MM-DD` under a `### HH:MM` heading with its `^quick-<id>` marker, checked on disk, then removed from the inbox. The marker already stops a duplicate if filing is retried.
- If one capture fails, filing stops. The rest stay in the inbox and the notice says how many were added and why it stopped.
- Filing is still refused while a draft is unsaved.

## How it is built

- **Rust on Rune only.** The toolkit (`rune`, pinned at `af2e602`) has a global shortcut (`AppHandle::register_shortcut`, which on the Mac uses the system hot-key call that needs no permission prompt), floating panel windows (`WindowOptions::launcher_panel`) and more than one window per app (`App::window` with `App::keep_running`). Its `examples/launcher` is a notes app with a shortcut-opened panel. Build Part 1 on those.
- The Android mic button is a small change to the existing Kotlin quick-note screen. Android's shell is Kotlin today; this adds no new language.
- No Swift is added or changed.

## Approaches considered

**Mac capture**

- **A. Shortcut and box inside Sakina (picked by Usman).** Fast, no setup, works only while Sakina runs.
- B. Turn on the iPhone "Save quick note" action for the Mac. Works when Sakina is closed, but the key is set up by hand in the Shortcuts app and the text goes through the system's slower prompt.
- C. No code: bind the existing "open today's note" link to a key. It brings Sakina forward, which is the interruption this design removes.

**Voice**

- **A. Point to the device's own voice typing (this design).** No speech code or new permissions in Sakina. Weakest on iPhone, where the app cannot start dictation itself.
- B. Sakina's own record button on each platform's local speech model. One tap everywhere, a live transcript, hold-to-talk. This is the voice recorder Usman asked for and needs its own design: microphone and speech permissions, and calling Apple's speech framework from Rust.
- C. Ship one speech model inside Sakina. Same behaviour everywhere, but a large download and it ignores the good models the devices already have. Ruled out by Usman's direction.

**Filing**

- **A. Keep the inbox, list everything, add "Add all" (picked by Usman).** Keeps the hold before search and the assistant.
- B. No inbox: append to today's note when Sakina opens. Fewer taps, but text from Siri or a Shortcut would reach search and the assistant unseen.

## Constraints

- Work starts from `main` at `2806269` or later, which holds the phone capture work and the inbox (`crates/sakina-app/src/ui/notes/inbox.rs`).
- The Mac app is the sandboxed 0.70 preview built by `scripts/rune-mac.sh`, not the installed 0.65 app.
- The inbox file format is fixed by the phone apps: UUID file name, `.md`, not empty, at most 65,536 bytes.

## Checks

- Automated: filing all across two days; filing a capture that is not the newest; a retry after a failure adds nothing twice; save rules for the box (empty, too long, NUL, UUID file name); the key does nothing when the switch is off, in the sample workspace or when locked; a changed key is saved and used; refused keys are refused; the nudge stops after three showings.
- Close the main window, summon the box with ⌘', save a capture, and click the Dock icon. Confirm the main window reopens with the updated inbox. Quit and check that the key is released.
- By hand on a real Mac: the box opens over another app, Sakina stays behind, focus returns to the other app, the mic button starts dictation, the taken-key notice appears for a key macOS itself uses.
- By hand on a phone: the Android mic button, and the iPhone Action Button Shortcut from `docs/notes.md`.
- `docs/notes.md` gains a short "Quick notes" section covering the Mac key, voice and the inbox.

## Left to the builder

- Exact panel size and position, and how the panel talks to the main window (follow the toolkit's launcher example).
- Whether the toolkit can swap a global shortcut while the app runs. If it cannot, a changed key applies the next time Sakina starts, and Settings says so.
- How the toolkit reports a key that is already taken.
- Whether the Mac lets Sakina start dictation from the mic button without Swift. If it does not, the button shows which key to press instead.
- Final wording of notices.
