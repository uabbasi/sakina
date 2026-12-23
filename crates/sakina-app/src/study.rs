//! Voluntary first-week study. No network or free-text fields. Only the
//! participant-reviewed projection in report() may leave this workspace.
use sakina_storage::Storage;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use uuid::Uuid;

#[cfg(test)]
mod tests;

const KEY: &str = "study.json";
const DAY: i64 = 86_400_000;
const END: i64 = 8 * DAY;
const SAVE_ERROR: &str =
    "Study settings changed or couldn’t be saved. Reopen the study and check your choice.";
type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Event {
    Welcome,
    LookPreview,
    SampleOpened,
    QuickStart,
    Connect,
    SourceReview,
    SourceReady,
    GraphReview,
    GraphPreview,
    GraphSaved,
    GraphOpened,
    Ready,
    SetupComplete,
    FirstUse,
    FollowUp,
    Retry,
    Skip,
}
impl Event {
    fn useful(self) -> bool {
        matches!(self, Self::FirstUse | Self::FollowUp | Self::GraphSaved)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    count: u8,
    first_ms: i64,
    dwell_ms: Option<i64>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    pilot_id: String,
    revision: u32,
    start_ms: i64,
    age_ms: i64,
    last: Event,
    steps: BTreeMap<Event, Step>,
    returned_day_1: bool,
    returned_day_7: bool,
}

impl Sample {
    fn valid(&self) -> bool {
        Uuid::parse_str(&self.pilot_id).is_ok_and(|id| {
            id.get_version_num() == 4
                && id.get_variant() == uuid::Variant::RFC4122
                && id.to_string() == self.pilot_id
        }) && self.revision > 0
            && (0..=END).contains(&self.age_ms)
            && self.steps.contains_key(&self.last)
            && self
                .steps
                .get(&Event::Welcome)
                .is_some_and(|step| step.first_ms == 0)
            && self.steps.values().all(|step| {
                step.count > 0
                    && (0..=self.age_ms).contains(&step.first_ms)
                    && step.dwell_ms.is_none_or(|v| (0..=self.age_ms).contains(&v))
            })
    }

    fn mark(&mut self, event: Event) {
        self.last = event;
        let step = self.steps.entry(event).or_insert(Step {
            count: 0,
            first_ms: self.age_ms,
            dwell_ms: None,
        });
        step.count = step.count.saturating_add(1);
        if event.useful()
            && self
                .steps
                .iter()
                .any(|(e, s)| e.useful() && s.first_ms < DAY)
        {
            match self.age_ms / DAY {
                1 => self.returned_day_1 = true,
                7 => self.returned_day_7 = true,
                _ => {}
            }
        }
    }
}

// Upper bounds in the first 15 minutes. Day zero ends at exactly 24 hours.
fn bucket(ms: i64) -> &'static str {
    match ms {
        ..=5000 => "5s",
        5_001..=15_000 => "15s",
        15_001..=30_000 => "30s",
        30_001..=60_000 => "60s",
        60_001..=120_000 => "120s",
        120_001..=300_000 => "300s",
        300_001..=600_000 => "600s",
        600_001..=900_000 => "900s",
        _ if ms < DAY => "under_24h",
        _ => "24h_or_later",
    }
}

#[derive(Default)]
pub(crate) struct Session {
    sample: Option<Sample>,
    raw: Option<Vec<u8>>,
    // Never resume a dwell interval after the app closes.
    previous_ms: Option<i64>,
}

impl Session {
    pub(crate) fn load(store: &dyn Storage) -> Self {
        let Ok(Some(raw)) = store.read(KEY) else {
            return Self::default();
        };
        let sample = match serde_json::from_slice::<Option<Sample>>(&raw) {
            Ok(None) => None,
            Ok(Some(data)) if data.valid() => Some(data),
            _ => return Self::default(),
        };
        Self {
            sample,
            raw: Some(raw),
            previous_ms: None,
        }
    }

    pub(crate) fn revision(&self) -> Option<u32> {
        self.sample.as_ref().map(|data| data.revision)
    }
    pub(crate) fn participant(&self) -> Option<&str> {
        self.sample.as_ref().map(|data| data.pilot_id.as_str())
    }

    pub(crate) fn until_checkpoint(&self, now_ms: i64) -> Option<std::time::Duration> {
        let data = self.sample.as_ref()?;
        [30000, 300000, 900000]
            .into_iter()
            .find(|limit| *limit > data.age_ms)
            .map(|limit| {
                std::time::Duration::from_millis(
                    limit
                        .saturating_sub(now_ms.saturating_sub(data.start_ms))
                        .clamp(0, limit) as u64,
                )
            })
    }

    pub(crate) fn enabled(&self) -> bool {
        self.sample.is_some()
    }

    fn write(
        &mut self,
        store: &dyn Storage,
        sample: Option<Sample>,
        previous_ms: Option<i64>,
    ) -> Result<()> {
        let raw = serde_json::to_vec(&sample).map_err(|_| SAVE_ERROR)?;
        if store.replace(KEY, self.raw.as_deref(), &raw).is_err() {
            // A second window may already have opted out.
            *self = Self::load(store);
            return Err(SAVE_ERROR.into());
        }
        *self = Self {
            sample,
            raw: Some(raw),
            previous_ms,
        };
        Ok(())
    }

    pub(crate) fn start(&mut self, store: &dyn Storage, now_ms: i64) -> Result<()> {
        if self.enabled() {
            return Ok(());
        }
        let mut data = Sample {
            pilot_id: Uuid::new_v4().to_string(),
            revision: 1,
            start_ms: now_ms,
            age_ms: 0,
            last: Event::Welcome,
            steps: BTreeMap::new(),
            returned_day_1: false,
            returned_day_7: false,
        };
        data.mark(Event::Welcome);
        self.write(store, Some(data), Some(now_ms))
    }

    pub(crate) fn stop(&mut self, store: &dyn Storage) -> Result<()> {
        if self.enabled() {
            self.write(store, None, None)?;
        }
        Ok(())
    }

    pub(crate) fn record(&mut self, store: &dyn Storage, now_ms: i64, event: Event) -> Result<()> {
        self.advance(store, now_ms, Some(event))
    }

    /// Call when the participant requests a preview. The sender should use
    /// that exact preview, without advancing the clock again.
    pub(crate) fn observe(&mut self, store: &dyn Storage, now_ms: i64) -> Result<()> {
        self.advance(store, now_ms, None)
    }

    // Reaching a clock boundary says nothing about attention. Keep the
    // previous interaction for the next measured interval.
    pub(crate) fn checkpoint(&mut self, store: &dyn Storage, now_ms: i64) -> Result<()> {
        let previous = self.previous_ms.take();
        self.observe(store, now_ms)?;
        self.previous_ms = previous;
        Ok(())
    }

    fn advance(&mut self, store: &dyn Storage, now_ms: i64, event: Option<Event>) -> Result<()> {
        let Some(mut data) = self.sample.clone() else {
            return Ok(());
        };
        if data.age_ms == END {
            // Even a completed report must honor a later opt-out elsewhere.
            if event.is_none() && store.read(KEY).map_err(|_| SAVE_ERROR)? != self.raw {
                *self = Self::load(store);
                return Err(SAVE_ERROR.into());
            }
            return Ok(());
        }
        let age = now_ms.saturating_sub(data.start_ms);
        if age < data.age_ms {
            self.previous_ms = None;
            return Err("Check the device clock before measuring elapsed time.".into());
        }
        data.age_ms = age.min(END);
        data.revision = data.revision.checked_add(1).ok_or(SAVE_ERROR)?;
        // A gap over a minute provides no evidence of continuous attention.
        // Unknown durations remain null. Viewing the report also ends a step.
        if age < END
            && let Some(prev) = self.previous_ms
        {
            let gap = now_ms.saturating_sub(prev);
            if (1..=60_000).contains(&gap)
                && let Some(step) = data.steps.get_mut(&data.last)
            {
                *step.dwell_ms.get_or_insert(0) += gap;
            }
        }
        let action = event.filter(|_| age < END);
        if let Some(event) = action {
            data.mark(event)
        }
        self.write(store, Some(data), action.map(|_| now_ms))
    }

    pub(crate) fn summary(&self) -> String {
        match &self.sample {
            None => "Timing starts when you join. Earlier steps are excluded.".into(),
            Some(data) => {
                let status = if data.age_ms == END {
                    "Measurement finished."
                } else {
                    "Timing starts when you join."
                };
                format!(
                    "{status} {} different actions recorded. A random study ID links your reports. Only counts, time ranges and return visits are included.",
                    data.steps.len()
                )
            }
        }
    }

    pub(crate) fn report(&self) -> Result<String> {
        let data = self.sample.as_ref().ok_or("The study is off.")?;
        let steps = data
            .steps
            .iter()
            .map(|(name, step)| {
                (
                    *name,
                    json!({
                        "first": bucket(step.first_ms),
                        "count": step.count,
                        "dwell": step.dwell_ms.map(bucket),
                    }),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let through = [900, 300, 30]
            .into_iter()
            .find(|s| data.age_ms >= s * 1000)
            .unwrap_or(0);
        serde_json::to_string_pretty(&json!({
            "version": 1,
            "pilot_id": data.pilot_id,
            "revision": data.revision,
            "through_seconds": through,
            "through_days": data.age_ms / DAY,
            "returned_day_1": data.returned_day_1,
            "returned_day_7": data.returned_day_7,
            "last": data.last,
            "steps": steps,
        }))
        .map_err(|_| SAVE_ERROR.into())
    }
}
