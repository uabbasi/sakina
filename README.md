# Sakina

Your life is personal. Keep your AI that way.

Sakina brings a private personal assistant and the Daybook journal to Mac, iPhone and Android. Open Today to see your next commitment, make a plan, and get ready for a meeting. Ask a question about a note to see the passage behind the answer. Daybook tracks fasting, weight, moods, activities and goals on the device.

Download the [Mac installer, Android APK or iPhone Simulator build](https://github.com/uabbasi/sakina/releases). The preview release includes signing and installation details.

## [Take a tour](docs/walkthrough.md)

[![Plan the morning, pack a field kit and find a study tip in a linked note](docs/looks/tour.png)](docs/walkthrough.md)

[Step through the phone screens here](docs/walkthrough.md), or choose **Get started → Setup options → Explore a sample notebook**. You can also choose **Take a tour** in Today or Settings on iPhone, Mac or Linux. The tour uses fictional data and requires no account. Earlier downloads don’t include it.

## Start on iPhone

[Build the Rune preview](platforms/ios/README.md) and try a sample day. Open the checklist and scroll to **Familiar faces** to see where invitations, email and Messages overlap. [Find familiar people and start your own Markdown graph](docs/apple-activity.md) with a calendar, a few email files or a sender list from Shortcuts.

## Try the new setup on Mac

Build the native Rune preview with `scripts/rune-mac.sh` and open the app it prints. [Try Still, Pace or Folio](docs/looks.md). Shop for dinner, plan a launch or get ready for biology lab. Check off an item, edit the list and tap Jamie’s name to read a tip. The sample disappears when you exit.

Choose **Get started** and start writing in Notes. The title is optional. Your new notebook starts locally without a language model. In an existing workspace, choose **Use without AI** in Settings. [Start a daily note](docs/notes.md), check off priorities from Today and search your Markdown files. No account or language model is required.

For your own day, connect Apple Calendar or use your own Google Desktop client in Advanced. Check recent invitations or sent mail to see who keeps coming up. **Review my day and people** lets you save only what you choose to your [Personal Knowledge Graph](docs/personal-knowledge-graph/README.md) in plain Markdown. You can also start with a local note. [Try the optional first-week study](docs/first-week.md).

Answers start on your device. To [use an eligible ChatGPT plan](docs/onboarding.md#connect-chatgpt), choose **Continue with ChatGPT** during setup or in Settings. You decide which questions can go to OpenAI. [Set up connections](docs/onboarding.md) · [Chat with your assistant](docs/conversation.md) · [Choose where your assistant answers](docs/model-routing.md)

## Try the local web app and CLI

With Rust installed, run these commands from the repository root.

```sh
cargo run --locked -p sakina-cli -- --example today
cargo run --locked -p sakina-cli -- --example serve
```

Open the private link on this computer. Try the day plan, notes, journal and Personal Knowledge Graph with fictional records. Choose **Settings → Plugins** to change which features appear. Press Ctrl+C to stop the server. See [local workspaces and permissions](docs/application-services.md) and the [CLI reference](crates/sakina-cli/README.md).

## Build the Rust and Rune preview

The Rust workspace runs the shared Sakina app on desktop and mobile. For an isolated example with fictional records, install Rust with rustup and run the following commands at the repository root.

```sh
cargo run --locked -- --example
scripts/rune-check.sh
```

On Mac and Linux, open **Knowledge graph → Try the example**. You can follow Sam to Harbor School, see who works there and review a possible connection. To try the standalone CLI, run `cargo run --locked -p sakina-cli -- --example person "Sam Rivera"`. Both use the same [Markdown notes](docs/personal-knowledge-graph/README.md). See the [CLI guide](crates/sakina-cli/README.md) for installation and editing.

[Build and migration guide](docs/rune-migration.md) · [iPhone and iPad](platforms/ios/README.md) · [Android](platforms/android/README.md) · [Personal information model](docs/ontology.md) · [Publish a module](docs/modules.md)

The 0.70 alpha uses separate app identities. Keep 0.65 installed and use copies of your files until the replacement passes the [release checks](docs/rune-migration.md#release-checks). The instructions below describe the 0.65 reference apps.

## Run on a Mac

Use Apple silicon, macOS 14 or later, a recent Xcode with the macOS 26 SDK or later, and CMake. Open `Sakina.xcodeproj`, select the **Sakina** scheme, and run. The initial build downloads pinned dependencies for optional local inference, Signal and Hermes. Their embedding scripts check the downloaded archives. A model download, a vault and provider accounts are optional.

To build a preview disk image, run `scripts/build-preview-dmg.sh`. The default preview uses ad-hoc signing. For local development, the generated project is checked in. Regenerate it with `xcodegen generate` after changing `project.yml`.

## Run on iPhone

Open `Sakina.xcodeproj`, choose **Sakina-iPhone**, select an iOS 17 or later simulator, and run. For your own iPhone, select your development team for both the app and its widget and provision the Daybook app group. The simulator build runs without a provider account. Choose a folder in Files to use your own Markdown notes, or start with the app’s local folder.

## Run on Android

The Android app starts from Daybook 1.7 and keeps its Room database, application ID and existing data formats. Debug installs beside the production Daybook app. Use JDK 21 and Android SDK platform 37 with build-tools 36.0.0. Compile and install on an Android 16 (API 36) or later device or emulator.

```sh
cd Daybook
./gradlew --max-workers=2 :androidApp:assembleDebug
adb install -r androidApp/build/outputs/apk/debug/androidApp-debug.apk
```

Open Daybook, then choose **Sakina** for your assistant. Existing production installations require their original signing key for an in-place update. The [Android guide](Daybook/README.md) covers private build settings, backup access and separate development installs.

## Move a journal between devices

In Daybook settings, export a JSON backup. On the other device, choose the backup, review what it contains, and confirm the import. Fasting, weights, mood definitions, entries and goals share a backup format across the three apps. Moving a backup is explicit. Your Android Room database and Apple journal stay separate. The optional [private backup receiver](Daybook/server/README.md) supports both families of apps.

## Try it on the Mac

- **Today** brings calendar events, unfinished tasks and selected notes into a short morning brief. Save or dismiss the suggested next step and open the source for meeting prep.
- **Ask Sakina** answers from the notes folder you choose. Choose where answers are generated and inspect AI activity in Settings. Cloud questions show the outgoing text for review.
- **Finance** includes spending, transactions, net worth, and Portfolio Atlas. Try the labeled example, preview a CSV import or connect a Tiller workbook.
- **Connections** include Apple Calendar and Reminders, Google, Canvas, Trello, phone access through your own Tailscale connection, and optional messaging. Features that use an external account need the corresponding permissions.

Read the [privacy notes](docs/privacy.md) and the [guide to quote files and modules](docs/quote-modules.md).

## Tests

```sh
swift test
xcodebuild -project Sakina.xcodeproj -scheme Sakina -destination 'platform=macOS' test
```

The default Xcode scheme runs app checks using fictional records. The separate **Sakina-System-UI** scheme exercises macOS dialogs. Optional upstream and model-dependent tests describe their prerequisites when skipped.


## Source and platform differences

The [platform checklist](docs/platforms.md) distinguishes local features, paired Mac features and external-account checks. The Android Daybook source retains its [GPL-3.0-only license](Daybook/LICENSE). Vendored components retain their notices.
