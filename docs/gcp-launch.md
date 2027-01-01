# Sakina on GCP · private beta proposal

**Decision** — Invite only. One person owns one private workspace. No sharing, public signup, organization switcher or automatic upload from a device. Start with Google sign-in and a new, empty Sakina workspace. Google login grants no access to Google data. The beta needs to work on a second device without a running Mac.

## Future hosting options

The current browser build runs locally. No cloud project or billing account is required.

For a future dedicated option, the customer would own the Google Cloud project, permissions, data and cloud bill. Sakina would supply an installer, updates and removal instructions. The installer would show costs and resources before deployment and leave existing local data alone until the owner chooses to transfer it. No installer or cloud service ships in this preview.

## Client and hosting direction

Keep desktop and mobile clients native. Run Rune WebAssembly in browsers. Each client owns its navigation, editor selection and drafts. Share workspace operations, content, settings, source identity and conflict rules through Rust. The [first browser trial](application-services.md#rune-in-the-browser) uses the local service. Native code still has direct storage paths. Before adding hosted writes, extract the common note operations and run the same permission, revision, conflict, retry and deletion tests against each storage implementation.

For the managed beta, start with shared stateless compute and a private workspace per user. Offer managed integration setup separately from the choice of infrastructure. Keep app credentials on the server and scope each user’s grants and refresh tokens to that workspace. A user must be able to see, disconnect and revoke each grant. Keep device-only sources on the device unless the owner explicitly chooses to sync. Define offline behavior before making hosted data authoritative.

A dedicated deployment can reduce the impact of a tenant isolation bug if it also has its own [service identity](https://cloud.google.com/run/docs/securing/service-identity), restricted storage and scoped secrets. It increases provisioning, upgrades, monitoring and recovery work. A managed server that can decrypt the data still has access. Protecting content from the operator would require a separate client-side encryption design and limits on server search and integrations.

Avoid an always-on VM per user for the first release. A dedicated [Cloud Run service can scale to zero](https://cloud.google.com/run/docs/about-instance-autoscaling), but instances are replaceable. State must survive replacement. Check [regional service quotas](https://cloud.google.com/run/quotas) and measure cold start, idle storage, background sync and the cost of restoring one workspace before offering dedicated hosting.

## What works now

Tested the compiled CLI with disposable example data in headless Chrome. No personal workspace or cloud resources used.

| Journey | Result |
|---|---|
| Open two independent servers | A bare URL prompted for the private link. The second example had neither the task nor note created in the first. This proves process separation only. |
| Today → Tasks | Added and removed a plan block. Created a task, completed it and saw Reopen after reload. |
| Notes → Ask | Saved Markdown, filtered by body and found the passage in Ask. Fixed Back skipping results. Verified Back, Forward and Back to notes with a filter. History holds an opaque identifier. Selection lasts within the loaded page. |
| Phone width | All nine pages opened at 375×812 without document overflow or console errors. Desktop flows ran at 1280×720. Touch, keyboard occlusion and Safari still need device tests. |

**Do not expose the local server.** [The loopback adapter](../crates/sakina-web/src/lib.rs) issues one bearer link to a single service. Tabs with that link share its permissions and workspace. [The service](../crates/sakina-service/src/lib.rs) uses local files, a process lock, snapshot revisions and polling. A login proxy in front would still share the data. [Cloud Run's writable filesystem](https://docs.cloud.google.com/run/docs/container-contract) is ephemeral. Keep local mode intact.

## First release

1. **Join.** An operator creates an expiring, single-use random invitation bound to one email. Store only a digest of the secret. Hand out the link privately. The page consumes the fragment into memory, removes it immediately and excludes third-party analytics. Show the invited account requirement, account switch and expired-link recovery. No workspace preview before authorization.
2. **Sign in.** Use [Identity Platform on Cloud Run](https://docs.cloud.google.com/run/docs/authenticating/end-users) with Google and one identity directory. [Identity tenants](https://docs.cloud.google.com/identity-platform/docs/multi-tenancy) separate user directories and providers. Our boundary is the workspace. Use a same-origin Cloud Run web service with Firebase Admin as the session boundary and a private Rust API callable only by its service account. Serve static assets separately from private responses within that web service. Keep the sign-in SDK and its allowed origins off the workspace page.
3. **Claim.** Verify a fresh ID token for this project with the Admin SDK, including provider and verified email. Within one database transaction lock the invite, verify its digest, expiry, unused state and exact intended address, create the unique owner mapping (issuer, UID) and workspace, and mark the invite used. Never match later logins by email. No invite and no active mapping means no data access, even with a valid Google account. Replaying the invite or racing two claims cannot create another workspace.
4. **Return.** Use a short-lived [server session cookie](https://firebase.google.com/docs/auth/admin/manage-cookies) with Secure, HttpOnly, SameSite=Lax, Path=/ and a __Host- name. Verify revocation, require same-origin POST and CSRF protection including login/logout. Avoid persistent browser auth state. Strip client identity headers, forward only verified identity through the authenticated internal call. Check active ownership on every operation. Sign-out clears the cookie, page content, drafts, caches and listeners across tabs. Support operator suspension and session revocation. Never log tokens, invite URLs, note text, search terms or request bodies.
5. **Use.** Land on Today with a clear first task or note action. Show only hosted features. Display the signed-in account and sign-out. Confirm saves only after durable commit. Offer retry and preserve the user's draft on conflict. Reopen on another device and continue.

## Isolation and consistency

- One [Cloud SQL PostgreSQL](https://docs.cloud.google.com/sql/docs/postgres/connect-run) database per environment. Separate migration owner and restricted runtime roles. Keep invite and owner lookup behind narrowly granted operations. Resolve workspace from the authenticated subject, never a body, path, header supplied by the browser or filename.
- Every content table has a non-null workspace ID and composite keys and foreign keys including it. In one transaction on a checked-out connection set the resolved workspace using parameterized transaction-local set_config. Enable and FORCE [row-level security](https://www.postgresql.org/docs/current/ddl-rowsecurity.html) with both USING and WITH CHECK, denying absent scope. No superuser, table ownership or BYPASSRLS for the application. Apply this to search, graph edges, imports, exports and job workers too. Return the same missing result for foreign and absent IDs.
- Reuse Rust validation and domain rules. Start with task and note rows, version checks on edits and unique per-workspace operation IDs for retries. Increment a workspace revision in the write transaction. Poll that cheap value on focus and while visible instead of scanning files per client. On conflict show both versions and allow copy or retry. Never silently overwrite. Private responses use Cache-Control no-store. No shared content caches.
- Keep attachments disabled until scoped object authorization, size limits and deletion work. Use [private Cloud Storage](https://docs.cloud.google.com/storage/docs/public-access-prevention) with server-generated workspace keys. Keep Apple, Obsidian and local model connections on the device. Future sync needs separate consent, stable source identifiers, deletion tracking and a conflict flow. Existing items keep their original provider. The primary source applies only to new items.
- Bound request sizes, per-account usage, connection pools and Cloud Run instance count against the database connection budget. Use separate least-privilege service identities, Secret Manager and redacted error counts. Budget for the database even when Cloud Run is idle. Enable backups and [point-in-time recovery](https://docs.cloud.google.com/sql/docs/postgres/backup-recovery/pitr), test restore into an isolated environment and document retention and export/deletion before real data.

## Missing features in priority order

| Priority | Gap | Acceptance test |
|---|---|---|
| Before any invites | Identity, durable storage and authorization | Two accounts on one deployment with the same item IDs. Prove isolation for list, detail, mutation, search and revision checks, pooled connection reuse, invite replay, expired sessions, account switch and suspension. |
| Before personal notes | Browser Notes creates and reads plain text. It lacks existing-note editing, safe rendered Markdown and draft recovery across navigation. | Edit on two devices, retry an interrupted save, leave with unsaved changes and recover without losing either version. Render untrusted Markdown without executing HTML or fetching remote images automatically. |
| Before pilot | Operations and recovery | Restore a backup, export and delete one account without affecting the other. Test narrow screens with the keyboard open and desktop keyboard navigation. |
| After pilot | Sources are saved snapshots, Ask is local passage search, the web graph has a separate folder and Finance is a viewer. | Add one explicit source at a time. Show freshness, disconnect, indexing status and which app owns edits. Rebuild only that owner's search and graph. |

Start with staging and two synthetic invitees. Ship login → Today → Tasks across two instances first, then Notes and search. Require the isolation suite on every storage change. Stop issuing invites and disable writes if isolation or durability fails. Revoke affected sessions, preserve redacted audit evidence and roll back the Cloud Run revision against a backward-compatible schema. Never redirect hosted users to a shared local server.
