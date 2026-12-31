mod study;
#[cfg(test)]
mod tests;
mod transfer;
mod ui;
mod workspace;
use rune::{App, AppSpec};
use transfer::*;
use ui::view;
use workspace::*;

pub fn start() {
    let app = App::new(AppSpec {
        poll: Some(|s: &mut State, clock, tx| {
            #[cfg(target_os = "ios")]
            {
                let locked = s.lock_if_needed();
                if s.awaiting_unlock {
                    if sakina_apple::protected_data_available() {
                        s.awaiting_unlock = false;
                        if let Err(error) = s.reload() {
                            s.notice = error;
                        }
                        return true;
                    }
                    tx.wake_after(std::time::Duration::from_millis(500));
                    return locked;
                }
            }
            let atlas = ui::notes::reader::poll(s, tx)
                | ui::notes::recovery::poll(s, tx)
                | ui::finance::poll(s, tx)
                | ui::notes::watch::poll(s, tx);
            let atlas = atlas
                | ui::notes::meaning::poll(s, tx)
                | ui::notes::attachment::poll(s, tx)
                | ui::notes::media::poll(s, tx);
            #[cfg(target_os = "macos")]
            let atlas = atlas | ui::quick::sync(s);
            if s.demo || s.blocked {
                return atlas;
            }
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
            let conversations = ui::conversations::poll(s, tx);
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
            let atlas = atlas | conversations;
            let current = chrono::Utc::now().timestamp_millis();
            tx.wake_at_unix((current / 60000 + 1) * 60000);
            let changed = atlas
                | ui::pilot::poll(s, tx)
                | ui::backup::poll(s, tx)
                | ui::sources::poll(s, tx)
                | ui::assistant::poll(s, clock, tx);
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            let changed = changed | ui::chatgpt::poll(s, tx);
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            let changed =
                changed | ui::google::poll(s, tx) | ui::phone::poll(s, tx) | ui::coach::poll(s, tx);
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            let changed = changed | ui::apple::poll(s, tx) | ui::timer::poll(s, tx);
            #[cfg(any(target_os = "ios", target_os = "android"))]
            let changed = changed | ui::paired::poll(s, tx);
            #[cfg(target_os = "android")]
            let changed = changed | ui::android::poll(s, tx) | ui::android::poll_folder(s, tx);
            if ui::notes::focus_due(s, current, tx) || current / 60000 != s.now / 60000 {
                s.tick();
                return true;
            }
            changed
        }),
        on_key: Some(ui::notes::shortcut),
        scenes: &[
            ("example", State::example),
            ("notes", |s| {
                s.example();
                s.navigate(Page::Notes);
            }),
            ("daybook", |s| {
                s.example();
                s.data.journal.settings.mood_enabled = true;
                s.navigate(Page::Daybook);
            }),
            ("chat", |s| {
                s.example();
                s.data.ai.route = sakina_assistant::Route::Paused;
                s.navigate(Page::Ask);
            }),
            ("guide", |s| {
                s.example();
                ui::guide::open(s);
            }),
            ("writing", ui::notes::scene),
            ("library", ui::notes::reader::scene),
            ("home-still", |s| {
                s.example();
                s.onboarding.show_look(ui::look::Look::Still);
                s.navigate(Page::Home);
            }),
            ("home-pace", |s| {
                s.example();
                s.data.focus = Some(sakina_modules::experience::Focus::start(s.now));
                s.data.focus_task = s.tasks.first().map(|task| task.id.clone());
                s.onboarding.show_look(ui::look::Look::Pace);
                s.navigate(Page::Home);
            }),
            ("home-folio", |s| {
                s.example();
                for (id, title) in [
                    ("lab", "Biology · Submit lab report due 2026-11-23"),
                    ("quiz", "Biology · Cell division quiz due 2026-11-26"),
                    ("essay", "History · Outline the essay due 2026-11-24"),
                    ("sources", "History · Compare two sources due 2026-11-27"),
                ] {
                    s.tasks
                        .push(sakina_planner::Task::new(id, format!("School · {title}")));
                }
                s.onboarding.show_look(ui::look::Look::Folio);
                s.navigate(Page::Home);
            }),
            ("home-rhythm", |s| {
                s.example();
                s.data.journal.settings.mood_enabled = true;
                if s.data.journal.active_fast().is_none() {
                    s.data.journal.start_fast(s.now - 9 * 3_600_000).unwrap();
                }
                s.onboarding.show_look(ui::look::Look::Rhythm);
                s.navigate(Page::Home);
            }),
            ("home-compass", |s| {
                s.example();
                s.data.finance.set_budget("3200").unwrap();
                s.onboarding.show_look(ui::look::Look::Compass);
                s.navigate(Page::Home);
            }),
            ("welcome", ui::onboarding::scene),
            ("pace", ui::onboarding::pace),
            ("folio", ui::onboarding::folio),
            ("launch-day", ui::onboarding::launch_day),
            ("campus", ui::onboarding::campus),
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
            ("knowledge", ui::knowledge::scene),
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
            ("people", ui::familiar::scene),
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
            ("tour-day", ui::knowledge::tour_day),
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
            ("tour-person", ui::knowledge::tour_person),
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
            ("tour-graph", ui::sample::tour_graph),
            ("tour-sources", ui::sample::tour_sources),
        ],
        ..AppSpec::new("Sakina", (1120., 780.), State::launch, view)
    })
    .on_quit_request(|s, _| {
        if s.event_draft.is_some() {
            s.notice = "Save or cancel your event before quitting.".into();
            return rune::QuitResponse::Defer;
        }
        if s.notebook.new_target.is_some() && !ui::notes::blank(s) {
            s.notice = "Save or discard the note before quitting.".into();
            return rune::QuitResponse::Defer;
        }
        #[cfg(target_os = "macos")]
        if s.notebook.apple_original.is_some() || ui::apple::mac::editing(s) {
            s.notice = "Save or discard the Apple edit before quitting.".into();
            return rune::QuitResponse::Defer;
        }
        // The recovery copy below keeps an open note. Nothing keeps these.
        let unsaved = s.moment.has_draft();
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
        let unsaved = unsaved || s.knowledge.writing_note();
        if unsaved {
            s.notice = "Save or discard your draft before quitting.".into();
            return rune::QuitResponse::Defer;
        }
        if let Err(e) = ui::notes::recovery::flush(s) {
            s.notice = e;
            rune::QuitResponse::Defer
        } else {
            rune::QuitResponse::Quit
        }
    })
    .on_focus(|s, focused, _| {
        #[cfg(target_os = "macos")]
        if !focused {
            s.quick_recording = false;
            ui::quick::sync(s);
        }
        if !focused && let Err(e) = ui::notes::recovery::flush(s) {
            s.notice = e;
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if !focused {
            s.paired.dismiss_review();
        }
        if focused {
            s.tick();
            #[cfg(any(target_os = "ios", target_os = "android", target_os = "macos"))]
            ui::notes::inbox::refresh(s);
            ui::notes::watch::refocus(s);
            #[cfg(target_os = "macos")]
            ui::conversations::refocus(s);
            #[cfg(target_os = "macos")]
            ui::apple::mac::refocus(s);
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "linux"))]
            if s.page == Page::Knowledge {
                ui::knowledge::refresh(s);
            }
        }
    })
    .on_open_url(|s, url, tx| {
        // External shortcuts can only open a blank editor, never write supplied text.
        if matches!(url, "sakina-rune://new-note" | "sakina-rune://today-note") && !s.demo {
            if s.page == Page::Welcome {
                s.notice = "Choose Write a note to get started.".into();
            } else if !ui::notes::can_capture(s) {
                s.notice = "Finish your current edit or return to Notes first.".into();
            } else if url == "sakina-rune://today-note" {
                s.notice = ui::notes::jot(s, tx).err().unwrap_or_default();
            } else {
                ui::notes::capture(s, tx);
            }
            return;
        }
        #[cfg(target_os = "android")]
        ui::android::open(s, url);
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        if url == "sakina-rune://daybook" && !s.demo && !s.blocked {
            if ui::has_draft(s) {
                s.notice = "Save or discard your draft before opening Daybook.".into();
            } else {
                s.navigate(Page::Daybook);
            }
        }
        #[cfg(not(any(target_os = "android", target_os = "ios", target_os = "macos")))]
        let _ = (s, url);
    });
    #[cfg(target_os = "macos")]
    let app = {
        let mut app = app.keep_running();
        ui::quick::attach(&mut app);
        app
    };
    app.run();
}

#[cfg(target_os = "android")]
rune::android_main!(start);
