# Find familiar people on iPhone and Mac

Start in the **Rune preview**. You can do the whole review on an iPhone. [Walk through the phone screens](walkthrough.md) or choose **Take a tour**, open the checklist and scroll to **Familiar faces** to try it before sharing anything.

<img src="looks/phone-people.png" alt="A phone-sized Rune example. Jamie appears on eleven different days across invitations, sent email and Messages." width="337">

## The quickest start on iPhone

1. Choose **Connect Apple Calendar**. After today's events load, choose **Check 30 days of Apple Calendar**. A Google calendar synced to iPhone works here too.
2. If someone appears on at least two dates, tap a name or address to see the activity. **Match names with Contacts** checks up to 30 frequent email addresses or numbers against the contacts you allow. You can also supply a name yourself.
3. Choose **Review my day and people**. Include the people you want, pick a separate folder in Files and preview the Markdown. Choose **Save my Personal Knowledge Graph → Explore my day**. Open a name and try **Add a line**.

To add another source, go to **Settings → Manage connections → Mail and Messages** (on a phone, find Settings under **More**). Each check is optional. You can review several together, or open an existing day and add people to it.

## Mail and Messages on iPhone

Sakina cannot browse your Mail or Messages history directly on iPhone. It can read a sender list you choose in Files or the From and Date headers from up to 100 original email files (`.eml`). There is no Mac, cloud account or AI requirement for reviewing these files.

### Make a sender list in Shortcuts

This is a manual setup in Apple’s Shortcuts app. The shortcut runs under your control. You can look through its output before sharing it with Sakina.

1. Where available, use **Find Messages** in Shortcuts and choose recent incoming messages from other people. Filter by date and sender. Limit the results to the last 30 days and up to 5,000 messages. If the action or the fields below aren’t available on your device, use the automation option below for new arrivals.
2. Use **Repeat with Each**. Format the date on the repeat item with **Format Date → Custom** and `yyyy-MM-dd`. In **Text**, insert the formatted date, a vertical bar and just the sender’s email address or phone number. Skip entries with missing addresses. Leave out your own messages, subjects and message text.
3. Combine the repeat results with **New Lines**. Use **Save File** to save a private `.txt` file in **On My iPhone**. Review the file. Each line should look like the examples below, with your own recent dates.
4. In Sakina choose **Choose Messages list**. For a separate email sender list choose **Choose Mail list**. Repeating a check replaces that preview. There is no ongoing access to the file.

```text
2026-12-18|jamie@example.org
2026-12-20|+12025550198
2026-12-21|jamie@example.org
```

**For new arrivals**, use an [Email or Message personal automation](https://support.apple.com/guide/shortcuts/apdd711f9dff/ios) in Shortcuts for senders you choose. Format the current date as above. Use the sender field from Shortcut Input. Append each line to a separate file for each app. Import the updated file when you want to check again. A sender list represents incoming activity. It cannot establish which messages you answered or distinguish group chats. Keep only the one-to-one contacts you want to review.

Keep files under 512 KB. A file in iCloud Drive can sync to other devices. **Clear preview** leaves the file in Files. Remove any personal automation in Shortcuts when you want it to stop.

## Additional Mac options

- **Check sent mail** with Apple Mail open. Approve Automation if you want this check. Sakina reads up to 40 items in Mail’s Sent mailbox order across accounts. It keeps only recent dates and direct recipients from messages with up to five To recipients. Your sending address helps exclude you. Mailbox order can vary.
- **Messages on this Mac → Choose how to share** opens a choice of a folder or a database copy. For the local folder press **⌘⇧G** in the picker and enter `~/Library/Messages`. macOS may deny access. A standalone, complete `chat.db` snapshot or a sender list is another option. A database copy can contain your entire conversations. Keep it private and outside the graph folder. A lone file copied while Messages is writing may be incomplete.
- Sakina reads direct chat dates, participants and direction from a supported database. It skips groups and reactions where the database identifies them. A day with messages both ways can be interesting, but it does not prove that a person replied to a particular message. Checks stop on incomplete database state, unsupported formats or more than 20,000 candidate exchanges.

[How the graph counts days](personal-knowledge-graph/README.md#people-you-see-often) · [Permissions and data](privacy.md#people-in-your-last-30-days) · [Build the iPhone preview](../platforms/ios/README.md)
