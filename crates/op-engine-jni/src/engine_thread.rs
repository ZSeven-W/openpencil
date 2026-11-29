//! Single-engine-thread runner for Android JNI and HarmonyOS NAPI, delegating
//! all queue admission, panic containment, drained shutdown, and reaper logic
//! to [`jian_platform::engine_thread::EngineThread`].
//!
//! Eliminates the cross-repo `op-engine-jni <-> jian-jni` engine-thread
//! duplication while preserving the exact mobile ABI contract:
//! - UI thread may block on [`EngineThread::call`] (UI -> Engine only).
//! - Callback frames bracketed with [`enter_callback_frame`] /
//!   [`exit_callback_frame`] detect callback-origin destroys so they defer via
//!   [`EngineThread::close_deferred`] instead of re-entering.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

pub use jian_platform::engine_thread::{drop_guarded, Dispatch, STATUS_CLOSING};

thread_local! {
    /// Depth of C-callback frames on the CURRENT thread (set by Android/OHOS
    /// callback trampolines). A destroy initiated inside a callback frame
    /// defers via [`EngineThread::close_deferred`] instead of blocking.
    static CALLBACK_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Bracket entry into a C callback frame on the current thread.
pub fn enter_callback_frame() {
    CALLBACK_DEPTH.with(|depth| depth.set(depth.get() + 1));
}

/// Bracket exit from a C callback frame on the current thread.
pub fn exit_callback_frame() {
    CALLBACK_DEPTH.with(|depth| depth.set(depth.get().saturating_sub(1)));
}

/// Returns `true` when the current thread is executing inside an FFI callback.
pub fn in_callback_frame() -> bool {
    CALLBACK_DEPTH.with(|depth| depth.get() > 0)
}

/// Thin adapter over [`jian_platform::EngineThread`] preserving the exact
/// `op-engine-jni` / `op-engine-napi` API surface and test seam.
pub struct EngineThread {
    inner: jian_platform::EngineThread,
    pending: Arc<AtomicUsize>,
}

impl EngineThread {
    /// Spawn a dedicated engine thread named `name`.
    pub fn spawn(name: &str) -> Self {
        let inner = jian_platform::EngineThread::spawn(name).expect("spawn engine thread");
        Self {
            inner,
            pending: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Test seam (host tests only): number of admitted jobs currently queued
    /// waiting to start or drain.
    #[doc(hidden)]
    pub fn queued_jobs(&self) -> usize {
        self.pending.load(Ordering::SeqCst)
    }

    /// Returns `true` when called on this engine thread.
    pub fn is_engine_thread(&self) -> bool {
        self.inner.is_engine_thread()
    }

    /// Non-blocking post. Returns [`Dispatch::Closing`] when the queue no
    /// longer admits work.
    pub fn post(&self, job: impl FnOnce() + Send + 'static) -> Dispatch<()> {
        self.post_with_cleanup(job, None::<fn()>)
    }

    /// Non-blocking post carrying an engine-thread cleanup hook for the
    /// drained-without-execution close path.
    pub fn post_with_cleanup(
        &self,
        job: impl FnOnce() + Send + 'static,
        cleanup: Option<impl FnOnce() + Send + 'static>,
    ) -> Dispatch<()> {
        self.pending.fetch_add(1, Ordering::SeqCst);
        let run_pending = Arc::clone(&self.pending);
        let cleanup_pending = Arc::clone(&self.pending);
        let dispatch = self.inner.post_with_cleanup(
            move || {
                run_pending.fetch_sub(1, Ordering::SeqCst);
                job();
            },
            Some(move || {
                cleanup_pending.fetch_sub(1, Ordering::SeqCst);
                if let Some(cleanup) = cleanup {
                    cleanup();
                }
            }),
        );
        if dispatch.is_closing() {
            self.pending.fetch_sub(1, Ordering::SeqCst);
        }
        dispatch
    }

    /// Blocking post-and-wait returning the job's owned result.
    ///
    /// Runs inline when already on the engine thread; panics in `job` are
    /// contained so the engine thread stays alive and re-raised on the caller.
    pub fn call<R: Send + 'static>(&self, job: impl FnOnce() -> R + Send + 'static) -> Dispatch<R> {
        if self.inner.is_engine_thread() {
            return Dispatch::Done(job());
        }
        self.pending.fetch_add(1, Ordering::SeqCst);
        let run_pending = Arc::clone(&self.pending);
        let outcome = self.inner.call(move || {
            run_pending.fetch_sub(1, Ordering::SeqCst);
            job()
        });
        if outcome.is_closing() {
            self.pending.fetch_sub(1, Ordering::SeqCst);
        }
        outcome
    }

    /// Callback-origin destroy: marks closing and schedules `final_job` to run
    /// on the engine thread strictly after the active FFI call unwinds.
    pub fn close_deferred(&self, final_job: impl FnOnce() + Send + 'static) -> Dispatch<()> {
        self.inner.close_deferred(final_job)
    }

    /// Synchronous teardown: drains pending cleanups on the engine thread,
    /// runs `final_job` strictly last, and joins (or spawns a reaper when
    /// called from the engine thread itself).
    pub fn close(&self, final_job: impl FnOnce() + Send + 'static) {
        self.inner.close(final_job);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::sync::atomic::AtomicBool;
    use std::thread;

    #[test]
    fn call_runs_on_the_engine_thread_and_returns_the_value() {
        let thread = EngineThread::spawn("op-test-engine");
        let owner = thread::current().id();
        let outcome = thread.call(|| thread::current().id());
        let ran = match outcome {
            Dispatch::Done(id) => id,
            _ => panic!("expected Done"),
        };
        assert_ne!(ran, owner);
        thread.close(|| {});
    }

    #[test]
    fn post_is_fire_and_forget() {
        let thread = EngineThread::spawn("op-test-post");
        let ran = Arc::new(AtomicBool::new(false));
        let flag = ran.clone();
        assert_eq!(
            thread.post(move || flag.store(true, Ordering::SeqCst)),
            Dispatch::Done(())
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !ran.load(Ordering::SeqCst) {
            assert!(std::time::Instant::now() < deadline, "posted job never ran");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        thread.close(move || {
            assert!(
                ran.load(Ordering::SeqCst),
                "posted job must run before teardown"
            );
        });
    }

    #[test]
    fn close_drains_parked_callers_with_closing() {
        let thread = Arc::new(EngineThread::spawn("op-test-drain"));
        let entered = Arc::new(std::sync::Barrier::new(2));
        let gate = Arc::new(std::sync::Barrier::new(2));
        let e = entered.clone();
        let g = gate.clone();
        let gated = thread.clone();
        assert!(matches!(
            gated.post(move || {
                e.wait();
                g.wait();
            }),
            Dispatch::Done(())
        ));
        entered.wait();

        let waiter_thread = thread.clone();
        let waiter = std::thread::spawn(move || waiter_thread.call(|| 42u32));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while thread.queued_jobs() < 1 {
            assert!(
                std::time::Instant::now() < deadline,
                "the call() waiter never enqueued"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        let closer_thread = thread.clone();
        let closed = Arc::new(AtomicBool::new(false));
        let flag = closed.clone();
        let closer = std::thread::spawn(move || {
            closer_thread.close(move || flag.store(true, Ordering::SeqCst))
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !thread.post(|| {}).is_closing() {
            assert!(
                std::time::Instant::now() < deadline,
                "closing never took effect"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        gate.wait();

        match waiter.join().unwrap() {
            Dispatch::Closing => {}
            other => panic!("expected Closing, got {other:?}"),
        }
        closer.join().unwrap();
        assert!(closed.load(Ordering::SeqCst), "final job must run");
    }

    #[test]
    fn call_from_callback_frame_runs_directly() {
        let thread = Arc::new(EngineThread::spawn("op-test-frame"));
        let inner_thread = thread.clone();
        let outcome = thread.call(move || {
            enter_callback_frame();
            let inner = inner_thread.call(|| 7u32);
            exit_callback_frame();
            inner
        });
        assert_eq!(outcome, Dispatch::Done(Dispatch::Done(7)));
        thread.close(|| {});
    }

    #[test]
    fn panicking_call_is_re_raised_on_the_caller() {
        let thread = EngineThread::spawn("op-test-panic");
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            let _ = thread.call(|| -> u32 { panic!("engine job panic") });
        }));
        assert!(outcome.is_err());
        assert_eq!(thread.call(|| 1u32), Dispatch::Done(1));
        thread.close(|| {});
    }
}
