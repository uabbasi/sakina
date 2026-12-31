# Set up Sakina

Open the **Rune preview** on [iPhone](../platforms/ios/README.md) or Mac. [Start with familiar people on iPhone](apple-activity.md). From a source checkout, run `scripts/rune-mac.sh` and open the app at the printed path. The preview has its own app identity. The older installer, the browser and the CLI do not launch this setup.

Choose [a starting mode](looks.md) on Welcome. Only Calm begins with writing. In Calm, choose **Write a note** and write a few lines. A title is optional. For an untitled Markdown note, Sakina uses the first line for the filename and keeps the text exactly as you typed it. Choose a title yourself if that line is sensitive. The checkbox button turns a line into a task. After you save the note, find that item in **Tasks → From notes**. A fresh workspace starts locally with no account or language model. Returning to Welcome preserves existing model settings.

To try Sakina without saving a note, choose **Write a note → Setup options → Explore a sample notebook** before you start writing. You can also [follow the walkthrough](walkthrough.md) or choose **Take a tour** in Today or Settings on iPhone, Mac and Linux. On a phone, **More** opens the remaining pages. **Exit tour** returns you to your own workspace or setup.

The tour opens a fictional notebook. Use **Next** and **Back** above the page to move through five steps. Open a note or PDF to explore, then use **Return to tour** or close the PDF. **Finish tour** returns you to your workspace or setup. Try **Settings → Sources** for an event, a message, a plan and a [public-domain reading](../crates/sakina-app/assets/tour/README.md) with each tour. Compare lentil soups in Calm, investigate missing signups in Pace or trace a greenhouse food web in Folio. Follow a link in **Notes → Map** or explore the project in **Knowledge graph** on Mac, iOS or Linux. Tour changes disappear when you leave.

## Keep a notebook

After setup, Sakina opens on **Home**. Select **Notes** for the shared library. Choose **New note** for a standalone file, or use **Today’s note** to collect several thoughts in one place. In the desktop app, press **⌘N** on Mac or **Ctrl+N** on other platforms. In the browser, save with **⌘Enter** or **Ctrl+Enter** before closing the tab. Browser drafts only last for that tab session.

Use **Rediscover** to revisit up to five notes last changed at least six months ago. The selection rotates daily. Use **Back to recent** to return to the newest notes.

The **New note** widget on Apple devices opens the editor. On iPhone, combine **Dictate Text** with **Save quick note** in Shortcuts to capture without opening the editor. On Android, use the quick note widget to type or dictate. Your device handles speech recognition and may use an online service. These quick captures wait on the device until you add them to the note for the day you captured them. File them before removing the app.

A successful local save does not confirm sync to another device. Use your shared Markdown folder or original Apple account for sync. To keep a note out of Sakina’s assistant context, add `#noai` in its text or `noai` to its `tags` property. Other apps with access to the folder can still read the file.

## Preview your notes

On Mac, click the **folder icon** beside the sidebar button, then **Open Obsidian vault**. Choose the folder containing your Markdown files. The same picker is available from Today and Settings → Notes. Search by title, folder, text, alias or #tag. Use **Entire vault** to widen a search without retyping it.

The preview is read-only. The footer shows how many notes are indexed. Click the excluded count or **Coverage** to include extra Markdown from Archive, Archives, Wiki or Templates for this preview. Private and hidden folders stay excluded. Close and reopen the preview to pick up external changes. Your working folder stays the same.

To edit the originals, select a note and choose **Enable editing…** in the footer (**Edit…** on narrow screens). Check the folder path and choose **Use as working notebook**. Save or review any existing draft first. The selected note opens for editing if it belongs to the writable folder. **Save** updates the original file. Sakina remembers this folder for new notes and tasks. To cancel, choose **Keep read-only**. To change the working folder later, use **Settings → Notes**.

Pass `--vault "/absolute/path/to/folder"` at launch to set the preview picker's starting directory. You still choose the folder. **Choose writable folder** is a separate action that changes where Sakina saves notes and tasks.

## Where new items go

Open **Settings → General → Where new items go** after connecting a source. Each supported source appears under the kinds of items it provides. Choose a default separately for Notes, Tasks and Events. Only sources that can create items offer a button. Sakina starts with your working Markdown folder. On Mac you can also choose Apple’s default Notes folder, Reminders list or Calendar after connecting Apple.

Changing a default leaves existing items in place. A new note keeps the destination it had when you started writing. If that destination becomes unavailable, reconnect it before saving. Sakina won’t send the draft somewhere else.

After you approve a Canvas or Trello import, upcoming deadlines appear in Tasks and Today. These feeds don’t report completion, so update the original service and refresh the import. Removing the import removes its deadlines from Sakina.

**Today → Show schedule** combines connected calendars with timed events from your notebook. Use **Add event** for a same-day time range in the displayed time zone. With Sakina selected, events go in **Sakina Calendar.md** next to **Sakina Tasks.md**. Keep the identifiers in those files intact. Tasks includes Apple Reminders alongside your Markdown tasks. You can mark eligible reminders complete or reopen them there.

On each Mac, select the same synced folder and connect the same Apple accounts. Defaults are per Mac. Apple and your folder sync service move changes between machines. Sakina checks locally and keeps different items with identical names separate. It cannot prevent simultaneous offline edits. If two versions of an event disagree, reconcile the copies in your folder before relying on time suggestions. If Tasks finds a second Markdown file starting with **Sakina Tasks** that contains different Sakina task data, choose **Review other file** to inspect it. Sakina never deletes the extra copy.

## Apple on Mac

Choose **Settings → Apple → Connect Apple**. Allow access in the Mac prompts. Keep the panel open while connecting. There are no calendars, lists or folders to pick. You can decline one app and still use the others.

When all available apps connect, Sakina opens your graph if there are records to explore. A successful **Refresh Apple** returns you to your previous screen. If a read fails, check the red message in the panel. For Notes you can open the app and choose **Retry Notes** without reconnecting the others. Unreadable records are skipped. If Sakina cannot check attachments or sharing, edit that note in Apple Notes.

Use **Library** to browse the working notebook alongside Apple records. Search by title or text, or choose **Knowledge graph** to explore links, tags, people and places. A name match is a suggestion. Different people can share the same name.

The graph favors items that connect different parts of your library. Choose a filter such as **People** or **Places** to see those items and their neighbors. Choose **All** to clear the filter. Contacts need another reference, such as a note, event or name match in approved email activity. A contact’s organization alone does not qualify. Search in the Library still includes those contacts. It groups same-title events and reminders within a calendar or list. Select a group to find the individual records and their dates. Use **Find in graph** to reach items outside the overview. **Overview** takes you back to the starting view.

Sakina follows note links, nested tags and Apple relationships. It also suggests connections from matching names, shared title words and repeated capitalized phrases in notes. Select a connection to check its source. Suggestions stay in memory on your device and never change the originals.

- **Calendar** includes events within 365 days of today in either direction. Today shows today’s schedule. You can edit titles for writable, nonrepeating events without invitees.
- **Reminders** includes all lists and completed items. Change the title in the Library or mark writable, nonrepeating reminders complete in Tasks.
- **Notes** includes unlocked notes outside Recently Deleted and Trash. After you delete or restore a note in Apple Notes, **Refresh Apple** updates search and the graph. Open a note and choose **Edit** to use the Markdown editor for supported formatting and simple tables. Save writes to the original. Apple drafts stay in memory until you save. For attachments, shared notes and complex formatting, choose **Open in Apple Notes**. You can preview supported images and PDFs up to 64 MB in Sakina. Some embedded objects lack a filename or attachment ID. Use **Open note in Apple Notes** beside the attachment to see it in its original context. The library response must fit in 64 MB. If Notes is closed on startup, choose **Refresh Apple** to launch it.
- **Contacts** includes names and organizations. Edit the organization from the contact in the Library.

Sakina checks connected sources when you return to the app. Use **Refresh Apple** to check immediately. Sakina remembers successful connections and checks them on reopening without requesting new permissions. Calendar also checks for a new day.

**Disconnect Apple** clears these reads and stops automatic checks. To revoke permission, use **System Settings → Privacy & Security**. Notes access is under **Automation**.

## Setup options

After **Get started**, open **Setup options** while the editor is empty. Choose **Personal assistant → Use without AI** to open Today immediately. The same choice is in Settings. Search runs on your device and you can [write, link, and check off notes](notes.md), plan tasks and browse files without an account. This choice survives a restart. Choose **Turn on device AI** in Settings to change it later.

1. Open **Experience** to [choose a starting point](looks.md). Try a fictional day in Calm, a launch in Pace or a campus week in Folio. You can choose **Personal assistant**, type a name, then press Return or choose **Save and continue**. You can also choose **Set up connections** or **Skip setup**. Sakina saves the experience, tool choices, assistant name and progress locally in `welcome.json`. To switch later use **Settings → General → Change experience**.
2. Start with one calendar. Add contacts, reminders, notes or mail only if useful. You can return through **Settings → Manage connections**. Use **Revisit welcome** to rename your assistant.
3. Choose whether to include tasks in Today. Use local Markdown tasks, select an Apple Reminders list, review dated cards from a Trello calendar export, or turn tasks off. Copying a card creates a local task. Changes stay local.
4. Choose on-device answers, review each cloud request, enable [Smart routing](model-routing.md) or use search without AI. Open **Chat** to ask about your day, or open **Today** to check it yourself. [Chat and model choices](conversation.md) explains what goes to a model and what stays in activity history.

## Make your first day

From Welcome, choose **Get started → Setup options → Set up connections**. You can start either way.

- **See who keeps coming up.** Connect a calendar. On iPhone or Mac, choose **Check 30 days of Apple Calendar**. With a Google connection on Mac or Linux, choose **Find people with Google**. You can include Gmail Sent by allowing Gmail metadata in Advanced. Tap a name to compare invitations and outgoing messages over time. You can [review how the suggestions work](personal-knowledge-graph/README.md#people-you-see-often).
- **Mail and Messages** lets you [bring in a sender list, choose email files or check Mac activity](apple-activity.md).
- **Start with a local note.** Write a plan, a feeling or someone on your mind, then choose **Save to Notes**. Today brings it back with **How did it go?**. Your focus and check-in are separate, editable Markdown notes. Tomorrow you can reuse the previous focus or begin again.

On iPhone, Mac and Linux, choose **Review my day and people** after saving a thought or previewing a supported calendar, contact or group of people. Include a suggested group or pick individual items. Choose a name for an address if needed. To export copies, choose a separate local folder, then **Preview my notes → Save Markdown files → Explore my day**. You can come back through **Today → Export today to Markdown** when you have something to add. [How your graph works](personal-knowledge-graph/README.md)

The optional [first-week study](first-week.md) starts only if you join under **Setup options** on your first visit. You can review or stop it there or in Settings. You can use every feature without joining.

## Choose one thing to do

Choose **Today → Open Guide**. Reserve a suggested 15-minute block in Sakina, or spend five minutes on one task. The short option leaves your task and calendar unchanged. If you have an upcoming event, scroll down or select **Next event** to review it. You can open a matching note or start an editable prep draft. Use **Back** to return from a note or task. **End guide** or Escape takes you back to Today.

## Open an item from the graph

In **Knowledge graph**, select a name to see its connections. Choose **Open note**, **Open contact**, **Open reminder**, **Open event** or **Open task**. The arrow beside a result opens it directly. Back returns to the graph. For a topic or a group of recurring events, choose a linked item or a dated entry first.

## Choose news on Today

The **News** card starts with Hacker News, Techmeme, Brutalist Report and Lobsters unless you already have feeds. Headlines refresh hourly while Today is open and stay available locally. Choose **Sources** on the card to change the list or pause automatic refresh. Choose **Refresh news** to check now. Select a headline to open the article in your browser.

## Connect ChatGPT

1. In a regular Rune workspace on Mac, Linux or Windows, choose **Continue with ChatGPT** under **Where should answers come from?** You can also start in **Settings → ChatGPT plan**. The example day stays offline.
2. Choose your account and workspace in the browser. OpenAI asks separately for permission to use your plan. If you sign in without that permission, you can choose **Allow ChatGPT plan usage** in Settings later.
3. Return to Sakina and choose **Ask before each cloud request**. In **Chat**, type “Why do seasons change?” and choose **Use my message alone**. Select **Review for the cloud**, check the account and message, then choose **Send once**. Eligible requests use your plan allowance or credits.

Signing in leaves your privacy settings unchanged. You can keep answers on your device or [choose Smart routing](model-routing.md#try-smart-routing). See [ChatGPT accounts and models](model-routing.md#chatgpt-accounts-and-models) for account switching, usage limits and sign-out.

## Connect a calendar

**Apple on Mac and iPhone.** On Mac, choose [Connect Apple](#apple-on-mac). On iPhone, choose **Connect Apple Calendar**. This starts the [system permission request](https://developer.apple.com/documentation/eventkit/accessing-the-event-store) when needed. Apple asks for full access to read events. On iPhone, Sakina reads today's events. This includes Google calendars already syncing through Apple Calendar. No Apple account password or developer key goes into Sakina.

The quick action remembers the all-calendars choice. On iPhone, to limit reads, open **Calendars, Contacts and Reminders → Choose one calendar** before connecting. Pick it again after restarting. This avoids saving its identifier. You can disconnect in Sakina and change permissions in device settings.

**Google on Mac and Linux.** This preview has no Sakina-owned Google registration. On Mac the simplest path is to use an already synced calendar above. For direct sign-in, open **Google services and Advanced setup**, choose **Choose desktop client JSON** and select the file from your Google Cloud project. A Desktop OAuth client is required. Enable Google Calendar API, People API or Gmail API for the services you choose. Test projects may require adding your account as a test user.

Choose **Continue with Google** and approve in the system browser. Calendar is the default. Sakina requests read access to events on calendars you own and previews today on your primary calendar. You can see the preview in Today before saving. Use the calendar review to save a local copy for planning. Refresh the preview and save again to update that copy.

Google sign-in ends when you quit unless you opt into **Keep me signed in on this Mac**. This stores the refresh grant, selected client and allowed services in Keychain for this workspace. Disconnect locally to clear sign-in and previews, or choose to revoke access at Google. Revocation can affect other apps using that Google project. Copies you saved in Notes, your graph or your calendar remain. Turn off Sources to stop using connections in Sakina. This does not revoke permissions.

**Android.** Use **Read today’s calendar** for visible calendars syncing to the phone. The connection lasts for this session. On iPhone and Android, add a Google account in device settings to make its calendars available. Direct Google OAuth is desktop only.

**Availability.** Today suggests 15-minute task slots around busy events from your connected calendars and notebook. A successful read works even on an empty day. Suggestions pause if the device calendar is unavailable or out of date. A saved Google snapshot or a calendar file containing today’s events can supply availability for the day you save it. Choose **Reserve 15 min** to add a block to Sakina only. Turn off suggestions in **Settings → Today**. The browser and CLI cannot use private device calendar rows to plan time.

## Bring a few things with you

- Apple asks separately for [Contacts](https://developer.apple.com/documentation/contacts/accessing-the-contact-store) and Reminders. Search for a person and review the card, or on iPhone choose one list to see incomplete reminders.
- Turn on Google Contacts to preview names, email addresses and organizations in pages of 20. Gmail is separate. The preview reads sender and subject for up to three inbox messages. These choices request access to contact lists and mail metadata beyond the displayed sample. Disconnect and sign in again to change services.
- On iPhone, Mac or Linux, you can export a contact as a [Markdown note](personal-knowledge-graph/README.md) in a separate folder. Preview a contact's name alone, or confirm a specific relationship to the listed organization. Review the proposed Markdown before saving. Sakina does not infer a job from a contact card, save the address or provider ID, or merge people by name.
- **Bring in notes or mail** previews a text or Markdown export from Apple Notes or Google Docs (up to 256 KiB), or just the From, Subject and Date headers of one original `.eml` message (headers up to 64 KiB). Review the destination and title before saving. These are one-time imports. No mailbox or Notes library is synced.

## Enable the packaged Google shortcut for a release

Register a dedicated [Desktop client](https://developers.google.com/identity/protocols/oauth2/native-app), configure the consent screen and enable the relevant APIs. Keep the downloaded file outside Git. Build on an Apple silicon Mac with the following environment.

```sh
SAKINA_GOOGLE_CLIENT_FILE="/path/outside/repo/desktop.json" \
SAKINA_REQUIRE_GOOGLE_CLIENT=1 scripts/rune-mac.sh
```

The build validates the file and stages only the installed client ID and optional Desktop client secret before signing. Anyone with the app can read those fields. Never supply server credentials, user grants or service account keys. The signed bundle reads its own resource. For unbundled Mac and Linux development, set `SAKINA_GOOGLE_CLIENT_FILE` when starting the process. The required flag makes a missing client fail the Mac release build.

With a packaged registration, **Sign in with Google** starts Calendar-only authorization in the browser. The desktop flow uses a loopback redirect, state and PKCE. Additional services, saved sign-in and choosing a different client require the detailed form. Google still controls account choice and consent.

Before distribution, use test accounts to verify consent, cancellation, partial grants, Keychain renewal, disconnect and revocation. Test Apple grants and denial on a signed device. The account-free suite in `scripts/rune-check.sh` exercises simulated responses and local files without accessing personal accounts.
