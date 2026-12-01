//! Full pure-Rust `wgpu` web editor mount (`mount_web`).
//!
//! Builds [`super::inner::ShellInner`] backed by [`crate::wgpu_backend::WgpuWebBackend`]
//! (WebGPU primary + WebGL2 fallback, zero CanvasKit / zero Skia) and wires all
//! DOM listeners (spatial ARIA mirror, 16 px mobile IME proxy, unified W3C
//! `PointerEvent` + `VisualViewport`, keyboard, wheel, resize, file IO, and
//! daemon/VS Code bootstrap).

use wasm_bindgen::prelude::*;

use super::inner::{
    dispatch_a11y_dom_event, run_late_init_recovery, start_bootstrap_reset, ShellInner,
    BOOTSTRAP_RESET_RETRIES,
};

/// See [`super::mount_web`] — the `#[wasm_bindgen]` export delegates here.
pub(super) async fn mount_web(canvas_id: String) -> Result<(), JsValue> {
    use crate::listener::{add_listener, now_ms_perf, now_unix_secs, Listener};
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::JsCast;
    use web_sys::{MouseEvent, WheelEvent};

    console_error_panic_hook::set_once();
    // Before any layout: size text the browser paints with browser metrics.
    crate::wgpu_backend::install_browser_aware_layout_measure();

    let window = web_sys::window().ok_or_else(|| JsValue::from_str("mount_web: no window"))?;
    crate::vscode_bridge::install_early();
    let document = window
        .document()
        .ok_or_else(|| JsValue::from_str("mount_web: no document"))?;
    let canvas: web_sys::HtmlCanvasElement = document
        .get_element_by_id(&canvas_id)
        .ok_or_else(|| JsValue::from_str("mount_web: canvas not found"))?
        .dyn_into()
        .map_err(|_| JsValue::from_str("mount_web: element is not a <canvas>"))?;

    let dev_w = canvas.width().max(1) as f32;
    let dev_h = canvas.height().max(1) as f32;
    let css_w = (canvas.client_width().max(1)) as f32;
    let dpr = (dev_w / css_w).max(1.0);
    let logical_w = (dev_w / dpr).round().max(1.0) as u32;
    let logical_h = (dev_h / dpr).round().max(1.0) as u32;

    let mut host = crate::widget_host::WidgetHost::new();
    host.editor_state_mut().chat.minimize();
    let search = window.location().search().unwrap_or_default();
    let renderer_resolution = crate::renderer_kind::WebRendererKind::from_query_string(&search);
    if let Some(reason) = renderer_resolution.fallback_reason.as_ref() {
        web_sys::console::warn_1(&JsValue::from_str(&format!("[op-renderer] {reason}")));
    }
    host.editor_state_mut().editor_ui.embed = op_editor_core::EmbedHost::from_query(&search);
    host.editor_state_mut().editor_ui.host_owns_chat =
        crate::web_settings::host_owns_chat_from_query(&search);
    let credential_load = crate::web_settings::load_into(host.editor_state_mut());
    crate::studio_web::probe_bound_file(host.editor_state().editor_ui.embed);
    crate::web_generator_runner::probe_capability();
    crate::web_settings::theme::apply_after_load(
        host.editor_state_mut(),
        credential_load.payload_theme(),
    );
    if let Some(theme) = crate::web_settings::theme::host_theme_from_query(&search) {
        crate::web_settings::theme::set_host_override(host.editor_state_mut(), theme);
    }
    if let Some(locale) = crate::web_settings::host_locale_from_query(&search) {
        host.editor_state_mut()
            .editor_ui
            .set_host_locale_override(Some(locale));
    }
    // Start locale catalog prefetch ahead of async WebGPU/WebGL2 adapter init.
    let initial_locale = host.editor_state().editor_ui.effective_locale();
    let initial_catalog = crate::web_asset_fetch::prefetch_initial_catalog(initial_locale);

    let mut backend = crate::wgpu_backend::init_wgpu_backend(&canvas_id, dpr, logical_w, logical_h)
        .await
        .map_err(|err| JsValue::from_str(&err.to_string()))?;
    // A rebuilt GPU context (after device / context loss) paints on the next frame.
    backend.set_repaint_hook(crate::repaint_coalescer::request);

    crate::studio_web::apply_entry_surface(host.editor_state_mut());
    if let Some(catalog) = initial_catalog {
        let _ = catalog.await;
    }
    host.mark_editor_state_dirty();
    let settings_fingerprint = credential_load.initial_settings_fingerprint(host.editor_state());
    let credential_fingerprint = credential_load.initial_fingerprint(host.editor_state());
    let initial_credential_json = credential_load
        .loaded
        .then(|| crate::web_settings::server_credentials_json(host.editor_state()))
        .flatten();
    let a11y = crate::a11y_dom::A11yDomMirror::create(&canvas);
    let ime = crate::ime_input::ImeInput::create(&canvas);
    let video_overlay = crate::video_overlay::VideoOverlayLayer::create(&canvas)
        .ok_or_else(|| JsValue::from_str("mount_web: document unavailable for video preview"))?;
    let inner = Rc::new(RefCell::new(ShellInner {
        backend,
        renderer_kind: renderer_resolution.active,
        host,
        settings_fingerprint,
        credential_fingerprint,
        canvas: canvas.clone(),
        a11y,
        ime,
        video_overlay,
    }));
    crate::web_credential_sync::reset();
    crate::studio_web::adopt_bound_file_answer(&inner);
    {
        let mut b = inner.borrow_mut();
        let _ = b.resize_to_window(&window)?;
        b.host.editor_state_mut().editor_ui.font_import_supported = true;
        b.host
            .editor_state_mut()
            .editor_ui
            .style_import_file_picker_supported = true;
        b.host.editor_state_mut().editor_ui.account_mcp_tokens_entry =
            crate::daemon_base::tenant_param().is_some();
        b.repaint();
    }
    {
        let inner_for_paint = inner.clone();
        crate::repaint_coalescer::install(Rc::new(move || {
            if let Ok(mut b) = inner_for_paint.try_borrow_mut() {
                b.host.set_clocks(
                    crate::listener::now_ms_perf(),
                    crate::listener::now_unix_secs(),
                );
                b.repaint();
                drop(b);
                crate::preview_pump::ensure(&inner_for_paint);
                crate::web_fonts::drain_font_requests(&inner_for_paint);
                crate::bundled_fonts_web::drain_pending_apply(&inner_for_paint);
                crate::web_fonts::drain_missing_fonts_detection(&inner_for_paint);
            } else {
                crate::repaint_coalescer::request();
            }
        }));
    }
    if op_editor_ui::image_runtime::has_pending_decodes() {
        crate::repaint_coalescer::request();
    }
    if let Ok(mut b) = inner.try_borrow_mut() {
        b.host.begin_bundled_font_loading();
    }
    crate::web_fonts::drain_font_requests(&inner);
    crate::web_fonts::drain_missing_fonts_detection(&inner);
    crate::bundled_fonts_web::load_bundled_fonts_at_mount(&inner);
    crate::web_fonts::load_imported_fonts_at_mount(&inner);

    // ---- daemon bootstrap: startup sequence ----
    let sync_controller: crate::live_sync_glue::SharedSync =
        Rc::new(RefCell::new(crate::live_sync_glue::SyncController::new()));
    crate::vscode_bridge::install(&inner, sync_controller.clone());
    let is_iframe = crate::vscode_bridge::in_iframe(&window);
    if is_iframe {
        crate::vscode_bridge::await_init(&window, 2000).await;
    }
    crate::web_credential_sync::start();
    if let Some(json) = initial_credential_json {
        crate::web_credential_sync::credential_changed(json);
    }
    crate::web_chat::fetch_models(&inner);
    crate::iconify_web::fetch_brand_catalog(&inner);
    crate::agent_indicator_sync::start(&inner);
    crate::web_auth_sync::start(&inner);
    crate::collab_sync::start(&inner);
    {
        let base = crate::daemon_base::daemon_base();
        let managed = crate::live_sync::bridge_token().is_some();
        let inner_for_sync = inner.clone();
        let inner_for_ready = inner.clone();
        let inner_for_hook = inner.clone();
        let base_for_recovery = base.clone();
        let sync_for_start = sync_controller.clone();
        let done = std::rc::Rc::new(std::cell::Cell::new(false));
        let complete: std::rc::Rc<dyn Fn()> = {
            let done = done.clone();
            std::rc::Rc::new(move || {
                if done.replace(true) {
                    return;
                }
                crate::live_sync_glue::start(&inner_for_sync, sync_for_start.clone());
                if managed {
                    crate::vscode_bridge::emit_ready(&inner_for_ready);
                } else if crate::live_sync::bridge_token().is_some() {
                    run_late_init_recovery(base_for_recovery.clone(), inner_for_ready.clone());
                } else if is_iframe {
                    let inner_hook = inner_for_hook.clone();
                    let base_hook = base_for_recovery.clone();
                    crate::vscode_bridge::register_late_init_hook(move || {
                        run_late_init_recovery(base_hook.clone(), inner_hook.clone());
                    });
                }
            })
        };
        start_bootstrap_reset(base, complete, BOOTSTRAP_RESET_RETRIES);
    }

    let mut listeners: Vec<Listener> = Vec::new();
    let canvas_target: web_sys::EventTarget = canvas.clone().into();
    let win_target: web_sys::EventTarget = window.clone().into();

    // Spatial ARIA DOM mirror (#57): delegated focusin/click on the hidden overlay.
    let mirror_target = inner.try_borrow().ok().and_then(|b| {
        b.a11y
            .as_ref()
            .map(|m| -> web_sys::EventTarget { m.container().clone().into() })
    });
    if let Some(mirror_target) = mirror_target {
        {
            let inner = inner.clone();
            add_listener::<web_sys::FocusEvent, _, _>(
                &mirror_target,
                "focusin",
                &mut listeners,
                move |evt| {
                    dispatch_a11y_dom_event(&inner, evt.target(), true);
                },
            )?;
        }
        {
            let inner = inner.clone();
            add_listener::<MouseEvent, _, _>(
                &mirror_target,
                "click",
                &mut listeners,
                move |evt| {
                    dispatch_a11y_dom_event(&inner, evt.target(), false);
                },
            )?;
        }
    }

    // Unified W3C PointerEvent (mouse/touch/pen), drag-cleanup, context-menu
    // suppression, CSS touch-action lock, and VisualViewport keyboard observer.
    super::mount_pointer::register_pointer_and_viewport_listeners(
        &inner,
        &window,
        &document,
        &canvas,
        &canvas_target,
        &win_target,
        &mut listeners,
    )?;

    // wheel -> pan / zoom
    {
        let inner = inner.clone();
        add_listener::<WheelEvent, _, _>(&canvas_target, "wheel", &mut listeners, move |evt| {
            use crate::event::pointer::{classify_wheel_intent, WheelIntent};

            evt.prevent_default();
            let Ok(mut b) = inner.try_borrow_mut() else {
                return;
            };
            let (w, h) = b.backend.logical_size();
            let (x, y) = b.event_offset_to_logical(evt.offset_x() as f32, evt.offset_y() as f32);
            let mut modifiers = op_editor_ui::Modifiers::empty();
            modifiers.set(op_editor_ui::Modifiers::SHIFT, evt.shift_key());
            modifiers.set(op_editor_ui::Modifiers::CTRL, evt.ctrl_key());
            modifiers.set(op_editor_ui::Modifiers::CMD, evt.meta_key());
            modifiers.set(op_editor_ui::Modifiers::ALT, evt.alt_key());
            let consumed = match classify_wheel_intent(
                evt.delta_x() as f32,
                evt.delta_y() as f32,
                evt.delta_mode(),
                w,
                h,
                modifiers,
            ) {
                WheelIntent::Zoom {
                    scroll_delta_y,
                    canvas_delta_y,
                } => {
                    let zoom_modifier = evt.ctrl_key() || evt.meta_key() || evt.alt_key();
                    b.host.apply_workspace_long_page_wheel(
                        x,
                        y,
                        scroll_delta_y,
                        zoom_modifier,
                        w,
                        h,
                    ) || b.host.apply_wheel_with_canvas_delta(
                        x,
                        y,
                        scroll_delta_y,
                        canvas_delta_y,
                        w,
                        h,
                    )
                }
                WheelIntent::Pan { dx, dy } => b.host.apply_pan_gesture(x, y, dx, dy, w, h),
            };
            if consumed {
                crate::repaint_coalescer::request();
            }
        })?;
    }

    // compositionstart / compositionend / beforeinput -> hidden 16 px IME textarea (#54).
    if let Some(ime_target) = inner.try_borrow().ok().and_then(|b| {
        b.ime
            .as_ref()
            .map(|i| -> web_sys::EventTarget { i.input().clone().into() })
    }) {
        {
            let inner = inner.clone();
            add_listener::<web_sys::CompositionEvent, _, _>(
                &ime_target,
                "compositionstart",
                &mut listeners,
                move |_evt| {
                    if let Ok(b) = inner.try_borrow() {
                        if let Some(ime) = b.ime.as_ref() {
                            ime.clear();
                        }
                    }
                },
            )?;
        }
        {
            let inner = inner.clone();
            add_listener::<web_sys::CompositionEvent, _, _>(
                &ime_target,
                "compositionend",
                &mut listeners,
                move |evt| {
                    let Ok(mut b) = inner.try_borrow_mut() else {
                        return;
                    };
                    b.host.set_clocks(now_ms_perf(), now_unix_secs());
                    let committed = evt.data().unwrap_or_default();
                    let ime_evt = crate::event::ime::composition_end(committed);
                    let consumed = b.host.apply_ime(&ime_evt);
                    if let Some(ime) = b.ime.as_ref() {
                        ime.clear();
                    }
                    if consumed {
                        crate::repaint_coalescer::request();
                    }
                },
            )?;
        }
        {
            let inner = inner.clone();
            add_listener::<web_sys::InputEvent, _, _>(
                &ime_target,
                "beforeinput",
                &mut listeners,
                move |evt| {
                    let Some(text) = crate::event::ime::beforeinput_text(
                        &evt.input_type(),
                        evt.data().as_deref(),
                        evt.is_composing(),
                    ) else {
                        return;
                    };
                    let Ok(mut b) = inner.try_borrow_mut() else {
                        return;
                    };
                    b.host.set_clocks(now_ms_perf(), now_unix_secs());
                    let consumed = b.host.apply_paste_text(&text);
                    if let Some(ime) = b.ime.as_ref() {
                        ime.clear();
                    }
                    if consumed {
                        crate::repaint_coalescer::request();
                    }
                    drop(b);
                    crate::web_chat::drain_chat_flags(&inner);
                    crate::web_image_panel::drain_image_jobs(&inner);
                },
            )?;
        }
    }

    super::mount_keyboard::register_keyboard_listeners(&inner, &win_target, &mut listeners)?;

    {
        let inner = inner.clone();
        let window_for_resize = window.clone();
        add_listener::<web_sys::Event, _, _>(&win_target, "resize", &mut listeners, move |_evt| {
            let Ok(mut b) = inner.try_borrow_mut() else {
                return;
            };
            match b.resize_to_window(&window_for_resize) {
                Ok(true) => crate::repaint_coalescer::request(),
                Ok(false) => {}
                Err(err) => web_sys::console::error_1(&err),
            }
        })?;
    }

    crate::dom_io::register_io_listeners(&inner, &canvas, &win_target, &mut listeners)?;

    // Retain the shell + listeners for the page lifetime.
    std::mem::forget(inner);
    std::mem::forget(listeners);
    Ok(())
}
