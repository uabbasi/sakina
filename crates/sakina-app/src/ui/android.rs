//! Rust owns journal writes. Android receives just the current timer,
//! reminder policy and today's check-in status, never the journal.
use super::*;
use chrono::Timelike;
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

mod calendar;
#[cfg(target_os = "android")]
pub(super) fn calendar_settings(s: &State, t: Theme) -> El {
    calendar::settings(s, t)
}
#[cfg(target_os = "android")]
mod folder;
#[cfg(target_os = "android")]
pub(super) use folder::folder_settings;
#[cfg(target_os = "android")]
pub(crate) use folder::{PhoneFolder, poll_folder};
mod nano;
pub(crate) use calendar::Calendar;
#[cfg(target_os = "android")]
pub(crate) use calendar::poll;
#[cfg(target_os = "android")]
pub(crate) use nano::nano;

static STARTED: AtomicBool = AtomicBool::new(false);

fn snapshot(root: &Path, start: bool, today: &str, now: i64) -> Outcome<String> {
    let data = if start {
        let mut s = State::open(root)?;
        if s.data.journal.active_fast().is_none() {
            s.update(|d, at| d.journal.start_fast(at))?;
            STARTED.store(true, Ordering::Release);
        }
        s.data
    } else {
        let folder = sakina_storage::Folder::open(root).map_err(message)?;
        match folder.read("workspace.json").map_err(message)? {
            None => Data::default(),
            Some(bytes) => serde_json::from_slice::<Data>(&bytes).map_err(message)?,
        }
    };
    if data.version != 1 {
        return Err("Unknown workspace version".into());
    }
    let j = &data.journal;
    let settings = &j.settings;
    let active = j.active_fast().map(|f| {
        serde_json::json!({
            "start":f.start_epoch_millis, "seconds":f.target_seconds, "phase":f.phase(now)
        })
    });
    let mood = if settings.mood_enabled {
        j.mood
            .entries
            .iter()
            .filter(|e| e.date == today)
            .max_by_key(|e| (e.minute_of_day, e.created_epoch_millis))
            .and_then(|e| {
                j.mood
                    .moods
                    .iter()
                    .find(|m| m.uid == e.mood_uid)
                    .map(|m| serde_json::json!({"level":m.level,"minute":e.minute_of_day}))
            })
    } else {
        None
    };
    Ok(serde_json::json!({
        "active":active,"plan":settings.plan().1,"minute":settings.fast_start_minute,
        "days":settings.fast_days, "scheduled":settings.schedule_set,
        "lastMeal":settings.nudge_last_meal, "begin":settings.nudge_begin, "goal":settings.nudge_goal,
        "skip":data.android_import.as_ref().and_then(|p|p.extras.skip_start_nudges_on.as_ref()),
        "moodEnabled":settings.mood_enabled,"mood":mood
    }).to_string())
}

/// A widget start goes through the same optimistic workspace commit as the
/// app. Replace the cached bytes on focus, preserving text still being edited.
pub(crate) fn refresh(s: &mut State) {
    #[cfg(target_os = "android")]
    s.android_calendar
        .revalidate(s.data.rhythm.calendar && s.enabled(Page::Sources));
    if s.demo || s.blocked || !STARTED.swap(false, Ordering::AcqRel) {
        return;
    }
    match State::open(&s.root) {
        Ok(next) => {
            s.raw = next.raw;
            s.data = next.data;
            s.preview = None;
            s.upgrade_draft = None;
        }
        Err(_) => {
            STARTED.store(true, Ordering::Release);
            s.notice = "Reload Daybook to see the latest timer.".into();
        }
    }
}

/// Public intents may open a screen or choose a draft mood. Only the
/// private broadcast receiver can start a fast, and no intent saves a mood.
pub(crate) fn open(s: &mut State, url: &str) {
    if s.demo || s.blocked {
        return;
    }
    let level = match url {
        "sakina://daybook" => None,
        other => {
            let Some(level) = other
                .strip_prefix("sakina://daybook/mood/")
                .and_then(|v| v.parse::<i32>().ok())
                .filter(|v| (1..=5).contains(v))
            else {
                return;
            };
            if !s.data.journal.settings.mood_enabled {
                return;
            }
            Some(level)
        }
    };
    if has_draft(s) || !s.input.text.is_empty() || !s.body.text.is_empty() {
        s.notice = "Finish the current draft before opening a widget.".into();
        return;
    }
    s.tick();
    s.navigate(Page::Daybook);
    if s.page != Page::Daybook {
        return;
    }
    if let Some(level) = level
        && let Some(mood) = s
            .data
            .journal
            .mood
            .moods
            .iter()
            .find(|m| m.is_default && !m.archived && m.level == level)
    {
        s.mood = mood.uid.clone();
        s.notice = "Review your mood and save the check-in below.".into();
    }
}

fn schedule(s: &mut State) -> Outcome {
    let time = chrono::NaiveTime::parse_from_str(s.body.text.trim(), "%H:%M")
        .map_err(|_| "Enter a 24-hour time such as 20:00.")?;
    s.update(|d, _| {
        d.journal.settings.fast_start_minute = (time.hour() * 60 + time.minute()) as i32;
        d.journal.settings.schedule_set = true;
        Ok(())
    })?;
    s.body = TextEdit::default();
    Ok(())
}

pub(super) fn settings(s: &State, t: Theme) -> El {
    let cfg = &s.data.journal.settings;
    let minute = cfg.fast_start_minute;
    let mut c=t.card().child(t.heading("Fasting reminders"))
        .child(t.small("Enable Android notifications for a live timer and reminders. The home screen widgets also work with notifications off."))
        .child(t.button("android-notifications","Allow notifications",|_|{
            #[cfg(target_os="android")] bridge::request()?;
            Ok(())
        }))
        .child(t.body(if cfg.schedule_set {format!("Start time   ·   {:02}:{:02}",minute/60,minute%60)}else{"Set a start time to schedule evening reminders.".into()}))
        .child(text_input(&s.body,TextStyle::new(15.,450.)).key("fast-start-time").label("Fast start time").placeholder("20:00",t.quiet).w_full().h(44.).px(10.).radius(10.).fill(t.bg).color(t.ink).on_edit(|s:&mut State|&mut s.body))
        .child(t.button("fast-schedule","Save start time",schedule));
    for group in sakina_daybook::weekdays().chunks(4) {
        let mut days = row().w_full().gap(6.);
        for day in group {
            let enabled = cfg.fast_days.contains(day);
            let mark = if enabled { "✓ " } else { "" };
            let name = day.clone();
            let button = t.button(
                format!("day-{day}"),
                format!("{mark}{}", &day[..2]),
                move |s| {
                    s.update(|d, _| {
                        let days = &mut d.journal.settings.fast_days;
                        if days.contains(&name) {
                            if days.len() == 1 {
                                return Err("Keep at least one start day.".into());
                            }
                            days.retain(|d| d != &name);
                        } else {
                            days.push(name.clone());
                        }
                        Ok(())
                    })
                },
            );
            days = days.child(button.w(0.).grow(1.).label(format!("{mark}{day}")));
        }
        c = c.child(days);
    }
    for (key, label, on) in [
        ("meal", "Last meal soon", cfg.nudge_last_meal),
        ("begin", "Time to begin", cfg.nudge_begin),
        ("goal", "Goal reached", cfg.nudge_goal),
    ] {
        c = c.child(t.button(
            format!("nudge-{key}"),
            format!("{label} · {}", if on { "On" } else { "Off" }),
            move |s| {
                s.update(|d, _| {
                    let cfg = &mut d.journal.settings;
                    let value = match key {
                        "meal" => &mut cfg.nudge_last_meal,
                        "begin" => &mut cfg.nudge_begin,
                        _ => &mut cfg.nudge_goal,
                    };
                    *value = !*value;
                    Ok(())
                })
            },
        ));
    }
    col()
        .gap(14.)
        .w_full()
        .child(calendar::settings(s, t))
        .child(c)
}

#[cfg(target_os = "android")]
pub(super) mod bridge {
    use super::*;
    use jni::{
        JNIEnv, JavaVM,
        objects::{GlobalRef, JClass, JString},
        sys::{JNI_TRUE, jboolean, jstring},
    };
    use std::sync::OnceLock;

    pub(in crate::ui) static HOST: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_io_abbasi_sakina_rune_DaybookBridge_bind(
        env: JNIEnv,
        class: JClass,
    ) {
        if let (Ok(vm), Ok(host)) = (env.get_java_vm(), env.new_global_ref(class)) {
            let _ = HOST.set((vm, host));
        }
    }

    pub(super) fn calendar_request() -> Outcome {
        let (vm, class) = HOST.get().ok_or("Android activity unavailable.")?;
        let mut env = vm.attach_current_thread().map_err(message)?;
        let class: &JClass = class.as_obj().into();
        if env
            .call_static_method(class, "requestCalendar", "()V", &[])
            .is_err()
        {
            let _ = env.exception_clear();
            return Err("Could not request calendar access.".into());
        }
        Ok(())
    }

    pub(super) fn calendar_status() -> i32 {
        let Some((vm, class)) = HOST.get() else {
            return -1;
        };
        let Ok(mut env) = vm.attach_current_thread() else {
            return -1;
        };
        let class: &JClass = class.as_obj().into();
        env.call_static_method(class, "calendarStatus", "()I", &[])
            .and_then(|v| v.i())
            .unwrap_or_else(|_| {
                let _ = env.exception_clear();
                -1
            })
    }

    pub(super) fn calendar_read() -> Outcome<String> {
        let (vm, class) = HOST.get().ok_or("Android activity unavailable.")?;
        let mut env = vm.attach_current_thread().map_err(message)?;
        let class: &JClass = class.as_obj().into();
        let result = env
            .call_static_method(class, "readCalendar", "()Ljava/lang/String;", &[])
            .and_then(|v| v.l());
        let Ok(value) = result else {
            let _ = env.exception_clear();
            return Err("Android calendar unavailable.".into());
        };
        if value.is_null() {
            return Err("Android calendar unavailable.".into());
        }
        let text = JString::from(value);
        let output: String = env.get_string(&text).map_err(message)?.into();
        Ok(output)
    }

    pub(super) fn request() -> Outcome {
        let (vm, class) = HOST.get().ok_or("Android activity unavailable.")?;
        let mut env = vm.attach_current_thread().map_err(message)?;
        let class: &JClass = class.as_obj().into();
        let result = env.call_static_method(class, "requestNotifications", "()V", &[]);
        if result.is_err() {
            let _ = env.exception_clear();
            return Err("Open Android notification settings for Sakina.".into());
        }
        Ok(())
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_io_abbasi_sakina_rune_DaybookBridge_snapshot(
        mut env: JNIEnv,
        _class: JClass,
        root: JString,
        start: jboolean,
        today: JString,
        now: i64,
    ) -> jstring {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let root: String = env.get_string(&root).ok()?.into();
            let day: String = env.get_string(&today).ok()?.into();
            let json = super::snapshot(Path::new(&root), start == JNI_TRUE, &day, now).ok()?;
            Some(env.new_string(json).ok()?.into_raw())
        }))
        .ok()
        .flatten()
        .unwrap_or(std::ptr::null_mut())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    #[test]
    fn widgets_start_once_refresh_without_losing_drafts_and_hide_private_text() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.update(|d, _| {
            d.journal.settings.mood_enabled = true;
            d.journal.device = Some("private phone".into());
            Ok(())
        })
        .unwrap();
        s.input = TextEdit::new("unsaved");
        let raw = snapshot(root.path(), true, &s.day(), s.now).unwrap();
        assert!(!raw.contains("private phone"));
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value["active"]["seconds"], 57600);
        snapshot(root.path(), true, &s.day(), s.now).unwrap();
        refresh(&mut s);
        assert_eq!(s.data.journal.sessions.len(), 1);
        assert_eq!(s.input.text, "unsaved");
        s.update(|d, _| {
            d.light = true;
            Ok(())
        })
        .unwrap();
        assert_eq!(
            State::open(root.path())
                .unwrap()
                .data
                .journal
                .sessions
                .len(),
            1
        );
    }
    #[test]
    fn a_widget_cannot_prepare_a_mood_on_a_disabled_page() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.data.journal.settings.mood_enabled = true;
        s.set_plugin("daybook", false).unwrap();
        open(&mut s, "sakina://daybook/mood/5");
        assert_eq!(s.page, Page::Settings);
        assert_ne!(s.mood, "mood-5");
        assert!(s.notice.contains("unavailable"));
    }
    #[test]
    fn links_only_choose_drafts_and_schedule_requires_a_valid_clock_time() {
        let root = tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        open(&mut s, "sakina://daybook/start");
        assert_eq!(s.page, Page::Today);
        s.data.journal.settings.mood_enabled = true;
        s.body = TextEdit::new("in progress");
        open(&mut s, "sakina://daybook/mood/5");
        assert_eq!(s.body.text, "in progress");
        assert_eq!(s.page, Page::Today);
        s.body = TextEdit::default();
        open(&mut s, "sakina://daybook/mood/5");
        assert_eq!(s.page, Page::Daybook);
        assert_eq!(s.mood, "mood-5");
        assert!(s.data.journal.mood.entries.is_empty());
        assert!(s.data.journal.active_fast().is_none());
        s.body = TextEdit::new("24:00");
        assert!(schedule(&mut s).is_err());
        s.body = TextEdit::new("00:15");
        schedule(&mut s).unwrap();
        assert_eq!(s.data.journal.settings.fast_start_minute, 15);
        assert!(s.data.journal.settings.schedule_set);
        let _ = settings(&s, Theme::new(false));
    }
}
