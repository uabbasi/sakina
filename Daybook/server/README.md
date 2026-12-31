# Optional private backup receiver

The Android app and Apple apps can exchange compatible Daybook backups through this receiver. It uses the identity supplied by Tailscale Serve and keeps backup copies per account and per installation. Backup files on the server are readable JSON. Use an account and machine you trust with the selected journal.

Run `cargo run --locked -p sakina-receivers --bin daybook-backup --` on your own backup host. It listens on loopback port 8787. Set `DAYBOOK_DATA` to a private directory, create one subdirectory for each enrolled Tailscale login, and expose the listener through owner-controlled Tailscale Serve. Give the apps that private HTTPS address. Keep the development-only login flag off on a real server.

Apple uploads require a receiver that advertises `accountBoundUploads` in `GET /v1/backups`. The app sends the reviewed login in `X-Daybook-Expected-Login` to `PUT /v1/account-backup`. The receiver checks it against the identity on that request before accepting the journal, including the first backup from a new installation. Existing Android clients use `PUT /v1/backup`. Earlier receivers remain usable for browsing and restoring existing copies.

Run `cargo test --locked -p sakina-receivers -p sakina-backup` from the repository root to exercise the receiver with temporary storage and synthetic backup files.
