use super::*;

pub(super) fn fast(s: &mut State, original: Option<&Fast>) -> Outcome {
    let start = original.map_or(s.now - 16 * 3_600_000, |f| f.start_epoch_millis);
    let end = original.map_or(s.now, |f| {
        f.end_epoch_millis
            .unwrap_or_else(|| f.start_epoch_millis.saturating_add(f.target_seconds * 1000))
    });
    s.daybook.form = Form {
        original: Record::Fast(original.cloned()),
        start: TextEdit::new(s.display(start, STAMP)),
        end: TextEdit::new(s.display(end, STAMP)),
        name: TextEdit::new(original.map_or("Manual fast", |f| &f.plan_name)),
        value: TextEdit::new(original.map_or(960, |f| f.target_seconds / 60).to_string()),
        ..Default::default()
    };
    Ok(())
}

pub(super) fn fast_editor(s: &State, t: Theme) -> El {
    let f = &s.daybook.form;
    let running = matches!(&f.original,Record::Fast(Some(old)) if old.end_epoch_millis.is_none());
    let mut c = t
        .card()
        .child(t.heading(if running {
            "Running fast"
        } else {
            "Finished fast"
        }))
        .child(t.small("Enter local dates and times as YYYY-MM-DD HH:MM."))
        .child(field(t, "fast-name", "Plan name", &f.name, false, |s| {
            &mut s.daybook.form.name
        }))
        .child(field(t, "fast-start", "Start", &f.start, false, |s| {
            &mut s.daybook.form.start
        }))
        .child(field(
            t,
            "fast-end",
            if running { "Goal time" } else { "End" },
            &f.end,
            false,
            |s| &mut s.daybook.form.end,
        ));
    if !running {
        c = c.child(field(
            t,
            "fast-target",
            "Target in minutes",
            &f.value,
            false,
            |s| &mut s.daybook.form.value,
        ));
    }
    c
}

pub(super) fn save_fast(s: &mut State, old: Option<Fast>) -> Outcome {
    let f = &s.daybook.form;
    let replacing = old.as_ref().map(|v| v.start_epoch_millis);
    let running = old.as_ref().is_some_and(|v| v.end_epoch_millis.is_none());
    let start = instant(s, &f.start.text, replacing)?;
    let end = instant(
        s,
        &f.end.text,
        old.as_ref().map(|v| {
            v.end_epoch_millis
                .unwrap_or_else(|| v.start_epoch_millis.saturating_add(v.target_seconds * 1000))
        }),
    )?;
    let mut fast = old.unwrap_or_else(|| Fast {
        plan_id: "manual".into(),
        ..Default::default()
    });
    fast.plan_name = f.name.text.trim().into();
    fast.start_epoch_millis = start;
    fast.end_epoch_millis = (!running).then_some(end);
    if running {
        let duration = (end - start + 500) / 1000;
        if duration != fast.target_seconds {
            fast.target_seconds = duration;
            fast.plan_id = "custom".into();
            fast.plan_name = "Custom".into();
        }
    } else if f.value.text.trim() != (fast.target_seconds / 60).to_string() {
        fast.target_seconds = i64::from(minutes(&f.value.text)?) * 60;
    }
    s.update(|d, now| d.journal.save_fast(fast, replacing, now))
}

pub(super) fn weight(s: &mut State, old: Option<&Weight>) -> Outcome {
    let settings = &s.data.journal.settings;
    s.daybook.form = Form {
        original: Record::Weight(old.cloned()),
        start: TextEdit::new(s.display(old.map_or(s.now, |w| w.recorded_epoch_millis), STAMP)),
        unit: settings.weight_unit.clone(),
        value: TextEdit::new(
            old.map(|w| settings.display_weight(w.weight_kg).to_string())
                .unwrap_or_default(),
        ),
        ..Default::default()
    };
    Ok(())
}
pub(super) fn weight_editor(s: &State, t: Theme) -> El {
    let f = &s.daybook.form;
    t.card()
        .child(t.heading("Weigh-in"))
        .child(field(
            t,
            "weight-value",
            format!("Weight in {}", f.unit),
            &f.value,
            false,
            |s| &mut s.daybook.form.value,
        ))
        .child(field(
            t,
            "weight-date",
            "When (YYYY-MM-DD HH:MM)",
            &f.start,
            false,
            |s| &mut s.daybook.form.start,
        ))
}
pub(super) fn save_weight(s: &mut State, old: Option<Weight>) -> Outcome {
    let f = &s.daybook.form;
    let recorded = instant(
        s,
        &f.start.text,
        old.as_ref().map(|w| w.recorded_epoch_millis),
    )?;
    let settings = &s.data.journal.settings;
    if settings.weight_unit != f.unit {
        return Err("Weight units changed. Reopen the weigh-in.".into());
    }
    let value = f
        .value
        .text
        .trim()
        .parse::<f64>()
        .map_err(|_| "Enter a weight.")?;
    let kg = old
        .as_ref()
        .filter(|w| settings.display_weight(w.weight_kg) == value)
        .map_or_else(|| settings.kilograms(value), |w| w.weight_kg);
    s.update(|d, now| {
        if recorded > now {
            return Err("Choose a weigh-in time up to now.".into());
        }
        d.journal.edit_weight(kg, recorded, now, old.as_ref())
    })
}

pub(super) fn target(s: &mut State) -> Outcome {
    let kg = s.data.journal.settings.kilograms(
        s.daybook
            .target
            .text
            .trim()
            .parse()
            .map_err(|_| "Enter a weight.")?,
    );
    if !(20.0..=500.).contains(&kg) {
        return Err("Choose a weight between 20 and 500 kg.".into());
    }
    s.update(|d, _| {
        d.journal.settings.target_weight_kg = Some(kg);
        Ok(())
    })?;
    s.daybook.target = TextEdit::default();
    Ok(())
}
