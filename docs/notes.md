# Write a note, plan a day

Choose **Use without AI** on the welcome screen or in Settings. Today, local Search, Notes, Tasks and Daybook work without a language model. Search uses a small offline model to recognize related ideas. The features below are in the native Rune preview.

## A daily list

Choose **Start today’s note**. Type your first priority and press Return to continue the list. Press Return on an empty item to finish the list. Save the note. Today shows your progress and up to three checklist items. Checking a box updates the original Markdown file. Choose **Open today’s note** to come back to it. A new day gets its own file when you save it.

A checklist belongs to the note. Use **Tasks** for a separate to-do with a due date or a suggestion for your day plan.

## A notebook you can take with you

Open **Notes** (on a phone, **More → Notes**). Search by title or text, open a note and choose **Edit note**. A new note takes its filename and first heading from its title. Type `[[` to find another note. Tab accepts the first suggestion. Use a folder path such as `[[Classes/Biology]]` to distinguish two notes with the same name.

![A native editor with the source of a packing list](looks/writing.jpg)

While writing, move the caret to a line to see its Markdown. Nearby lines show emphasis, headings, inline code and note links. Use **Read** for the formatted document. **More** offers a split preview, find and replace, undo, redo, headings, lists, quotes and code. A wide window puts the preview beside your draft. Choose **Save note** before leaving. On a keyboard use Command on Mac or Control on other desktops.

After three letters, look below the editor for a word suggestion. Press Tab or click the suggestion to insert the remaining letters. Suggestions favor nearby words in the same draft, then check a bundled English word list. Undo removes the suffix. Use Tab on an empty list item to indent it.

Where supported, the system spellchecker underlines possible mistakes after you leave a word. Right-click an underline for suggestions. Spelling and word completion work without an LLM. On Mac, live spelling stops above 128 KiB because the system checker processes the whole note.

| Action | Shortcut |
| --- | --- |
| Switch notes from Today, Tasks, Notes or Search with no pending draft | ⌘O, then ↑ or ↓ and Return |
| Cancel switching and return to the previous note | Escape |
| Back or forward | ⌘[ or ⌘] |
| New note or edit the open note | ⌘N or ⌘E |
| Bold or italic | ⌘B or ⌘I |
| Web link or note link | ⌘K or ⇧⌘K |
| Heading or checklist | ⇧⌘H or ⇧⌘X |
| Accept a word or note suggestion | Tab |
| Indent or outdent a list item when no suggestion is active | Tab or Shift-Tab |
| Find text | ⌘F |
| Save | ⌘S |

You can open these files in a Markdown editor such as Obsidian. Use **Refresh** to see external edits. If the file changed while you were writing, copy your draft before cancelling and reopening the note. Sakina checks the original text before replacing a file. The reader follows local note links and does not load remote images or open web links. The reader breaks notes larger than 128 KiB into sections. Use **Next** and **Previous** to move through them. Oversized Markdown blocks appear as selectable source. Editing, finding and saving still use the whole document.

### Attachments

Open a local PDF or image from a note with a link like `![[Paper.pdf]]` or `[Map](Maps/Route.png)`. If two files have the same name, include the folder. The reader previews one PDF page at a time and supports JPEG, PNG and WebP. Files must be in the open folder, within the scan limits and at most 32 MiB. Preview requires a filesystem-backed notebook. PDF page fragments currently open at the first page. Search covers Markdown, including attachment links. It does not index text inside PDFs or images.

### Search

Notes searches paths first and then the full text, including tags. Linked mentions below a note take you back to the notes that reference it. Folder-qualified links disambiguate duplicate names. On desktop an explicitly chosen notebook can scan up to 200,000 directory entries and 256 MiB of Markdown. Hidden, private and excluded folders are skipped. Very large vaults can show incomplete results.

Type an English phrase in Notes or Search. Literal matches come first. Related notes appear automatically after a short pause, even with **Use without AI**. Try “automobile maintenance” for a note about car repairs. The [bundled model](../crates/sakina-search/README.md) ranks up to ten related notes using each filename and the first 4 KiB of text. The full note is checked for restricted content before ranking. The web app uses the local Rust service in **Ask Sakina** and, when Ask is enabled, **Notes**. No account, external model or download is needed.

**Personal Knowledge Graph** uses its own folder. Its editor shares the same writing tools. Graph edits and checklist changes go through a preview before you save them. [Set up a graph](onboarding.md#make-your-first-day).
