use super::*;
use sakina_assistant::Route;

fn diagnostics(s: &State) -> String {
    // Fixed fields only. Never interpolate an error, path, identifier or provider response.
    format!(
        "Sakina {} · {} {}\nNotebook available · {}\nWorkspace blocked · {}\nTasks unavailable · {}\nChat enabled · {}\nAI routing · {:?}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        s.vault_ready(),
        s.blocked,
        s.tasks_unavailable,
        s.enabled(Page::Ask),
        s.data.ai.route
    )
}

fn link(t: Theme, label: &'static str, section: Settings) -> El {
    t.action(format!("privacy-{label}"), label, move |s, tx| {
        s.settings = section;
        s.panel.detail = true;
        tx.scroll_to_instant(scroll_key(s), 0., 0.);
        Ok(())
    })
    .fill(t.card)
}

pub(super) fn view(s: &State, t: Theme) -> El {
    let location = if s.enabled(Page::Notes) && s.vault_ready() {
        destinations::hint(s, sakina_model::Kind::Note)
            .unwrap_or_else(|| "New notes save to your Markdown folder.".into())
    } else {
        "No active notebook".into()
    };
    let mut files = t
        .card()
        .child(t.card_header(&nav::FILES, "Files and backups"))
        .child(t.body(location))
.child(t.small("Open a Markdown note’s version history to review up to 10 earlier edits on this device. History isn’t a backup."))
.child(t.small("Back up each section separately in Data. These times show when you last opened a backup since launching Sakina. New edits may be missing."));
    for (label, page) in [
        ("Notes", Page::Notes),
        ("Local tasks", Page::Tasks),
        ("Practice questions", Page::Tasks),
        ("Daybook", Page::Daybook),
        ("Movement", Page::Daybook),
        ("Local finances", Page::Finance),
    ] {
        if s.enabled(page) {
            let status = s
                .backup
                .opened
                .get(label)
                .map(|&at| s.display(at, "%b %-d, %H:%M"))
                .unwrap_or_else(|| "Not checked".into());
            files = files.child(t.small(format!("{label} · {status}")));
        }
    }
    files=files.child(t.small("Automatic Daybook copies cover journal history only. Keep separate copies of attachments, drafts and connected originals."));
    if s.enabled(Page::Notes) && s.vault_ready() {
        files=files.child(t.small(s.vault().display().to_string()).wrap_anywhere().selectable(true))
          .child(t.small("Markdown is readable by apps with folder access. A synced folder may copy files to other devices."));
    }
    files = files
        .child(t.small(if s.backup.automatic_active() {
            "Automatic Daybook backup is running."
        } else {
            "No automatic Daybook folder or receiver backup is running."
        }))
        .child(
            t.card_footer()
                .child(link(t, "Notes settings", Settings::Notebook))
                .child(link(t, "Backups", Settings::Data)),
        );
    let mode = match s.data.ai.route {
        Route::Paused => "Search only. AI is paused.",
        Route::Local => "On this device. Chat won’t send requests to a cloud model.",
        Route::LocalFirst | Route::Subscription => "Cloud requests need your review.",
        Route::Smart => {
            "Smart routing. Approved providers can receive general questions automatically."
        }
    };
    let mut processing = t
        .card()
        .child(t.card_header(&nav::CHAT, "Chat and dictation"));
    if s.enabled(Page::Ask) {
        processing=processing.child(t.body(mode))
          .child(t.small("AI activity keeps requests and replies locally. Use #noai to exclude a note from assistant context."))
          .child(t.card_footer().child(assistant::activity_button(t)));
        if s.data.ai.route.allows_cloud() {
            processing =
                processing.child(t.button("privacy-local", "Keep Chat on this device", |s| {
                    assistant::route(s, Route::Local)
                }));
        }
        if s.data.ai.route != Route::Paused {
            processing = processing.child(t.button("privacy-pause", "Pause AI", |s| {
                assistant::route(s, Route::Paused)
            }));
        }
    } else {
        processing = processing.child(t.body("Chat is off."))
    }
    processing = processing.child(t.small(
        "Your keyboard or speech service handles dictation and may send audio to its provider.",
    ));
    let actions = t
        .card_footer()
        .child(link(t, "Connections", Settings::Connections))
        .child(link(t, "Plugins", Settings::Pages));
    #[cfg(target_os = "macos")]
    let actions = actions.child(link(t, "Apple", Settings::Apple));
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    let status = if s.phone.sharing() {
        "Phone sharing is on. Review permissions or stop sharing in Connections."
    } else {
        "Phone sharing is off."
    };
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let status = "Review connected devices and their access in Connections.";
    let report = diagnostics(s);
    col()
        .w_full()
        .gap(14.)
        .child(files)
        .child(processing)
        .child(
            t.card()
                .child(t.card_header(&nav::PLUG, "Sharing and access"))
                .child(t.body(status))
                .child(actions),
        )
        .child(
            t.card()
                .child(t.heading("Support details"))
                .child(t.small("Only the details below are copied. Nothing is sent."))
                .child(t.small(&report))
                .child(
                    row().child(t.action("copy-diagnostics", "Copy details", move |s, tx| {
                        tx.copy(report.clone());
                        s.notice = "Support details copied.".into();
                        Ok(())
                    })),
                ),
        )
}

#[test]
fn support_details_exclude_user_content() {
    let d = tempfile::tempdir().unwrap();
    let mut s = State::open(d.path()).unwrap();
    let before = diagnostics(&s);
    s.notice = "Sensitive error".into();
    s.input = TextEdit::new("Sensitive query");
    s.write_markdown("Private", "sensitive body").unwrap();
    assert_eq!(before, diagnostics(&s));
    assert!(!before.contains(d.path().to_str().unwrap()));
}
