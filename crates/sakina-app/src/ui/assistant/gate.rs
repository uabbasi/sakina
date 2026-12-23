//! Workers ask the foreground state to renew approval immediately before a
//! network effect. A closed view, a superseded workspace or a timeout denies it.
use super::*;

pub(super) struct Gate {
    checks: mpsc::Receiver<mpsc::Sender<bool>>,
    revision: u64,
    route: Route,
    plugins: Vec<u8>,
    validate: Box<dyn Fn(&State) -> bool + Send>,
}

pub(super) struct Worker(mpsc::Sender<mpsc::Sender<bool>>);

impl Gate {
    pub(super) fn pair(
        s: &State,
        validate: impl Fn(&State) -> bool + Send + 'static,
    ) -> Outcome<(Self, Worker)> {
        let plugins = s
            .features
            .as_ref()
            .map_err(Clone::clone)?
            .revision()
            .to_vec();
        let (tx, checks) = mpsc::channel();
        Ok((
            Self {
                checks,
                plugins,
                route: s.data.ai.route,
                revision: s.data.ai_revision,
                validate: Box::new(validate),
            },
            Worker(tx),
        ))
    }

    pub(super) fn valid(&self, s: &State) -> bool {
        s.page == Page::Ask
            && self.route.allows_cloud()
            && self.route == s.data.ai.route
            && self.revision == s.data.ai_revision
            && models_enabled(s)
            && s.features
                .as_ref()
                .is_ok_and(|features| features.revision() == self.plugins)
            && (self.validate)(s)
    }

    pub(super) fn poll(&self, s: &State) {
        if let Ok(reply) = self.checks.try_recv() {
            let _ = reply.send(self.valid(s));
        }
    }
}

impl Worker {
    pub(super) fn authorize(&self, active: &AtomicBool) -> bool {
        let (tx, rx) = mpsc::channel();
        active.load(Ordering::Acquire)
            && self.0.send(tx).is_ok()
            && rx.recv_timeout(Duration::from_secs(5)) == Ok(true)
            && active.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_request_cannot_outlive_its_policy_or_a_second_window() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Ask);
        route(&mut s, Route::LocalFirst).unwrap();
        let (gate, _) = Gate::pair(&s, |_| true).unwrap();
        assert!(gate.valid(&s));
        route(&mut s, Route::Local).unwrap();
        route(&mut s, Route::LocalFirst).unwrap();
        assert!(!gate.valid(&s));
        let (gate, _) = Gate::pair(&s, |_| true).unwrap();
        assert!(gate.valid(&s));
        let mut other = State::open(dir.path()).unwrap();
        route(&mut other, Route::Paused).unwrap();
        assert!(!gate.valid(&s));
    }

    #[test]
    fn a_worker_needs_a_live_source_for_each_request() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Ask);
        let (local, _) = Gate::pair(&s, |_| true).unwrap();
        assert!(!local.valid(&s));
        route(&mut s, Route::LocalFirst).unwrap();
        let file = s.vault().join("Harbor.md");
        std::fs::write(&file, "Harbor planning").unwrap();
        s.input = TextEdit::new("Harbor");
        let original = context(&s).unwrap();
        let (gate, worker) = Gate::pair(&s, move |state| {
            context(state).is_ok_and(|current| current == original)
        })
        .unwrap();
        let (tx, rx) = mpsc::channel();
        let h = std::thread::spawn(move || {
            let active = AtomicBool::new(true);
            for _ in 0..2 {
                tx.send(worker.authorize(&active)).unwrap();
            }
        });
        for expected in [true, false] {
            if !expected {
                std::fs::write(&file, "Harbor password: fixture").unwrap();
            }
            loop {
                gate.poll(&s);
                match rx.recv_timeout(Duration::from_millis(10)) {
                    Ok(allowed) => {
                        assert_eq!(allowed, expected);
                        break;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        panic!("authorization worker stopped")
                    }
                }
            }
        }
        h.join().unwrap();
    }

    #[test]
    fn disabled_plugin_or_dropped_view_cancels_live_requests() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = State::open(dir.path()).unwrap();
        s.navigate(Page::Ask);
        route(&mut s, Route::LocalFirst).unwrap();
        let (gate, worker) = Gate::pair(&s, |_| true).unwrap();
        assert!(gate.valid(&s));
        let mut other = State::open(dir.path()).unwrap();
        other.set_plugin(Page::Ask.key(), false).unwrap();
        assert!(!gate.valid(&s));
        drop(gate);
        assert!(!worker.authorize(&AtomicBool::new(true)));
    }
}
