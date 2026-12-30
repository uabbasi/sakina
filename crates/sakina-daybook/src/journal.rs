use crate::*;
use chrono::{DateTime, SecondsFormat, Timelike};

pub const PLANS: [(&str, &str, i32); 6] = [
    ("13_11", "13:11", 780),
    ("16_8", "16:8", 960),
    ("18_6", "18:6", 1080),
    ("20_4", "20:4", 1200),
    ("omad", "OMAD", 1380),
    ("24h", "24h", 1440),
];

const MIN_FAST_MS: i64 = 36_000_000;
const LB_PER_KG: f64 = 2.2046226218487757;

impl Settings {
    pub fn plan(&self) -> (&'static str, &'static str, i32) {
        PLANS
            .into_iter()
            .find(|p| p.0 == self.default_plan_id)
            .unwrap_or(("custom", "Custom", self.custom_fasting_minutes))
    }
    pub fn display_weight(&self, kg: f64) -> f64 {
        if self.weight_unit == "kg" {
            kg
        } else {
            kg * LB_PER_KG
        }
    }
    pub fn kilograms(&self, display: f64) -> f64 {
        if self.weight_unit == "kg" {
            display
        } else {
            display / LB_PER_KG
        }
    }
}

impl Fast {
    pub fn elapsed_seconds(&self, now: i64) -> i64 {
        self.end_epoch_millis
            .unwrap_or(now)
            .saturating_sub(self.start_epoch_millis)
            .max(0)
            / 1000
    }
    pub fn phase(&self, now: i64) -> &'static str {
        match self.elapsed_seconds(now) / 3600 {
            ..4 => "Food energy",
            4..12 => "Stored glucose",
            12..18 => "Fat switch",
            18..24 => "Fat burning",
            _ => "Extended fast",
        }
    }
    pub(crate) fn valid(&self) -> bool {
        !self.plan_id.trim().is_empty()
            && !self.plan_name.trim().is_empty()
            && (1800..=604800).contains(&self.target_seconds)
            && self.start_epoch_millis > 0
            && self.end_epoch_millis.unwrap_or(i64::MAX) > self.start_epoch_millis
    }
}

impl Journal {
    pub fn active_fast(&self) -> Option<&Fast> {
        self.sessions.iter().find(|s| s.end_epoch_millis.is_none())
    }

    pub fn choose_plan(&mut self, id: &str, custom_minutes: i32, now: i64) -> Result<()> {
        if id == "custom" {
            if !(30..=10080).contains(&custom_minutes) {
                return Err("Choose a target between 30 minutes and 7 days.".into());
            }
            self.settings.custom_fasting_minutes = custom_minutes;
        } else if !PLANS.iter().any(|p| p.0 == id) {
            return Err("Unknown fasting plan.".into());
        }
        self.settings.default_plan_id = id.into();
        let (id, name, minutes) = self.settings.plan();
        if let Some(active) = self
            .sessions
            .iter_mut()
            .find(|f| f.end_epoch_millis.is_none())
        {
            active.plan_id = id.into();
            active.plan_name = name.into();
            active.target_seconds = i64::from(minutes) * 60;
            active.updated_epoch_millis = now;
        }
        Ok(())
    }
    pub fn start_fast(&mut self, now: i64) -> Result<()> {
        let (id, name, minutes) = self.settings.plan();
        self.save_fast(
            Fast {
                plan_id: id.into(),
                plan_name: name.into(),
                target_seconds: i64::from(minutes) * 60,
                start_epoch_millis: now,
                ..Default::default()
            },
            None,
            now,
        )
    }
    /// Returns the original fast for undo. Ended fasts shorter than ten hours are discarded.
    pub fn end_fast(&mut self, now: i64) -> Result<Fast> {
        let f = self
            .active_fast()
            .ok_or("There is no fast in progress.")?
            .clone();
        if now < f.start_epoch_millis {
            return Err("Check the start time.".into());
        }
        if now.saturating_sub(f.start_epoch_millis) < MIN_FAST_MS {
            self.deleted
                .insert(format!("fast/{}", f.start_epoch_millis));
            self.sessions
                .retain(|s| s.start_epoch_millis != f.start_epoch_millis);
        } else {
            self.save_fast(
                Fast {
                    end_epoch_millis: Some(now),
                    ..f.clone()
                },
                Some(f.start_epoch_millis),
                now,
            )?;
        }
        Ok(f)
    }
    pub fn save_fast(&mut self, mut f: Fast, replacing: Option<i64>, now: i64) -> Result<()> {
        if !f.valid() || f.start_epoch_millis > now {
            return Err("Check the plan and start time.".into());
        }
        if let Some(end) = f.end_epoch_millis {
            if end > now.saturating_add(60000) {
                return Err("The end time is in the future.".into());
            }
            if end - f.start_epoch_millis < MIN_FAST_MS {
                return Err("Fasts under 10 hours cannot be saved.".into());
            }
        }
        if self.sessions.iter().any(|s| {
            Some(s.start_epoch_millis) != replacing
                && s.start_epoch_millis < f.end_epoch_millis.unwrap_or(i64::MAX)
                && s.end_epoch_millis.unwrap_or(i64::MAX) > f.start_epoch_millis
        }) {
            return Err("These times overlap another fast.".into());
        }
        if f.created_epoch_millis == 0 {
            f.created_epoch_millis = now
        }
        f.updated_epoch_millis = now;
        self.sessions
            .retain(|s| Some(s.start_epoch_millis) != replacing);
        if let Some(previous) = replacing
            && previous != f.start_epoch_millis
        {
            self.deleted.insert(format!("fast/{previous}"));
        }
        self.deleted
            .remove(&format!("fast/{}", f.start_epoch_millis));
        self.sessions.push(f);
        Ok(())
    }
    pub fn save_weight(&mut self, kg: f64, recorded: i64, now: i64) -> Result<()> {
        self.edit_weight(kg, recorded, now, None)
    }
    pub fn edit_weight(
        &mut self,
        kg: f64,
        recorded: i64,
        now: i64,
        replacing: Option<&Weight>,
    ) -> Result<()> {
        if !(20.0..=500.).contains(&kg) || recorded <= 0 || now <= 0 {
            return Err("Check the time and enter a weight between 20 and 500 kg.".into());
        }
        let mut w = Weight {
            weight_kg: kg,
            recorded_epoch_millis: recorded,
            created_epoch_millis: now,
        };
        if let Some(old) = replacing {
            let pos = self
                .weights
                .iter()
                .position(|x| x == old)
                .ok_or("This weight has changed.")?;
            w.created_epoch_millis = old.created_epoch_millis;
            self.weights[pos] = w;
        } else {
            self.weights.push(w)
        }
        Ok(())
    }
    pub fn new_entry(&self, now: i64, offset_minutes: i32) -> Result<Entry> {
        let time = local(now, offset_minutes)?;
        let yesterday = time.date().pred_opt().ok_or("Invalid date")?.to_string();
        let backdate = time.hour() < 3 && !self.mood.entries.iter().any(|e| e.date == yesterday);
        Ok(Entry {
            uid: new_id()?,
            date: if backdate {
                yesterday
            } else {
                time.date().to_string()
            },
            minute_of_day: if backdate {
                1439
            } else {
                (time.hour() * 60 + time.minute()) as i32
            },
            ..Default::default()
        })
    }
    pub fn save_entry(&mut self, mut e: Entry, now: i64, offset_minutes: i32) -> Result<()> {
        let time = local(now, offset_minutes)?;
        if e.uid.trim().is_empty()
            || !e.valid_time()
            || (&e.date, e.minute_of_day)
                > (
                    &time.date().to_string(),
                    (time.hour() * 60 + time.minute()) as i32,
                )
        {
            return Err("Choose a date and time up to now.".into());
        }
        if !self.mood.moods.iter().any(|m| m.uid == e.mood_uid) {
            return Err("Choose a mood.".into());
        }
        if e.note_title.chars().count() > 200 || e.note_html.chars().count() > 200000 {
            return Err(
                "Use a title up to 200 characters and a note up to 200,000 characters.".into(),
            );
        }
        if !e
            .activity_uids
            .iter()
            .all(|id| self.mood.activities.iter().any(|a| a.uid == *id))
            || !e.scale_values.iter().all(|(id, v)| {
                self.mood
                    .scales
                    .iter()
                    .any(|s| s.uid == *id && s.range().is_some_and(|r| r.contains(v)))
            })
        {
            return Err("An activity or scale has changed. Review this entry.".into());
        }
        let mut seen = std::collections::HashSet::new();
        e.activity_uids.retain(|id| seen.insert(id.clone()));
        if e.created_epoch_millis == 0 {
            e.created_epoch_millis = now
        }
        e.updated_epoch_millis = now;
        self.mood.entries.retain(|old| old.uid != e.uid);
        self.mood.entries.push(e);
        self.settings.mood_enabled = true;
        Ok(())
    }
    pub fn goal_name<'a>(&'a self, g: &'a Goal) -> &'a str {
        if !g.name.is_empty() {
            return &g.name;
        }
        self.mood
            .activities
            .iter()
            .find(|a| a.uid == g.activity_uid)
            .map_or("Activity", |a| &a.name)
    }
    pub fn save_goal(&mut self, mut g: Goal, now: i64) -> Result<()> {
        if g.uid.trim().is_empty()
            || !g.valid()
            || !self.mood.activities.iter().any(|a| a.uid == g.activity_uid)
        {
            return Err("Check activity, repeat schedule and dates.".into());
        }
        if !g.archived
            && self.mood.goals.iter().any(|o| {
                !o.archived
                    && o.uid != g.uid
                    && o.activity_uid == g.activity_uid
                    && o.end_date.as_ref().is_none_or(|d| g.start_date <= *d)
                    && g.end_date.as_ref().is_none_or(|d| o.start_date <= *d)
            })
        {
            return Err("This activity already has a goal during that period.".into());
        }
        if g.created_epoch_millis == 0 {
            g.created_epoch_millis = now
        }
        g.updated_epoch_millis = now;
        self.mood.goals.retain(|o| o.uid != g.uid);
        self.mood.goals.push(g);
        Ok(())
    }
    pub fn fasts_csv(&self) -> Result<String> {
        let mut w = csv::Writer::from_writer(vec![]);
        let iso = |ms| {
            DateTime::from_timestamp_millis(ms)
                .map(|d| d.to_rfc3339_opts(SecondsFormat::Millis, true))
                .ok_or("Invalid timestamp")
        };
        w.write_record([
            "id",
            "plan_id",
            "plan_name",
            "target_seconds",
            "start_iso",
            "end_iso",
            "duration_seconds",
        ])
        .map_err(|e| e.to_string())?;
        let mut rows: Vec<_> = self.sessions.iter().collect();
        rows.sort_by_key(|f| f.start_epoch_millis);
        for (idx, f) in rows.into_iter().enumerate() {
            w.serialize((
                idx + 1,
                &f.plan_id,
                &f.plan_name,
                f.target_seconds,
                iso(f.start_epoch_millis)?,
                f.end_epoch_millis.map(iso).transpose()?,
                f.end_epoch_millis.map(|ms| f.elapsed_seconds(ms)),
            ))
            .map_err(|e| e.to_string())?;
        }
        String::from_utf8(w.into_inner().map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }
}
