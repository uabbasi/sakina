# Sakina plugins

A plugin is one JSON file. You can distribute it on your own site, share it offline or propose it for the [community catalog](catalog.json). A catalog listing is optional.

This is a draft format for Sakina builds with **Settings → Plugins → Community plugins**. Earlier builds may only accept API 1 cards. The app must support the capabilities you request.

## Try a plugin

Open **Settings → Plugins**. Use **From link…** with a direct HTTPS link to a package or catalog, or download the JSON and use **Choose plugin file**. Review the publisher ID, destination and counts before choosing **Install plugin**. You can decline without giving access.

| Package | What you get | Availability |
| --- | --- | --- |
| [Obsidian](packages/obsidian.json) | Choose your vault root to search, link and edit the original Markdown files. Each quick note becomes a separate file in `Inbox/`. | Desktop and iOS |
| [Study overview](packages/study.json) | Today cards for assignments and notebook tasks, including completed tasks. | Native app |
| [Field notes](packages/field_notes.json) | Example for publishers. Save captures in `Field Notes/` instead of `Inbox/`. | Desktop and iOS |

To remove a Markdown plugin, switch to the app folder or another Markdown folder under Notes, disable the plugin, then select **Remove plugin**. Your files stay in place.

Google is built in on macOS and Linux. Manage sign-in and service permissions under **Settings → Connections**. No plugin is required.

## Publish your own

1. Copy a package above. Give it a reverse-domain ID you control, a clear title and version 1. Explain the data each card counts and what happens after setup.
2. Check the file against [plugin.schema.json](plugin.schema.json). Use the Sakina validator for byte limits, reserved folders and unsafe labels. Run this from a checkout of Sakina that supports API 2.

   ```sh
   cargo run --locked -p sakina-modules --example validate -- path/to/plugin.json
   ```

3. Install the file in an empty workspace. Test setup, restart, disable, enable and removal. Use synthetic data.
4. Host the UTF-8 JSON at a public HTTPS URL that serves the file directly, without credentials, redirects or query parameters. Share the link. For an update, keep the ID and increase the version. The user must review the new package. Changing an integration or capture directory requires removal and a new setup.
5. To propose a listing, submit the package under `packages/` and include the same JSON object in `catalog.json`. Describe your tests and include a changelog. Keep personal data, credentials and local paths out of packages.

## Format

- Limit each package to 16 KiB. A catalog is a JSON array of up to 64 packages with distinct IDs, up to 256 KiB in total. Use the exact fields in the schema. Duplicate keys and unknown fields are rejected.
- IDs have at least two lowercase segments starting with letters and using letters, digits or underscores. The `org.sakina` namespace is reserved. IDs and labels are at most 96 UTF-8 bytes. Use plain text without control or directional override characters.
- API 1 declares one to eight Today cards. API 2 declares zero to eight cards and one integration. Card counts cover available workspace records and follow folder changes. Incomplete coverage can give an unknown count. Each card names one record kind from the schema.
- The `markdown` integration requires Notes. Its `inbox` is a single visible folder directly inside a folder chosen by the user. Use 1–48 ASCII letters, digits, spaces, underscores or hyphens, beginning with a letter and with no trailing space. Reserved and excluded directories are rejected. Capture files inherit folder sharing.
- Plugins cannot request account sign-in or access credentials. A calendar card counts saved events across available sources.
- Each workspace supports one installed plugin per integration kind. The host renders settings and cards and performs all file and account operations. Packages cannot run scripts, fetch resources or read note contents. New kinds of operations require host support.

## Trust

Publishers supply their own names and IDs. Packages are unsigned. Confirm the origin before installing an update. Downloading contacts the chosen server and reveals normal request metadata. The app stores approved packages locally. No plugin account is needed.
