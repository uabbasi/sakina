# Write a note, plan a day

On Welcome choose **Notes · Write in today’s note**. Type directly into today’s page. When you pause, **Saved** confirms the text reached the Markdown file named `Day YYYY-MM-DD.md`. An empty page creates no file. Choose **Done** to read the note. On **Today**, **Continue** opens at the end. **Edit** in today’s Markdown note uses the same automatic saving. **New note** starts a separate file with an optional title.

If another device changed the file, Sakina keeps a recovery draft on this device and leaves the other version alone. Check the draft before trying to save again. A note in Apple Notes still uses **Save**. No AI or account is required for local writing.

## Revisit a line

In the native app, choose Notes as your mode. Open a saved Markdown note and choose **Revisit**. Choose a line, then one of the next seven days. If there’s only one line, choose the day directly. You can change the date or remove it in the original note. Each note has one revisit date on this device.

On that day or the next time you open Notes Home, choose **Open original**, **Later**, **Dismiss** or **Write back**. Dismiss leaves the text intact. If the line changed, choose it again in the original. Sakina never substitutes a different sentence.

**Save reply and link** adds your reply and a link to the original in today’s Markdown file in the same folder. Check who can read the folder first. Use **Open reflection** in the original note to return to the reply, even after scheduling another reminder. The link works without Sakina. Revisit dates stay on this device.

## A daily list

Choose **Start today’s note**. After a restart, choose **Resume today’s note** to continue your unsaved draft. If you left a different note unfinished, choose **Resume draft** to review it before starting another. Type your first priority and press Return to continue the list. Press Return on an empty item to finish the list. Save the note. Today shows your progress and up to three checklist items. Checking a box updates the original Markdown file. Choose **Open today’s note** to come back to it. A new day gets its own file when you save it.

Choose **+ Add task** on Today. Type a task and press Return. To set a deadline, end the title with \`due YYYY-MM-DD\`. Today shows up to five open tasks, with the earliest deadlines first. Check a task to complete it or choose **Undo** to put it back. **View all tasks** includes completed items.

When an event appears in **Next event**, choose **Prepare for event** if the preparation tools are hidden. Choose **Start prep note** to open a Markdown draft with the event, time, goal, questions, decisions and follow-up checklist. The draft has local recovery. **Save** creates the note in your working notebook. Neither action changes your calendar.

Use the top arrows to go back and forward between pages. Search remembers your query. An unfinished task stays in the input field while you move around the app. Save it before quitting. When leaving a note with unsaved changes, choose **Save** or **Discard changes** to continue, or **Keep writing** to stay in the editor.

For Mac defaults, shared calendars and the combined task list, see [Where new items go](onboarding.md#where-new-items-go).

Open **Tasks → From notes** to see checklist items across visible Markdown files. Click a title to open its source. Checking a writable item updates its original line. Dated items come first. A reminder here is a label, with no system alert or calendar event. On Apple devices, selected Apple Reminders can also appear read-only. Apple Notes is separate and is not imported.

```markdown
## Saturday
- [ ] Reserve a table due 2027-01-08
- [ ] Pick up bread @2027-01-09 16:30
- [ ] Call the host ⏰ 2027-01-09 17:00
```

Use 📅 for a due date or ⏳ for a scheduled date. End the line with a date and optional 24-hour time. Use the separate **Add task** control for day planning.

## A notebook you can take with you

Open **All notes** or **Notes**. Search by title or text, open a local note and tap the text to edit. A new note takes its filename and first heading from its title. Leave the title blank to use the first line instead. If that name is taken, Sakina adds a number. Type `[[` to find another note. Tab accepts the first suggestion. Use a folder path such as `[[Classes/Biology]]` to distinguish two notes with the same name.

![A native editor with the source of a packing list](looks/writing.jpg)

While writing, move the caret to a line to see its Markdown. Nearby lines show emphasis, headings, inline code and note links. Use **Preview** for the formatted document. Click a checkbox in the editor to toggle the task. Undo restores the original Markdown. In long notes the editor limits formatting near the cursor and can show the raw checkbox syntax. Choose **•••** for split preview, find and replace, undo, redo, numbered lists, quotes and code. A wide window puts the preview beside your draft. Choose **Save** before leaving. On a keyboard use Command on Mac or Control on other desktops.

Click or tap a note link while writing, in **Preview**, or in split preview. The linked note opens read-only above your draft. Follow another link to go deeper. Use the back and forward arrows to retrace your steps or **Return to draft** to go straight back to your writing. In a long draft, move the caret near a link to activate its formatting.

If a draft links to a note outside this notebook, choose **Find in vault · Read only** and select the folder on desktop or iOS. Sakina tries the missing link again and uses that folder for other missing note links in this draft. While this draft is open, the folder icon opens the same read-only vault. Inside Library, press **⌘O** or **Ctrl+O** to search. Your original notebook is still the save destination. Choose **Disconnect** to release the folder, or save or discard the draft. The folder selection ends when Sakina quits.

Type / at the beginning of an empty line to insert a table, task, heading, list, quote, note link, numbered list or inline code. Type a few letters to narrow the choices. Tap the command, or use the arrow keys and Return. Escape keeps the text literal. Undo restores the command.

**••• → Focus** hides navigation while you write. Choose **Exit focus** to return. Selecting text shows the word and character counts for just that passage.

In reading view, plain headings like **## [2026-04-05] field-notes | Orchard survey** show the date and category above the title. A title that names a unique Markdown file in the current index opens that file. This changes only the display. Explicit web links in the library open in your browser when clicked.

After three letters, look below the editor for a word suggestion. Press Tab or click the suggestion to insert the remaining letters. Suggestions favor nearby words in the same draft, then check a bundled English word list. Undo removes the suffix. Use Tab on an empty list item to indent it.

Where supported, the system spellchecker underlines possible mistakes after you leave a word. Right-click an underline for suggestions. Spelling and word completion work without an LLM. On Mac, live spelling stops above 128 KiB because the system checker processes the whole note.

| Action | Shortcut |
| --- | --- |
| Switch notes from Today, Tasks, Notes or Search with no pending draft | ⌘O, then ↑ or ↓ and Return |
| Find a command, then press Return to run the first match | ⌘P |
| Step back or close the library | Escape |
| Back or forward | ⌘[ or ⌘] |
| New note or edit the open note | ⌘N or ⌘E |
| Bold or italic | ⌘B or ⌘I |
| Web link or note link | ⌘K or ⇧⌘K |
| Heading or checklist | ⇧⌘H or ⇧⌘X |
| Accept a word or note suggestion | Tab |
| Indent or outdent a list item when no suggestion is active | Tab or Shift-Tab |
| Find text | ⌘F |
| Toggle Focus from the note body | ⇧⌘F |
| Save | ⌘S |

You can open these files in a Markdown editor such as Obsidian. In Today, Notes or Search, Sakina checks the folder about every four seconds and on focus. It compares modification times and sizes, reads changed files and drops removed ones. Checks pause while you edit. Use **Refresh** to reread Markdown immediately. If the file changed while you were writing, copy your draft before cancelling and reopening the note. Sakina checks the original text before replacing a file. Selecting a web link opens it in your browser. Remote images require a separate tap. The reader breaks notes larger than 128 KiB into sections. Use **Next** and **Previous** to move through them. Oversized Markdown blocks appear as selectable source. Editing, finding and saving still use the whole document.

### Use an Obsidian vault

On desktop or iPhone, open **Settings → Plugins**. Choose [the Obsidian package](../plugins/packages/obsidian.json) using **Choose plugin file** or paste a direct link with **From link…**. Review the capture destination, select **Install plugin**, then **Connect vault**. Select the vault root, one level above `Inbox/`. Sakina uses your original files for editing, search, links and backlinks. There’s nothing to install in Obsidian.

The plugin requires Notes. Disabling it pauses vault access and leaves quick notes captured while paused on this device. **Settings → Notes → Choose Markdown folder** works independently.

- **Capture.** On Mac, press **⌘'** and Return. On iPhone, run **Save quick note** and open Sakina to finish filing. Each capture becomes a separate Markdown file in `Inbox/`. Sakina creates the folder on first save. Quick notes saved before connecting stay on the device unless you choose **File**.
- **Write.** In the editor, a new untitled Markdown note also goes to Inbox. Named notes and daily notes stay at the root. The vault becomes the default for new notes. Your previous notebook stays where it was.
- **Sort.** Open **Inbox** in Notes. On Mac, iPhone and Linux, open a capture and choose **Move out of Inbox…**. Enter an existing folder such as `Projects/Garden` or leave it blank for the vault root. Moving keeps the filename. Links with the old folder path, bookmarks and history may still refer to the old location. You can also sort in Obsidian. Sakina checks for changes on focus and while browsing.
- **Disconnect.** Choose **Keep folder without quick capture** to keep editing this vault with manual filing. **Use app folder** switches back to Sakina’s own notebook. Neither action deletes files.

The vault’s sharing and sync rules apply. Hidden, private, deleted and other excluded folders stay outside the working index. If a quick capture can’t be filed, its local copy stays in Notes. Sakina retries for the same connection. After switching vaults, review the destination before filing it manually.

### Quick notes

**Mac.** While Sakina is running, press **⌘'** (Command and apostrophe) from any app. Type a thought or press the mic button or your Mac’s dictation key. **Return** saves it to the inbox. **Shift+Return** adds a line. **Esc** hides the box and keeps the text for next time, until you quit.

**Save a link or article.** Paste one public HTTPS link into the body of a new local note. **Save** keeps the link without visiting the site. **Get article** contacts the displayed site and inserts the article text and source link as Markdown. Review it and tap **Save**. If you’re offline or the site blocks reading, keep the link and try again by editing the saved note.

**Save an article on Mac.** In Notes mode, copy an article URL and choose **Paste article link** on Today, or paste it into **⌘'**. Review the address. **Save article** (⌘Return) fetches the public HTTPS page and saves its title, original address and readable text as Markdown in Inbox. Return alone saves just the link without fetching. A page that requires sign-in, redirects, needs JavaScript or exceeds the size limit may yield only the link or a partial article. The clipper does not use your browser session. Check your vault’s sharing settings before filing personal links.

**Dictate on Mac.** In Quick note press the microphone. Allow Microphone and Speech Recognition if prompted. Wait for **Listening on this Mac**, speak, then press Stop to insert the text or Return to save. The mic stops on leaving the panel or after one minute. Sakina requires on-device recognition for this button. If it is unavailable in your language, use the keyboard dictation key or type.

Closing the main window leaves the shortcut active. Click Sakina’s Dock icon to reopen the window. **⌘Q** quits Sakina and releases the shortcut. To change it or turn it off, go to **Settings → Notes → Quick note shortcut**. Choose **Change** and press the keys you want. If macOS reports a conflict, Sakina turns the shortcut off so you can choose another.

**iPhone.** Open **New note** from the widget and tap the keyboard mic to dictate into the editor. To save straight to the inbox, create a shortcut in Shortcuts with two actions, then assign it to the Action Button.

1. **Dictate Text**
2. **Save quick note** with **Dictated Text** as its input

**Android.** Open the quick note widget, type or tap **🎤 Speak**, then choose **Save to inbox**. You can also begin with **Dictate** on the widget.

The voice tip appears the first three times. Your device handles dictation. Android requests offline recognition, but the speech service may use the network.

**Filing without a connected Inbox.** Open **Notes** to see the five newest inbox previews. Captures stay on this device, outside search and the assistant, until you add them. **Add** opens the daily note for the capture date with the text filed under its time. With two or more captures, **Add all to their days** files the entire inbox in time order and keeps you on the list. If filing stops, the notice tells you how many were added. The remaining captures stay in the inbox.

### Settings

Choose **Settings** at the bottom of the sidebar. On a phone, tap **Settings** or **Modes → Settings** in the bottom bar. On a phone, open a section and use the back arrow to return to the list. Close with **×** or Escape to return to your work. Save drafts before changing folders or importing data.

In **Settings → Today**, the morning brief shows its current local time. Enter a new time in 24-hour format and choose **Set time** or press Return. Your open note or task stays intact.

### Reading and writing Markdown

Select a phrase and choose **••• → Highlight** to wrap it in `==`. Use **Strike** for `~~old text~~`. The editor reveals the markers on the active line. Highlights work within a single run of plain text. Code and escaped markers stay literal. Return continues quotes, lists and checkboxes. Shift-Return inserts a hard line break.

Try this in a new note, then switch to **Preview** or split preview.

```markdown
> [!tip] First light
> Keep ==basil== near the **east window**.[^1]

Plant | Pots | Light
:--- | ---: | :---:
Basil | 12 | Sun
Mint | 3 | Shade

- [x] Sow the basil
- [ ] Water the mint

[^1]: Six hours of morning light.

Dappled light
: Sunlight filtered through leaves.
```

Choose **••• → Table** for a two-column table. To start with data, select lines of tab-separated text first. The first heading is selected for you. Press Tab or Shift-Tab to move through the cells. Press Return just after the closing pipe of a filled data row to add a row. Shift-Return inserts a hard line break. Type `\|` for a literal pipe or `<br>` for a line break inside a cell.

Choose **Read → Edit table**. Tap a cell to type, then use the toolbar to add, move or delete rows and columns, change alignment or sort by the selected column. Swipe sideways for more actions on a phone. **Done** returns to your draft. **Save** writes the note. Editing a cell normalizes the table spacing. Use Markdown for large, irregular or nested tables. The grid accepts up to 400 cells including the separator row and 64 KiB of source.

Use **Preview** or **Split preview** to see the grid. A colon at either end of a column separator sets alignment. Scroll sideways over a wide table or drag its bottom scrollbar. Vertical scrolling still moves through the note. The source and preview scroll independently. Scrollbars appear when content overflows. Page Up and Page Down also work on long pages.

Footnotes are numbered by first appearance. In a saved note, click a reference to move to its definition in the displayed section. For code, put a language name such as `rust` or `python` after the opening fence. The native reader highlights recognized languages on blocks up to 32 KiB and 2,048 tokens. Larger blocks and unknown languages keep their plain code styling.

Write $\frac{a}{b}$ inline or put a display equation between pairs of dollar signs. Sakina typesets supported TeX locally with STIX Two Math. A fenced block marked "mermaid" renders supported diagrams locally. Unsupported or oversized expressions and diagrams stay readable as source. For simple formulas try `H<sub>2</sub>O` and `x<sup>2</sup>`. The reader also styles attribute-free inline `<mark>`, `<kbd>`, `<u>`, `<s>` and `<del>` pairs. Bold, italic and code tags work too. Other HTML stays literal. Scripts never execute.

Use #field/birds for a nested tag. Tap a tag in a saved note to search. Write ^[a short aside] for an inline footnote. Surround a comment with %% markers to hide it in Read. A block comment starts at the beginning of a line and ends at the next %% or the end of that section. This is formatting, not encryption. Comments stay in the Markdown file.

Add 🔴, 🟠, 🟡, 🟢, 🔵 or 🟣 right after the opening == to color a highlight. The formatting toolbar also includes six colors. Open **Settings → Notes → Strict line breaks** to join single returns in paragraphs. Use Shift-Return for a hard break.

Use ![Photo|240](photo.png) for a local image, or ![[photo.png|240x160]] to set both dimensions. Visible photos load from the open folder. For an external HTTPS image, tap **Load image** to contact the named host. The host receives the requested URL and your network address. Sakina limits remote downloads to 8 MiB, skips redirects and keeps decoded pixels in memory. Images that exceed preview limits remain links or labels.

Write `[Mint](Herbs/Mint.md#first-harvest)` to follow a path relative to this note. Use `%20` for spaces. Reference links such as `[Mint][plant]` with a separate `[plant]: Herbs/Mint.md` definition work too. The note map and linked mentions include both these links and wiki links. Only visible notebook files are available.

For a heading, use `[[Mint#First harvest]]`, or give it a stable ID with `## First harvest {#pick}` and link to `[Pick](Mint.md#pick)`. To link to a paragraph, end it with a space and `^seed` and use `[[Mint#^seed]]`. Put the ID on its own line after a list to point to the list. The embed form `![[Mint#^seed]]` also opens that passage. Choose **Show entire note** to read from the beginning. Large notes render one section at a time, so keep reference definitions and their uses together.

To check compatibility, download the [CommonMark 0.31.2 examples](https://spec.commonmark.org/0.31.2/spec.json) and run the command below. It checks native rendering, source ranges, plain paragraphs and offline behavior. Sakina extends the syntax with wiki links and checklists and does not generate HTML.

```sh
SAKINA_COMMONMARK_SPEC=/path/to/spec.json cargo test --locked -p sakina-app --lib commonmark_native_corpus -- --ignored
```

### Getting around

In Notes mode, **Today** opens your writing space. **All notes** holds search, **New checklist**, **Tags** and **Bookmarks**. Back leaves an untouched checklist immediately. Tags are ranked by the number of notes and then by recency. Select a tag for exact matches, and use Back to retrace your steps. From a saved Markdown note, choose **Bookmark** to keep it in the list.

Select **All notes → More → Browse files** or the **folder icon** on Today to browse the library. On a wide screen, folders, matches and the selected note appear side by side. On a narrow screen, open the sidebar, choose a folder, then tap **Show results**. **Back** returns from a preview. Scroll through the results or use **Attachments** to jump to the files below the notes. Use **Up** for the parent folder. **All notes** goes to the root and clears the search. Pinned and recent folders last until you close the library.

In a vault preview, local PNG, JPEG and WebP embeds such as `![[Pasted image 123.png]]` load as you scroll. Select a picture to open it. If two images have the same filename, specify the folder in the link. The preview does not fetch remote images.

Switch from **Folders** to **Tags** to browse all tags in the current folder and its subfolders. Expand a group to see its nested tags or type part of a name in **Filter tags** to search across groups. A number next to a tag counts notes, even when a note uses that tag more than once.

Press **⌘O** on Mac or **Ctrl+O** on other desktops to focus search. Try a folder name and part of a title together, such as “orchard review”. Results show the folder or, for reading notes, an author and rating when available. Hover over a result for its full path. A body match adds one line of context. Tags and neighboring properties stay out of that excerpt. Select a folder to narrow results or **Entire vault** to broaden them. Use the arrow keys to preview notes. **Open note** takes you to a working note. [Preview vault without editing](onboarding.md#preview-your-notes) opens a separate read-only preview.

Bookmarks remember the file path across restarts. After a rename you may need to bookmark the new path. On desktop, **⌘P** or **Ctrl+P** opens the command palette. Other modes also show recently opened notes as tabs.

In a saved note, select **Properties** to expand the fields or select a tag to find related notes. Notes mode shows up to two related passages, prioritizing notes that link here, then notes with at least two shared tags. Select a title to jump to the link or open the related note. **More → Show links to this note** opens its map. Use **More → Explore connections** for the full graph where available. Select a neighbor to follow it, **Back** to retrace your steps or the center to read the note.

Put YAML properties between lines of three dashes at the top of a file. Edit them in the source. For example, add `aliases: [Garden]` and `tags: [biology, fieldwork]` to a note with a heading named **Mint**. Search for `#fieldwork` or follow `[[Garden#Mint]]`. Use `[[#Mint]]` in the same note. Aliases must be unique.

### Recovery

After a brief pause in typing, on focus loss and at normal quit, Sakina saves a private local draft. Open Notes after a restart to resume it. If the original changed, the draft opens as a new copy. To discard an unfinished note, choose **Discard…** beside **Save**, then **Discard changes**. This clears the local recovery copy. If you were editing a saved file, its previous contents stay intact. Choose **Keep writing** to cancel. **History** shows up to ten previous versions for that path from edits made in Sakina, including checklist changes. Open one to review, then **Save** to restore it or **Back** to leave the file alone. External edits do not create versions.

### Attachments

Open a local PDF or image from a note with a link like `![[Paper.pdf]]` or `[Map](Maps/Route.png)`. If two files have the same name, include the folder. On desktop, choose **Whole page** for an overview and **Fit width** to read. Scroll continuously through a PDF, or use the arrows around the page number. Sakina renders visible pages and keeps one neighboring page on either side. The reader also supports JPEG, PNG and WebP. Files must be in the open folder, within the scan limits and at most 32 MiB. Preview requires a filesystem-backed notebook. Use `[[Paper.pdf#page=3]]` to open a specific page.

Notes and Search match filenames, embedded PDF text and words recognized locally in images. Open a result to jump to the first matching PDF page. Up to 12 matching attachments appear at once. The index builds in memory each session. PDF extraction stops after 1,500 pages or 4 MiB of text per file. Encrypted or scanned pages may have no searchable text. Image recognition can miss words. Related-idea ranking applies to Markdown.

### Search

Notes searches paths first and then the full text, including tags. Linked mentions below a note take you back to the notes that reference it. Folder-qualified links disambiguate duplicate names. On desktop an explicitly chosen notebook can scan up to 200,000 directory entries and 256 MiB of Markdown. Hidden, private and excluded folders are skipped. Very large vaults can show incomplete results.

Type an English phrase in Notes or Search. Literal matches come first. Related notes appear automatically after a short pause, even with **Use without AI**. Try “automobile maintenance” for a note about car repairs. The [bundled model](../crates/sakina-search/README.md) ranks up to ten related notes using each filename and the first 4 KiB of text. The full note is checked for restricted content before ranking. The web app uses the local Rust service in **Ask Sakina** and, when Ask is enabled, **Notes**. No account, external model or download is needed.

**Knowledge graph** shows the working notebook and connected Apple records together. Select a name to see its connections. **Open original** takes you to the source. [Exporting Markdown copies](onboarding.md#make-your-first-day) is optional.
