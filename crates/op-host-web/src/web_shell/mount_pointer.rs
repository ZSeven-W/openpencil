//! Unified W3C `PointerEvent`, multi-touch/stylus, drag-cleanup, and mobile
//! `VisualViewport` listener registration for the pure-Rust `wgpu` web mount.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Document, Event, EventTarget, HtmlCanvasElement, MouseEvent, PointerEvent, Window};

use super::inner::ShellInner;
use crate::event::touch::{
    PointerGestureTracker, PointerKind, PointerSample, TouchAction, CANVAS_TOUCH_LOCK_CSS,
    LONG_PRESS_DURATION_MS,
};
use crate::event::viewport_mobile::MobileViewportObserver;
use crate::listener::{add_listener, now_ms_perf, now_unix_secs, Listener};

fn sample_from_pointer_event(inner: &ShellInner, evt: &PointerEvent, now_ms: u64) -> PointerSample {
    let (x, y) = inner.event_offset_to_logical(evt.offset_x() as f32, evt.offset_y() as f32);
    PointerSample {
        pointer_id: evt.pointer_id(),
        kind: PointerKind::from_w3c(&evt.pointer_type()),
        x,
        y,
        button: evt.button(),
        pressure: evt.pressure(),
        tilt_x: evt.tilt_x(),
        tilt_y: evt.tilt_y(),
        is_primary: evt.is_primary(),
        t_ms: now_ms,
    }
}

fn dispatch_touch_actions(
    inner: &mut ShellInner,
    actions: &[TouchAction],
    shift: bool,
    alt: bool,
    now_ms: u64,
    now_unix: u64,
) -> bool {
    if actions.is_empty() {
        return false;
    }
    inner.host.set_modifier_shift(shift);
    inner.host.set_modifier_alt(alt);
    inner.host.set_clocks(now_ms, now_unix);
    let (w, h) = inner.backend.logical_size();
    let mut repaint = false;

    for &action in actions {
        match action {
            TouchAction::SetTouchDensity(is_touch) => {
                let ui = &mut inner.host.editor_state_mut().editor_ui;
                if ui.touch != is_touch {
                    ui.touch = is_touch;
                    inner.host.mark_editor_state_dirty();
                    repaint = true;
                }
            }
            TouchAction::PrimaryPress { x, y } => {
                if inner.host.apply_press(x, y, w, h) {
                    repaint = true;
                }
            }
            TouchAction::MiddlePanStart { x, y } => {
                let started = inner.host.apply_pan_press(x, y, w, h);
                inner.host.set_space_pan(started);
                if started {
                    repaint = true;
                }
            }
            TouchAction::ContextPress { x, y } => {
                if inner.host.apply_right_press(x, y, w, h) {
                    repaint = true;
                }
            }
            TouchAction::CursorMove { x, y } => {
                if inner.host.apply_cursor_move(x, y) {
                    repaint = true;
                }
                let cursor = inner.host.motion_timeline_cursor_css(x, y);
                let style = inner.canvas.style();
                if style.get_property_value("cursor").ok().as_deref() != Some(cursor) {
                    let _ = style.set_property("cursor", cursor);
                }
            }
            TouchAction::Release { was_middle_pan } => {
                if inner.host.apply_release_with_viewport(w, h) {
                    repaint = true;
                }
                if was_middle_pan {
                    inner.host.set_space_pan(false);
                }
            }
            TouchAction::PinchPan {
                midpoint_x,
                midpoint_y,
                pan_dx,
                pan_dy,
                zoom_delta_y,
            } => {
                if (pan_dx.abs() > f32::EPSILON || pan_dy.abs() > f32::EPSILON)
                    && inner
                        .host
                        .apply_pan_gesture(midpoint_x, midpoint_y, pan_dx, pan_dy, w, h)
                {
                    repaint = true;
                }
                if zoom_delta_y.abs() > f32::EPSILON
                    && inner.host.apply_wheel_with_canvas_delta(
                        midpoint_x,
                        midpoint_y,
                        zoom_delta_y,
                        zoom_delta_y,
                        w,
                        h,
                    )
                {
                    repaint = true;
                }
            }
        }
    }
    repaint
}

fn drain_post_press_queues(inner: &Rc<RefCell<ShellInner>>) {
    crate::studio_web::drain_home_replace_confirm(inner);
    crate::web_chat::drain_chat_flags(inner);
    crate::studio_web::ensure_workspace_pump(inner);
    crate::web_image_panel::drain_image_jobs(inner);
    crate::web_builtin_model_discovery::drain_pending_builtin_model_discovery(inner);
    crate::iconify_web::drain_iconify_request(inner);
    crate::codegen_web::drain_codegen_flags(inner);
    crate::web_design_md::drain_design_md_action(inner);
    crate::web_style_import::drain_pending_style_import(inner);
    crate::dom_io::drain_pending_file_action(inner);
    crate::dom_io::drain_pending_attachment_pick(inner);
    crate::dom_io::drain_pending_kit_io(inner);
    crate::theme_preset_io::drain_pending_theme_preset_io(inner);
    crate::web_fonts::drain_font_requests(inner);
    crate::web_fonts::drain_missing_fonts_detection(inner);
}

fn arm_long_press_timeout(
    window: &Window,
    inner: &Rc<RefCell<ShellInner>>,
    tracker: &Rc<RefCell<PointerGestureTracker>>,
) {
    let inner = Rc::clone(inner);
    let tracker = Rc::clone(tracker);
    let callback = Closure::once_into_js(move || {
        let now_ms = now_ms_perf();
        let actions = {
            let Ok(mut tr) = tracker.try_borrow_mut() else {
                return;
            };
            tr.poll_long_press(now_ms)
        };
        if actions.is_empty() {
            return;
        }
        if let Ok(mut b) = inner.try_borrow_mut() {
            if dispatch_touch_actions(&mut b, &actions, false, false, now_ms, now_unix_secs()) {
                crate::repaint_coalescer::request();
            }
        }
    });
    let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
        callback.unchecked_ref(),
        LONG_PRESS_DURATION_MS as i32,
    );
}

fn apply_canvas_touch_lock(canvas: &HtmlCanvasElement) {
    let style = canvas.style();
    let _ = style.set_property("touch-action", "none");
    let _ = style.set_property("user-select", "none");
    let _ = style.set_property("-webkit-user-select", "none");
    let _ = style.set_property("-webkit-touch-callout", "none");
    let _ = style.set_property("overscroll-behavior", "none");
    debug_assert!(CANVAS_TOUCH_LOCK_CSS.contains("touch-action: none"));
}

/// Register unified W3C `PointerEvent`, drag-cleanup (`pointercancel` /
/// `lostpointercapture` / `visibilitychange` / `blur`), context-menu suppression,
/// and mobile `VisualViewport` keyboard-inset listeners.
pub(super) fn register_pointer_and_viewport_listeners(
    inner: &Rc<RefCell<ShellInner>>,
    window: &Window,
    document: &Document,
    canvas: &HtmlCanvasElement,
    canvas_target: &EventTarget,
    win_target: &EventTarget,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    apply_canvas_touch_lock(canvas);

    let tracker = Rc::new(RefCell::new(PointerGestureTracker::new()));

    {
        let inner = Rc::clone(inner);
        let tracker = Rc::clone(&tracker);
        let canvas = canvas.clone();
        let window = window.clone();
        add_listener::<PointerEvent, _, _>(canvas_target, "pointerdown", listeners, move |evt| {
            let now_ms = now_ms_perf();
            let now_unix = now_unix_secs();
            if evt.button() == 1 || evt.pointer_type() == "touch" {
                evt.prevent_default();
            }
            let _ = canvas.set_pointer_capture(evt.pointer_id());
            let (actions, arm_long_press) = {
                let Ok(b) = inner.try_borrow() else {
                    return;
                };
                let sample = sample_from_pointer_event(&b, &evt, now_ms);
                let Ok(mut tr) = tracker.try_borrow_mut() else {
                    return;
                };
                let actions = tr.on_pointer_down(sample);
                let arm = tr.is_long_press_armed();
                (actions, arm)
            };
            if arm_long_press {
                arm_long_press_timeout(&window, &inner, &tracker);
            }
            if !actions.is_empty() {
                if let Ok(mut b) = inner.try_borrow_mut() {
                    if dispatch_touch_actions(
                        &mut b,
                        &actions,
                        evt.shift_key(),
                        evt.alt_key(),
                        now_ms,
                        now_unix,
                    ) {
                        crate::repaint_coalescer::request();
                    }
                }
                drain_post_press_queues(&inner);
            }
        })?;
    }

    {
        add_listener::<MouseEvent, _, _>(canvas_target, "contextmenu", listeners, move |evt| {
            evt.prevent_default();
        })?;
    }

    {
        let inner = Rc::clone(inner);
        let tracker = Rc::clone(&tracker);
        add_listener::<PointerEvent, _, _>(canvas_target, "pointermove", listeners, move |evt| {
            let now_ms = now_ms_perf();
            let now_unix = now_unix_secs();
            let actions = {
                let Ok(b) = inner.try_borrow() else {
                    return;
                };
                let sample = sample_from_pointer_event(&b, &evt, now_ms);
                let Ok(mut tr) = tracker.try_borrow_mut() else {
                    return;
                };
                tr.on_pointer_move(sample)
            };
            if !actions.is_empty() {
                if let Ok(mut b) = inner.try_borrow_mut() {
                    if dispatch_touch_actions(
                        &mut b,
                        &actions,
                        evt.shift_key(),
                        evt.alt_key(),
                        now_ms,
                        now_unix,
                    ) {
                        crate::repaint_coalescer::request();
                    }
                }
            }
            crate::tooltip_pump::ensure(&inner);
        })?;
    }

    // Window-level pointerup -> release drags even when released outside the
    // canvas, and synchronously focus the 16 px IME `<textarea>` inside the
    // user-activation call stack so iOS Safari summons the software keyboard.
    {
        let inner = Rc::clone(inner);
        let tracker = Rc::clone(&tracker);
        let canvas = canvas.clone();
        add_listener::<PointerEvent, _, _>(win_target, "pointerup", listeners, move |evt| {
            let now_ms = now_ms_perf();
            let now_unix = now_unix_secs();
            if evt.button() == 1 {
                evt.prevent_default();
            }
            let _ = canvas.release_pointer_capture(evt.pointer_id());
            let actions = {
                let Ok(b) = inner.try_borrow() else {
                    return;
                };
                let sample = sample_from_pointer_event(&b, &evt, now_ms);
                let Ok(mut tr) = tracker.try_borrow_mut() else {
                    return;
                };
                tr.on_pointer_up(sample)
            };
            if let Ok(mut b) = inner.try_borrow_mut() {
                if dispatch_touch_actions(
                    &mut b,
                    &actions,
                    evt.shift_key(),
                    evt.alt_key(),
                    now_ms,
                    now_unix,
                ) {
                    crate::repaint_coalescer::request();
                }
                b.sync_ime_from_user_gesture();
            }
        })?;
    }

    // pointercancel + lostpointercapture -> cleanly unwind active drags if the
    // OS interrupts touch (incoming call, system edge swipe, palm rejection).
    for event_name in ["pointercancel", "lostpointercapture"] {
        let inner = Rc::clone(inner);
        let tracker = Rc::clone(&tracker);
        let target: &EventTarget = if event_name == "pointercancel" {
            win_target
        } else {
            canvas_target
        };
        add_listener::<PointerEvent, _, _>(target, event_name, listeners, move |evt| {
            let now_ms = now_ms_perf();
            let actions = {
                let Ok(mut tr) = tracker.try_borrow_mut() else {
                    return;
                };
                tr.on_pointer_cancel(evt.pointer_id(), now_ms)
            };
            if !actions.is_empty() {
                if let Ok(mut b) = inner.try_borrow_mut() {
                    if dispatch_touch_actions(
                        &mut b,
                        &actions,
                        false,
                        false,
                        now_ms,
                        now_unix_secs(),
                    ) {
                        crate::repaint_coalescer::request();
                    }
                }
            }
        })?;
    }

    // visibilitychange (hidden) + window blur -> drop any in-flight drag.
    {
        let inner = Rc::clone(inner);
        let tracker = Rc::clone(&tracker);
        let doc = document.clone();
        let doc_target: EventTarget = document.clone().into();
        add_listener::<Event, _, _>(&doc_target, "visibilitychange", listeners, move |_evt| {
            if !doc.hidden() {
                return;
            }
            let actions = {
                let Ok(mut tr) = tracker.try_borrow_mut() else {
                    return;
                };
                tr.reset_all()
            };
            if !actions.is_empty() {
                if let Ok(mut b) = inner.try_borrow_mut() {
                    if dispatch_touch_actions(
                        &mut b,
                        &actions,
                        false,
                        false,
                        now_ms_perf(),
                        now_unix_secs(),
                    ) {
                        crate::repaint_coalescer::request();
                    }
                }
            }
        })?;
    }
    {
        let inner = Rc::clone(inner);
        let tracker = Rc::clone(&tracker);
        add_listener::<Event, _, _>(win_target, "blur", listeners, move |_evt| {
            let actions = {
                let Ok(mut tr) = tracker.try_borrow_mut() else {
                    return;
                };
                tr.reset_all()
            };
            if !actions.is_empty() {
                if let Ok(mut b) = inner.try_borrow_mut() {
                    if dispatch_touch_actions(
                        &mut b,
                        &actions,
                        false,
                        false,
                        now_ms_perf(),
                        now_unix_secs(),
                    ) {
                        crate::repaint_coalescer::request();
                    }
                }
            }
        })?;
    }

    // VisualViewport keyboard-inset + CSS env(safe-area-inset-*) observer.
    if let Ok(observer) = MobileViewportObserver::create(window, document) {
        let initial = observer.metrics();
        if let Ok(mut b) = inner.try_borrow_mut() {
            b.host.editor_state_mut().editor_ui.keyboard_occlusion = initial.keyboard_inset;
        }
        if let Some(vv) = window.visual_viewport() {
            let vv_target: EventTarget = vv.into();
            let observer = Rc::new(RefCell::new(observer));
            for event_name in ["resize", "scroll"] {
                let inner = Rc::clone(inner);
                let observer = Rc::clone(&observer);
                add_listener::<Event, _, _>(&vv_target, event_name, listeners, move |_evt| {
                    let next = {
                        let Ok(mut obs) = observer.try_borrow_mut() else {
                            return;
                        };
                        obs.refresh()
                    };
                    if let Some(metrics) = next {
                        if let Ok(mut b) = inner.try_borrow_mut() {
                            let ui = &mut b.host.editor_state_mut().editor_ui;
                            if (ui.keyboard_occlusion - metrics.keyboard_inset).abs() >= 0.5 {
                                ui.keyboard_occlusion = metrics.keyboard_inset;
                                b.host.mark_editor_state_dirty();
                                crate::repaint_coalescer::request();
                            }
                        }
                    }
                })?;
            }
        }
    }

    Ok(())
}
