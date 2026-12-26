# Your Personal Knowledge Graph

In the Rune preview on iPhone, Mac or Linux, open **Knowledge graph → Try the example**. Choose Alex, follow the connection to Sam and open Harbor School. Try **Review** to decide whether Robin teaches Sam. Closing the example discards your changes.

For a copy you can keep, copy the entire [example folder](example/Me.md) to a local folder. Open the copy as a vault in Obsidian or choose it in Sakina. All names and examples are fictional. The [command line](../../crates/sakina-cli/README.md) can read the same folder.

## Begin with today

On iPhone, Mac or Linux, choose **Review my day and people** during [setup](../onboarding.md). Pick up to 12 things from today’s focus, calendar events and the people currently previewed. Apple previews are available on iPhone and Mac. You can start without connecting anything by saving a focus. Sakina offers up to 50 events per calendar source and the current contacts preview. Timed events start today. All-day events come from today’s preview.

Choose an empty folder or a graph with a single clear owner. Review the Markdown before saving. In an empty folder Sakina creates `Me.md`. Your assistant’s name stays separate. The note `Days/YYYY-MM-DD.md` links to you, selected event notes and selected people. It includes your focus only if you chose it. Contact notes contain the name and source. You can add a relationship later. Nothing in this step needs a model.

These are independent copies. Changing the original or disconnecting a source leaves your saved Markdown in place. If today’s note already exists, you can open it or add people to it. You can confirm a link to a matching person without changing their note. If two people have the same name, give them distinct names before saving. The graph folder is available for this session. To take your data elsewhere, keep the whole folder with its subfolders and your separate Notes folder.

## People you see often

After a [check you start](../onboarding.md#make-your-first-day), Sakina looks for an email address or phone number on at least two different days in the last 30 local dates, including today. It counts a date once even if there were ten emails or the same invitation appeared in two calendars. More active days come first. For ties it favors people who appear in more than one of calendar, mail and Messages, then recent activity. [Check Mail and Messages](../apple-activity.md). Invitations do not prove attendance. Use this as a way to find people you recognize. You decide which relationships belong in your notes.

The preview can miss someone who uses several addresses. A shared address can represent several people. You can use a name from a contact preview, choose your own, or leave the person out. New notes for these suggestions contain the chosen name, date range, sources and day counts. Different sources can cover the same dates. [What each check can read](../privacy.md#people-in-your-last-30-days)

Open **Explore my day** and choose a name. Try **Add a line** or **Edit note**, review the change and save. Follow the incoming link back to your day. Use **New note** to start another page. If you edit a file in Obsidian during review, refresh and check the new version before saving.

## Start your own

1. Open **Knowledge graph → Choose folder** outside the example. Choose an empty local folder or a folder of Markdown notes. Keep it separate from the Notes folder you use with Chat.
2. In an empty folder, enter your name and review the proposed note. After saving, choose **Add person**. Open your own page and choose **Add connection**.
3. Open the file in your editor. Change a sentence or a connection and save. Return to Sakina or choose **Refresh**. You can keep working without an account.
4. Choose **Close** to release the folder. Open it again when you need it. Your saved notes stay in place.

## What you write

A note about someone should look like something you would have written anyway. This is the entire visible part of [Sam’s note](example/People/Sam%20Rivera.md).

```md
# Sam Rivera

Sam loves astronomy and is building a cardboard telescope.

## Connections

- Goes to [[Harbor School]]

## Things to remember

Ask about the night sky project. Sam wants to be the one to explain it.
```

You can start with just a name and a sentence. No form, special keyboard, plugin or technical vocabulary. Use ordinary links when you want to jump to another note. Put a short line under **Connections** when you want to tell Sakina exactly how two things are related.

In [your own note](example/Me.md) you wrote `- Parent of [[Sam Rivera]]`. In Sakina, opening Sam shows **Child of** with a link back to you. In Obsidian you can already follow the backlink to Me. Write the connection once. Sakina can read it from either end without adding a second copy to Sam’s file.

**The Markdown files are your Personal Knowledge Graph.** You can close Sakina, change a connection in Obsidian, and reopen Sakina. Sakina reads the changed line. You can take the entire folder to another app, read it offline, and keep using it if Sakina disappears.

## Types and relationships

The map recognizes people, groups, places, projects, concepts, sources, events, days and general notes. Use folders such as Projects, Sources or Places, or put a tag such as `tags: [type/concept]` in YAML front matter. The first recognized type tag overrides the folder for display, except for the owner and people. A type tag alone never creates a contact.

Under **Connections**, write one link per line. For example, a project can say `- Cites [[Field guide]]` and the guide then shows **Cited by**. Other pairs include **Part of / Includes**, **Explores / Explored by** and **Meets at / Meeting place for**. Ordinary links stay separate from these statements.

## What the notes tell you

[Robin](example/People/Robin%20Park.md) works at [Harbor School](example/Groups/Harbor%20School.md). Sam goes there. Robin sent the invitation to [science night](example/Days/Science%20night.md).

| You ask | Sakina can say |
| --- | --- |
| Where does Sam go to school? | Harbor School. [You wrote that in Sam’s note.](example/People/Sam%20Rivera.md) |
| Who do I know there? | Robin Park. [The example history mentions Apple Contacts.](example/History/Robin%20at%20Harbor%20School.md) |
| Is Robin Sam’s teacher? | I don’t know. [Here’s why I wondered.](example/Review/Robin%20and%20Sam.md) |

Opening a suggestion shows what led to it, where that information came from and exactly what would change. Preview the change and choose **Save changes** to keep it. **Yes** adds the line `- Teaches [[Sam Rivera]]` to Robin’s connections. **Edit** lets you choose a different connection. **No** keeps that suggestion from resurfacing. **Later** leaves it undecided. Ignoring a question never turns it into a fact.

To correct a connection later, edit or remove its line in the note. History can explain an earlier choice. It cannot restore a missing line. If the evidence changes, check the original notes. A question stored in Review may still say “Waiting for you” in Obsidian after you answer it. Sakina reads the decision from History.

## A few everyday edits

- **Add someone.** Create `People/Nora Lee.md`, put `# Nora Lee` at the top and write what you want to remember. Add `- Friend of [[Nora Lee]]` under Connections in Me.
- **Change schools.** Replace Harbor School in Sam’s note. If the date matters, add it to a sentence in the note. The file edit date says nothing about the first day of school.
- **Correct a measurement.** Change the number in [Thursday’s check-in](example/Days/2026-10-08.md). The next scan reads the corrected number.
- **Keep a thought private.** Write it as ordinary prose. Sakina leaves the wording alone. Text outside Connections can mention someone without making a claim about them. Anyone with access to the folder can still read it.
- **Use a nickname.** [Robin’s note](example/People/Robin%20Park.md) has an optional nickname at the top. You can leave that area out entirely. Two people can share a nickname.

Sakina can add one hidden line at the very bottom so it recognizes a note after you rename it. You never have to type an ID. In a plain text editor you can see the line. In a Markdown reader it usually disappears.

## What stays under your control

The graph works offline in the folder you choose. On iPhone, Mac or Linux, you can [review a contact](../onboarding.md) and explicitly save a name and optional connection. [Chat](../conversation.md) searches the open graph only when you choose that action. Phone sharing does not include this folder. This preview has no mobile graph screen or built-in sync.

Keep private notes and health information in a device-local folder. A cloud drive may copy readable files, including your review history. Anyone with folder access can read them. Keep a backup before editing important notes.

If Sakina reports an interrupted save, leave the folder intact. Follow the [recovery steps](providers.md#recover-an-interrupted-save) before making more changes.

See the [engineering design](design.md) and the [guide for storage and integration authors](providers.md).
