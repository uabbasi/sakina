# Quick Notes Capture Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Save a thought from any Mac app with ⌘' without Sakina coming forward, point to voice typing on Mac, iPhone and Android, and file the whole quick-notes inbox in one action.

**Architecture:** The capture box is a second Rune window (a floating launcher panel with its own small state) added to the existing app with `App::window`. The global shortcut is registered at run time on the main app's handle, so the handler can read the main state and the key can be swapped without a restart. Saving is one plain function that writes a UUID-named Markdown file into the inbox folder the app already reads; filing reuses the existing per-capture routine.

**Tech Stack:** Rust, the `rune` toolkit pinned at `af2e602` (`App::window`, `WindowOptions::launcher_panel`, `AppHandle::register_shortcut`), `sakina_storage::Folder`, Kotlin for one button on the existing Android quick-note screen.

**Spec:** `docs/superpowers/specs/2026-12-30-notes-capture-design.md`

## Global Constraints

- No Swift is added or changed. New code is Rust on Rune. The only non-Rust change is the Android mic button in `QuickNoteActivity.kt`.
- Work starts from `main` at `2806269` or later, in a personal worktree.
- Inbox file format is fixed: file name `<uuid>.md`, body trimmed, not empty, at most 65,536 bytes, no NUL bytes.
- A capture stays out of search and the assistant until filed. Nothing here may write a capture anywhere but the inbox folder.
- The capture box never brings Sakina's main window forward. `sakina-rune://` links still never carry text.
- Voice starts only when the person presses a mic button or their device's own dictation key.
- Default shortcut is `super+quote` (shown as ⌘'). A shortcut needs ⌘, ⌥ or ⌃ plus one key.
- The voice nudge shows at most three times per device.
- Every task ends green on: `CARGO_TARGET_DIR=$HOME/worktrees/.build/sakina CARGO_INCREMENTAL=0 scripts/rune-check.sh` (format, clippy with warnings as errors, all workspace tests).
- Commits go on the feature branch only. No push and no pull request until Usman asks. End each commit message with `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`.

## Review Focus

1. Two captures made in the same minute on one day: both must land under their own `### HH:MM` heading, neither treated as a duplicate of the other. Pinned in Task 1.
2. A capture that changed or vanished on disk between listing and pressing Add (the phone app, or a second copy of Sakina): Add reports it, reloads the list and loses nothing. Pinned in Task 1.
3. Text near the limit made of multi-byte characters, and text that is only spaces and newlines: the limit counts bytes after trimming, and blank text closes the box without a file. Pinned in Task 3.
4. A saved shortcut string that no longer parses (edited data, toolkit upgrade): Sakina falls back to ⌘' without an error. Pinned in Task 2.
5. Pressing the shortcut while the box already holds unsaved text: the text stays. Pinned in Task 3.

## File Structure

| File | Responsibility |
|---|---|
| `crates/sakina-app/src/ui/notes/inbox.rs` (modify) | Inbox list, per-capture Add, Add all |
| `crates/sakina-app/src/ui/quick.rs` (create) | Save rules, shortcut setting and recorder, Settings card. `#[cfg(any(target_os = "macos", test))]` |
| `crates/sakina-app/src/ui/quick/panel.rs` (create) | Capture box state and view, window attach, shortcut registration, dictation. Same cfg through its parent |
| `crates/sakina-app/src/workspace.rs` (modify) | Three saved settings, one transient flag |
| `crates/sakina-app/src/lib.rs` (modify) | Attach the box, sync the shortcut, reload the inbox on Mac focus |
| `crates/sakina-app/src/ui.rs`, `ui/notes.rs` (modify) | Module line, Settings card placement, recorder hook, nudge counter, iPhone hint |
| `platforms/android/.../QuickNoteActivity.kt` (modify) | Mic button and hint |
| `docs/notes.md` (modify) | "Quick notes" section |

---

### Task 0: Workspace

- [ ] **Step 1:** From `~/dev/sakina` run `~/bin/wt list`, then `~/bin/wt add feature/quick-capture main`. Work only in the path it prints.
- [ ] **Step 2:** Move `docs/superpowers/specs/2026-12-30-notes-capture-design.md` and this plan from the primary checkout (where they are untracked) into the worktree at the same paths.
- [ ] **Step 3:** Commit both files: `git add docs/superpowers && git commit -m "Add the quick notes capture design and plan"`.
- [ ] **Step 4:** Run the gate from Global Constraints. Expected: passes, proving a clean baseline.

---

### Task 1: List the inbox, add one, add all

**Files:**
- Modify: `crates/sakina-app/src/ui/notes/inbox.rs` (tests live at the bottom of the same file, beside the existing one), `crates/sakina-app/src/lib.rs` (`on_focus`)

**Interfaces:**
- Consumes: existing `refresh`, `folder`, `local`, `open`, `has_draft`, `State::display`, `State::write_note`, `State::replace_note`.
- Produces: `pub(crate) fn refresh(s: &mut State)` unchanged in signature, now leaving `s.library.quick` sorted oldest first by `(modified, path)`. Internal: `fn store(s: &mut State, name: &str) -> Outcome<usize>`, `fn file(s: &mut State, name: &str) -> Outcome`, `fn file_all(s: &mut State) -> Outcome`, `fn preview(body: &str) -> String`.

Test helper for all tests in this task: write a capture with a fixed modified time using `std::fs::File::set_modified`. Use these instants in **milliseconds**, the unit of `Document.modified` and `State::display` (build the `SystemTime` with `Duration::from_millis`): `A = 1_773_144_000_000` (2026-03-10 12:00 UTC), `A2 = 1_773_144_300_000` (12:05 the same day), `B = 1_773_316_800_000` (2026-03-12 12:00 UTC).

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn add_all_files_oldest_first_across_two_days()
// captures "first" at A, "second" at A2, "other day" at B; refresh; file_all
// assert: inbox folder has no .md files; s.library.quick is empty
// assert: the note titled s.display(A, "Day %F") contains "first" before "second"
// assert: the note titled s.display(B, "Day %F") contains "other day"
// assert_eq!(s.notice, "Added 3 quick notes to 2 days.");

#[test] fn add_files_a_capture_that_is_not_the_newest()
// captures at A and B; file(&mut s, <name of the A capture>) is Ok
// assert: the A file is gone, the B file remains, quick.len() == 1

#[test] fn two_captures_in_one_minute_both_land()
// "one" and "two" both at A; file_all
// assert: the day note contains "one" once and "two" once, and two "^quick-" lines

#[test] fn add_all_stops_at_the_first_failure_and_keeps_the_rest()
// captures at A, A2, B; refresh; then overwrite the A2 file on disk with other text
// let err = file_all(&mut s).unwrap_err();
// assert!(err.starts_with("Added 1 of 3 quick notes. "));
// assert: A file gone; A2 and B files still on disk

#[test] fn add_on_a_row_that_vanished_reloads_the_inbox()
// captures at A and B; refresh; delete the A file on disk; file(&mut s, <A name>) is Err
// assert: quick.len() == 1 (the list was reloaded) and the B file is untouched

#[test] fn retry_after_a_crash_between_save_and_removal_adds_nothing_twice()
// capture "once" at A; pre-write the day note with the exact entry file() would append
// (### HH:MM, text, ^quick-<id>); file() is Ok; the note contains "once" exactly once; inbox file gone

#[test] fn an_unsaved_draft_blocks_add_all()
// compose a draft; file_all is Err("Finish your draft first. Your quick notes are still in the inbox.")
// assert: every inbox file still on disk

#[test] fn the_add_all_button_shows_its_result()
// two captures; render the Notes page through Runtime; tap "file-quick-all"
// assert_eq!(rt.state.notice, "Added 2 quick notes to 1 day.") when both are on day A
// (the button wrapper clears the notice before the handler, so the handler's text must survive)

#[test] fn preview_is_the_first_non_blank_line_cut_to_80_characters()
// assert_eq!(preview("\n\n  call dentist \nmore"), "call dentist");
// assert_eq!(preview(&"é".repeat(200)).chars().count(), 80);
```

- [ ] **Step 2: Run them and see them fail**

Run: `CARGO_TARGET_DIR=$HOME/worktrees/.build/sakina cargo test --locked -p sakina-app --features sqlite inbox`
Expected: compile errors for `file_all`, `store`, `preview`.

- [ ] **Step 3: Implement**

- `refresh`: after the existing filter, sort oldest first by `(modified, path)`. `Folder::notes` returns newest first today, so the current card's `.last()` is the oldest capture; do not rely on that order.
- `lib.rs` `on_focus`: widen the cfg on `ui::notes::inbox::refresh(s)` to `any(target_os = "ios", target_os = "android", target_os = "macos")`.
- `store(s, name) -> Outcome<usize>`: today's `file` body with three changes. It finds the capture by name anywhere in `s.library.quick` (not only the last). It removes it from the list with `retain(|n| n.path != name)` (not `pop`). It returns the index of the day's note where `file` used to call `open`. The draft guard, the byte comparison, the `^quick-<id>` marker and the verify-before-remove step stay exactly as they are.
- `file(s, name) -> Outcome`: `store`, then `open(s, i)`.
- `file_all(s) -> Outcome`: refuse a draft with `"Finish your draft first. Your quick notes are still in the inbox."`. Walk the names oldest first calling `store`. Track the count filed and the set of day titles. On the first error return `Err(format!("Added {done} of {total} quick notes. {error}"))`. On success set `s.notice` to `"Added {n} quick notes to {d} days."`, with `quick note` and `day` singular when the number is 1, and open nothing.
- `view`: header `"Quick notes · {n} in inbox"`. Then the five newest captures, newest first, one row each: `%H:%M` when the capture's day is `s.day()` and `%b %-d` otherwise, `preview(body)`, and an action keyed `file-quick-{row}` labelled `Add` (row 0 is the newest). Past five, one line `"and {n} more"`. Keep the line `"On this device until added to {target} as Markdown."`. When there are two or more captures, add an action keyed `file-quick-all` labelled `Add all to their days`.

- [ ] **Step 4: Run the tests and the existing inbox test**

Run: same command as Step 2. Expected: all pass, including `capture_is_private_until_filed_and_a_stale_daily_file_never_consumes_it`.

- [ ] **Step 5: Commit**

```bash
git add crates/sakina-app/src/ui/notes/inbox.rs crates/sakina-app/src/lib.rs
git commit -m "List every quick note in the inbox and file them all in one action"
```

---

### Task 2: The shortcut setting: default, change, refuse, keep

**Files:**
- Create: `crates/sakina-app/src/ui/quick.rs`
- Modify: `crates/sakina-app/src/workspace.rs`, `crates/sakina-app/src/ui/notes.rs` (top of `shortcut`), `crates/sakina-app/src/ui.rs` (module line, `Notebook` arm of `settings`)

The setting is saved here and takes effect in Task 3. Gate the module, the `quick_recording` field, the `notes.rs` hook and the Settings card all with `#[cfg(any(target_os = "macos", test))]`, so no platform compiles unused code (the gate treats warnings as errors).

**Interfaces:**
- Produces, in `Data` (each `#[serde(default)]`): `pub quick_key: Option<String>`, `pub quick_key_off: bool`. In `State` (set false in `State::empty`): `pub quick_recording: bool`.
- Produces, in `quick.rs`: `pub(crate) const DEFAULT_KEY: &str = "super+quote";` `pub(crate) fn key(s: &State) -> rune::Shortcut` `pub(crate) fn label(key: &rune::Shortcut) -> String` `pub(crate) fn record(s: &mut State, ev: &rune::KeyEvent, physical: Option<rune::PhysicalKeyCode>) -> bool` `pub(crate) fn recording(s: &State) -> bool` `pub(super) fn settings(s: &State, t: Theme) -> El`.

- [ ] **Step 1: Write the failing tests** (in `quick.rs`). Build physical keys with `"super+quote".parse::<rune::Shortcut>().unwrap().physical_key()` so the tests do not name key-code variants.

```rust
#[test] fn the_default_key_is_command_apostrophe()
// assert_eq!(label(&key(&s)), "⌘'");
// assert_eq!(label(&"ctrl+alt+n".parse().unwrap()), "⌃⌥N");
// assert_eq!(label(&"shift+super+slash".parse().unwrap()), "⇧⌘/");

#[test] fn recording_saves_the_new_key_and_it_survives_a_relaunch()
// s.quick_recording = true; record(&mut s, &<event for super+slash>, Some(<slash key>)) == true
// assert_eq!(s.data.quick_key.as_deref(), Some("super+slash")); assert!(!s.quick_recording);
// assert_eq!(s.notice, "Quick note shortcut is now ⌘/.");
// State::open(same root): label(&key(&reopened)) == "⌘/"

#[test] fn recording_refuses_reserved_and_unmodified_keys()
// super+q: notice == "⌘Q is used by the Mac. Pick another shortcut."; quick_key unchanged; still recording
// plain "n" and shift+n: notice == "Use ⌘, ⌥ or ⌃ with one key."; unchanged; still recording
// Escape with no modifiers: recording ends, quick_key unchanged, notice empty

#[test] fn leaving_settings_stops_recording()
// Change pressed, then the page or Settings section changes: recording(&s) is false,
// record(&mut s, <super+slash>) returns false, clears quick_recording and leaves quick_key unchanged

#[test] fn an_unparseable_saved_key_falls_back_to_the_default()
// s.data.quick_key = Some("not a key".into()); assert_eq!(label(&key(&s)), "⌘'");
```

- [ ] **Step 2: Run and see them fail.** `cargo test ... quick`. Expected: missing items.

- [ ] **Step 3: Implement**

- `key`: parse `quick_key`, or `DEFAULT_KEY` when it is absent or does not parse.
- `label`: from the canonical string (`Shortcut`'s `Display`, order `ctrl+alt+shift+super`): `ctrl` ⌃, `alt` ⌥, `shift` ⇧, `super` ⌘, then the key: `quote` `'`, `slash` `/`, `comma` `,`, `period` `.`, `semicolon` `;`, `backquote` `` ` ``, `space` `Space`, a single letter or digit upper-cased, anything else with its first letter upper-cased.
- `recording`: `s.quick_recording && s.page == Page::Settings && s.settings == Settings::Notebook`. The recording tests set that page and section first.
- `record`: when `!recording(s)`, clears `quick_recording` and returns `false`; otherwise always `true`. Bare Escape ends recording. A press with no physical key, or one `Shortcut::from_physical_key(physical, ev.mods)` rejects (a modifier on its own), is ignored. Refuse when the canonical string has none of `ctrl+`, `alt+`, `super+`. Refuse when it is in `const RESERVED: [&str; 14] = ["super+q", "super+w", "super+tab", "super+space", "super+c", "super+v", "super+x", "super+z", "super+a", "super+s", "super+comma", "super+h", "super+m", "super+backquote"]`. Otherwise `s.update` sets `quick_key = Some(canonical)` and `quick_key_off = false`, end recording, set the notice.
- `settings`: a card with heading `Quick note shortcut`; the line `Press {label} in any app to save a thought to the Notes inbox. It works while Sakina is running.`; a button keyed `quick-change` labelled `Change` that calls `tx.blur()` and sets `s.quick_recording = true` (`on_key` only sees keys the focused control leaves), replaced while `recording(s)` by the line `Press the new shortcut, or Esc to cancel.`; a button keyed `quick-toggle` labelled `Turn off` or `Turn on` that flips `quick_key_off`. Follow the `timer-menu` button in `ui/timer.rs` for the `s.update` pattern.
- `ui/notes.rs`, first lines of `shortcut`: `if s.quick_recording && crate::ui::quick::record(s, ev, tx.physical_key()) { return true; }`.
- `ui.rs`, `Notebook` arm: add `.child(quick::settings(s, t))` under the task's cfg.

- [ ] **Step 4: Run the tests.** Expected: pass.

- [ ] **Step 5: Commit**

```bash
git add crates/sakina-app/src/workspace.rs crates/sakina-app/src/ui/quick.rs crates/sakina-app/src/ui/notes.rs crates/sakina-app/src/ui.rs
git commit -m "Add a changeable quick note shortcut setting with a default of Command-apostrophe"
```

---

### Task 3: Save rules and the Mac capture box

**Files:**
- Create: `crates/sakina-app/src/ui/quick/panel.rs`
- Modify: `crates/sakina-app/src/ui/quick.rs` (`mod panel;`, `save`, `allowed`), `crates/sakina-app/src/ui/notes.rs` (`nudge`), `crates/sakina-app/src/workspace.rs` (`voice_hints`), `crates/sakina-app/src/lib.rs`

**Reference to follow:** `examples/launcher/src/main.rs` and `views.rs` in the pinned toolkit (`~/.cargo/git/checkouts/rune-*/af2e602/examples/launcher`). The box is that example's launcher with one multi-line field.

**Interfaces:**
- Consumes: `quick::key`, `quick::label`, `quick::recording`, `ui::notes::inbox::refresh`.
- Produces, in `quick.rs`: `pub(crate) fn save(folder: &std::path::Path, text: &str) -> Outcome<String>` (the new file name) and `pub(crate) fn allowed(s: &State) -> bool`. In `Data`: `#[serde(default)] pub voice_hints: u8`. In `ui/notes.rs`, under `#[cfg(any(target_os = "macos", target_os = "ios", test))]`: `pub(crate) fn nudge(s: &mut State) -> bool`.
- Produces: `pub(crate) struct Quick { pub text: rune::TextEdit, pub folder: Option<PathBuf>, pub hint: bool, pub error: String }` `pub(crate) fn view(q: &Quick, cx: &mut rune::Cx<Quick>) -> El` `fn submit(q: &mut Quick, tx: &mut Tx)` `fn prepare(q: &mut Quick, folder: PathBuf, hint: bool)` and, under `#[cfg(target_os = "macos")]`: `pub(crate) fn attach(app: &mut rune::App<State>)` `pub(crate) fn sync(s: &mut State) -> bool` (true when it changed `s`).

- [ ] **Step 1: Write the failing tests**. In `quick.rs`:

```rust
#[test] fn save_writes_one_uuid_markdown_file_the_inbox_shows()
// root = tempdir; s = State::open(root); folder = s.root.join("QuickNotes") (not yet created)
// let name = save(&folder, "  call dentist \n").unwrap();
// assert!(uuid::Uuid::try_parse(name.strip_suffix(".md").unwrap()).is_ok());
// assert_eq!(std::fs::read_to_string(folder.join(&name)).unwrap(), "call dentist");
// crate::ui::notes::inbox::refresh(&mut s); assert_eq!(s.library.quick.len(), 1);

#[test] fn save_counts_bytes_after_trimming_and_refuses_blank_long_and_nul()
// assert!(save(&folder, " \n\t ").is_err());
// assert!(save(&folder, &"a".repeat(65_536)).is_ok());
// assert_eq!(save(&folder, &"a".repeat(65_537)).unwrap_err(), "Too long for a quick note. Shorten it, or write it in Notes.");
// assert!(save(&folder, &"é".repeat(32_769)).is_err());          // 65,538 bytes, 32,769 characters
// assert!(save(&folder, &format!(" {} ", "a".repeat(65_536))).is_ok());
// assert_eq!(save(&folder, "a\0b").unwrap_err(), "Use plain text only.");
// after the refusals: the folder holds only the files from the Ok calls

#[test] fn capture_is_not_allowed_in_the_sample_workspace_when_blocked_or_with_notes_off()
// allowed(&s) is true for a fresh personal State; false after s.demo = true; false after s.blocked = true;
// false after Notes is disabled the way existing tests disable a page

#[test] fn the_nudge_shows_three_times_then_never()
// nudge(&mut s) is true, true, true, false; reopen the State: false
```

In `panel.rs` (they run on Linux CI too). Drive the view with `rune::Runtime::new(Quick { .. }, view, (480., 132.), rune::Env::new(true, 2.))`, sending keys the way `crates/sakina-app/src/tests.rs` does.

```rust
#[test] fn return_saves_the_text_clears_the_box_and_shift_return_adds_a_line()
// folder = tempdir; type "milk"; Shift+Enter; type "eggs"; no file yet; Enter
// assert: exactly one .md file whose text is "milk\neggs"; rt.state.text.text is empty; error empty

#[test] fn a_refused_save_keeps_the_text_and_says_why()
// text = "a".repeat(65_537); Enter
// assert: no file; text unchanged; rt.state.error == "Too long for a quick note. Shorten it, or write it in Notes."

#[test] fn return_on_a_blank_box_writes_nothing()
// text = "  \n"; Enter; assert: the folder holds no .md file; error empty

#[test] fn escape_keeps_what_was_typed()
// type "half a thought"; Escape; assert_eq!(rt.state.text.text, "half a thought"); no file

#[test] fn summoning_again_keeps_unsaved_text()
// q.text holds "draft"; q.error = "old".into(); prepare(&mut q, other_folder.clone(), true)
// assert_eq!(q.text.text, "draft"); assert_eq!(q.folder, Some(other_folder)); assert!(q.hint); assert!(q.error.is_empty());

#[test] fn the_box_shows_the_field_the_mic_and_the_nudge_only_when_asked()
// hint false: rt.find("quick-text") and rt.find("quick-mic") are Some; rt.find("quick-nudge") is None
// hint true: rt.find("quick-nudge") is Some
```

- [ ] **Step 2: Run and see them fail.** `cargo test ... quick`. Expected: missing items.

- [ ] **Step 3: Implement saving, the state, view and submit**

- `save`: trim; blank returns `Err("Write something first.")`; apply the two limits with the messages in the tests; `std::fs::create_dir_all(folder)`; write with `sakina_storage::Folder::open(folder)?.replace(&name, None, text.as_bytes())`, which refuses to overwrite and writes through a temporary file. Map IO errors with the crate's `message`.
- `allowed`: `!s.demo && !s.blocked && !s.scripted && s.enabled(Page::Notes)`, the same test `inbox::refresh` uses.
- `nudge`: when `voice_hints < 3`, add one through `s.update` and return true.
- `view`: one rounded card as in the example's `launcher_view`, without its result rows and resize strips. A multi-line `text_input` keyed `quick-text`, label and placeholder `Quick note`, `.window_drag()` on the row. A button keyed `quick-mic` showing 🎤 (its action comes in Task 4; for now it only moves focus to `quick-text`). A footer line `Return saves · Esc closes`. When `q.hint`, a line keyed `quick-nudge`: `Press 🎤 to speak`. When `q.error` is not empty, a line keyed `quick-error` with it.
- Field keys (`on_input_key`): Enter without Shift calls `submit` and is consumed; Escape calls `tx.close_window()`; everything else is left to the field, so Shift+Enter inserts a line.
- `submit`: blank after trimming closes the window; no folder sets the error `Sakina isn’t ready. Try again.`; otherwise `quick::save`. On `Ok`: clear text and error, `tx.close_window()`, then ask the main window to reload its inbox with `main.update(|s, _| crate::ui::notes::inbox::refresh(s))` when the handles exist. On `Err(e)`: `q.error = e`, window stays open.
- `prepare`: sets `folder` and `hint`, clears `error`, leaves `text` alone.

- [ ] **Step 4: Implement the window and the shortcut** (macOS only, not unit-tested; Task 6 checks it by hand)

- Handles: `static HANDLES: OnceLock<(AppHandle<State>, AppHandle<Quick>)>`. If the compiler rejects `AppHandle` as not `Sync`, use `thread_local!` with the same pair; every use is on the app thread.
- `attach(app)`: take `app.handle()`. Build the box as the example builds its launcher: `App::new(AppSpec::new("Quick note", (480., 132.), || unreachable!(), view)).windowless().init(..)` with the field focused, and `.on_focus(|_, focused, tx| if !focused { tx.close_window() })`. Add it with `app.window(WindowSpec::from_app("quick", panel).options(WindowOptions::launcher_panel()))`. Store both handles.
- `summon(s: &mut State, tx: &mut Tx)`, the shortcut's handler: return when `!quick::allowed(s)`. Compute `s.root.join("QuickNotes")` and `notes::nudge(s)`, pass both to the box with `panel.update(move |q, _| prepare(q, folder, hint))`. Then place and show it exactly as the example's `global_shortcut` handler does: `place(DisplayTarget::Primary, OverlayPlacement::Edge { edge: ScreenEdge::Top, margin: 150.0, align: Align::Center, inset: 0.0 })`, then `activate(token)` when `tx.activation_token()` gives one, else `open()`.
- `sync(s)`: keeps `static BOUND: Mutex<Option<(String, rune::ShortcutId)>>` equal to what is wanted. Wanted is the canonical string of `quick::key(s)` when `quick::allowed(s) && !s.data.quick_key_off && !quick::recording(s)`, else nothing. Releasing the key while recording lets the person press the current shortcut again without opening the box. When they differ: `unregister_shortcut` the old id, then `main.register_shortcut(key, summon)` for the new one. On `Err(ShortcutError::Conflict)`: set `quick_key_off = true` through `s.update` and set the notice `"{label} is used by {owner}. The quick note shortcut is off. Pick another in Settings → Notes."`, where owner is `main.shortcut_owner(&key)` or `another app`. On `Err(ShortcutError::NotRunning)`: do nothing, the next call retries. Any other error: same as Conflict with the error's text as the reason.
- `lib.rs` `start()`: bind the built `App` to a variable, call `ui::quick::attach(&mut app)` under `#[cfg(target_os = "macos")]`, then `app.run()`. In `poll`, before the `if s.demo || s.blocked` early return, call `ui::quick::sync(s)` under the same cfg and OR its result into what `poll` returns. The toolkit runs `poll` again after every handler, so Change, the toggle and a new key need no call of their own. In `on_focus`, when focus is lost, clear `quick_recording` and call `sync`. Re-export `attach` and `sync` from `quick.rs`.

- [ ] **Step 5: Run the tests and the gate.** `cargo test ... quick`, then the full gate. Expected: pass.

- [ ] **Step 6: Commit**

```bash
git add crates/sakina-app/src
git commit -m "Open a quick note box over any Mac app with a global shortcut"
```

---

### Task 4: The Mac mic button starts dictation

**Files:**
- Modify: `crates/sakina-app/Cargo.toml`, `crates/sakina-app/src/ui/quick/panel.rs`

**Interfaces:**
- Produces: `fn dictate() -> bool` (true when macOS accepted the request).

The toolkit has no call for this. macOS has one standard action, `startDictation:`, which the toolkit's own Edit menu already lists. Send it from Rust through the toolkit's Objective-C bindings crate, which is already part of the build.

- [ ] **Step 1: Write the failing test** (in `panel.rs`)

```rust
#[test] fn the_mic_button_says_how_to_turn_dictation_on_when_it_cannot_start()
// tap "quick-mic" (dictate() returns false in test builds)
// assert_eq!(rt.state.error, "Dictation is off. Turn it on in System Settings → Keyboard → Dictation, or type here.");
```

- [ ] **Step 2: Run and see it fail.** Expected: error stays empty.

- [ ] **Step 3: Implement**

- `Cargo.toml`, under `[target.'cfg(target_os = "macos")'.dependencies]`: `rune-objc = { git = "https://github.com/anomalyco/rune", rev = "af2e602af290ded351091bb03aab8a2fccae90db", features = ["app-kit"] }` (the same repository and revision as `rune`). Run `cargo check -p sakina-app` once without `--locked` to update `Cargo.lock`.
- `dictate`, under `#[cfg(all(target_os = "macos", not(test)))]`: get `NSApplication`'s `sharedApplication` and send it `sendAction:to:from:` with `sel!(startDictation:)`, a nil target and a nil sender; return the BOOL. Use `rune_objc`'s `msg_send!` and `sel!` the way `crates/rune-shell/src/native_menu/ios/uikit.rs:96-101` looks up a class and sends to it. One `// SAFETY:` line: main thread, standard AppKit action. Under any other cfg it returns `false`.
- The `quick-mic` action: focus `quick-text`, then set `q.error` to the message in the test when `dictate()` is false, and clear it when true.

- [ ] **Step 4: Run the test and the gate.** Expected: pass.

- [ ] **Step 5: Commit**

```bash
git add crates/sakina-app/Cargo.toml Cargo.lock crates/sakina-app/src/ui/quick/panel.rs
git commit -m "Start Mac dictation from the quick note box's mic button"
```

If Task 6's hand check shows dictated text does not reach the box: delete `dictate` and the `rune-objc` line, make the button set the line `Press your dictation key to speak (🎤, or Fn twice).`, change the test to expect that line, and say so in `docs/notes.md`.

---

### Task 5: Voice nudge on the phones

**Files:**
- Modify: `crates/sakina-app/src/ui/notes.rs`, the struct behind `State::notebook`, `platforms/android/src/main/kotlin/io/abbasi/sakina/rune/QuickNoteActivity.kt`
- Test: `crates/sakina-app/src/tests.rs`

**Interfaces:**
- Consumes: `notes::nudge` (Task 3).
- Produces: `pub voice_hint: bool` on the notebook struct; `fn hint_voice(s: &mut State)` in `ui/notes.rs` under `#[cfg(any(target_os = "ios", test))]`.

- [ ] **Step 1: Write the failing test** (in `tests.rs`, phone size `(393., 852.)` as the existing phone tests use)

```rust
#[test] fn a_blank_note_points_to_the_keyboard_mic_three_times()
// three rounds: compose a blank note, ui::notes::hint_voice(&mut s), render, rt.find("voice-hint") is Some
// fourth round: rt.find("voice-hint") is None
// and: composing any note without calling hint_voice shows no hint
```

- [ ] **Step 2: Run and see it fail.** `cargo test ... keyboard_mic`. Expected: `hint_voice` not found.

- [ ] **Step 3: Implement the iPhone hint**

- `compose` sets `voice_hint = false` at its start. `hint_voice` sets it to `nudge(s)`. `capture` calls `hint_voice` after `new_note` succeeds, under `#[cfg(target_os = "ios")]`.
- In the editor, beside the existing line `Without a title, the first line names the file.`, add a line keyed `voice-hint`: `Tap 🎤 on the keyboard to speak.` when `voice_hint` is set.

- [ ] **Step 4: Implement the Android mic button** (`QuickNoteActivity`)

- Move the recogniser launch from `onCreate` into `private fun dictate()` and call it from both places. Add a third button to `controls`, labelled `🎤 Speak`, that calls it. The existing `Dictation unavailable. Type here instead.` error stays as the unavailable message.
- Add a `TextView` under the field with `Press 🎤 to speak`, shown while `getPreferences(MODE_PRIVATE).getInt("voice_hints", 0) < 3`. Add one to that counter in `onCreate` when `savedInstanceState == null`.

- [ ] **Step 5: Run the Rust test and the gate.** Expected: pass. The Android host app does not build on the Mac. It is built in Task 6 by the `Rune` workflow.

- [ ] **Step 6: Commit**

```bash
git add crates/sakina-app/src platforms/android/src/main/kotlin/io/abbasi/sakina/rune/QuickNoteActivity.kt
git commit -m "Point to voice typing in the phone quick note flows"
```

---

### Task 6: Document, build, check by hand

**Files:**
- Modify: `docs/notes.md`

- [ ] **Step 1: Write the "Quick notes" section** in `docs/notes.md`, after "A notebook you can take with you". Cover, in plain sentences: the Mac key (⌘', Return, Shift+Return, Esc, where to change it, that it works only while Sakina is running); speaking on each device; the iPhone Action Button Shortcut as two steps, "Dictate Text" then "Save quick note" with the dictated text as its input; the inbox, Add and Add all, and that captures stay out of search and the assistant until added.
- [ ] **Step 2: Find out whether Sakina keeps running with its window closed.** `lib.rs` does not call `keep_running()`, so closing the main window should end the app and the shortcut with it. Confirm on the built app and state the result in the section.
- [ ] **Step 3: Run the gate.** Expected: pass.
- [ ] **Step 4: Build the Mac preview** with `scripts/rune-mac.sh` and open it. Do not replace an app Usman has open with unsaved work; ask first.
- [ ] **Step 5: Hand checks on the Mac.** Each is pass or fail; record the result in the final report.
  1. In another app, press ⌘' within five seconds of launching Sakina: the box appears, Sakina's window stays behind.
  2. Type, press Return: the box closes, focus is back in the other app, Notes shows the new count.
  3. Press ⌘' with text typed, Esc, ⌘' again: the text is still there.
  4. Press the mic button and speak: the words appear in the box and the box stays open. Repeat with the Mac's own dictation key; if either closes the box, macOS took focus, so keep the box open on focus loss while dictation runs. On failure, apply Task 4's fallback.
  5. Settings → Notes → Change, press ⌘/: the old key stops working and ⌘/ opens the box at once. Press ⌘Q while recording: note whether Sakina refuses it or quits.
  6. Set the key to one another app holds (⌘Space, held by Raycast, is refused by the reserved list, so use another): record what happens. macOS reports a clash only for its own shortcuts and for apps that claimed the key exclusively, so no notice is expected for most apps. Then set it to an enabled system shortcut, such as one listed in System Settings → Keyboard: the notice names the key and the switch is off.
  7. Open the sample workspace: the key does nothing and reaches the app in front.
  8. With three captures in the inbox, press "Add all to their days": the notice matches the files on disk.
- [ ] **Step 6: Commit the docs**, then ask Usman before pushing. Once pushed, run `gh workflow run rune.yml --ref feature/quick-capture` to build Linux, Windows and the Android host app (25 to 40 minutes).
- [ ] **Step 7: Hand checks on phones** (need Usman's devices): the Android `🎤 Speak` button and its three-time hint; the iPhone keyboard hint in a blank note; the Action Button Shortcut from the docs.
