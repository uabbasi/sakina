# Connections across the five modes

Choose **Settings → Google** on Mac or Linux to [set up a desktop client](../onboarding.md#connect-a-calendar). Calendar starts selected. **Select six services** lets you review the full set below. Remove any service you don't need. Only **Continue with Google** starts authorization. To change permissions after connecting, open **Manage access**, disconnect and sign in again.

Select a service to see its results, the refresh arrow to check just that service, or **Refresh previews** to check the approved services together. Each row shows its latest result or error. Refreshing previews never reads workbook cells.

## What you can search

**Search everything** (⌘K on Mac, Ctrl+K on Linux) checks enabled local records and the previews available on this device. A missing result may simply be outside the preview. Refresh a service in **Google** to check for changes. The current connection is read-only.

| Service | What Sakina uses | Where to go |
|---|---|---|
| [Calendar](https://developers.google.com/workspace/calendar/api/v3/reference/events) | Today on the primary calendar | Open the original event when linked, or save a local copy of the schedule for planning. |
| Contacts | Names, organizations and email addresses in pages of 20 | **Load more contacts** extends the list up to 200. Copy an email from the row. Refresh starts again at the first page. |
| Gmail | Sender, subject and local time of up to three inbox messages | Open the message in Gmail. |
| [Tasks](https://developers.google.com/workspace/tasks/reference/rest/v1/tasks/list) | Up to 20 open tasks per list from the first 10 lists | Tasks with due dates come first, earliest first. Open the original when Google provides a link. |
| Drive | Names and metadata of the five most recently modified files | Notes and Learning highlight up to three files with readable names. Open the full preview in Google or search by name. The file contents stay in Drive. |
| [Sheets](https://developers.google.com/workspace/sheets/api/scopes) | The permission covers all spreadsheets. Money waits for you to choose a Tiller workbook. | Review the workbook in Money. Search can find recent file names via Drive. It does not search spreadsheet cells. |

Health has a separate opt-in for today's steps through [Google Health](https://developers.google.com/health). Google previews are temporary. Opening a file, message or task uses the account active in the browser. Saved calendar copies survive disconnect.

## What to offer next

Keep local records, search, export, disconnect and bring-your-own Google credentials available to everyone. Offer managed Google sign-in as a paid convenience that removes Cloud project setup. Keep the same per-service review and direct links. A subscription should never unlock additional scopes on its own.

These are proposed next steps, not current sync guarantees.

| Mode | First useful connection | What would earn a subscription |
|---|---|---|
| Notes | Obsidian vault plugin and Drive | Managed Google setup and opt-in indexing of chosen folders. A search hit should return to the exact passage. |
| Tasks | Google Tasks and [Trello](https://developer.atlassian.com/cloud/trello/rest/api-group-boards/) | Keep a selected board current. Show one task with its origin and reflect completion after confirmation. |
| Learning | Drive and [Readwise highlights](https://readwise.io/api_deets) for independent study | Turn a selected passage into a review question linked to the source. Add [Classroom](https://developers.google.com/workspace/classroom/reference/rest/v1/courses.courseWork/list) and Canvas for assignments. |
| Health | Google Health, then [Health Connect](https://developer.android.com/health-and-fitness/health-connect) on Android and Apple Health on iPhone | Reconcile duplicate workouts across services. Keep basic device access free and request health permissions separately. |
| Money | Local CSV and a Tiller workbook in Sheets | Offer an optional [bank feed](https://plaid.com/docs/transactions/) with duplicate detection and pending-to-posted reconciliation. Never infer account balances from email. |

Before expanding sync, test the same round trip in each mode. Find a record, see where it came from, open its original, return to the same results and disconnect. A failed refresh must stay distinguishable from an empty source.
