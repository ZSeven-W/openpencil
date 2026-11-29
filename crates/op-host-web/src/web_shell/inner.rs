//! Live pure-Rust `wgpu` web editor shell state (`ShellInner`) and daemon bootstrap.
//!
//! Owns the [`crate::widget_host::WidgetHost`] + [`crate::wgpu_backend::WgpuWebBackend`]
//! pair driven by `mount_web`, implements [`crate::repaint_ctx::RepaintContext`],
//! routes spatial ARIA DOM events, and drives the managed bootstrap reset sequence.

use op_editor_ui::RenderBackend;
use wasm_bindgen::prelude::*;

use crate::wgpu_backend::WgpuWebBackend;

/// Minimum backing-store DPR used by the web shell so glyphs and 1 px chrome
/// edges remain crisp on embedded webviews that report DPR 1.
const MIN_WEB_RENDER_DPR: f32 = 2.0;

/// Resolve the display device-pixel ratio with a 2x quality floor.
pub(super) fn display_dpr(native_dpr: f32) -> f32 {
    (if native_dpr.is_finite() {
        native_dpr
    } else {
        MIN_WEB_RENDER_DPR
    })
    .max(MIN_WEB_RENDER_DPR)
}

/// Live shell state for the pure-Rust `wgpu` web host.
pub(super) struct ShellInner {
    pub(super) backend: WgpuWebBackend,
    /// Active web renderer resolved at mount time (`WebRendererKind::Wgpu`).
    #[allow(dead_code)]
    pub(super) renderer_kind: crate::renderer_kind::WebRendererKind,
    pub(super) host: crate::widget_host::WidgetHost,
    pub(super) settings_fingerprint: Option<crate::web_settings::Fingerprint>,
    pub(super) credential_fingerprint: crate::web_settings::CredentialFingerprint,
    pub(super) canvas: web_sys::HtmlCanvasElement,
    /// Spatially-positioned ARIA DOM mirror (#57) kept incrementally synced after
    /// every paint so screen readers can inspect the opaque `<canvas>` surface.
    pub(super) a11y: Option<crate::a11y_dom::A11yDomMirror>,
    /// Hidden 16 px IME-capture `<textarea>` (#54) focused while a text field
    /// owns keyboard input so CJK composition and iOS Safari soft keyboards work.
    pub(super) ime: Option<crate::ime_input::ImeInput>,
    /// DOM-side video playback overlay used while preview is active.
    pub(super) video_overlay: crate::video_overlay::VideoOverlayLayer,
}

impl ShellInner {
    pub(super) fn repaint(&mut self) {
        if crate::web_asset_fetch::reconcile_pending_locale(
            &mut self.host.editor_state_mut().editor_ui,
        ) {
            self.host.mark_editor_state_dirty();
        }
        self.backend.drain_pending_decodes(2);
        if self.host.editor_state().editor_ui.icon_picker.open {
            crate::iconify_web::ensure_core_catalog();
        }
        crate::web_asset_fetch::drain_pending();
        crate::collab_avatar_fetch::drain_pending();
        self.host.retry_pending_scene_template();
        crate::web_generator_runner::pump(&mut self.host);
        crate::web_chat::reconcile_models(self.host.editor_state_mut());
        if crate::web_settings::save_credentials_if_changed(
            self.host.editor_state(),
            &mut self.credential_fingerprint,
        )
        .is_some()
        {
            if let Some(json) =
                crate::web_settings::server_credentials_json(self.host.editor_state())
            {
                crate::web_credential_sync::credential_changed(json);
            }
        }
        let sync_error = crate::web_credential_sync::current_sync_error();
        {
            let settings = &mut self.host.editor_state_mut().editor_ui.agent_settings;
            if settings.web_credential_sync_error != sync_error {
                settings.web_credential_sync_error = sync_error;
            }
        }
        let (w, h) = self.backend.logical_size();
        self.backend.begin_frame();
        self.host.paint_dyn(&mut self.backend, w, h);
        self.backend.end_frame();
        if op_editor_ui::shader_clock::animated_shader_on_screen()
            || self.host.motion_timeline_playing()
        {
            crate::repaint_coalescer::request();
        }
        let placements = self.host.preview_video_overlay_placements(w, h);
        self.video_overlay.sync(&self.canvas, w, h, &placements);
        self.sync_a11y();
        let ime_focus = self.host.text_input_focus_active();
        let ime_anchor = self.host.ime_anchor_rect().map(|anchor| {
            let bounds = self.canvas.get_bounding_client_rect();
            let scale_x = if w == 0.0 {
                1.0
            } else {
                bounds.width() / f64::from(w)
            };
            let scale_y = if h == 0.0 {
                1.0
            } else {
                bounds.height() / f64::from(h)
            };
            (
                bounds.left() + f64::from(anchor.origin.x) * scale_x,
                bounds.top() + f64::from(anchor.origin.y + anchor.size.y) * scale_y,
            )
        });
        if let Some(ime) = self.ime.as_mut() {
            if let Some((left, top)) = ime_anchor {
                ime.sync_position(left, top);
            }
            ime.sync_focus(ime_focus);
        }
        let _ = crate::web_settings::theme::save_if_changed(self.host.editor_state());
        if !crate::web_settings::credential_migration_pending(&self.credential_fingerprint) {
            if let Some(settings_fingerprint) = self.settings_fingerprint.as_mut() {
                let _ = crate::web_settings::save_if_changed(
                    self.host.editor_state(),
                    settings_fingerprint,
                );
            }
        }
        if self.host.layout_transition_active() {
            crate::repaint_coalescer::request();
        }
        if op_editor_ui::image_runtime::has_pending_decodes() {
            crate::repaint_coalescer::request();
        }
    }

    /// Synchronously align hidden IME `<textarea>` position + focus inside a
    /// `pointerup` user-activation call stack so iOS Safari opens the software
    /// keyboard when tapping an editable field.
    pub(super) fn sync_ime_from_user_gesture(&mut self) {
        let (w, h) = self.backend.logical_size();
        let ime_focus = self.host.text_input_focus_active();
        let ime_anchor = self.host.ime_anchor_rect().map(|anchor| {
            let bounds = self.canvas.get_bounding_client_rect();
            let scale_x = if w == 0.0 {
                1.0
            } else {
                bounds.width() / f64::from(w)
            };
            let scale_y = if h == 0.0 {
                1.0
            } else {
                bounds.height() / f64::from(h)
            };
            (
                bounds.left() + f64::from(anchor.origin.x) * scale_x,
                bounds.top() + f64::from(anchor.origin.y + anchor.size.y) * scale_y,
            )
        });
        if let Some(ime) = self.ime.as_mut() {
            if let Some((left, top)) = ime_anchor {
                ime.sync_position(left, top);
            }
            ime.focus_from_user_gesture(ime_focus);
        }
    }

    /// Incrementally diff the spatial ARIA DOM overlay from a freshly
    /// assembled tree, mapping logical bounds into the canvas's CSS size.
    fn sync_a11y(&mut self) {
        if let Some(mirror) = self.a11y.as_mut() {
            let (w, h) = self.backend.logical_size();
            let tree = self.host.accessibility_tree_update(w, h);
            let bounds = self.canvas.get_bounding_client_rect();
            let scale_x = if w > 0.0 && bounds.width() > 0.0 {
                bounds.width() / f64::from(w)
            } else {
                1.0
            };
            let scale_y = if h > 0.0 && bounds.height() > 0.0 {
                bounds.height() / f64::from(h)
            } else {
                1.0
            };
            mirror.update_scaled(&tree, scale_x, scale_y);
            if let Some(toast) = self.host.editor_state().editor_ui.editor_toast.as_ref() {
                let locale = self.host.editor_state().editor_ui.effective_locale();
                let message = match op_i18n::translate_dynamic(locale, &toast.i18n_key) {
                    Some(template) => op_i18n::interpolate(template, &toast.arg_pairs()),
                    None => toast.i18n_key.clone(),
                };
                let politeness = match toast.level {
                    op_editor_core::editor_toast::EditorToastLevel::Info => {
                        crate::a11y_dom::LivePoliteness::Polite
                    }
                    op_editor_core::editor_toast::EditorToastLevel::Warn => {
                        crate::a11y_dom::LivePoliteness::Assertive
                    }
                };
                mirror.announce_toast_once(toast.shown_at_ms, politeness, &message);
            }
        }
    }

    pub(super) fn resize_to_window(&mut self, window: &web_sys::Window) -> Result<bool, JsValue> {
        let css_w = window
            .inner_width()?
            .as_f64()
            .unwrap_or_else(|| self.canvas.client_width().max(1) as f64)
            .round()
            .max(1.0) as u32;
        let css_h = window
            .inner_height()?
            .as_f64()
            .unwrap_or_else(|| self.canvas.client_height().max(1) as f64)
            .round()
            .max(1.0) as u32;
        let dpr = display_dpr(window.device_pixel_ratio() as f32);
        let dev_w = ((css_w as f32) * dpr).round().max(1.0) as u32;
        let dev_h = ((css_h as f32) * dpr).round().max(1.0) as u32;

        let style = format!(
            "width: {css_w}px; height: {css_h}px; {}",
            crate::event::touch::CANVAS_TOUCH_LOCK_CSS
        );
        let mut changed = self.canvas.get_attribute("style").as_deref() != Some(style.as_str());
        if changed {
            self.canvas.set_attribute("style", &style)?;
        }
        if self.canvas.width() != dev_w {
            self.canvas.set_width(dev_w);
            changed = true;
        }
        if self.canvas.height() != dev_h {
            self.canvas.set_height(dev_h);
            changed = true;
        }
        let (logical_w, logical_h) = self.backend.logical_size();
        let backend_changed = logical_w.round() as u32 != css_w
            || logical_h.round() as u32 != css_h
            || (self.backend.dpr() - dpr).abs() > f32::EPSILON;
        if changed || backend_changed {
            self.backend.resize_for_display(css_w, css_h, dpr);
            return Ok(true);
        }
        Ok(false)
    }

    pub(super) fn event_offset_to_logical(&self, offset_x: f32, offset_y: f32) -> (f32, f32) {
        let (logical_w, logical_h) = self.backend.logical_size();
        crate::event::pointer::map_offset_to_logical(
            offset_x,
            offset_y,
            self.canvas.client_width().max(1) as f32,
            self.canvas.client_height().max(1) as f32,
            logical_w,
            logical_h,
        )
    }
}

impl crate::repaint_ctx::RepaintContext for ShellInner {
    fn host(&self) -> &crate::widget_host::WidgetHost {
        &self.host
    }
    fn host_mut(&mut self) -> &mut crate::widget_host::WidgetHost {
        &mut self.host
    }
    fn reset_persistence_baselines(&mut self, load: &crate::web_settings::CredentialLoad) {
        self.settings_fingerprint = load.initial_settings_fingerprint(self.host.editor_state());
        self.credential_fingerprint = load.initial_fingerprint(self.host.editor_state());
    }
    fn viewport_size(&self) -> (f32, f32) {
        self.backend.logical_size()
    }
    fn register_system_font(&mut self, family: &str, bytes: &[u8]) -> bool {
        self.backend.register_system_font(family, bytes)
    }
    fn register_imported_font(&mut self, family: &str, bytes: &[u8]) -> bool {
        self.backend.register_imported_font(family, bytes)
    }
    fn register_imported_font_from_bytes(&mut self, bytes: &[u8]) -> Option<String> {
        self.backend.register_imported_font_from_bytes(bytes)
    }
    fn register_bundled_font(&mut self, family: &str, bytes: &[u8]) -> bool {
        self.backend.register_bundled_font(family, bytes)
    }
    fn imported_family_list(&self) -> Vec<String> {
        self.backend.imported_family_list()
    }
    fn remove_imported_font(&mut self, family: &str) {
        self.backend.remove_imported_font(family);
    }
    fn repaint(&mut self) -> Result<(), JsValue> {
        ShellInner::repaint(self);
        if let Some(err) = self.backend.last_error() {
            return Err(JsValue::from_str(&err.to_string()));
        }
        Ok(())
    }
}

/// Resolve an accessibility DOM event's target to its `accesskit::NodeId`
/// and route it into the host (#57).
pub(super) fn dispatch_a11y_dom_event(
    inner: &std::rc::Rc<std::cell::RefCell<ShellInner>>,
    target: Option<web_sys::EventTarget>,
    is_focus: bool,
) {
    use wasm_bindgen::JsCast;
    let Some(element) = target.and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else {
        return;
    };
    let Some(node_id) = crate::a11y_dom::A11yDomMirror::node_id_for_target(&element) else {
        return;
    };
    let Ok(mut b) = inner.try_borrow_mut() else {
        return;
    };
    b.host.set_clocks(
        crate::listener::now_ms_perf(),
        crate::listener::now_unix_secs(),
    );
    if b.host.apply_a11y_action(node_id.0, is_focus) {
        crate::repaint_coalescer::request();
    }
}

/// Retries for the bootstrap sync-reset after a transport/server error.
pub(super) const BOOTSTRAP_RESET_RETRIES: u8 = 1;

/// POST the bootstrap `POST /api/mcp/sync-reset`, invoking `complete` once
/// settled or after bounded retries.
pub(super) fn start_bootstrap_reset(
    base: String,
    complete: std::rc::Rc<dyn Fn()>,
    retries_left: u8,
) {
    let url = crate::daemon_base::daemon_url("/api/mcp/sync-reset");
    let on_reset: std::rc::Rc<dyn Fn(u16, String)> = {
        let complete = complete.clone();
        let base = base.clone();
        std::rc::Rc::new(move |status: u16, body: String| {
            if body.contains("\"ok\":true") || status == 409 {
                complete();
                return;
            }
            if retries_left > 0 {
                start_bootstrap_reset(base.clone(), complete.clone(), retries_left - 1);
                return;
            }
            web_sys::console::warn_1(&JsValue::from_str(
                "[op-bridge] sync-reset failed after retry; proceeding on a best-effort daemon",
            ));
            complete();
        })
    };
    if !crate::live_sync::post_json_with_status(&url, "", on_reset) {
        if retries_left > 0 {
            start_bootstrap_reset(base, complete, retries_left - 1);
        } else {
            web_sys::console::warn_1(&JsValue::from_str(
                "[op-bridge] sync-reset could not be issued after retry; proceeding",
            ));
            complete();
        }
    }
}

/// Run the managed late-init recovery: a tokened bootstrap sync-reset whose
/// completion emits `ready`.
pub(super) fn run_late_init_recovery(
    base: String,
    inner_ready: std::rc::Rc<std::cell::RefCell<ShellInner>>,
) {
    let done = std::rc::Rc::new(std::cell::Cell::new(false));
    let complete: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(move || {
        if done.replace(true) {
            return;
        }
        crate::vscode_bridge::emit_ready(&inner_ready);
    });
    start_bootstrap_reset(base, complete, BOOTSTRAP_RESET_RETRIES);
}
