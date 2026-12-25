# Write a note, plan a day

Choose **Use without AI** on the welcome screen or in Settings. Today, local Search, Notes, Tasks and Daybook work without a model. The features below are in the native Rune preview.

## A daily list

Choose **Start today’s note**. Type your first priority and press Return to continue the list. Press Return on an empty item to finish the list. Save the note. Today shows your progress and up to three checklist items. Checking a box updates the original Markdown file. Choose **Open today’s note** to come back to it. A new day gets its own file when you save it.

A checklist belongs to the note. Use **Tasks** for a separate to-do with a due date or a suggestion for your day plan.

## A notebook you can take with you

Open **Notes** (on a phone, **More → Notes**). Search by title or text, open a note and choose **Edit note**. A new note takes its filename and first heading from its title. Type `[[` to find another note. Tab accepts the first suggestion. Use a folder path such as `[[Classes/Biology]]` to distinguish two notes with the same name.

![A native editor with the source of a packing list](looks/writing.jpg)

Use **Read** to check the result. **More** offers live preview, find and replace, undo, redo, headings, lists, quotes and code. A wide window puts the preview beside your draft. Choose **Save note** before leaving. On a keyboard use Command on Mac or Control on other desktops.

| Action | Shortcut |
| --- | --- |
| Find and open a note in Notes | ⌘O, then Return |
| New note or edit the open note | ⌘N or ⌘E |
| Bold or italic | ⌘B or ⌘I |
| Web link or note link | ⌘K or ⇧⌘K |
| Heading or checklist | ⇧⌘H or ⇧⌘X |
| Indent or outdent a list item | Tab or Shift-Tab |
| Find text | ⌘F |
| Save | ⌘S |

You can open these files in a Markdown editor such as Obsidian. Use **Refresh** to see external edits. If the file changed while you were writing, copy your draft before cancelling and reopening the note. Sakina checks the original text before replacing a file. The reader follows local note links and does not load remote images or open web links. Very large or dense notes open as selectable source text.

### Search

Notes searches paths first and then the full text, including tags. Linked mentions below a note take you back to the notes that reference it. Folder-qualified links disambiguate duplicate names. On desktop an explicitly chosen notebook can scan up to 200,000 directory entries and 256 MiB of Markdown. Hidden, private and excluded folders are skipped. Very large vaults can show incomplete results.

With device AI enabled, enter an English phrase in Notes and choose **Search by meaning**. The web app offers the same action in **Ask Sakina** for its local workspace. Try “automobile maintenance” for a note about car repairs. The [bundled model](../crates/sakina-search/README.md) ranks up to ten related notes using each filename and the first 4 KiB of text. The full note is checked for restricted content before use. No account, external model or download is needed. Choose **Text search** or change the query to return to literal matches in Notes.

**Personal Knowledge Graph** uses its own folder. Its editor shares the same writing tools. Graph edits and checklist changes go through a preview before you save them. [Set up a graph](onboarding.md#make-your-first-day).
