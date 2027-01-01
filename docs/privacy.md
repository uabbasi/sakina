# Your life is personal. Keep your AI that way.

Sakina starts on your Mac. The Sakina app does not send your notes, prompts, answers, finances or health data to its publisher for training, analytics or crash reporting.

## Browser access on Mac

**Settings → General → Open in browser** starts a local helper with access to saved data in Notes, Tasks, Learning, Health and Money. This includes private reflections and expenses. On Mac, opening Notes also loads the text of eligible notes from an existing Apple Notes connection. The browser can update supported originals. Disconnecting stops future reads and edits. Close the browser tab to clear already displayed notes. Provider credentials, external vaults and unsaved desktop drafts stay out of the browser. Use a trusted browser profile and extensions. A private link opens the tab. The tab removes the key from the address bar and keeps it in session storage for reloads.

Quitting the desktop app leaves the helper running. Use **Stop browser access** in the launching app to disconnect immediately, or close the tab. The helper exits after three minutes without contact. A disconnected tab can still display personal content. Save changes before disconnecting.

## Local notebook

**Connect Apple on Mac.** One action requests separate permissions for Calendar, Reminders, Contacts and Notes. Search and graph use event titles, dates, calendars, locations and attendee names within one year either side of today, all reminder lists including finished items, contact names and organizations, and unlocked note titles, text, HTML and attachment names. These records stay in memory. Opening a supported attachment uses a temporary local file. Automation grants control of Notes. Saving supported edits changes the original in the Apple app, which may sync it to other devices. Sakina does not export Apple records into the working Markdown folder. It remembers successful connections locally and checks them on startup, when you return to Sakina, or when the Mac reports a change. Your defaults in **Settings → General → Where new items go** are local to this Mac. Choosing Apple sends new items you save to the selected Apple app. Choosing Sakina puts new items in the working Markdown folder, where your existing sync or version control tools may share them. Disconnect in Settings → Apple to clear the index and stop those checks. Revoke permissions in System Settings → Privacy & Security.

**Community plugins.** Browse contacts GitHub. From link contacts the public HTTPS server you choose. Downloads send no notes, account credentials or inventory of installed plugins. The server sees ordinary request information such as your IP address. JSON packages are unsigned. Review the origin, destinations and counts. Disable a plugin to pause it. Remove it to forget its package and grants. To revoke account access, use Connections first.

**Mac Quick note.** The mic uses Apple’s on-device speech recognition. Sakina does not save audio. Keyboard dictation follows your Mac’s settings. **Paste article link** reads the clipboard when pressed. Only **Save article** requests the public page from the publisher, without browser cookies. The publisher receives your request, including the URL query and your network address. The source URL stays in the Markdown file.

**Sources and defaults.** Each device remembers where to create new notes, tasks and events. Connecting a source usually leaves those choices unchanged. **Connect vault** and **Use vault and Inbox** make that vault the default for new notes. New quick captures become searchable Markdown files in its Inbox. The first line can appear in the filename. Anyone with access to that vault may see them, including through sync or version control. Earlier captures stay private until you file them. Approved calendar imports and Canvas or Trello deadlines can appear in planning and the local graph. Viewing them does not create Markdown files or grant write access to the service.

**Apple diagnostics.** In Console, filter for subsystem `org.sakina.workspace.rune` and category `Notes`. The Notes reader logs whether the request was interactive, whether it covered the library, record counts and numeric error codes. It omits titles, text, attachments and raw script errors. The graph can match a unique full name to already approved mail activity over the past 30 days. It uses day counts and names only.

**Splash detection.** Desktop Chat checks the model list and readiness at `127.0.0.1:8000` without sending your message. Treat a server on this port as a separate provider. It can store or forward a prompt you approve. [Model choices and review](model-routing.md).

**Read-only previews.** [Preview vault without editing](onboarding.md#preview-your-notes) builds a temporary local index of eligible Markdown, PDFs, JPEG, PNG and WebP files. Text extracted from attachments stays in memory. Including optional Archive, Archives, Wiki or Templates folders adds Markdown only for that preview. Sakina does not save a bookmark for this preview or change your working folder. On Mac, **Preview selected notes** uses Automation, which grants control of Apple Notes. The fixed script reads only selected unlocked notes' titles and plain text. On mobile you choose an exported file. These previews stay out of Sakina's tasks, backups and assistant. Closing a standalone preview drops its contents. A folder selected with **Find in vault** stays available for links and browsing until you disconnect it, finish the draft or quit. Extra folders selected in Coverage still close with the preview. Choosing **Enable editing…** and confirming **Use vault and Inbox** or **Use as Markdown folder** ends the preview and saves access to the selected folder. Working notes are then available to tasks, backups and enabled assistant features. Extra folders included only in preview remain excluded. macOS can remember Automation approval until you revoke it.

In the native preview, choosing a writable filesystem notebook lets Sakina scan eligible Markdown, PDF, JPEG, PNG and WebP files under that folder. It checks for changes automatically. Attachment text stays in memory. [Local OCR models](../crates/sakina-app/assets/ocr/README.md) recognize words in images. Search and OCR work without a language model or network connection.

Bookmarks, the latest unfinished note and up to ten prior versions per note are stored in app storage, separate from the Markdown folder. They can contain sensitive text and can remain after you switch folders, move or delete a note. They may be included in device backups. Choose **Discard… → Discard changes** to clear the draft’s recovery copy. Tour files are temporary and use fictional data.

**Note search.** Even with **Use without AI**, a local machine learning model can match related ideas. It produces numeric representations of the query and eligible note excerpts. Rune keeps these in memory and discards the index on refresh or save. The local web service also performs this search. No language model, provider account or network model request is involved.

## Optional setup study in Rune

Measurement starts only if you join on the first welcome screen. For eight days Sakina records step counts and timings locally under a random study ID. That ID links reports from the same study. Your writing, assistant name, event titles, people, provider identifiers and exact clock times are excluded from the shareable report.

You can review and export a report in Settings. Ordinary builds have no study server. In a pilot build with a named server, you can separately allow sharing this session or send one reviewed report. The server can see your network address and when a report arrives. You can stop sharing or stop and clear your local report. Copies already sent, in transit or exported are outside the app’s control. [Read how the study works](first-week.md).

## People in your last 30 days

You start each check. The native preview compares addresses and dates on this device. It can use names in the contacts you already previewed. No model receives the results during discovery.

- **Apple Calendar on iPhone and Mac** checks invitations in the calendar selection you authorized. Large calendars can exceed the check limit. Choose a smaller set and try again.
- **Google Calendar** checks up to 200 events on your primary calendar. Both calendars skip invitations with more than 12 participants.
- **Gmail** checks your account address and up to 40 Sent headers for direct recipients. It may check older headers for dates. It skips groups of more than five direct recipients. This check requests neither subject nor message text. The separate inbox preview has its own scope.
- **Mail and Messages on iPhone** take sender lists from Files that you can prepare with Shortcuts. You can also choose original emails to check From and Date. No direct mailbox or chat history permission is requested. Imported files remain where you saved them.
- **Apple Mail on Mac** uses [Automation](https://support.apple.com/guide/mac-help/allow-apps-to-automate-and-control-other-apps-mchl108e1718/mac). This permission lets an app control Mail. Sakina uses a fixed script to check dates, sender addresses and direct recipients on up to 40 Sent items. It skips large lists and does not request subjects, bodies or attachments. To revoke, use Privacy & Security → Automation.
- **Messages on Mac** reads dates, participants and directions from the folder or database you choose. The database can include content beyond what Sakina reads. The app uses read-only SQLite with a list of allowed columns. It does not request Full Disk Access. macOS may deny access. You can use sender lists instead.
- **Match names with Contacts** is optional. The app checks up to 30 repeat email addresses or numbers in your permitted contacts and looks for exact matches after normalizing case or phone punctuation. The contact picker can also check the first phone number on one selected card when you ask.

[See the instructions and limits](apple-activity.md). The address matches and activity strips stay in memory. Only the people you review and save become part of your Markdown graph. Those suggestions save a name, sources and aggregate day counts with a date range. They omit addresses, individual message dates, invitations and provider IDs. Other items such as a calendar event have separate selections. Anyone with access to the folder can read the notes. A cloud drive can sync them.

## Native Rune preview

**News on Today.** When Today is open, Sakina checks selected public feeds over HTTPS if its local headlines are at least an hour old. The initial selection is Hacker News, Techmeme, Brutalist Report and Lobsters unless you already have news sources. Publishers receive ordinary web requests including your IP address. The requests contain no personal workspace data or sign-in credentials. Use **Today → News → Sources → Pause automatic refresh** to switch to manual requests. Opening an article launches your browser.

[Choose where your assistant answers](model-routing.md) describes the controls in the Rune preview. Device processing is the default. Older cloud settings require a fresh review for each request. Only an explicit Smart routing choice can authorize a general question without another preview. Personal source material always requires review or stays local. The app blocks recognized credentials from model requests.

**ChatGPT on desktop.** OpenAI handles sign-in in the browser. Sakina receives account information for the picker and checks for separate permission to use your plan. This connection gives Sakina no access to your ChatGPT conversations. Signing in sends no notes. Choosing a model fetches your account’s model list. Sending a question includes the message and any approved excerpt. Sakina requests `store: false` and OpenAI’s [data controls](https://openai.com/consumer-privacy/) apply. **AI activity** keeps a local copy of the 200 most recent requests and answers, or fewer when they are long, until you clear it.

**Saved accounts.** Sakina keeps credentials in Keychain on Mac and in memory on Linux and Windows. The workspace can retain a random host identifier, an opaque account reference and the model choice. Linux and Windows also remember the issued client ID so your next sign-in can reuse the registration. The account picker shows a short code until you sign back in. **Sign out** asks OpenAI to end the selected session and clears local tokens. The Mac keeps the account label and registration for later sign-in. If Sakina cannot confirm revocation, disconnect the app in ChatGPT settings. Signing out leaves local activity intact.

## Where answers happen in the original Mac app

**Canvas** contacts the school only when you connect or refresh. The private calendar feed link is stored in this Mac’s Keychain. Activity shows the kind of request and its outcome. The feed link and course contents stay out of that entry.

**A morning-brief skill in Sakina** runs only when you choose **Run on this Mac**. Sakina pairs the reviewed instructions with the current morning brief and records the local request and reply.

**Only on this Mac** is the starting choice. Sakina searches the vault you selected and gives one matching note passage to Apple Intelligence, Qwen, or Gemma on your Mac. If the model is unavailable, you can read the passage.

**Start on my Mac** gives you the local answer first. If you want ChatGPT’s help, preview the question, note title, excerpt and instructions. You can shorten the quotation or remove the title using **Share less**. **Send to ChatGPT** sends that message to OpenAI through your eligible ChatGPT plan.

**Use my ChatGPT** gives Sakina permission to send each question you ask and one matching passage, including its title, directly to your selected ChatGPT account. You can still preview and shorten the message before asking. Searching for text, connecting a vault and signing in do not send passages. Automatic summaries and the welcome demo run on your Mac in every mode. You can turn automatic summaries off separately.

OpenAI handles sign-in in your browser. Answers appear inside Sakina. OpenAI applies its own terms and data handling. Sakina requests a response with storage disabled. [OpenAI privacy controls](https://openai.com/consumer-privacy/) · [OpenAI sign-in](https://developers.openai.com/siwc/quickstart)

If you previously chose **My subscription**, Sakina starts on your Mac and asks before sending. A previous **No AI** choice stays paused until you choose a mode.

## Check an action

Open **AI & cloud activity** in Settings and select an entry. Local entries show the instructions, exact prompt and completed response. A ChatGPT entry includes the exact outgoing message and JSON request body, the permission used and the completed response. Entries include time, provider, model and outcome, with elapsed time when the operation finishes. Interrupted attempts can remain unconfirmed. Earlier versions saved only metadata, so their prompts and replies are unavailable.

**Search everything** checks enabled local records and available [Google previews](product/connections.md#what-you-can-search) on the desktop. This includes the open tasks in your Google Tasks preview when you authorize them. Typing a search does not send your query to Google. Opening an original uses your browser, which may be signed into a different account.

Connection receipts identify which service Sakina tried to reach, why, what kinds of information it sent, and the time and outcome. These include Google account permissions, Calendar, Gmail headers, Drive, Fitbit, Tiller in Google Sheets, Trello board calendars, each subscribed news publisher and optional model downloads from Hugging Face. These services operate under their own connection settings. A Google read can require several requests, each with its own receipt. Connection receipts leave out private links, workbook and message IDs, credentials and returned records. An interrupted request can show an unconfirmed outcome.

ChatGPT sign-in, token refresh, model discovery and sign-out record their operation, time, duration and outcome. Credentials and account details are excluded. The history can contain private note passages and facts from your connected sources. Sakina keeps it in the app’s private Application Support folder on your Mac and excludes it from backups. **Clear activity history** removes all saved AI and connection entries, including their prompts and replies. Clearing during an active request also discards its later completion record. Future activity starts a new history.

Your AI routing preferences live on this Mac. AI settings let you export those preferences as JSON or forget them. The AI choices apply to the same notes and modules when you switch models. Local vault files remain under your control. Signing out of ChatGPT removes local tokens and attempts to revoke the provider grant. Old API key records from an earlier preview can be removed explicitly in AI settings.

The ChatGPT integration uses a narrow part of the CaMeL runtime. Before every text submission, the recipient must have permission for the exact question and excerpt authorized by the selected route. The app also checks the active policy and account. [Sakina’s authorization checks](../crates/sakina-camel/src/lib.rs)

## Module help

Open **Settings → Module help**, or choose **Ask about this module** while setting up a connection. In the help window you can choose whether to include its setup status and the last two exchanges. Status describes which step worked or failed. Workbook contents, tracker readings and private connection links are excluded. To use your ChatGPT subscription, review the full outgoing message and choose **Send to ChatGPT**. The activity history on your Mac records the request and reply. Module help can explain a fix or draft an improvement for you to review.

## Conversations and messaging

Each conversation uses its selected sources and the text you saved for it. Threads and unsent drafts stay in the running Mac app. Choosing **Remember…** opens an editable preview before writing to the selected vault. Each conversation has its own Markdown note. **Make a to-do…** saves a standard checkbox in `Sakina Tasks.md`. The fictional workspace uses its own conversations.

**Settings → Messaging** offers Signal, Telegram and WhatsApp. Pairing connects one Sakina conversation to one private chat. A linked Signal device receives account traffic. Sakina routes only questions beginning with `/ask` or the older `/coach` in Note to Self. Telegram and WhatsApp deliver messages through their own services. Incoming questions appear in Sakina for you to open. Sending a reply requires reviewing the recipient and exact text. A send receipt appears in **Settings → AI & cloud activity**.

## Daybook and the phone apps

Daybook stores your journal on each device. The iPhone journal uses file protection and can be included in device backups according to your Apple backup settings. You can review and import a backup on another device. The Apple apps can also write backups to a folder you select. If that folder belongs to a cloud drive, the drive handles synchronization. Scheduled uploads to a private receiver require approval on each Apple device. Including moods is a separate choice. In Android Daybook, the original backup and account settings continue to govern what goes to Drive or your private receiver.

On iPhone, Ask can use Apple Intelligence when available. On Android, **Ask on this phone** uses an available Gemini Nano model to read the question and the passage you picked. The passage stays visible when the model is unavailable. You can inspect and clear prompts and answers in Settings on the device that ran the model. Android keeps its latest 30 local attempts. [Google's on-device model documentation](https://developers.google.com/ml-kit/genai/prompt/android/get-started)

**Pair with a Mac** opens that Mac’s workspace. The Mac owner chooses additional sources for all paired phones and can remove each phone separately. Saved reflections and reviewed ChatGPT questions each have their own switch. For a cloud question, the phone shows the destination and the exact text. Send authorizes that message once. Its receipt on the Mac identifies the phone and the reviewed recipient. Disconnecting the listener ends its pairings and clears its sharing choices. Pairing does not copy or merge your Daybook journal.

## Privacy and local recovery in Sakina Rune

**Settings → Privacy** shows the working Markdown folder, Chat routing, backup status and links to sharing controls. The support summary lists only the app version, platform, architecture, routing mode and availability flags. Copying it does not send a report.

**Settings → Data → Encrypted file backup** saves one section at a time. Choose notebook Markdown, local tasks including study tasks and plans, practice questions with answers and review dates, Daybook journal, movement or local finances. Automatic Daybook copies cover the journal only. Back up attachments, unsaved drafts and connected originals separately. Active and paused timers are excluded. Each file must fit within 64 MiB. Keep its password separately. The password protects this file only. Existing Markdown, JSON exports and automatic backups keep their original formats.

To recover, enter the original password and choose **Open encrypted backup**. Settings → Privacy shows the last time you opened each kind of backup during this app session. Opening an older file does not verify later edits. Review the counts for tasks, questions, movement or money before restoring. Each of those four requires an empty destination. Restoring tasks writes the task file to the current notebook, which may sync. For Markdown, search by filename, preview the note and restore a new copy into the working folder. This preserves the original text. It does not recreate a folder tree or reconnect relative attachments. Daybook shows its usual preview before merging. Starting with this version, Daybook remembers deleted check-ins, weigh-ins and fasts. Importing an older backup skips those identities. A deletion marker from another device never erases a live local record. Older backups cannot tell you about deletions made after they were saved. On a fresh device, restore the newest backup first.

For interoperability, a version 1 file contains the six ASCII bytes SAKINA, byte 1, a random 16-byte salt and a random 12-byte nonce, followed by AES-256-GCM ciphertext and a 16-byte authentication tag. The entire 35-byte header is authenticated as additional data. The key is 32 bytes derived from the exact UTF-8 password with PBKDF2-HMAC-SHA256 and 600,000 iterations. The payload for notes is a UTF-8 JSON array of Markdown files with path, body and modification time. Daybook uses a JSON backup object. Other sections start with `records-v1\n` (one newline) followed by a JSON object with a single `Tasks`, `Questions`, `Movement` or `Money` field.

Desktop model options check local memory and free space before download. Sakina suggests Gemma at 4–7 GiB and Qwen from 8 GiB. It reserves 1 GiB of headroom and blocks a new download if the system reports less than 20% battery while discharging. Your system may not expose battery status. Downloads require a click and contact Hugging Face. Opening Notes never starts a model download.
