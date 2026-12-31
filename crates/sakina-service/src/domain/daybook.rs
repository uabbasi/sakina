//! Daybook owns schedule, date, overlap and weight validation. Write only
//! the rows changed by that API so unfamiliar native fields survive edits.
use super::*;
use chrono::{NaiveDate, Offset, TimeZone};
use sakina_daybook::{self as db, Entry, Goal, Journal, PLANS};
use std::cmp::Reverse;

fn offset(local: &DateTime<Tz>) -> i32 {
    local.offset().fix().local_minus_utc() / 60
}

fn select<'a>(name: &str, options: impl Iterator<Item = (&'a str, &'a str)>) -> Result<String> {
    let mut found = options.filter(|(label, _)| *label == name);
    match (found.next(), found.next()) {
        (Some((_, id)), None) if !id.is_empty() => Ok(id.into()),
        _ => Err("Choose an available mood or activity with a unique name.".into()),
    }
}

fn activity(j: &Journal, name: &str) -> Result<String> {
    select(
        name,
        j.mood
            .activities
            .iter()
            .filter(|a| !a.archived)
            .map(|a| (a.name.as_str(), a.uid.as_str())),
    )
}

fn append<T: serde::Serialize>(list: &mut Value, record: Option<&T>) -> Result<()> {
    if list.is_null() {
        *list = json!([]);
    }
    let rows = list.as_array_mut().ok_or("Check the saved Daybook list.")?;
    rows.push(json!(record.ok_or("Cannot find the new Daybook record.")?));
    Ok(())
}

fn check_in(
    j: &mut Journal,
    raw: &mut Value,
    p: &Value,
    now: i64,
    local: &DateTime<Tz>,
) -> Result<()> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct CheckIn {
        mood: String,
        #[serde(default)]
        activities: Vec<String>,
        #[serde(default)]
        note: String,
    }
    let input: CheckIn = params(p)?;
    let mut entry = j.new_entry(now, offset(local))?;
    entry.mood_uid = select(
        &input.mood,
        j.mood
            .moods
            .iter()
            .filter(|m| !m.archived)
            .map(|m| (m.name.as_str(), m.uid.as_str())),
    )?;
    entry.activity_uids = input
        .activities
        .iter()
        .map(|name| activity(j, name))
        .collect::<Result<_>>()?;
    let text = input.note.trim();
    if text.chars().count() <= 200 && !text.contains(['\r', '\n']) {
        entry.note_title = text.into();
    } else {
        entry.note_html = db::note::store(&text.replace('&', "&amp;"));
    }
    j.save_entry(entry, now, offset(local))?;
    raw["settings"]["moodEnabled"] = json!(true);
    append(&mut raw["mood"]["entries"], j.mood.entries.last())
}

fn goal(j: &mut Journal, raw: &mut Value, p: &Value, now: i64, day: &str) -> Result<()> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Create {
        activity: String,
        #[serde(default)]
        title: String,
        repeat: Option<String>,
        times: Option<i32>,
    }
    let input: Create = params(p)?;
    let g = Goal {
        uid: db::new_id()?,
        activity_uid: activity(j, &input.activity)?,
        name: input.title.trim().into(),
        repeat: input.repeat.unwrap_or_else(|| "daily".into()),
        times: input.times.unwrap_or(1),
        start_date: day.into(),
        weekdays: db::weekdays(),
        ..Default::default()
    };
    if g.name.chars().count() > 200
        || g.name.chars().any(char::is_control)
        || (g.repeat == "daily" && g.times != 1)
    {
        return Err("Check the goal name and number of days.".into());
    }
    j.save_goal(g, now)?;
    raw["settings"]["moodEnabled"] = json!(true);
    append(&mut raw["mood"]["goals"], j.mood.goals.last())
}

fn start(j: &mut Journal, raw: &mut Value, p: &Value, now: i64) -> Result<()> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Start {
        hours: f64,
    }
    let input: Start = params(p)?;
    if j.active_fast().is_some() {
        return Err("There is already a fast in progress.".into());
    }
    let minutes = input.hours * 60.;
    if !minutes.is_finite()
        || !(30.0..=10080.).contains(&minutes)
        || (minutes.round() - minutes).abs() > 1e-8
    {
        return Err("Choose a whole number of minutes between 30 minutes and 7 days.".into());
    }
    let minutes = minutes.round() as i32;
    let plan = PLANS
        .iter()
        .find(|x| x.2 == minutes)
        .map_or("custom", |x| x.0);
    j.choose_plan(plan, minutes, now)?;
    j.start_fast(now)?;
    raw["settings"]["defaultPlanId"] = json!(j.settings.default_plan_id);
    if plan == "custom" {
        raw["settings"]["customFastingMinutes"] = json!(minutes);
    }
    append(&mut raw["sessions"], j.sessions.last())
}

fn stop(j: &mut Journal, raw: &mut Value, p: &Value, now: i64) -> Result<()> {
    empty(p)?;
    let mut active = j
        .sessions
        .iter()
        .enumerate()
        .filter(|(_, s)| s.end_epoch_millis.is_none());
    let (index, session) = active.next().ok_or("There is no fast in progress.")?;
    let start = session.start_epoch_millis;
    if active.next().is_some()
        || j.sessions
            .iter()
            .filter(|s| s.start_epoch_millis == start)
            .count()
            != 1
    {
        return Err("Check the overlapping saved fasts first.".into());
    }
    j.end_fast(now)?;
    // Without its marker, an older backup would bring a discarded fast back.
    if !j.deleted.is_empty() {
        raw["deleted"] = json!(j.deleted);
    }
    let rows = raw["sessions"]
        .as_array_mut()
        .ok_or("Check the saved fasts.")?;
    let mut changed = rows.remove(index);
    // The native journal discards fasts shorter than ten hours.
    if j.sessions.len() > rows.len() {
        if !changed.is_object() {
            return Err("Check the saved fast.".into());
        }
        changed["endEpochMillis"] = json!(now);
        changed["updatedEpochMillis"] = json!(now);
        rows.push(changed);
    }
    Ok(())
}

pub(super) fn run(w: &mut Workspace, method: &str, p: &Value) -> Result<Value> {
    let local = local_time(w)?;
    let day = local.date_naive().to_string();
    let mut raw = w
        .data
        .get("journal")
        .cloned()
        .unwrap_or_else(|| json!(Journal::fresh()));
    if !raw.is_object()
        || ["mood", "settings"]
            .iter()
            .any(|key| raw.get(*key).is_some_and(|v| !v.is_object()))
    {
        return Err("Check the saved Daybook data.".into());
    }
    let mut j = Journal::deserialize(&raw).map_err(|_| "Check the saved Daybook data.")?;
    match method {
        "daybook" => empty(p)?,
        "daybook.entry" => check_in(&mut j, &mut raw, p, w.now, &local)?,
        "daybook.goal" => goal(&mut j, &mut raw, p, w.now, &day)?,
        "daybook.weight" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Weight {
                kg: f64,
            }
            let input: Weight = params(p)?;
            j.save_weight(input.kg, w.now, w.now)?;
            append(&mut raw["weights"], j.weights.last())?;
        }
        "daybook.start" => start(&mut j, &mut raw, p, w.now)?,
        "daybook.stop" => stop(&mut j, &mut raw, p, w.now)?,
        _ => return Err("Unknown Daybook action.".into()),
    }
    if method != "daybook" {
        w.data["journal"] = raw;
    }
    Ok(view(&j, w, &day))
}

// Daybook stores local dates and minutes. Preserve the original wall time
// even when an imported time falls in a daylight-saving gap.
fn timestamp(entry: &Entry, zone: Tz) -> Option<i64> {
    let d = entry.date.parse::<NaiveDate>().ok()?;
    let minute = u32::try_from(entry.minute_of_day).ok()?;
    let at = d.and_hms_opt(minute / 60, minute % 60, 0)?;
    let local = zone.from_local_datetime(&at);
    let first = local.earliest()?.timestamp_millis();
    let last = local.latest()?.timestamp_millis();
    Some(
        if (0..60_000).contains(&entry.created_epoch_millis.saturating_sub(last)) {
            last
        } else {
            first
        },
    )
}

fn view(j: &Journal, w: &Workspace, day: &str) -> Value {
    let levels: Vec<_> = j
        .mood
        .moods
        .iter()
        .filter(|m| !m.archived)
        .map(|m| m.level)
        .collect();
    let moods: Vec<_> = j
        .mood
        .moods
        .iter()
        .filter(|m| !m.archived)
        .map(|m| &m.name)
        .collect();
    let activities: Vec<_> = j
        .mood
        .activities
        .iter()
        .filter(|a| !a.archived)
        .map(|a| &a.name)
        .collect();
    let activity_name = |id: &str| {
        j.mood
            .activities
            .iter()
            .find(|a| a.uid == id)
            .map_or("Unknown activity", |a| a.name.as_str())
    };
    let goals:Vec<_>=j.mood.goals.iter().map(|g|json!({"title":j.goal_name(g),"activity":activity_name(&g.activity_uid),"repeat":g.repeat,"times":g.times,
        "weekdays":g.weekdays,"start_date":g.start_date,"end_date":g.end_date,"archived":g.archived})).collect();
    let mut entries: Vec<_> = j.mood.entries.iter().collect();
    entries.sort_by_key(|e| Reverse((&e.date, e.minute_of_day, e.created_epoch_millis)));
    let entries:Vec<_>=entries.into_iter().map(|e|{
        let mood=j.mood.moods.iter().find(|m|m.uid==e.mood_uid).map_or("Unknown mood",|m|m.name.as_str());
        let labels:Vec<_>=e.activity_uids.iter().map(|id|activity_name(id)).collect();
        let body=db::note::plain(&e.note_html);
        let note=[e.note_title.as_str(),body.as_str()].into_iter().filter(|s|!s.is_empty()).collect::<Vec<_>>().join("\n");
        json!({"at":timestamp(e,w.zone),"date":e.date,"minute":e.minute_of_day,"mood":mood,"activities":labels,"note":note})
    }).collect();
    let mut weights: Vec<_> = j.weights.iter().collect();
    weights.sort_by_key(|x| Reverse(x.recorded_epoch_millis));
    let weights: Vec<_> = weights
        .into_iter()
        .map(|x| json!({"at":x.recorded_epoch_millis,"kg":x.weight_kg}))
        .collect();
    let mut fasts: Vec<_> = j.sessions.iter().collect();
    fasts.sort_by_key(|f| Reverse(f.start_epoch_millis));
    let fasts:Vec<_>=fasts.into_iter().map(|f|json!({"start":f.start_epoch_millis,"end":f.end_epoch_millis,"target_hours":f.target_seconds as f64/3600.})).collect();
    json!({"now":w.now,"zone":w.zone.name(),"day":day,"moods":moods,"levels":levels,"plan_minutes":j.settings.plan().2,"activities":activities,"entries":entries,
        "goals":goals,"weights":weights,"fasts":fasts})
}
