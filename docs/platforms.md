# Sakina and Daybook

The Mac app, iPhone app and Android app can each run with local storage. Android keeps Daybook’s original package and Room database. The two Apple apps use the same Swift journal. Choose a backup to transfer data between devices. Pairing a phone with a Mac gives access to a separate Mac workspace.

| Experience | Mac | iPhone | Android |
| --- | --- | --- | --- |
| Fasting, weight, mood and goals | Native Daybook | Same native Daybook | Original Daybook screens, widgets and Room data. Production Mood follows the existing owner setting |
| Journal transfers | Daybook JSON import/export, Daylio CSV and archive import | Same Apple implementation, Files chooser | Original JSON, CSV and Daylio workflows |
| Day plan and tasks | Brief at the chosen time while Sakina is running, next step, meeting prep, vault tasks, optional Reminders list | Foreground brief, local tasks, Apple Calendar and Reminders, day plan and meeting prep | Phone tasks, chosen calendar access, brief while Today is open, Add or Dismiss, sourced prep and fictional example |
| Notes | Folder-backed Markdown and local Ask | Files folder, Markdown creation, sourced passages and optional Apple Intelligence | Reviewed file imports, persisted folder access, sourced passages and optional on-device Gemini Nano |
| Spending and net worth | CSV and Tiller, ledger, holdings, tax lots, Portfolio Atlas | CSV import and export, ledger, holdings, tax lots and Portfolio Atlas for imported or fictional holdings | Reviewed imports, monthly ledger and category drill-down, historical balances, holdings, allocation drill-down, tax lots, CSV exports and the offline example Atlas |
| News, quotes, classes and boards | News feeds, daily quotes, Canvas and Trello | News, quotes, Canvas and Trello on the phone | Selected news feeds, Markdown quotes, Canvas course selection, assignment links and study planning, and Trello |
| Private Mac connection | Tailscale Serve and single-use pairing codes | Native client for the paired workspace | Private browser workspace launched from the app |
| Assistant on the Mac | Apple Intelligence, downloaded Qwen or Gemma, reviewed ChatGPT, optional Hermes, messaging and AI history | Paired phone can ask about explicitly enabled Mac sources | Same paired capability in the private phone view |
| Timer away from the app | Menu bar, optional widget in a provisioned app | Widget, local notifications | Original widget, notification and alarm behavior |

Pairing by itself exposes the existing Today task view. In Mac Settings → Phone, choose additional summaries for all paired phones or grant access to Ask my notes. A phone can then read the matching passage from the chosen vault. Source questions on the paired route run on the Mac and can fall back to the source text. Saved coach reflections have a separate switch. Stopping the listener clears sessions and grants. When the Mac owner separately enables reviewed ChatGPT requests, a paired phone can preview the exact question, excerpt, and destination account and choose Send. The Mac enforces the review and records the request and response. You can revoke individual phones. Google, Tiller, ChatGPT, Hermes and messaging are configured on the Mac. The phones can connect to their own Canvas and Trello feeds.

## Moving between devices

- A Daybook JSON backup carries fasting, weights, mood records and goals. Phone tasks have a separate Markdown transfer. Assistant activity, connection permissions and accounts belong to the device where you set them up.
- The Apple apps support a chosen backup folder and a private Daybook server. A folder in iCloud Drive or another Files provider uses that provider’s own sync. Android retains its Google Drive backup and private server options.
- The downloadable Android preview uses a separate application ID. It opens a fresh database alongside an existing Daybook installation. Export a journal and import it into the preview to try it with a copy. Installing a production update over an existing installation requires its original signer.

## Build and verification

- Mac and iPhone project definitions are in `project.yml`. The generated Xcode project is included. Run the **Sakina** scheme for the Mac and **Sakina-iPhone** for the phone.
- The Mac preview uses ad-hoc signing. Its menu-bar timer works in this build. To enable the Mac widget’s shared timer file, use an Apple team and provision the app and extension for `group.org.sakina.daybook`. Build with `SAKINA_APP_ENTITLEMENTS=Widgets/MacAppWithTimer.entitlements` and `SAKINA_WIDGET_ENTITLEMENTS=Widgets/MacWithTimer.entitlements`. This shares the timer after the user enables it in Daybook.
- Android build, test commands and private deployment properties are in the [Android guide](../Daybook/README.md).
- Apple and Android can be tested with the synthetic records in `Daybook/server/testdata`. External services additionally require accounts and authorization. A fixture exercises app behavior independently of those accounts.
