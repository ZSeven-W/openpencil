//! Pure-Rust [`MeasureBackend`] adapter backed by `jian-text`.
//!
//! Bridges `jian_text::JianMeasure` + `jian_text::FontSystem` into
//! `op-pen-loader`'s Strangler-Fig measurement seam (`measure_backend.rs`).
//! Compiled only when the `jian-text-measure` Cargo feature is enabled, with
//! zero C++ / Skia linkage (`jian-text` is pulled with
//! `default-features = false`, omitting glyph rasterization).

use std::rc::Rc;
use std::sync::Arc;

use jian_core::layout::measure::{MeasureBackend, MeasureRequest, MeasureResult};
use jian_text::{FontSystem, JianMeasure};

use crate::measure_backend::{
    install_measure_backend_factory, replace_measure_backend_factory, MeasureBackendFactory,
    MeasureBackendKind, MeasureSeamError,
};

/// Pure-Rust shaping-backed [`MeasureBackend`] powered by `jian-text`.
///
/// Wraps [`jian_text::JianMeasure`] and delegates both text shaping metrics
/// and font-registry generation tracking so `CachingMeasureBackend` and
/// `SceneBuildCache` automatically invalidate on runtime font registration.
pub struct JianTextMeasure {
    inner: JianMeasure,
}

impl JianTextMeasure {
    /// Construct a `JianTextMeasure` backed by the host platform's system fonts
    /// plus any globally registered bundled/imported `jian-text` fonts.
    pub fn new() -> Self {
        Self {
            inner: JianMeasure::new(),
        }
    }

    /// Construct a deterministic `JianTextMeasure` using only registered
    /// bundled/imported `jian-text` fonts (no system font discovery).
    pub fn bundled_only() -> Self {
        Self {
            inner: JianMeasure::bundled_only(),
        }
    }

    /// Construct a `JianTextMeasure` backed by a caller-configured [`FontSystem`].
    pub fn with_font_system(font_system: FontSystem) -> Self {
        Self {
            inner: JianMeasure::with_font_system(font_system),
        }
    }

    /// Access the underlying [`FontSystem`] mutably (for instance-local font
    /// registration or inspection).
    pub fn with_font_system_mut<T>(&self, f: impl FnOnce(&mut FontSystem) -> T) -> T {
        self.inner.with_font_system_mut(f)
    }

    /// Borrow the underlying [`jian_text::JianMeasure`].
    pub fn inner(&self) -> &JianMeasure {
        &self.inner
    }
}

impl Default for JianTextMeasure {
    fn default() -> Self {
        Self::new()
    }
}

impl MeasureBackend for JianTextMeasure {
    fn measure(&self, req: &MeasureRequest<'_>) -> MeasureResult {
        self.inner.measure(req)
    }

    fn font_generation(&self) -> u64 {
        self.inner.font_generation()
    }
}

/// [`MeasureBackendFactory`] that constructs per-thread [`JianTextMeasure`]
/// instances for the process-global measurement seam.
#[derive(Debug, Clone, Copy, Default)]
pub struct JianTextMeasureFactory {
    bundled_only: bool,
}

impl JianTextMeasureFactory {
    /// Create a factory backed by host system fonts plus globally registered
    /// `jian-text` fonts.
    pub const fn new() -> Self {
        Self {
            bundled_only: false,
        }
    }

    /// Create a deterministic factory backed only by registered `jian-text`
    /// fonts (no system font discovery).
    pub const fn bundled_only() -> Self {
        Self { bundled_only: true }
    }
}

impl MeasureBackendFactory for JianTextMeasureFactory {
    fn kind(&self) -> MeasureBackendKind {
        MeasureBackendKind::JianText
    }

    fn create_backend(&self) -> Rc<dyn MeasureBackend> {
        if self.bundled_only {
            Rc::new(JianTextMeasure::bundled_only())
        } else {
            Rc::new(JianTextMeasure::new())
        }
    }

    fn font_generation(&self) -> u64 {
        jian_text::font_generation()
    }
}

/// Install [`JianTextMeasureFactory`] as the process-global measurement backend
/// if no custom factory is already installed.
pub fn install_jian_text_measure_backend() -> Result<(), MeasureSeamError> {
    install_measure_backend_factory(Arc::new(JianTextMeasureFactory::new()))
}

/// Replace any installed measurement backend factory with
/// [`JianTextMeasureFactory`], bumping the seam epoch so thread-local caches
/// immediately switch to `jian-text`.
pub fn use_jian_text_measure_backend() {
    replace_measure_backend_factory(Arc::new(JianTextMeasureFactory::new()));
}

/// Register bundled font blobs with `jian-text`'s global font registry, bumping
/// the font generation so layout and measurement caches pick up the new faces.
pub fn register_bundled_fonts(fonts: Vec<Vec<u8>>) {
    let _ = jian_text::register_bundled_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;
    use jian_core::layout::measure::{FontStyleKind, StyledRun};

    fn single_run<'a>(
        text: &'a str,
        font_size: f32,
        font_weight: u16,
        letter_spacing: f32,
    ) -> [StyledRun<'a>; 1] {
        [StyledRun {
            text,
            font_family: None,
            font_size,
            font_weight,
            font_style: FontStyleKind::Normal,
            letter_spacing,
        }]
    }

    #[test]
    fn jian_text_measure_shapes_latin_cjk_and_wraps() {
        let backend = JianTextMeasure::new();

        let empty = backend.measure(&MeasureRequest {
            runs: &[],
            line_height: 0.0,
            max_width: None,
        });
        assert_eq!(empty.width, 0.0);
        assert_eq!(empty.height, 0.0);
        assert_eq!(empty.line_count, 0);

        let short_runs = single_run("Hello", 16.0, 400, 0.0);
        let long_runs = single_run("Hello OpenPencil pure-Rust typography", 16.0, 400, 0.0);
        let short = backend.measure(&MeasureRequest {
            runs: &short_runs,
            line_height: 0.0,
            max_width: None,
        });
        let long = backend.measure(&MeasureRequest {
            runs: &long_runs,
            line_height: 0.0,
            max_width: None,
        });
        assert!(short.width > 10.0 && long.width > short.width * 3.0);
        assert_eq!(short.line_count, 1);

        let wrapped = backend.measure(&MeasureRequest {
            runs: &long_runs,
            line_height: 1.4,
            max_width: Some(110.0),
        });
        assert!(
            wrapped.line_count >= 2,
            "long text must wrap at max_width=110: {wrapped:?}"
        );
        assert!(wrapped.height > short.height);

        let cjk_runs = single_run("导航已结束，可随时恢复导航", 13.0, 400, 0.0);
        let cjk = backend.measure(&MeasureRequest {
            runs: &cjk_runs,
            line_height: 0.0,
            max_width: None,
        });
        assert!(cjk.width > 80.0, "CJK string must measure wide: {cjk:?}");
        let cjk_wrapped = backend.measure(&MeasureRequest {
            runs: &cjk_runs,
            line_height: 0.0,
            max_width: Some(80.0),
        });
        assert!(
            cjk_wrapped.line_count >= 2 && cjk_wrapped.height > cjk.height,
            "CJK string must wrap under 80px: {cjk_wrapped:?}"
        );
    }

    #[test]
    fn jian_text_factory_reports_kind_and_builds_measure_backend() {
        let factory = JianTextMeasureFactory::new();
        assert_eq!(factory.kind(), MeasureBackendKind::JianText);
        assert_eq!(factory.font_generation(), jian_text::font_generation());

        let backend = factory.create_backend();
        let runs = single_run("Factory check", 16.0, 600, 0.5);
        let measured = backend.measure(&MeasureRequest {
            runs: &runs,
            line_height: 1.2,
            max_width: None,
        });
        assert!(measured.width > 20.0 && measured.height > 10.0);
        assert_eq!(measured.line_count, 1);
    }
}
