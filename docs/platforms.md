# Where Sakina works

Use the [Rust app](build.md) for the five Notes experiences. Each device starts with its own workspace. A shared Markdown folder can carry files between devices through its provider. Pairing lets a phone use a running computer with specific permissions. Neither arrangement synchronizes the whole workspace.

| Surface | Capture and storage | Other capabilities and limits |
| --- | --- | --- |
| Mac | Write in Notes or press **⌘'** while Sakina is running. Choose a writable Markdown folder. | Native graph, Apple integration including Notes, optional Google connection, desktop models and hosting for paired phones. |
| iPhone and iPad | Write in Notes, use the configured widget or set up **Save quick note** in Shortcuts. Use Files for a notebook. | Native graph, Calendar, Contacts, Reminders and paired access. Apple Notes integration requires the Mac app. Widgets need the right signing and app group. |
| Android | Use Notes or the quick note widget. The local notebook is writable. A picked **Phone notes folder** gives read access for search. | Phone calendar for the session, Daybook widgets, optional Drive backup and paired access. No native graph page. Build the [Sakina APK](../platforms/android/README.md) for these features. |
| Linux | Write in Notes or use a local Markdown folder. | Native graph, optional Google connection and hosting for paired phones. |
| Windows | Desktop Notes and local files. | Shared Rust screens with platform limits. No native graph page. |
| Web and CLI | Work with the host’s enabled features through the [local service](application-services.md). | A smaller set of operations. The separate paired browser has its own grants. Neither reproduces the five native home screens. |

## Keeping your work

- [File quick notes](notes.md#quick-notes) on the capturing device. Until filed, they stay outside the searchable notebook. Device dictation may use a network service.
- [Encrypted file backups](privacy.md) cover notebook Markdown and the Daybook journal separately. Keep attachments, separate task files and connected originals with their own backups. Keep the password separately.
- To move a journal, export Daybook JSON and review it on the receiving device before saving. A journal backup holds sensitive data. A plain JSON file is readable by anyone who can open it.
- Follow the [release checks](build.md#release-checks) for local builds. Verify permissions, widgets, signing and background behavior on real devices before relying on them.
