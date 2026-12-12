# Optional private backup receiver

The Android app and Apple apps can exchange compatible Daybook backups through this receiver. It uses the identity supplied by Tailscale Serve and keeps backup copies per account and per installation. Backup files on the server are readable JSON. Use an account and machine you trust with the selected journal.

Run `python3 daybook_backup.py` on your own backup host. It listens on loopback port 8787. Set `DAYBOOK_DATA` to a private directory, create one subdirectory for each enrolled Tailscale login, and expose the listener through owner-controlled Tailscale Serve. Give the apps that private HTTPS address. Keep the development-only login flag off on a real server.

Run `python3 -m unittest test_daybook_backup` from this directory to exercise the receiver with temporary storage and synthetic backup files.
