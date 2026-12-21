//! Timer projection for Apple's local notification center and menu bar.
//! Only start, target and the selected schedule leave the journal.
#[cfg(any(target_os = "macos", target_os = "ios"))]
use super::*;
use sakina_daybook::{Journal, WEEKDAYS};
use serde_json::{Value, json};

fn projection(j: &Journal, enabled: bool, menu: bool) -> Value {
    let settings = &j.settings;
    let active = j.active_fast();
    let start = active.map(|f| f.start_epoch_millis);
    let target = active.and_then(|f| {
        f.start_epoch_millis
            .checked_add(f.target_seconds.checked_mul(1000)?)
    });
    let mut alerts = vec![];
    if let Some(due) = target {
        if settings.nudge_goal {
            alerts.push(json!({"id":"goal","title":"Fasting goal reached","due":due}));
        }
    } else if active.is_none()
        && settings.schedule_set
        && (0..1440).contains(&settings.fast_start_minute)
    {
        for (i, day) in WEEKDAYS.iter().enumerate() {
            if !settings.fast_days.iter().any(|d| d == day) {
                continue;
            }
            for (include, id, title, offset) in [
                (settings.nudge_last_meal, "meal", "Last meal soon", -30),
                (settings.nudge_begin, "begin", "Time to begin your fast", 0),
            ] {
                if !include {
                    continue;
                }
                let minute = settings.fast_start_minute + offset;
                let weekday = ((i + 1 - usize::from(minute < 0)) % 7) + 1;
                alerts.push(json!({"id":format!("{id}-{day}"),"title":title,"weekday":weekday,"minute":minute.rem_euclid(1440)}));
            }
        }
    }
    json!({"started":start,"target":target,"alerts":alerts,"enabled":enabled,"menu":menu,"prompt":false})
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
#[derive(Default)]
pub(crate) struct Session {
    job: Option<sakina_apple::TimerJob>,
    last: Option<Value>,
    prompt: bool,
}
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    use std::time::Duration;
    let mut changed = false;
    #[cfg(target_os = "macos")]
    if s.data.timer_menu && sakina_apple::menu_requested() {
        s.navigate(Page::Daybook);
        changed = true;
    }
    if let Some(job) = &s.timer.job {
        if let Some(done) = job.poll() {
            s.timer.job = None;
            if let Err(reason) = done {
                s.notice = reason.into();
            }
            changed = true;
        } else {
            tx.wake_after(Duration::from_millis(150));
            return changed;
        }
    }
    let mut value = projection(
        &s.data.journal,
        s.data.timer_notifications,
        s.data.timer_menu,
    );
    value["widget"] = Value::Bool(s.data.timer_widget);
    if s.timer.last.as_ref() != Some(&value) || s.timer.prompt {
        let previously_active = s.timer.last.as_ref().is_some_and(|prev| {
            ["enabled", "widget", "menu"]
                .iter()
                .any(|k| prev[*k] == true)
        });
        s.timer.last = Some(value.clone());
        if !previously_active
            && !s.data.timer_widget
            && !s.data.timer_notifications
            && !s.data.timer_menu
        {
            return changed;
        }
        value["prompt"] = Value::Bool(std::mem::take(&mut s.timer.prompt));
        match sakina_apple::TimerJob::start(value) {
            Ok(job) => {
                s.timer.job = Some(job);
                tx.wake_after(Duration::from_millis(150));
            }
            Err(e) => {
                s.notice = e.into();
                changed = true;
            }
        }
    }
    changed
}
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(super) fn settings(s: &State, t: Theme) -> El {
    let alerts = s.data.timer_notifications;
    let c=t.card().child(t.heading("Daybook timer"))
        .child(t.small("The timer can notify you at your fasting goal and on your scheduled days. Notifications can appear on a locked screen."))
        .child(t.button("timer-alerts",if alerts {"Disable reminders"}else{"Allow timer reminders"},move|s|{
            s.update(|d,_|{d.timer_notifications = !alerts;Ok(())})?;
            s.timer.prompt = !alerts;
            Ok(())
        }));
    #[cfg(target_os = "macos")]
    let c = c.child(t.button(
        "timer-menu",
        if s.data.timer_menu {
            "Hide menu bar timer"
        } else {
            "Show menu bar timer"
        },
        |s| {
            s.update(|d, _| {
                d.timer_menu = !d.timer_menu;
                Ok(())
            })
        },
    ));
    #[cfg(all(target_os = "ios", target_abi = "sim"))]
    let c = c.child(t.button(
        "timer-widget",
        if s.data.timer_widget {
            "Stop sharing timer with widget"
        } else {
            "Show timer in widget"
        },
        |s| {
            s.update(|d, _| {
                d.timer_widget = !d.timer_widget;
                Ok(())
            })
        },
    ));
    c
}

#[test]
fn monday_after_midnight_places_meal_on_sunday_and_active_fast_replaces_schedule() {
    let mut j = Journal::fresh();
    j.settings.schedule_set = true;
    j.settings.fast_start_minute = 15;
    j.settings.fast_days = vec!["MONDAY".into()];
    let p = projection(&j, true, false);
    assert_eq!(p["alerts"][0]["weekday"], 1);
    assert_eq!(p["alerts"][0]["minute"], 1425);
    assert_eq!(p["alerts"][1]["weekday"], 2);
    j.start_fast(1_800_000_000_000).unwrap();
    let p = projection(&j, true, false);
    assert_eq!(p["alerts"].as_array().unwrap().len(), 1);
    assert_eq!(p["alerts"][0]["due"], 1_800_057_600_000i64);
    assert_eq!(p["prompt"], false);
}
