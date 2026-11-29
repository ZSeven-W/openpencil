//! Engine-handle registry delegating to [`jian_platform::HandleRegistry`].
//!
//! Handles are monotonic non-reused `i64` ids (`>= 1`; `0` is [`HANDLE_FAILURE`]).
//! Destroyed engines remain tombstoned so post-teardown `last_error(handle)`
//! stays readable without risking ABA reuse.

use std::sync::atomic::{AtomicI64, Ordering};

pub use jian_platform::registry::HANDLE_FAILURE;

/// Tombstoning handle table shared by `op-engine-jni` (Android) and
/// `op-engine-napi` (HarmonyOS).
pub struct Registry<T> {
    inner: jian_platform::HandleRegistry<T>,
    max_issued: AtomicI64,
}

impl<T> Default for Registry<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Registry<T> {
    pub fn new() -> Self {
        Self {
            inner: jian_platform::HandleRegistry::new(),
            max_issued: AtomicI64::new(0),
        }
    }

    /// Registers a live engine, returning its monotonic handle (`>= 1`).
    pub fn insert(&self, payload: T) -> i64 {
        let id = self.inner.insert(payload);
        self.max_issued.fetch_max(id, Ordering::SeqCst);
        id
    }

    /// Runs `f` against the live payload, or `None` for unknown/tombstoned handles.
    pub fn with<R>(&self, handle: i64, f: impl FnOnce(&T) -> R) -> Option<R> {
        self.inner.with(handle, f)
    }

    /// Runs `f` against the live payload with mutable access, or `None`.
    pub fn with_mut<R>(&self, handle: i64, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        self.inner.with_mut(handle, f)
    }

    /// Records the last error text for a handle.
    pub fn set_error(&self, handle: i64, message: impl Into<String>) {
        self.inner.set_error(handle, message);
    }

    /// The last error text for a previously issued handle (`None` for never-issued ids).
    pub fn error(&self, handle: i64) -> Option<String> {
        if handle <= HANDLE_FAILURE || handle > self.max_issued.load(Ordering::SeqCst) {
            return None;
        }
        Some(self.inner.last_error(handle))
    }

    /// Error text from the last create failure (`HANDLE_FAILURE`).
    pub fn create_error(&self) -> String {
        self.inner.last_error(HANDLE_FAILURE)
    }

    /// Records the create failure text.
    pub fn set_create_error(&self, message: impl Into<String>) {
        self.inner.set_create_error(message);
    }

    /// Tombstones a live engine while keeping its error text readable.
    pub fn remove(&self, handle: i64) {
        let _ = self.inner.take(handle);
    }

    /// Removes a live engine record for teardown, returning its payload.
    pub fn take(&self, handle: i64) -> Option<T> {
        self.inner.take(handle)
    }

    /// The last error text for `handle` (`HANDLE_FAILURE` reads the create error).
    pub fn last_error(&self, handle: i64) -> String {
        self.inner.last_error(handle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_are_monotonic_and_never_reused() {
        let registry = Registry::new();
        let a = registry.insert(10u32);
        let b = registry.insert(20u32);
        assert!(a >= 1 && b > a);
        registry.remove(a);
        assert_eq!(registry.with(a, |v| *v), None);
        let c = registry.insert(30u32);
        assert!(c > b);
    }

    #[test]
    fn with_and_with_mut_see_live_payloads_only() {
        let registry = Registry::new();
        let handle = registry.insert(vec![1, 2, 3]);
        assert_eq!(registry.with(handle, |v| v.len()), Some(3));
        registry.with_mut(handle, |v| v.push(4));
        assert_eq!(registry.with(handle, |v| v.len()), Some(4));
        registry.remove(handle);
        assert_eq!(registry.with(handle, |v| v.len()), None);
        assert_eq!(registry.with(999, |v| v.len()), None);
    }

    #[test]
    fn errors_outlive_payloads_and_creates() {
        let registry = Registry::new();
        registry.set_create_error("bad document");
        assert_eq!(registry.create_error(), "bad document");

        let handle = registry.insert(1u32);
        registry.set_error(handle, "gpu failure");
        assert_eq!(registry.error(handle).as_deref(), Some("gpu failure"));
        registry.remove(handle);
        assert_eq!(registry.error(handle).as_deref(), Some("gpu failure"));
        assert_eq!(registry.error(999), None);
    }
}
