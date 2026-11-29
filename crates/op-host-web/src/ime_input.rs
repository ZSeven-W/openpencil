//! Hidden IME-capture `<textarea>` for the CanvasKit web shell (#54 + Wave 2 mobile IME).
//!
//! The editor renders to a `<canvas>`, which is not an editable element, so a
//! browser IME (CJK / mobile soft keyboard) has nowhere to compose — composition
//! events never fire and iOS Safari refuses to open the software keyboard.
//!
//! Mobile browser invariants:
//! - The proxy is a `<textarea>` styled with `font-size:16px;` so iOS Safari
//!   never triggers automatic viewport zoom when focusing an editable element
//!   (Safari zooms any input with computed font-size < 16 px).
//! - Programmatic `.focus()` must execute synchronously inside the native DOM
//!   `pointerup` / `touchend` user-activation call stack (`focus_from_user_gesture`),
//!   because iOS Safari ignores `.focus()` called later inside `requestAnimationFrame`.
//! - `compositionend` and `beforeinput` are wired in `canvaskit/mount.rs` to
//!   `WidgetHost::apply_ime` / `apply_paste_text`.
//!
//! Compiled under both the `web` stub and the production `canvaskit` build;
//! only the latter wires it, so its surface reads as dead code under `web`.
#![cfg_attr(not(feature = "web"), allow(dead_code))]

use wasm_bindgen::JsCast;
use web_sys::HtmlTextAreaElement;

/// The id of the hidden IME proxy element appended next to the canvas.
const INPUT_ID: &str = "op-ime-input";
/// HTML tag used for the hidden IME capture proxy.
pub(crate) const IME_PROXY_TAG: &str = "textarea";
/// Minimum CSS font-size (px) required to prevent iOS Safari focus auto-zoom.
pub(crate) const IME_PROXY_FONT_SIZE_PX: u32 = 16;

/// Off-screen-but-focusable style. NOT `display:none` / `visibility:hidden`
/// (both block focus + IME composition); uses `opacity:0` + `pointer-events:none`
/// and `font-size:16px` so it stays invisible, unclickable, and zoom-safe on iOS.
const HIDDEN_STYLE_TAIL: &str = "width:1px;height:1px;\
opacity:0;border:0;padding:0;margin:0;resize:none;overflow:hidden;\
pointer-events:none;z-index:-1;";

/// Build the complete inline CSS style for the hidden IME proxy positioned at
/// CSS-viewport coordinates `(left, top)`.
pub(crate) fn build_proxy_style(left: i32, top: i32) -> String {
    format!(
        "position:fixed;left:{left}px;top:{top}px;font-size:{IME_PROXY_FONT_SIZE_PX}px;\
line-height:{IME_PROXY_FONT_SIZE_PX}px;{HIDDEN_STYLE_TAIL}"
    )
}

/// Owns the hidden IME `<textarea>` and tracks its focus state so we only call
/// `focus()` / `blur()` on a transition (no per-frame focus churn).
pub(crate) struct ImeInput {
    input: HtmlTextAreaElement,
    focused: bool,
    position: Option<(i32, i32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FocusAction {
    Focus,
    Blur,
    None,
}

fn focus_action(want: bool, cached: bool, owns_dom_focus: bool) -> FocusAction {
    match (want, cached, owns_dom_focus) {
        (true, true, true) | (false, false, false) => FocusAction::None,
        (true, _, _) => FocusAction::Focus,
        (false, _, _) => FocusAction::Blur,
    }
}

impl ImeInput {
    /// Create the hidden `<textarea>` proxy and append it as a sibling of
    /// `canvas` (or, if that fails, to `<body>`). Returns `None` only if the
    /// DOM is unreachable.
    pub(crate) fn create(canvas: &web_sys::HtmlCanvasElement) -> Option<Self> {
        let document = canvas
            .owner_document()
            .or_else(|| web_sys::window().and_then(|w| w.document()))?;

        // Reuse an existing `<textarea>` across re-mounts; if a stale non-textarea
        // element occupies INPUT_ID, remove it before creating the new proxy.
        let existing = document.get_element_by_id(INPUT_ID);
        let input: HtmlTextAreaElement =
            match existing.and_then(|el| match el.dyn_into::<HtmlTextAreaElement>() {
                Ok(textarea) => Some(textarea),
                Err(stale) => {
                    stale.remove();
                    None
                }
            }) {
                Some(textarea) => {
                    let _ = textarea.set_attribute("style", &build_proxy_style(0, 0));
                    textarea
                }
                None => {
                    let el = document.create_element(IME_PROXY_TAG).ok()?;
                    let el: HtmlTextAreaElement = el.dyn_into::<HtmlTextAreaElement>().ok()?;
                    el.set_id(INPUT_ID);
                    let _ = el.set_attribute("style", &build_proxy_style(0, 0));
                    let _ = el.set_attribute("aria-hidden", "true");
                    let _ = el.set_attribute("tabindex", "-1");
                    // Keep the browser from autofilling / autocorrecting the
                    // throwaway composition buffer.
                    let _ = el.set_attribute("autocomplete", "off");
                    let _ = el.set_attribute("autocorrect", "off");
                    let _ = el.set_attribute("autocapitalize", "off");
                    let _ = el.set_attribute("spellcheck", "false");
                    let _ = el.set_attribute("inputmode", "text");
                    if let Some(parent) = canvas.parent_node() {
                        let _ = parent.append_child(&el);
                    } else if let Some(body) = document.body() {
                        let _ = body.append_child(&el);
                    }
                    el
                }
            };

        Some(Self {
            input,
            focused: false,
            position: None,
        })
    }

    /// The proxy `<textarea>` element — `canvaskit/mount.rs` attaches the
    /// `compositionstart` / `compositionend` / `beforeinput` listeners to it.
    pub(crate) fn input(&self) -> &HtmlTextAreaElement {
        &self.input
    }

    /// Whether this proxy is `document.activeElement` right now. The `keydown`
    /// text gate reads this (not the cached flag) so a failed `focus()` falls
    /// back to typing from `keydown`.
    pub(crate) fn owns_dom_focus(&self) -> bool {
        self.input
            .owner_document()
            .and_then(|document| document.active_element())
            .is_some_and(|active| {
                let active: wasm_bindgen::JsValue = active.into();
                let input: wasm_bindgen::JsValue = self.input.clone().into();
                js_sys::Object::is(&active, &input)
            })
    }

    /// Synchronously focus or blur the proxy inside a user-activation event
    /// handler (`pointerup` / `touchend`). On iOS Safari, calling `.focus()`
    /// synchronously within the gesture call stack is required to summon the
    /// software keyboard.
    pub(crate) fn focus_from_user_gesture(&mut self, want: bool) {
        if want {
            self.focused = true;
            let _ = self.input.focus();
        } else {
            self.sync_focus(false);
        }
    }

    /// Drive focus from the host's text-input-active state. The cached flag is
    /// only a churn hint: a canvas press can move real DOM focus to the canvas
    /// without changing host input ownership, so every sync also verifies
    /// `document.activeElement` and repairs focus when they diverge.
    pub(crate) fn sync_focus(&mut self, want: bool) {
        match focus_action(want, self.focused, self.owns_dom_focus()) {
            FocusAction::Focus => {
                self.focused = true;
                let _ = self.input.focus();
            }
            FocusAction::Blur => {
                self.focused = false;
                let _ = self.input.blur();
            }
            FocusAction::None => {}
        }
    }

    /// Place the invisible DOM caret at a CSS-viewport point. Integer pixels
    /// keep style churn deterministic while remaining more precise than the
    /// platform candidate-window placement itself.
    pub(crate) fn sync_position(&mut self, left: f64, top: f64) {
        let next = (left.round() as i32, top.round() as i32);
        if self.position == Some(next) {
            return;
        }
        self.position = Some(next);
        let _ = self
            .input
            .set_attribute("style", &build_proxy_style(next.0, next.1));
    }

    /// Empty the throwaway composition buffer (called on composition
    /// start/end) so it never accumulates committed text — the commit is read
    /// from the event's `data`, never the textarea value.
    pub(crate) fn clear(&self) {
        self.input.set_value("");
    }
}

#[cfg(test)]
mod tests {
    use super::{
        build_proxy_style, focus_action, FocusAction, IME_PROXY_FONT_SIZE_PX, IME_PROXY_TAG,
    };

    #[test]
    fn focus_action_repairs_dom_focus_lost_while_host_stays_active() {
        assert_eq!(focus_action(true, true, false), FocusAction::Focus);
    }

    #[test]
    fn focus_action_blurs_reused_dom_input_when_host_is_inactive() {
        assert_eq!(focus_action(false, false, true), FocusAction::Blur);
    }

    #[test]
    fn focus_action_avoids_churn_when_cache_and_dom_agree() {
        assert_eq!(focus_action(true, true, true), FocusAction::None);
        assert_eq!(focus_action(false, false, false), FocusAction::None);
    }

    #[test]
    fn ime_proxy_uses_16px_textarea_to_prevent_ios_safari_zoom() {
        assert_eq!(IME_PROXY_TAG, "textarea");
        const { assert!(IME_PROXY_FONT_SIZE_PX >= 16) };
        let style = build_proxy_style(120, 340);
        assert!(style.contains("font-size:16px;"));
        assert!(style.contains("position:fixed;left:120px;top:340px;"));
        assert!(style.contains("opacity:0;"));
        assert!(style.contains("pointer-events:none;"));
    }
}
