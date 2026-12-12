# Sakina

Your life is personal. Keep your AI that way.

Sakina is a private assistant for your Mac. Open Today to see your next commitment, make a plan, and get ready for a meeting. Ask a question about a note to see the passage behind the answer. Try the fictional example day before connecting anything.

## Run on a Mac

Use Apple silicon, macOS 14 or later, a recent Xcode with the macOS 26 SDK or later, and CMake. Open `Sakina.xcodeproj`, select the **Sakina** scheme, and run. The initial build downloads pinned dependencies for optional local inference, Signal and Hermes. Their embedding scripts check the downloaded archives. A model download, a vault and provider accounts are optional.

To build a preview disk image, run `scripts/build-preview-dmg.sh`. The default preview uses ad-hoc signing. For local development, the generated project is checked in. Regenerate it with `xcodegen generate` after changing `project.yml`.

## Try it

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
