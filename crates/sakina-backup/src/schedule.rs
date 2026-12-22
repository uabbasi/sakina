//! Daybook change watcher. The daily deadline is independent of edits.
//! Times supplied by the host are Unix milliseconds.
use super::OFFLINE;
const DAY: i64 = 86_400_000;

pub struct Schedule {
    daily: i64,
    pending: Option<i64>,
    sending: Option<i64>,
    last: Option<i64>,
    empty: bool,
    unsent: Option<i64>,
    changed_during_send: Option<i64>,
    retries: u8,
    stopped: bool,
}

impl Schedule {
    pub fn start(now: i64) -> Self {
        Self {
            daily: now.saturating_add(DAY),
            pending: Some(now),
            sending: None,
            last: None,
            empty: false,
            unsent: Some(now),
            changed_during_send: None,
            retries: 0,
            stopped: false,
        }
    }

    pub fn changed(&mut self, now: i64, empty: bool) {
        self.empty = empty;
        self.retries = 0;
        if empty {
            self.pending = None;
            self.unsent = None;
            self.changed_during_send = None;
            return;
        }
        if self.sending.is_some() {
            self.changed_during_send.get_or_insert(now);
        }
        self.unsent.get_or_insert(now);
        self.pending = Some(now.saturating_add(5000));
        if self.daily <= now {
            self.daily = now.saturating_add(DAY);
        }
    }

    pub fn next(&self) -> Option<i64> {
        if self.stopped || self.empty || self.sending.is_some() {
            return None;
        }
        Some(self.pending.map_or(self.daily, |p| p.min(self.daily)))
    }

    pub fn take_due(&mut self, now: i64) -> bool {
        if self.next().is_none_or(|deadline| deadline > now) {
            return false;
        }
        if now >= self.daily {
            self.daily = now.saturating_add(DAY);
            self.retries = 0;
        }
        self.pending = None;
        self.sending = Some(now);
        self.changed_during_send = None;
        true
    }

    /// A local edit during preflight superseded a snapshot before the PUT.
    /// Preserve the queued newer revision without recording a false success.
    pub fn superseded(&mut self) -> bool {
        if self.sending.is_some() && (self.changed_during_send.is_some() || self.empty) {
            self.sending = None;
            return true;
        }
        false
    }

    pub fn finish(&mut self, now: i64, result: Result<(), &str>) {
        let Some(snapshot) = self.sending.take() else {
            return;
        };
        match result {
            Ok(()) => {
                self.last = Some(snapshot);
                self.unsent = self.changed_during_send.take();
                self.retries = 0;
            }
            // Retry unreachable preflights only. Never replay an uncertain PUT.
            Err(OFFLINE) => {
                if !self.empty && self.pending.is_none() && self.retries < 2 {
                    self.pending = Some(now.saturating_add(30_000 << self.retries));
                    self.retries += 1;
                }
            }
            Err(_) => self.stopped = true,
        }
    }

    pub fn stopped(&self) -> bool {
        self.stopped
    }
    pub fn last_saved(&self) -> Option<i64> {
        self.last
    }
    pub fn overdue(&self, now: i64) -> bool {
        self.unsent.is_some_and(|n| now.saturating_sub(n) > DAY)
    }
}
