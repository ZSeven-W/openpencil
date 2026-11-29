//! Runtime preview-asset loader and feature gate for shipped preview JPEGs.
//!
//! Mirrors `op_editor_core::scene_template_catalog`'s `embedded-templates`
//! pattern:
//! - Desktop/iOS/Android builds with default feature `embedded-previews`
//!   compile the ~6.9 MiB of preview JPEGs (`scene_template_previews/` and
//!   `prompt_center_previews/`) into `.rodata` via `include_bytes!`.
//! - `wasm32`, HarmonyOS (`target_env = "ohos"`), and `--no-default-features`
//!   builds omit all `include_bytes!` preview blobs from `.rodata` and resolve
//!   them lazily through [`load_external_preview_bytes`], consulting:
//!   1. `op_editor_core::web_assets` in-memory cache,
//!   2. a registered process-global [`PreviewAssetLoader`] callback
//!      (e.g. HarmonyOS HAP `rawfile/<relative_path>`),
//!   3. a configured filesystem root directory ([`configure_preview_dir`])
//!      containing `scene_template_previews/<id>.jpg` and
//!      `prompt_center_previews/<id>.jpg`.

use std::sync::{Arc, Mutex, OnceLock};

use op_editor_core::prompt_center_catalog::prompt_catalogue;
use op_editor_core::scene_template_catalog::scene_template_document_route;
use op_editor_core::web_assets::{self, WEB_ASSET_ROUTE_PREFIX};

/// Subdirectory under the assets root holding scene-template preview JPEGs.
pub const SCENE_TEMPLATE_PREVIEWS_DIR: &str = "scene_template_previews";

/// Subdirectory under the assets root holding prompt-center preview JPEGs.
pub const PROMPT_CENTER_PREVIEWS_DIR: &str = "prompt_center_previews";

/// On-demand runtime preview-asset loader callback.
///
/// Receives a relative preview path such as
/// `"scene_template_previews/slide-deck.jpg"` or
/// `"prompt_center_previews/gallery-wander.jpg"` and returns the encoded image
/// bytes read from a platform asset bundle (such as HarmonyOS HAP
/// `rawfile/<relative_path>`).
pub type PreviewAssetLoader = Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// Hard cap on a single runtime-loaded preview image (8 MiB).
const MAX_EXTERNAL_PREVIEW_BYTES: usize = 8 * 1024 * 1024;

#[derive(Default)]
struct ExternalPreviewConfig {
    loader: Option<PreviewAssetLoader>,
    #[cfg(not(target_arch = "wasm32"))]
    dir: Option<std::path::PathBuf>,
}

fn external_config() -> &'static Mutex<ExternalPreviewConfig> {
    static CONFIG: OnceLock<Mutex<ExternalPreviewConfig>> = OnceLock::new();
    CONFIG.get_or_init(|| Mutex::new(ExternalPreviewConfig::default()))
}

/// Whether shipped scene-template and prompt-center preview JPEGs are compiled
/// into `.rodata` for this build (`embedded-previews` feature on non-`wasm32`,
/// non-`ohos`).
pub const fn previews_embedded() -> bool {
    cfg!(all(
        feature = "embedded-previews",
        not(target_arch = "wasm32"),
        not(target_env = "ohos")
    ))
}

/// Register a process-global on-demand preview loader callback used whenever
/// previews are externalized (HarmonyOS `rawfile`, `--no-default-features`,
/// or explicit runtime lookup).
pub fn register_preview_loader(loader: PreviewAssetLoader) {
    let mut cfg = external_config()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    cfg.loader = Some(loader);
}

/// Clear any previously registered runtime preview loader callback.
pub fn clear_preview_loader() {
    let mut cfg = external_config()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    cfg.loader = None;
}

/// Configure a filesystem root directory containing
/// `scene_template_previews/<id>.jpg` and `prompt_center_previews/<id>.jpg`
/// for on-demand loading on non-`wasm32` targets.
#[cfg(not(target_arch = "wasm32"))]
pub fn configure_preview_dir(dir: std::path::PathBuf) {
    let mut cfg = external_config()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    cfg.dir = Some(dir);
}

/// Clear any previously configured filesystem preview directory.
#[cfg(not(target_arch = "wasm32"))]
pub fn clear_preview_dir() {
    let mut cfg = external_config()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    cfg.dir = None;
}

/// Build the canonical `web_assets` route for a shipped scene-template preview
/// (including the extra showcase previews such as
/// `"coffee-order-app-home-preview"`), or `None` for unknown ids.
pub fn scene_template_preview_route(template_id: &str) -> Option<String> {
    let known = scene_template_document_route(template_id).is_some()
        || matches!(
            template_id,
            "coffee-order-app-single"
                | "coffee-counter-desktop-single"
                | "coffee-order-app-home-preview"
                | "coffee-order-app-menu-preview"
                | "coffee-order-app-order-preview"
        );
    known
        .then(|| format!("{WEB_ASSET_ROUTE_PREFIX}{SCENE_TEMPLATE_PREVIEWS_DIR}/{template_id}.jpg"))
}

/// Build the canonical `web_assets` route for a shipped prompt-center preview,
/// or `None` for custom or unknown prompt ids.
pub fn prompt_center_preview_route(prompt_id: &str) -> Option<String> {
    let known = prompt_catalogue()
        .iter()
        .any(|prompt| prompt.id == prompt_id);
    known.then(|| format!("{WEB_ASSET_ROUTE_PREFIX}{PROMPT_CENTER_PREVIEWS_DIR}/{prompt_id}.jpg"))
}

fn valid_preview_relative_path(route: &str) -> Option<&str> {
    let rel = route.strip_prefix(WEB_ASSET_ROUTE_PREFIX)?;
    let (dir, file) = rel.split_once('/')?;
    if dir != SCENE_TEMPLATE_PREVIEWS_DIR && dir != PROMPT_CENTER_PREVIEWS_DIR {
        return None;
    }
    if file.is_empty()
        || file.contains('/')
        || file.contains('\\')
        || file.contains("..")
        || !file.ends_with(".jpg")
    {
        return None;
    }
    Some(rel)
}

/// Install preview JPEG bytes for a canonical preview route
/// (`"/pkg/assets/scene_template_previews/<id>.jpg"` or
/// `"/pkg/assets/prompt_center_previews/<id>.jpg"`) into the runtime asset
/// registry (`web_assets`).
///
/// Returns `false` if `route` is not a valid preview route, `bytes` is empty
/// or oversized, or the route was already installed.
pub fn install_preview_asset(route: &str, bytes: Vec<u8>) -> bool {
    if valid_preview_relative_path(route).is_none() {
        return false;
    }
    if bytes.is_empty() || bytes.len() > MAX_EXTERNAL_PREVIEW_BYTES {
        return false;
    }
    web_assets::install(route, bytes)
}

/// Install a shipped scene-template preview's JPEG bytes into `web_assets`.
///
/// Returns `false` if `template_id` is unknown, `bytes` is empty/oversized,
/// or the preview was already installed.
pub fn install_scene_template_preview(template_id: &str, bytes: Vec<u8>) -> bool {
    let Some(route) = scene_template_preview_route(template_id) else {
        return false;
    };
    install_preview_asset(&route, bytes)
}

/// Install a shipped prompt-center preview's JPEG bytes into `web_assets`.
///
/// Returns `false` if `prompt_id` is unknown, `bytes` is empty/oversized,
/// or the preview was already installed.
pub fn install_prompt_center_preview(prompt_id: &str, bytes: Vec<u8>) -> bool {
    let Some(route) = prompt_center_preview_route(prompt_id) else {
        return false;
    };
    install_preview_asset(&route, bytes)
}

/// Resolve a shipped preview JPEG from the runtime asset registry, registered
/// loader callback, or configured preview directory.
pub fn load_external_preview_bytes(route: &str) -> Option<&'static [u8]> {
    if let Some(cached) = web_assets::installed_bytes(route) {
        return Some(cached);
    }
    let rel = valid_preview_relative_path(route)?;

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
        if let Some(bytes) = loader(rel) {
            if !bytes.is_empty() && bytes.len() <= MAX_EXTERNAL_PREVIEW_BYTES {
                let _ = web_assets::install(route, bytes);
                return web_assets::installed_bytes(route);
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    if let Some(dir) = dir {
        let path = dir.join(rel);
        if let Ok(meta) = std::fs::metadata(&path) {
            if meta.is_file() && (meta.len() as usize) <= MAX_EXTERNAL_PREVIEW_BYTES {
                if let Ok(bytes) = std::fs::read(&path) {
                    if !bytes.is_empty() {
                        let _ = web_assets::install(route, bytes);
                        return web_assets::installed_bytes(route);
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
            .join("assets")
            .join(rel);
        if let Ok(bytes) = std::fs::read(&path) {
            if !bytes.is_empty() && bytes.len() <= MAX_EXTERNAL_PREVIEW_BYTES {
                let _ = web_assets::install(route, bytes);
                return web_assets::installed_bytes(route);
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn test_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: Mutex<()> = Mutex::new(());
        LOCK.lock().unwrap_or_else(|poison| poison.into_inner())
    }

    #[test]
    fn install_rejects_unknown_ids_invalid_routes_and_empty_bytes() {
        let _guard = test_lock();
        assert!(!install_scene_template_preview(
            "nonexistent-template-id",
            vec![0xFF, 0xD8, 0xFF]
        ));
        assert!(!install_prompt_center_preview(
            "nonexistent-prompt-id",
            vec![0xFF, 0xD8, 0xFF]
        ));
        assert!(!install_preview_asset(
            "/pkg/assets/scene_template_previews/../secret.jpg",
            vec![0xFF, 0xD8, 0xFF]
        ));
        assert!(!install_preview_asset(
            "/pkg/assets/other_dir/foo.jpg",
            vec![0xFF, 0xD8, 0xFF]
        ));
        assert!(!install_scene_template_preview(
            "daily-sign-card",
            Vec::new()
        ));
        assert!(!install_prompt_center_preview("gallery-wander", Vec::new()));
    }

    #[test]
    fn external_loader_fetches_once_and_caches_in_web_assets() {
        let _guard = test_lock();
        clear_preview_loader();
        #[cfg(not(target_arch = "wasm32"))]
        clear_preview_dir();

        let route = "/pkg/assets/scene_template_previews/synthetic-loader-test.jpg";
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        register_preview_loader(Arc::new(move |rel| {
            if rel == "scene_template_previews/synthetic-loader-test.jpg" {
                counter.fetch_add(1, Ordering::SeqCst);
                Some(vec![0xFF, 0xD8, 0xFF, 0xE0])
            } else {
                None
            }
        }));

        let first = load_external_preview_bytes(route).expect("loaded via callback");
        let second = load_external_preview_bytes(route).expect("cached in web_assets");
        assert_eq!(first, &[0xFF, 0xD8, 0xFF, 0xE0]);
        assert_eq!(first, second);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "second lookup must hit cached web_assets registry"
        );
        clear_preview_loader();
    }

    #[test]
    fn previews_embedded_reflects_feature_and_target() {
        let expected = cfg!(all(
            feature = "embedded-previews",
            not(target_arch = "wasm32"),
            not(target_env = "ohos")
        ));
        assert_eq!(previews_embedded(), expected);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn external_dir_loader_reads_real_preview_files_from_disk() {
        let _guard = test_lock();
        clear_preview_loader();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        configure_preview_dir(dir);

        let scene_route = scene_template_preview_route("notice-board-card").expect("route");
        let scene_bytes =
            load_external_preview_bytes(&scene_route).expect("scene preview from disk");
        assert_eq!(&scene_bytes[..2], &[0xFF, 0xD8]);

        let prompt_route = prompt_center_preview_route("gallery-wander").expect("route");
        let prompt_bytes =
            load_external_preview_bytes(&prompt_route).expect("prompt preview from disk");
        assert_eq!(&prompt_bytes[..2], &[0xFF, 0xD8]);

        clear_preview_dir();
    }
}
