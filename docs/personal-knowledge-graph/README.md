# Your Personal Knowledge Graph

**Design for review · No app changes.** The [sample folder](example/Me.md) contains fictional notes. You can open the folder named `example` as a vault in Obsidian today. Start with **Me**, open **Sam Rivera**, then follow **Harbor School**. The sample contains no plugins or settings. The behaviors described below are proposed for Sakina.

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

In [your own note](example/Me.md) you wrote `- Parent of [[Sam Rivera]]`. In Sakina, opening Sam would show you under **Parents**. In Obsidian you can already follow the backlink to Me. Write the connection once. Sakina can read it from either end without adding a second copy to Sam’s file.

**The Markdown files are your Personal Knowledge Graph.** You can close Sakina, change a connection in Obsidian, and reopen Sakina. The change should be there. You can take the entire folder to another app, read it offline, and keep using it if Sakina disappears.

## What Sakina can figure out

[Robin](example/People/Robin%20Park.md) works at [Harbor School](example/Groups/Harbor%20School.md). Sam goes there. Robin sent the invitation to [science night](example/Days/Science%20night.md).

| You ask | Sakina can say |
| --- | --- |
| Where does Sam go to school? | Harbor School. [You wrote that in Sam’s note.](example/People/Sam%20Rivera.md) |
| Who do I know there? | Robin Park. [You confirmed Robin’s workplace from Apple Contacts.](example/History/Robin%20at%20Harbor%20School.md) |
| Is Robin Sam’s teacher? | I don’t know. [Here’s why I wondered.](example/Review/Robin%20and%20Sam.md) |

Opening a suggestion shows what led to it, where that information came from and exactly what would change. **Yes** adds the line `- Teaches [[Sam Rivera]]` to Robin’s connections. **Edit** lets you write the right connection. **No** keeps that suggestion from resurfacing. **Later** leaves it undecided. Ignoring a question never turns it into a fact.

If you change your mind, edit the line or revisit the decision. You can ask **How do you know?** from a connection, event or answer. **You wrote this**, **From Apple Contacts**, **Suggested by Sakina** and **Confirmed by you** mean different things. A suggestion from another app stays a suggestion even when Sakina imports it.

## A few everyday edits

- **Add someone.** Create `People/Nora Lee.md`, put `# Nora Lee` at the top and write what you want to remember. Add `- Friend of [[Nora Lee]]` under Connections in Me.
- **Change schools.** Replace Harbor School in Sam’s note. If the date matters, add it to a sentence in the note. Sakina can ask when the change happened. It must never use the file edit date as the first day of school.
- **Correct a measurement.** Change the number in [Thursday’s check-in](example/Days/2026-10-08.md). Any summary based on the old value needs to update. The original tracker stays untouched.
- **Keep a thought private.** Write it as ordinary prose. Sakina leaves the wording alone. Text outside Connections can mention someone without making a claim about them. Permission to use prose for questions or suggestions is a separate choice.
- **Use a nickname.** [Robin’s note](example/People/Robin%20Park.md) has an optional nickname at the top. You can leave that area out entirely. Two people can share a nickname.

Sakina can add one hidden line at the very bottom so it recognizes a note after you rename it. You never have to type an ID. In a plain text editor you can see the line. In a Markdown reader it usually disappears.

## What stays under your control

Choose a folder on this device. A phone can be your only device. You can also use separate folders for work and personal life. Each stays independent.

If you choose to keep a folder in iCloud Drive or Google Drive, the provider can receive the readable files in that folder. Anyone who can read the folder can read those notes, including its review history. Sakina should explain this before the first copy leaves the device. Keep information you don’t want there in a separate local folder. A folder named Health doesn’t lock its contents. The proposed default keeps health information on this device, separate from folders you choose to sync.

You decide which sources to connect, what to keep, what an assistant can read and when it can send anything elsewhere. Knowing that someone is your child, doctor or colleague gives that person no access to your notes.

## Scope of this proposal

First make the files easy to write and reliable to reopen on a Mac. The same design must work for the app, the `sakina` command line and a phone. A visual graph explorer can come later. Ordinary notes and links already give you a way to explore.

For the team building Sakina, see the [engineering specification](design.md).
