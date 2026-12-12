# Daybook for Android

The Android app combines Daybook 1.7.0 from the `android-shared` branch at `aa8a4d096fcd20d7c70a02711a6297fe3d025fe5` with a Sakina tab. The combined Android version is 1.8.0 (13). Daybook is based on MyFastingApp by Rohan Winsor. The Android source is distributed under GPL-3.0-only. [Daybook source revision](https://github.com/uabbasi/daybook/tree/aa8a4d096fcd20d7c70a02711a6297fe3d025fe5) · [MyFastingApp](https://github.com/rohanwinsor/MyFastingApp) · [License](LICENSE)

Daybook opens on Today. Fasts, weight, trends, mood entries, activities, scales, goals, Daylio import, notifications, widgets, JSON/CSV export, Google Drive and home-server recovery use the original Android components and data formats. Mood follows the existing owner-only rule on release builds.

## Sakina on the phone

- **Today** shows the first open phone task, the current or scheduled Daybook fast, and today's upcoming events when you grant Android calendar access. Add tasks or tap one to complete or reopen it. Export or import **Sakina Tasks.md** to transfer task IDs and completion between devices.
- **Notes** imports a reviewed private copy of a selected UTF-8 Markdown or text file. Search results quote matching lines and identify the filename and line number. Re-importing the same document updates its copy. Choose an Obsidian folder to search Markdown in place or create a new note there. Folder access persists until you disconnect it. **Ask on this phone** optionally uses an available Gemini Nano model with the selected passage. The source still works offline without a model. Settings → Assistant activity shows the exact prompt and reply, model, time and elapsed duration.
- **Finance** previews a UTF-8 USD CSV and its first records before saving it. Transaction statements replace the previous statement and show monthly spending and income. Use Date, Description and signed Amount columns. Optional Type distinguishes income, expenses and transfers. Balance imports update each Account and Date pair. Use signed Balance or a Liability class for debts. Net worth sums each account's latest reported balance and shows its observation date. The personal portfolio reads dated holdings and tax lots. A separate fictional portfolio opens in the interactive offline Portfolio Atlas.
- **Quotes** rotates the same 50 readings as the Apple apps. It can use a quote module or include a reviewed Markdown collection with blockquotes beginning with `>`.
- **News** fetches headlines from publications you select. **Feeds** can check an ordinary public Trello board or read a Trello or Canvas private calendar you choose. For Canvas, choose a course, open an assignment at your school, or see a study step before its deadline. A suggested time uses your enabled phone calendar and saved day plan. Refresh to update the offline copy. Disconnecting removes the saved feed and its events.
- **Mac workspace** opens the private HTTPS address shown in Sakina's Phone settings on the Mac. Connect both devices to Tailscale and enter the single-use pairing code in your Android browser. The browser can update tasks in the Mac vault. Phone tasks can be transferred through the Markdown export. Finance files are imported into private Android storage. New notes are written to the authorized vault folder.

## Build and update

Use JDK 21, Android SDK Platform 37, Build Tools 36.0.0 and an API 36+ device. From this directory:

```sh
./gradlew :androidApp:assembleDebug :androidApp:testDebugUnitTest :shared:testAndroidHostTest
```

The debug APK is `androidApp/build/outputs/apk/debug/androidApp-debug.apk` with application ID `io.abbasi.daybook.dev`. Run Android instrumentation on a disposable emulator with `:androidApp:connectedDebugAndroidTest`. The Daybook test suite modifies its debug installation's data.

For an existing private deployment, place its same settings in this directory's ignored `local.properties` before producing a release:

```properties
daybook.ownerLogin=owner@example.test
daybook.backupOrigin=https://backup.example.ts.net:8443
```

Use the exact owner login recognized by the existing receiver. Daybook reads the previously authenticated login from the same preferences and compares it with the configured owner. Without configuration, release Mood stays hidden and home-server backup is disabled. Debug builds can exercise Mood locally. The production application ID is `io.abbasi.daybook`. An in-place update requires the existing private signing configuration and certificate. The Room database remains `myfastingapp.db` at schema v4 and existing widgets retain their component names.

## Attribution

Hanken Grotesk and Gelasio use the SIL Open Font License. The Material Symbols Rounded icons use the Apache License 2.0. The corresponding notices are included with the app. [Font license](shared/src/commonMain/composeResources/files/font-license.txt) · [Icon license](shared/src/commonMain/composeResources/files/icon-notice.txt)
