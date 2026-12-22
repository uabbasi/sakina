//! The Ask worker owns one cancellable request. No Java prompt or answer is
//! retained by the bridge once the worker returns.
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

type Reply<T> = Result<T, &'static str>;
const CANCELLED: &str = "Question cancelled.";
const UNAVAILABLE: &str = "Gemini Nano is unavailable on this phone.";

fn wait_for_answer(
    active: &AtomicBool,
    timeout: Duration,
    mut poll: impl FnMut() -> Reply<Option<String>>,
) -> Reply<String> {
    let start = Instant::now();
    while active.load(Ordering::Acquire) {
        if start.elapsed() >= timeout {
            return Err(UNAVAILABLE);
        }
        if let Some(value) = poll()? {
            if !active.load(Ordering::Acquire) {
                break;
            }
            return value
                .strip_prefix("answer:")
                .filter(|answer| !answer.trim().is_empty())
                .map(String::from)
                .ok_or(UNAVAILABLE);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(CANCELLED)
}

#[cfg(target_os = "android")]
pub(crate) fn nano(prompt: &str, active: &AtomicBool) -> Reply<String> {
    use jni::objects::{JClass, JString, JValue};
    if !active.load(Ordering::Acquire) {
        return Err(CANCELLED);
    }
    let (vm, class) = super::bridge::HOST.get().ok_or(UNAVAILABLE)?;
    let mut env = vm.attach_current_thread().map_err(|_| UNAVAILABLE)?;
    let class: &JClass = class.as_obj().into();
    let token = env.new_string(prompt).and_then(|input| {
        env.call_static_method(
            class,
            "nanoStart",
            "(Ljava/lang/String;)J",
            &[JValue::Object(&input)],
        )?
        .j()
    });
    let Ok(token) = token else {
        let _ = env.exception_clear();
        return Err(UNAVAILABLE);
    };
    if token == 0 {
        return Err(UNAVAILABLE);
    }
    let args = [JValue::Long(token)];
    let result = wait_for_answer(active, Duration::from_secs(60), || {
        let reply = env
            .call_static_method(class, "nanoPoll", "(J)Ljava/lang/String;", &args)
            .and_then(|v| v.l())
            .map_err(|_| UNAVAILABLE)?;
        if reply.is_null() {
            return Ok(None);
        }
        let text = JString::from(reply);
        Ok(Some(env.get_string(&text).map_err(|_| UNAVAILABLE)?.into()))
    });
    if result.is_err() {
        let _ = env.exception_clear();
    }
    // Also forget completed requests. Never let an old worker cancel a new question.
    if env
        .call_static_method(class, "nanoFinish", "(J)V", &args)
        .is_err()
    {
        let _ = env.exception_clear();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_questions_ignore_even_a_completed_answer() {
        let active = AtomicBool::new(true);
        assert_eq!(
            wait_for_answer(&active, Duration::from_secs(1), || {
                active.store(false, Ordering::Release);
                Ok(Some("answer:late".into()))
            }),
            Err(CANCELLED)
        );
        assert_eq!(
            wait_for_answer(&active, Duration::from_secs(1), || panic!()),
            Err(CANCELLED)
        );
    }

    #[test]
    fn nano_only_returns_completed_nonempty_replies() {
        let active = AtomicBool::new(true);
        assert_eq!(
            wait_for_answer(&active, Duration::ZERO, || panic!()),
            Err(UNAVAILABLE)
        );
        for status in ["unavailable", "failed", "answer:   "] {
            assert_eq!(
                wait_for_answer(&active, Duration::from_secs(1), || Ok(Some(status.into()))),
                Err(UNAVAILABLE)
            );
        }
        let mut replies = [None, Some("answer:A 🐈".into())].into_iter();
        assert_eq!(
            wait_for_answer(&active, Duration::from_secs(1), || Ok(replies
                .next()
                .unwrap())),
            Ok("A 🐈".into())
        );
    }
}
