//! Text-measurement backend seam for `op-pen-loader`.
//!
//! Defaults to pure-Rust `jian-text` (`JianMeasure`, enabled by the default
//! `jian-text-measure` Cargo feature) while providing a [`MeasureBackendFactory`]
//! registration seam for host-configured or test measurement backends.
//!
//! Thread-local layout caches watch an atomic seam epoch alongside the font
//! registry generation, so installing or clearing a factory invalidates cached
//! backend handles and memoized measurements immediately.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use jian_core::layout::measure::MeasureBackend;

use crate::measure_cache::CachingMeasureBackend;

/// Identifies which text-measurement implementation backs flex layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureBackendKind {
    /// Pure-Rust `jian-text` (`parley` + `fontique` + `skrifa`) shaper.
    JianText,
    /// Zero-dependency heuristic estimator (`jian_core::layout::measure::default_backend`).
    Estimate,
    /// Caller-supplied custom or test measurement backend.
    Custom,
}

/// Structured error returned by [`install_measure_backend_factory`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MeasureSeamError {
    /// A custom factory is already installed; call [`replace_measure_backend_factory`]
    /// if an explicit override is intended.
    AlreadyInstalled { current: MeasureBackendKind },
}

impl fmt::Display for MeasureSeamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyInstalled { current } => {
                write!(
                    f,
                    "measure backend factory already installed (active: {current:?})"
                )
            }
        }
    }
}

impl std::error::Error for MeasureSeamError {}

/// Factory injected at host startup to supply a per-thread [`MeasureBackend`]
/// (e.g. `jian_text::JianMeasure` / `JianTextMeasure`) with zero C++ deps.
pub trait MeasureBackendFactory: Send + Sync {
    /// Logical kind reported by [`active_measure_backend_kind`].
    fn kind(&self) -> MeasureBackendKind;

    /// Constructs a fresh per-thread backend instance. `op-pen-loader` wraps
    /// the returned backend in [`CachingMeasureBackend`] automatically.
    fn create_backend(&self) -> Rc<dyn MeasureBackend>;

    /// Monotonic font-registry generation used to invalidate memoized
    /// measurements and scene caches when fonts are added or removed.
    fn font_generation(&self) -> u64 {
        0
    }
}

static INSTALLED_FACTORY: RwLock<Option<Arc<dyn MeasureBackendFactory>>> = RwLock::new(None);
static SEAM_EPOCH: AtomicU64 = AtomicU64::new(0);

struct CachedThreadBackend {
    epoch: u64,
    backend: Rc<dyn MeasureBackend>,
}

thread_local! {
    static THREAD_MEASURE_BACKEND: RefCell<Option<CachedThreadBackend>> = const { RefCell::new(None) };
}

/// Installs a process-global [`MeasureBackendFactory`] if none is installed yet.
pub fn install_measure_backend_factory(
    factory: Arc<dyn MeasureBackendFactory>,
) -> Result<(), MeasureSeamError> {
    let mut guard = INSTALLED_FACTORY
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(existing) = guard.as_ref() {
        return Err(MeasureSeamError::AlreadyInstalled {
            current: existing.kind(),
        });
    }
    *guard = Some(factory);
    SEAM_EPOCH.fetch_add(1, Ordering::AcqRel);
    Ok(())
}

/// Replaces any installed [`MeasureBackendFactory`] and bumps the seam epoch.
pub fn replace_measure_backend_factory(factory: Arc<dyn MeasureBackendFactory>) {
    let mut guard = INSTALLED_FACTORY
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *guard = Some(factory);
    SEAM_EPOCH.fetch_add(1, Ordering::AcqRel);
}

/// Clears any installed [`MeasureBackendFactory`], reverting to the compiled
/// default (`JianText` under `jian-text-measure`, else `Estimate`).
pub fn clear_measure_backend_factory() {
    let mut guard = INSTALLED_FACTORY
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if guard.take().is_some() {
        SEAM_EPOCH.fetch_add(1, Ordering::AcqRel);
    }
}

/// Returns the active [`MeasureBackendKind`] for the current process.
pub fn active_measure_backend_kind() -> MeasureBackendKind {
    let guard = INSTALLED_FACTORY
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(factory) = guard.as_ref() {
        return factory.kind();
    }
    default_compiled_kind()
}

/// Returns the thread-local memoized [`MeasureBackend`] selected by the seam.
pub fn layout_measure_backend() -> Rc<dyn MeasureBackend> {
    let current_epoch = SEAM_EPOCH.load(Ordering::Acquire);
    THREAD_MEASURE_BACKEND.with(|cell| {
        let mut slot = cell.borrow_mut();
        if let Some(entry) = slot.as_ref() {
            if entry.epoch == current_epoch {
                return Rc::clone(&entry.backend);
            }
        }
        let backend = build_measure_backend();
        *slot = Some(CachedThreadBackend {
            epoch: current_epoch,
            backend: Rc::clone(&backend),
        });
        backend
    })
}

/// Process-global font + seam generation observed by [`CachingMeasureBackend`]
/// and `SceneBuildCache` to drop stale layout entries.
pub(crate) fn current_font_generation() -> u64 {
    let epoch = SEAM_EPOCH.load(Ordering::Acquire);
    let factory_gen = {
        let guard = INSTALLED_FACTORY
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.as_ref().map(|factory| factory.font_generation())
    };
    let font_gen = factory_gen.unwrap_or_else(default_font_generation);
    epoch.wrapping_mul(1_000_003).wrapping_add(font_gen)
}

fn build_measure_backend() -> Rc<dyn MeasureBackend> {
    let factory = {
        let guard = INSTALLED_FACTORY
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.clone()
    };
    if let Some(factory) = factory {
        return Rc::new(CachingMeasureBackend::new(factory.create_backend()));
    }
    default_measure_backend()
}

#[cfg(feature = "jian-text-measure")]
fn default_compiled_kind() -> MeasureBackendKind {
    MeasureBackendKind::JianText
}

#[cfg(not(feature = "jian-text-measure"))]
fn default_compiled_kind() -> MeasureBackendKind {
    MeasureBackendKind::Estimate
}

#[cfg(feature = "jian-text-measure")]
fn default_font_generation() -> u64 {
    jian_text::font_generation()
}

#[cfg(not(feature = "jian-text-measure"))]
fn default_font_generation() -> u64 {
    0
}

#[cfg(feature = "jian-text-measure")]
fn default_measure_backend() -> Rc<dyn MeasureBackend> {
    Rc::new(CachingMeasureBackend::new(Rc::new(
        crate::jian_text_measure::JianTextMeasure::new(),
    )))
}

#[cfg(not(feature = "jian-text-measure"))]
fn default_measure_backend() -> Rc<dyn MeasureBackend> {
    jian_core::layout::measure::default_backend()
}

#[cfg(test)]
static SEAM_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
pub(crate) fn seam_test_lock() -> std::sync::MutexGuard<'static, ()> {
    SEAM_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jian_core::layout::measure::{FontStyleKind, MeasureRequest, MeasureResult, StyledRun};
    use std::sync::atomic::AtomicUsize;

    struct StubJianTextFactory {
        calls: Arc<AtomicUsize>,
        font_gen: Arc<AtomicU64>,
    }

    struct StubMeasure {
        calls: Arc<AtomicUsize>,
    }

    impl MeasureBackend for StubMeasure {
        fn measure(&self, req: &MeasureRequest<'_>) -> MeasureResult {
            self.calls.fetch_add(1, Ordering::Relaxed);
            let chars: usize = req.runs.iter().map(|r| r.text.chars().count()).sum();
            MeasureResult {
                width: chars as f32 * 9.0,
                height: 18.0,
                line_count: 1,
                baseline: 14.0,
            }
        }
    }

    impl MeasureBackendFactory for StubJianTextFactory {
        fn kind(&self) -> MeasureBackendKind {
            MeasureBackendKind::JianText
        }

        fn create_backend(&self) -> Rc<dyn MeasureBackend> {
            Rc::new(StubMeasure {
                calls: Arc::clone(&self.calls),
            })
        }

        fn font_generation(&self) -> u64 {
            self.font_gen.load(Ordering::Acquire)
        }
    }

    #[test]
    fn seam_injects_caches_invalidates_and_restores_default_backend() {
        let _guard = seam_test_lock();
        clear_measure_backend_factory();

        let expected_default = if cfg!(feature = "jian-text-measure") {
            MeasureBackendKind::JianText
        } else {
            MeasureBackendKind::Estimate
        };
        assert_eq!(active_measure_backend_kind(), expected_default);

        let calls = Arc::new(AtomicUsize::new(0));
        let font_gen = Arc::new(AtomicU64::new(1));
        let factory = Arc::new(StubJianTextFactory {
            calls: Arc::clone(&calls),
            font_gen: Arc::clone(&font_gen),
        });
        install_measure_backend_factory(Arc::clone(&factory) as Arc<dyn MeasureBackendFactory>)
            .expect("first install succeeds");
        assert!(matches!(
            install_measure_backend_factory(factory as Arc<dyn MeasureBackendFactory>),
            Err(MeasureSeamError::AlreadyInstalled {
                current: MeasureBackendKind::JianText
            })
        ));
        assert_eq!(active_measure_backend_kind(), MeasureBackendKind::JianText);

        let backend = layout_measure_backend();
        let runs = [StyledRun {
            text: "ABCD",
            font_family: None,
            font_size: 16.0,
            font_weight: 400,
            font_style: FontStyleKind::Normal,
            letter_spacing: 0.0,
        }];
        let req = MeasureRequest {
            runs: &runs,
            line_height: 0.0,
            max_width: None,
        };
        assert_eq!(backend.measure(&req).width, 36.0);
        assert_eq!(backend.measure(&req).width, 36.0);
        assert_eq!(
            calls.load(Ordering::Relaxed),
            1,
            "injected factory must be wrapped in CachingMeasureBackend"
        );

        // Bumping the factory's font generation invalidates the memoized entry.
        font_gen.fetch_add(1, Ordering::AcqRel);
        assert_eq!(backend.measure(&req).width, 36.0);
        assert_eq!(calls.load(Ordering::Relaxed), 2);

        clear_measure_backend_factory();
        assert_eq!(active_measure_backend_kind(), expected_default);
    }
}
