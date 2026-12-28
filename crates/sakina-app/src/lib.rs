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
    App::new(AppSpec {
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
            if current / 60000 != s.now / 60000 {
                s.tick();
                return true;
            }
            changed
        }),
        on_key: Some(ui::notes::shortcut),
        scenes: &[
            ("example", State::example),
            ("writing", ui::notes::scene),
            ("library", ui::notes::reader::scene),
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
        if let Err(e) = ui::notes::recovery::flush(s) {
            s.notice = e;
            rune::QuitResponse::Defer
        } else {
            rune::QuitResponse::Quit
        }
    })
    .on_focus(|s, focused, _| {
        if !focused && let Err(e) = ui::notes::recovery::flush(s) {
            s.notice = e;
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if !focused {
            s.paired.dismiss_review();
        }
        if focused {
            s.tick();
            ui::moment::refocus(s);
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
    .on_open_url(|s, url, _| {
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
    })
    .run();
}

#[cfg(target_os = "android")]
rune::android_main!(start);
