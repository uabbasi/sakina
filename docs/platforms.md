# Sakina and Daybook

The Mac app, iPhone app and Android app can each run with local storage. Android keeps Daybook’s original package and Room database. The two Apple apps use the same Swift journal. Choose a backup to transfer data between devices. Pairing a phone with a Mac gives access to a separate Mac workspace.

| Experience | Mac | iPhone | Android |
| --- | --- | --- | --- |
| Fasting, weight, mood and goals | Native Daybook | Same native Daybook | Original Daybook Android screens and Room data |
| Journal transfers | Daybook JSON import/export, Daylio CSV and archive import | Same Apple implementation, Files chooser | Original JSON, CSV and Daylio workflows |
| Day plan and tasks | Scheduled brief, next step, meeting prep, vault tasks, optional Reminders list | Local tasks, Apple Calendar and Reminders, plan and note prep | Phone tasks, calendar with permission and Daybook context. Paired Mac tasks are separate |
| Notes | Folder-backed Markdown and local Ask | Files folder, Markdown creation, sourced passages and optional Apple Intelligence | Local Markdown passages, reviewed file imports and folder access |
| Spending and net worth | CSV and Tiller, ledger, holdings, tax lots, Portfolio Atlas | CSV imports, ledger, holdings, tax lots, example Atlas | Reviewed transaction, balance, holding and lot imports. Example Atlas uses the same offline renderer |
| News, quotes, classes and boards | News feeds, daily quotes, Canvas and Trello | News, quotes, Canvas and Trello on the phone | Supported phone sources are described in the Android guide |
| Private Mac connection | Tailscale Serve and single-use pairing codes | Native client for the paired workspace | Private browser workspace launched from the app |
| Assistant on the Mac | Apple Intelligence, downloaded Qwen or Gemma, reviewed ChatGPT, optional Hermes, messaging and AI history | Paired phone can ask about explicitly enabled Mac sources | Same paired capability in the private phone view |
| Timer away from the app | Menu bar, optional widget in a provisioned app | Widget, local notifications | Original widget, notification and alarm behavior |

Pairing by itself exposes the existing Today task view. In Mac Settings → Phone, choose additional summaries or grant access to Ask my notes. A phone can then read the matching passage from the chosen vault. Source questions on the paired route run on the Mac and can fall back to the source text. Saved coach reflections have a separate switch. Stopping the listener clears sessions and grants. External-provider setup, hosted AI and messaging administration are Mac workflows.

## Build and verification

- Mac and iPhone project definitions are in `project.yml`. The generated Xcode project is included. Run the **Sakina** scheme for the Mac and **Sakina-iPhone** for the phone.
- The Mac preview uses ad-hoc signing. Its menu-bar timer works in this build. To enable the Mac widget’s shared timer file, use an Apple team and provision the app and extension for `group.org.sakina.daybook`. Build with `SAKINA_APP_ENTITLEMENTS=Widgets/MacAppWithTimer.entitlements` and `SAKINA_WIDGET_ENTITLEMENTS=Widgets/MacWithTimer.entitlements`. This shares the timer after the user enables it in Daybook.
- Android build, test commands and private deployment properties are in the [Android guide](../Daybook/README.md).
- Apple and Android can be tested with the synthetic records in `Daybook/server/testdata`. External services additionally require accounts and authorization. A fixture exercises app behavior independently of those accounts.
