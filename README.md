# Sakina

Your life is personal. Keep your AI that way.

Choose [a starting mode](docs/looks.md) for the same workspace. Choose Notes, Tasks, Learning, Health or Money. Each works without an account or an AI model.

Download the [Mac installer, Android APK or iPhone Simulator build](https://github.com/uabbasi/sakina/releases). The preview release includes signing and installation details.

## [Take a tour](docs/walkthrough.md)

[![Plan the morning, pack a field kit and find a study tip in a linked note](docs/looks/tour.png)](docs/walkthrough.md)

[Step through the phone screens here](docs/walkthrough.md), or choose **Setup options → Explore a sample notebook**. You can also choose **Take a tour** in Today or Settings on iPhone, Mac or Linux. The tour uses fictional data and requires no account. Earlier downloads don’t include it.

## Start on iPhone

[Build the Rune preview](platforms/ios/README.md) and try a sample day. Open the checklist and scroll to **Familiar faces** to see where invitations, email and Messages overlap. [Find familiar people and export linked notes](docs/apple-activity.md) with a calendar, a few email files or a sender list from Shortcuts.

## Try the new setup on Mac

Build the native Rune preview with `scripts/rune-mac.sh` and open the app it prints. Choose a mode on Welcome. To try another later, go to **Home → Change mode**. Your existing records and permissions stay in place.

Choose **Notes · Write in today’s note** to start writing on today’s page. Your notes stay in local Markdown files. In an existing workspace, choose **Use without AI** in Settings. [Start a daily note](docs/notes.md), check off priorities from Today and search your Markdown files. No account or language model is required.

For your own day, connect Apple Calendar or [set up Google with your own sign-in file](docs/onboarding.md#connect-a-calendar) under **Settings → Google**. Check recent invitations or sent mail to see who keeps coming up. **Review my day and people** lets you export only what you choose as [linked Markdown files](docs/personal-knowledge-graph/README.md). You can also start with a local note. [Try the optional first-week study](docs/first-week.md).

Answers start on your device. To [use an eligible ChatGPT plan](docs/onboarding.md#connect-chatgpt), choose **Continue with ChatGPT** during setup or in Settings. You decide which questions can go to OpenAI. [Set up connections](docs/onboarding.md) · [Chat with your assistant](docs/conversation.md) · [Choose where your assistant answers](docs/model-routing.md)

## Open Sakina in your browser on Mac

Choose **Settings → General → Open in browser** in the packaged Mac app. You can quit the desktop app after the tab opens. To open the installed build without a desktop window, run `scripts/rune-web.sh --mac`. The Rune WebAssembly preview works with saved local data in all five modes and connected Apple Notes. Use the native app for other connected accounts and external vaults. See [setup and limits](docs/application-services.md#rune-in-the-browser).

## Try the standalone CLI and its sample

With Rust installed, run these commands from the repository root.

```sh
cargo run --locked -p sakina-cli -- --example home
cargo run --locked -p sakina-cli -- --example serve
```

Open the private link on this computer. Use the menu on Home to try each mode with fictional records. Choose **Settings → Plugins** to change which features appear. Press Ctrl+C to stop the server. See [local workspaces and permissions](docs/application-services.md) and the [CLI reference](crates/sakina-cli/README.md).

## Build the Rust and Rune preview

The Rust workspace runs the shared Sakina app on desktop and mobile. For an isolated example with fictional records, install Rust with rustup and run the following commands at the repository root.

```sh
cargo run --locked -- --example
scripts/rune-check.sh
```

On Mac and Linux, **Knowledge graph** opens your library directly. Use the tour to explore fictional records. To try the standalone CLI, run `cargo run --locked -p sakina-cli -- --example person "Sam Rivera"`. The CLI uses these [Markdown notes](docs/personal-knowledge-graph/README.md). See the [CLI guide](crates/sakina-cli/README.md) for installation and editing.

[Build and verification guide](docs/build.md) · [iPhone and iPad](platforms/ios/README.md) · [Android](platforms/android/README.md) · [Personal information model](docs/ontology.md) · [Publish a plugin](plugins/README.md)

## Run on Android

Use the [Android build guide](platforms/android/README.md) for the Rust app. Run `scripts/rune-android.sh arm64-v8a` and install the APK it prints on an Android 16 or later test device. The separate [Daybook project](Daybook/README.md) builds a different app.

## Move a journal between devices

In Daybook settings, export a JSON backup. On the other device, choose the backup, review what it contains, and confirm the import. Fasting, weights, mood definitions, entries and goals share a backup format across the three apps. Moving a backup is explicit. Each device keeps its own journal. The optional [private backup receiver](Daybook/server/README.md) supports both families of apps.

Read the [privacy notes](docs/privacy.md) and the [guide to quote files and modules](docs/quote-modules.md).

## Tests

```sh
scripts/rune-check.sh
```

The checks use fictional records. See the [Android guide](Daybook/README.md) for the Daybook tests and the [build guide](docs/build.md#release-checks) for simulator tests.

## Source and platform differences

The [platform checklist](docs/platforms.md) distinguishes local features, paired Mac features and external-account checks. The Android Daybook source retains its [GPL-3.0-only license](Daybook/LICENSE). Vendored components retain their notices.
