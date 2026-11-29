//! The shipped scene-template documents, daemon routes, and runtime loader.
//!
//! Split out of `scene_template_catalog.rs` (pure code motion) so the
//! catalogue spine stays under the 800-line cap as the library grows: these
//! two tables gain a line per template, the parser and scene enum do not.
//! Re-exported from the spine, so every import path is unchanged.

use std::sync::{Arc, Mutex, OnceLock};

/// On-demand runtime template document loader callback.
///
/// Receives a shipped template id (e.g. `"slide-deck"`) and returns UTF-8 `.op`
/// JSON bytes read from a platform asset bundle (such as HarmonyOS HAP
/// `rawfile/scene_templates/<id>.op`).
pub type SceneTemplateLoader = Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// Hard cap on a single runtime-loaded template document (16 MiB).
const MAX_EXTERNAL_TEMPLATE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Default)]
struct ExternalTemplateConfig {
    loader: Option<SceneTemplateLoader>,
    #[cfg(not(target_arch = "wasm32"))]
    dir: Option<std::path::PathBuf>,
}

fn external_config() -> &'static Mutex<ExternalTemplateConfig> {
    static CONFIG: OnceLock<Mutex<ExternalTemplateConfig>> = OnceLock::new();
    CONFIG.get_or_init(|| Mutex::new(ExternalTemplateConfig::default()))
}

/// Whether shipped scene-template `.op` documents are compiled into `.rodata`
/// for this build (`embedded-templates` feature on non-`wasm32`, non-`ohos`).
pub const fn templates_embedded() -> bool {
    cfg!(all(
        feature = "embedded-templates",
        not(target_arch = "wasm32"),
        not(target_env = "ohos")
    ))
}

/// Register a process-global on-demand template loader callback used whenever
/// templates are externalized (HarmonyOS `rawfile`, `--no-default-features`,
/// or explicit runtime lookup).
pub fn register_scene_template_loader(loader: SceneTemplateLoader) {
    let mut cfg = external_config()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    cfg.loader = Some(loader);
}

/// Clear any previously registered runtime template loader callback.
pub fn clear_scene_template_loader() {
    let mut cfg = external_config()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    cfg.loader = None;
}

/// Configure a filesystem directory containing `<template_id>.op` files for
/// on-demand loading on non-`wasm32` targets (e.g. mobile `asset_base/scene_templates`).
#[cfg(not(target_arch = "wasm32"))]
pub fn configure_scene_template_dir(dir: std::path::PathBuf) {
    let mut cfg = external_config()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    cfg.dir = Some(dir);
}

/// Install a shipped template document's UTF-8 `.op` bytes into the runtime
/// asset registry (`web_assets`). Returns `false` if `template_id` is unknown,
/// oversized, not valid UTF-8, or already installed.
pub fn install_scene_template_document(template_id: &str, bytes: Vec<u8>) -> bool {
    let Some(route) = scene_template_document_route(template_id) else {
        return false;
    };
    if bytes.is_empty() || bytes.len() > MAX_EXTERNAL_TEMPLATE_BYTES {
        return false;
    }
    if std::str::from_utf8(&bytes).is_err() {
        return false;
    }
    crate::web_assets::install(route, bytes)
}

/// Resolve a shipped template document from the runtime asset registry,
/// registered loader callback, or configured template directory.
pub fn load_external_template_document(template_id: &str) -> Option<&'static str> {
    let route = scene_template_document_route(template_id)?;
    if let Some(cached) = crate::web_assets::installed_str(route) {
        return Some(cached);
    }

    let (loader, dir) = {
        let cfg = external_config()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        #[cfg(not(target_arch = "wasm32"))]
        let dir = cfg.dir.clone();
        #[cfg(target_arch = "wasm32")]
        let dir: Option<()> = None;
        (cfg.loader.clone(), dir)
    };

    if let Some(loader) = loader {
        if let Some(bytes) = loader(template_id) {
            if !bytes.is_empty()
                && bytes.len() <= MAX_EXTERNAL_TEMPLATE_BYTES
                && std::str::from_utf8(&bytes).is_ok()
            {
                let _ = crate::web_assets::install(route, bytes);
                return crate::web_assets::installed_str(route);
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    if let Some(dir) = dir {
        let path = dir.join(format!("{template_id}.op"));
        if let Ok(meta) = std::fs::metadata(&path) {
            if meta.is_file() && (meta.len() as usize) <= MAX_EXTERNAL_TEMPLATE_BYTES {
                if let Ok(bytes) = std::fs::read(&path) {
                    if !bytes.is_empty() && std::str::from_utf8(&bytes).is_ok() {
                        let _ = crate::web_assets::install(route, bytes);
                        return crate::web_assets::installed_str(route);
                    }
                }
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = dir;

    #[cfg(all(test, not(target_arch = "wasm32")))]
    {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/scene_templates")
            .join(format!("{template_id}.op"));
        if let Ok(bytes) = std::fs::read(&path) {
            if !bytes.is_empty() && std::str::from_utf8(&bytes).is_ok() {
                let _ = crate::web_assets::install(route, bytes);
                return crate::web_assets::installed_str(route);
            }
        }
    }

    None
}

/// The shipped documents.
///
/// Embedded on desktop/iOS/Android when `embedded-templates` is enabled so
/// opening a template needs no filesystem. NOT embedded on `wasm32`, on
/// HarmonyOS (`target_env = "ohos"`), or when `--no-default-features` disables
/// `embedded-templates`: there the ~7.9 MiB of JSON is loaded on demand via
/// [`load_external_template_document`] (`web_assets` cache, registered loader
/// callback, or configured `scene_templates/` asset directory).
macro_rules! template_document {
    ($file:literal) => {{
        #[cfg(all(
            feature = "embedded-templates",
            not(target_arch = "wasm32"),
            not(target_env = "ohos")
        ))]
        {
            Some(include_str!(concat!(
                "../assets/scene_templates/",
                $file,
                ".op"
            )))
        }
        #[cfg(not(all(
            feature = "embedded-templates",
            not(target_arch = "wasm32"),
            not(target_env = "ohos")
        )))]
        {
            $crate::scene_template_catalog::load_external_template_document($file)
        }
    }};
}

/// Daemon route carrying a template's document.
///
/// `None` for an unknown id. Always present for a shipped template on both
/// platforms — native simply has no use for it, because its bytes are already
/// in the binary.
pub fn scene_template_document_route(template_id: &str) -> Option<&'static str> {
    macro_rules! route {
        ($file:literal) => {
            Some(concat!(
                "/pkg/assets/",
                "scene_templates",
                "/",
                $file,
                ".op"
            ))
        };
    }
    match template_id {
        "screenshot-tutorial" => route!("screenshot-tutorial"),
        "knowledge-carousel" => route!("knowledge-carousel"),
        "before-after" => route!("before-after"),
        "slide-deck" => route!("slide-deck"),
        "knowledge-card-vertical" => route!("knowledge-card-vertical"),
        "knowledge-card-square" => route!("knowledge-card-square"),
        "pitch-deck-dark" => route!("pitch-deck-dark"),
        "lecture-deck-light" => route!("lecture-deck-light"),
        "minimal-keynote" => route!("minimal-keynote"),
        "gradient-tech" => route!("gradient-tech"),
        "saas-landing-orange" => route!("saas-landing-orange"),
        "product-landing-light" => route!("product-landing-light"),
        "punch-quote-card" => route!("punch-quote-card"),
        "journal-checklist-card" => route!("journal-checklist-card"),
        "data-report-infographic" => route!("data-report-infographic"),
        "steps-flow-infographic" => route!("steps-flow-infographic"),
        "event-poster-deck" => route!("event-poster-deck"),
        "pitfall-list-infographic" => route!("pitfall-list-infographic"),
        "spine-culture-card" => route!("spine-culture-card"),
        "metric-single-card" => route!("metric-single-card"),
        "quote-frame-card" => route!("quote-frame-card"),
        "daily-sign-card" => route!("daily-sign-card"),
        "price-tier-card" => route!("price-tier-card"),
        "notice-board-card" => route!("notice-board-card"),
        "milestone-timeline-infographic" => route!("milestone-timeline-infographic"),
        "concept-contrast-infographic" => route!("concept-contrast-infographic"),
        "ranking-board-infographic" => route!("ranking-board-infographic"),
        "faq-thread-infographic" => route!("faq-thread-infographic"),
        "data-story-infographic" => route!("data-story-infographic"),
        "challenge-tracker-infographic" => route!("challenge-tracker-infographic"),
        "ecosystem-map-infographic" => route!("ecosystem-map-infographic"),
        "do-dont-comparison" => route!("do-dont-comparison"),
        "myth-truth-comparison" => route!("myth-truth-comparison"),
        "pricing-tiers-comparison" => route!("pricing-tiers-comparison"),
        "scenario-guide-comparison" => route!("scenario-guide-comparison"),
        "spec-table-comparison" => route!("spec-table-comparison"),
        "three-way-comparison" => route!("three-way-comparison"),
        "time-shift-comparison" => route!("time-shift-comparison"),
        "tradeoff-scale-comparison" => route!("tradeoff-scale-comparison"),
        "version-diff-comparison" => route!("version-diff-comparison"),
        "app-onboarding-triptych" => route!("app-onboarding-triptych"),
        "diy-blueprint-guide" => route!("diy-blueprint-guide"),
        "photo-composition-tutorial" => route!("photo-composition-tutorial"),
        "recipe-four-step" => route!("recipe-four-step"),
        "skincare-routine-cards" => route!("skincare-routine-cards"),
        "software-step-tutorial" => route!("software-step-tutorial"),
        "storage-makeover-steps" => route!("storage-makeover-steps"),
        "weekly-report-lesson" => route!("weekly-report-lesson"),
        "workout-breakdown-guide" => route!("workout-breakdown-guide"),
        "bookreview-silk-carousel" => route!("bookreview-silk-carousel"),
        "cityguide-film-carousel" => route!("cityguide-film-carousel"),
        "datareport-grid-carousel" => route!("datareport-grid-carousel"),
        "opinion-longform-carousel" => route!("opinion-longform-carousel"),
        "qa-chalkboard-carousel" => route!("qa-chalkboard-carousel"),
        "story-night-carousel" => route!("story-night-carousel"),
        "toolkit-notebook-carousel" => route!("toolkit-notebook-carousel"),
        "tutorial-journal-carousel" => route!("tutorial-journal-carousel"),
        "yearreview-mineral-carousel" => route!("yearreview-mineral-carousel"),
        "sounding-navy-deck" => route!("sounding-navy-deck"),
        "tidemark-slate-deck" => route!("tidemark-slate-deck"),
        "banxin-rule-deck" => route!("banxin-rule-deck"),
        "gridpaper-graphite-deck" => route!("gridpaper-graphite-deck"),
        "dossier-linen-deck" => route!("dossier-linen-deck"),
        "ledger-tick-deck" => route!("ledger-tick-deck"),
        "ai-support-pitch-deck" => route!("ai-support-pitch-deck"),
        "quarterly-review-deck" => route!("quarterly-review-deck"),
        "quicksort-lecture-deck" => route!("quicksort-lecture-deck"),
        "brand-concept-sheet" => route!("brand-concept-sheet"),
        "logo-qa-board" => route!("logo-qa-board"),
        "event-invitation-card" => route!("event-invitation-card"),
        "livestream-teaser-card" => route!("livestream-teaser-card"),
        "hiring-poster-card" => route!("hiring-poster-card"),
        "course-enroll-card" => route!("course-enroll-card"),
        "conference-agenda-card" => route!("conference-agenda-card"),
        "product-launch-card" => route!("product-launch-card"),
        "annual-report-card" => route!("annual-report-card"),
        "music-fest-poster-card" => route!("music-fest-poster-card"),
        "book-club-invite-card" => route!("book-club-invite-card"),
        "compound-effect-card" => route!("compound-effect-card"),
        "analytics-metric-card" => route!("analytics-metric-card"),
        "coffee-order-app" => route!("coffee-order-app"),
        "budget-ledger-app" => route!("budget-ledger-app"),
        "habit-fitness-app" => route!("habit-fitness-app"),
        "coffee-counter-desktop" => route!("coffee-counter-desktop"),
        "sales-dashboard-web" => route!("sales-dashboard-web"),
        "onboarding-training-deck" => route!("onboarding-training-deck"),
        "research-findings-deck" => route!("research-findings-deck"),
        "daybreak-coffee-site" => route!("daybreak-coffee-site"),
        "openpencil-intro-deck" => route!("openpencil-intro-deck"),
        "openpencil-intro-deck-43" => route!("openpencil-intro-deck-43"),
        "coffee-world-carousel" => route!("coffee-world-carousel"),
        "focus-mode-tutorial" => route!("focus-mode-tutorial"),
        "weekly-review-infographic" => route!("weekly-review-infographic"),
        "idea-to-publish-flow" => route!("idea-to-publish-flow"),
        "blank-vs-example-contrast" => route!("blank-vs-example-contrast"),
        "city-music-fest-poster" => route!("city-music-fest-poster"),
        _ => None,
    }
}

/// Return the document JSON for a template id.
///
/// The match is exhaustive over what ships; [`super::scene_template_catalogue`]
/// verifies every catalogue entry resolves here on native, so a template added
/// to the TOML without its document fails at first use rather than presenting a
/// card that does nothing when clicked.
///
/// On `wasm32` a `None` for a SHIPPED id means "not fetched yet" rather than
/// "no such template" — callers there must distinguish the two through
/// [`scene_template_document_route`], which answers for the id alone.
pub fn scene_template_document(template_id: &str) -> Option<&'static str> {
    match template_id {
        "screenshot-tutorial" => template_document!("screenshot-tutorial"),
        "knowledge-carousel" => template_document!("knowledge-carousel"),
        "before-after" => template_document!("before-after"),
        "slide-deck" => template_document!("slide-deck"),
        "knowledge-card-vertical" => template_document!("knowledge-card-vertical"),
        "knowledge-card-square" => template_document!("knowledge-card-square"),
        "pitch-deck-dark" => template_document!("pitch-deck-dark"),
        "lecture-deck-light" => template_document!("lecture-deck-light"),
        "minimal-keynote" => template_document!("minimal-keynote"),
        "gradient-tech" => template_document!("gradient-tech"),
        "saas-landing-orange" => template_document!("saas-landing-orange"),
        "product-landing-light" => template_document!("product-landing-light"),
        "punch-quote-card" => template_document!("punch-quote-card"),
        "journal-checklist-card" => template_document!("journal-checklist-card"),
        "data-report-infographic" => template_document!("data-report-infographic"),
        "steps-flow-infographic" => template_document!("steps-flow-infographic"),
        "event-poster-deck" => template_document!("event-poster-deck"),
        "pitfall-list-infographic" => template_document!("pitfall-list-infographic"),
        "spine-culture-card" => template_document!("spine-culture-card"),
        "metric-single-card" => template_document!("metric-single-card"),
        "quote-frame-card" => template_document!("quote-frame-card"),
        "daily-sign-card" => template_document!("daily-sign-card"),
        "price-tier-card" => template_document!("price-tier-card"),
        "notice-board-card" => template_document!("notice-board-card"),
        "milestone-timeline-infographic" => template_document!("milestone-timeline-infographic"),
        "concept-contrast-infographic" => template_document!("concept-contrast-infographic"),
        "ranking-board-infographic" => template_document!("ranking-board-infographic"),
        "faq-thread-infographic" => template_document!("faq-thread-infographic"),
        "data-story-infographic" => template_document!("data-story-infographic"),
        "challenge-tracker-infographic" => template_document!("challenge-tracker-infographic"),
        "ecosystem-map-infographic" => template_document!("ecosystem-map-infographic"),
        "do-dont-comparison" => template_document!("do-dont-comparison"),
        "myth-truth-comparison" => template_document!("myth-truth-comparison"),
        "pricing-tiers-comparison" => template_document!("pricing-tiers-comparison"),
        "scenario-guide-comparison" => template_document!("scenario-guide-comparison"),
        "spec-table-comparison" => template_document!("spec-table-comparison"),
        "three-way-comparison" => template_document!("three-way-comparison"),
        "time-shift-comparison" => template_document!("time-shift-comparison"),
        "tradeoff-scale-comparison" => template_document!("tradeoff-scale-comparison"),
        "version-diff-comparison" => template_document!("version-diff-comparison"),
        "app-onboarding-triptych" => template_document!("app-onboarding-triptych"),
        "diy-blueprint-guide" => template_document!("diy-blueprint-guide"),
        "photo-composition-tutorial" => template_document!("photo-composition-tutorial"),
        "recipe-four-step" => template_document!("recipe-four-step"),
        "skincare-routine-cards" => template_document!("skincare-routine-cards"),
        "software-step-tutorial" => template_document!("software-step-tutorial"),
        "storage-makeover-steps" => template_document!("storage-makeover-steps"),
        "weekly-report-lesson" => template_document!("weekly-report-lesson"),
        "workout-breakdown-guide" => template_document!("workout-breakdown-guide"),
        "bookreview-silk-carousel" => template_document!("bookreview-silk-carousel"),
        "cityguide-film-carousel" => template_document!("cityguide-film-carousel"),
        "datareport-grid-carousel" => template_document!("datareport-grid-carousel"),
        "opinion-longform-carousel" => template_document!("opinion-longform-carousel"),
        "qa-chalkboard-carousel" => template_document!("qa-chalkboard-carousel"),
        "story-night-carousel" => template_document!("story-night-carousel"),
        "toolkit-notebook-carousel" => template_document!("toolkit-notebook-carousel"),
        "tutorial-journal-carousel" => template_document!("tutorial-journal-carousel"),
        "yearreview-mineral-carousel" => template_document!("yearreview-mineral-carousel"),
        "sounding-navy-deck" => template_document!("sounding-navy-deck"),
        "tidemark-slate-deck" => template_document!("tidemark-slate-deck"),
        "banxin-rule-deck" => template_document!("banxin-rule-deck"),
        "gridpaper-graphite-deck" => template_document!("gridpaper-graphite-deck"),
        "dossier-linen-deck" => template_document!("dossier-linen-deck"),
        "ledger-tick-deck" => template_document!("ledger-tick-deck"),
        "ai-support-pitch-deck" => template_document!("ai-support-pitch-deck"),
        "quarterly-review-deck" => template_document!("quarterly-review-deck"),
        "quicksort-lecture-deck" => template_document!("quicksort-lecture-deck"),
        "brand-concept-sheet" => template_document!("brand-concept-sheet"),
        "logo-qa-board" => template_document!("logo-qa-board"),
        "event-invitation-card" => template_document!("event-invitation-card"),
        "livestream-teaser-card" => template_document!("livestream-teaser-card"),
        "hiring-poster-card" => template_document!("hiring-poster-card"),
        "course-enroll-card" => template_document!("course-enroll-card"),
        "conference-agenda-card" => template_document!("conference-agenda-card"),
        "product-launch-card" => template_document!("product-launch-card"),
        "annual-report-card" => template_document!("annual-report-card"),
        "music-fest-poster-card" => template_document!("music-fest-poster-card"),
        "book-club-invite-card" => template_document!("book-club-invite-card"),
        "compound-effect-card" => template_document!("compound-effect-card"),
        "analytics-metric-card" => template_document!("analytics-metric-card"),
        "coffee-order-app" => template_document!("coffee-order-app"),
        "budget-ledger-app" => template_document!("budget-ledger-app"),
        "habit-fitness-app" => template_document!("habit-fitness-app"),
        "coffee-counter-desktop" => template_document!("coffee-counter-desktop"),
        "sales-dashboard-web" => template_document!("sales-dashboard-web"),
        "onboarding-training-deck" => template_document!("onboarding-training-deck"),
        "research-findings-deck" => template_document!("research-findings-deck"),
        "daybreak-coffee-site" => template_document!("daybreak-coffee-site"),
        "openpencil-intro-deck" => template_document!("openpencil-intro-deck"),
        "openpencil-intro-deck-43" => template_document!("openpencil-intro-deck-43"),
        "coffee-world-carousel" => template_document!("coffee-world-carousel"),
        "focus-mode-tutorial" => template_document!("focus-mode-tutorial"),
        "weekly-review-infographic" => template_document!("weekly-review-infographic"),
        "idea-to-publish-flow" => template_document!("idea-to-publish-flow"),
        "blank-vs-example-contrast" => template_document!("blank-vs-example-contrast"),
        "city-music-fest-poster" => template_document!("city-music-fest-poster"),
        _ => None,
    }
}

#[cfg(test)]
mod external_loader_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn install_rejects_unknown_id_and_invalid_utf8() {
        assert!(!install_scene_template_document(
            "nonexistent-template-id",
            b"{}".to_vec()
        ));
        assert!(!install_scene_template_document(
            "daily-sign-card",
            vec![0xff, 0xfe]
        ));
        assert!(!install_scene_template_document(
            "daily-sign-card",
            Vec::new()
        ));
    }

    #[test]
    fn external_loader_fetches_once_and_caches_in_web_assets() {
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        register_scene_template_loader(Arc::new(move |id| {
            counter.fetch_add(1, Ordering::SeqCst);
            (id == "price-tier-card").then(|| br#"{"version":"1.0.0","children":[]}"#.to_vec())
        }));

        let first = load_external_template_document("price-tier-card").expect("loaded");
        let second = load_external_template_document("price-tier-card").expect("cached");
        assert_eq!(first, second);
        assert!(
            calls.load(Ordering::SeqCst) <= 1,
            "second lookup must hit the cached web_assets registry"
        );
        clear_scene_template_loader();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn external_dir_loader_reads_real_template_file_from_disk() {
        clear_scene_template_loader();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/scene_templates");
        configure_scene_template_dir(dir);
        let doc = load_external_template_document("notice-board-card").expect("disk template");
        assert!(doc.contains("\"version\""));
    }
}
