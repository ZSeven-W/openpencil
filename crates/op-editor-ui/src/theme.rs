//! OpenPencil editor theme tokens — Step 4 visual lift.
//!
//! Mirrors the TS app's shadcn-dark palette (apps/web/src/styles.css) so
//! the Rust shell renders the same color semantics without literal hex
//! strings sprinkled through widget code. Light theme is stubbed for
//! parity with the TS theme switch but Step 4 only ships the dark
//! palette (the TS app boots in dark by default — see the `dark`
//! class on `<html>`).
//!
//! Tokens follow shadcn naming so a TS reader maps them 1:1:
//! - `background` — root canvas behind everything
//! - `foreground` — primary text on `background`
//! - `card` / `card_foreground` — panel surfaces (LayerPanel, RightPanel)
//! - `popover` / `popover_foreground` — floating overlays (AIChatPanel)
//! - `primary` / `primary_foreground` — accent (selected tool, active row)
//! - `muted` / `muted_foreground` — subdued text + dividers
//! - `border` — 1px hairlines between sections
//! - `accent` — hover background on neutral controls
//! - `destructive` — error red (kept here for future use)

use crate::Color;

/// WCAG 2.1 Level AA minimum contrast ratio for normal text.
pub const WCAG_AA_CONTRAST_RATIO: f32 = 4.5;
/// WCAG 2.1 Level AAA minimum contrast ratio for normal text and high-contrast
/// mode (spec §4.7).
pub const WCAG_AAA_CONTRAST_RATIO: f32 = 7.0;
/// Standard focus-visible ring stroke width in logical pixels.
pub const FOCUS_RING_DEFAULT_WIDTH_PX: f32 = 1.5;
/// High-contrast focus-visible ring stroke width in logical pixels (spec §4.7).
pub const FOCUS_RING_HIGH_CONTRAST_WIDTH_PX: f32 = 2.0;

/// Focus-visible outline tokens resolved from a [`Theme`] and high-contrast
/// preference (spec §4.7).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FocusRingTokens {
    /// Primary focus ring stroke color.
    pub color: Color,
    /// Optional contrasting outer halo color (alpha `0.0` disables the halo).
    pub outer_halo: Color,
    /// Stroke width of the focus ring (`2.0px` in high-contrast mode).
    pub width_px: f32,
    /// Outward offset from the target's bounds in logical pixels.
    pub offset_px: f32,
}

/// Construct a `Color` from RGB byte triples + a 0..=1 alpha.
const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

/// Editor color tokens. Constructed once via `Theme::dark()`; widgets
/// receive a `&Theme` through `LayoutCx` / a host-owned theme cache so
/// changing the theme is one swap, not a rebuild of every widget.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub background: Color,
    pub foreground: Color,
    pub card: Color,
    pub card_foreground: Color,
    pub popover: Color,
    pub popover_foreground: Color,
    pub primary: Color,
    pub primary_foreground: Color,
    pub muted: Color,
    pub muted_foreground: Color,
    pub border: Color,
    pub accent: Color,
    pub accent_foreground: Color,
    pub destructive: Color,
    /// Text on a `destructive` surface (shadcn `--destructive-foreground`).
    pub destructive_foreground: Color,
    /// Secondary neutral surface + its foreground (shadcn `--secondary`).
    pub secondary: Color,
    pub secondary_foreground: Color,
    /// Form-field border (shadcn `--input`) — input box + switch off-track.
    pub input: Color,
    /// Focus-visible ring color (shadcn `--ring`).
    pub ring: Color,
    /// Solid background of an icon-only toolbar button on hover.
    pub button_hover: Color,
    /// Slightly lighter than `card` — used for the active page
    /// tab + neutral row highlights.
    pub row_selected: Color,
    /// Primary-tinted row highlight (e.g. selected layer row).
    /// Approximates `bg-blue-500/15` from the TS app.
    pub row_selected_primary: Color,
    /// Infinite-canvas surface behind document nodes. Slightly
    /// lighter than `background` so the canvas reads as a distinct
    /// surface (matches the TS app's `oklch(0.145 0 0)` ≈ `#252525`
    /// canvas tone, dialed back a touch for OP's chrome).
    pub canvas_surface: Color,
    /// Fill for user message bubbles in the AI chat transcript.
    /// Follows the overall neutral shell: a distinct graphite chip
    /// in both themes, with dedicated foreground for contrast.
    pub user_bubble: Color,
    pub user_bubble_foreground: Color,
    /// Success green for the ✓ ring on completed tool/step cards
    /// (#27 reference: ~#3FB950, matches GitHub's success green).
    pub status_success: Color,
    /// Warning amber for advisory text (provider not-installed /
    /// probe-warning lines) — tailwind amber-500 `#F59E0B`, the TS
    /// notInstalled / warning text color.
    pub status_warning: Color,
    /// Gold accent for the speed/effort chip in the AI chat bottom
    /// toolbar (#27: ⚡ icon + "2x" label in this color, no bg).
    /// ~#FFD93D (warm yellow, readable on dark panels).
    pub speed_accent: Color,
}

impl Theme {
    /// Dark palette tuned to the TS screenshot. Values eyeballed from
    /// the screenshot + apps/web/src/styles.css `.dark` block — exact
    /// hex parity isn't a goal, semantic parity is.
    pub const fn dark() -> Self {
        Self {
            background: rgb(0x12, 0x12, 0x12),
            foreground: rgb(0xfa, 0xfa, 0xfa),
            card: rgb(0x1e, 0x1e, 0x1e),
            card_foreground: rgb(0xfa, 0xfa, 0xfa),
            popover: rgb(0x18, 0x18, 0x18),
            popover_foreground: rgb(0xfa, 0xfa, 0xfa),
            primary: rgb(0x3b, 0x82, 0xf6),
            primary_foreground: rgb(0xff, 0xff, 0xff),
            muted: rgb(0x27, 0x27, 0x27),
            muted_foreground: rgb(0xa3, 0xa3, 0xa3),
            border: rgb(0x31, 0x31, 0x31),
            accent: rgb(0x2d, 0x2d, 0x2d),
            accent_foreground: rgb(0xfa, 0xfa, 0xfa),
            destructive: rgb(0xef, 0x44, 0x44),
            destructive_foreground: rgb(0xfa, 0xfa, 0xfa),
            secondary: rgb(0x2a, 0x2a, 0x2a),
            secondary_foreground: rgb(0xfa, 0xfa, 0xfa),
            input: rgb(0x34, 0x34, 0x34),
            ring: rgb(0x3b, 0x82, 0xf6),
            button_hover: rgba(0xff, 0xff, 0xff, 0.06),
            row_selected: rgb(0x30, 0x30, 0x30),
            row_selected_primary: rgba(0x3b, 0x82, 0xf6, 0.22),
            // Pencil-like dark canvas, kept slightly warmer/lighter than the shell.
            canvas_surface: rgb(0x1b, 0x1b, 0x1b),
            user_bubble: rgb(0x50, 0x52, 0x60),
            user_bubble_foreground: rgb(0xff, 0xff, 0xff),
            // GitHub-style success green ~#3FB950 for completed ✓ rings.
            status_success: rgb(0x3f, 0xb9, 0x50),
            // Warning amber is the same in both themes (amber-500).
            status_warning: rgb(0xf5, 0x9e, 0x0b),
            // #FFD93D — warm yellow for the ⚡ speed chip icon + label.
            speed_accent: rgb(0xff, 0xd9, 0x3d),
        }
    }

    /// Light palette stub. Step 4 boots the editor in dark; light is
    /// kept so the TopBar's theme toggle has somewhere to land in
    /// Step 5 without another schema change.
    pub const fn light() -> Self {
        Self {
            background: rgb(0xef, 0xef, 0xef),
            foreground: rgb(0x1d, 0x1d, 0x1f),
            card: rgb(0xf7, 0xf7, 0xf7),
            card_foreground: rgb(0x1d, 0x1d, 0x1f),
            popover: rgb(0xff, 0xff, 0xff),
            popover_foreground: rgb(0x1d, 0x1d, 0x1f),
            primary: rgb(0x3b, 0x82, 0xf6),
            primary_foreground: rgb(0xff, 0xff, 0xff),
            muted: rgb(0xe9, 0xe9, 0xe9),
            muted_foreground: rgb(0x68, 0x68, 0x6d),
            border: rgb(0xd8, 0xd8, 0xda),
            accent: rgb(0xe8, 0xe8, 0xea),
            accent_foreground: rgb(0x1d, 0x1d, 0x1f),
            destructive: rgb(0xef, 0x44, 0x44),
            destructive_foreground: rgb(0xfa, 0xfa, 0xfa),
            secondary: rgb(0xea, 0xea, 0xec),
            secondary_foreground: rgb(0x1d, 0x1d, 0x1f),
            input: rgb(0xe1, 0xe1, 0xe4),
            ring: rgb(0x3b, 0x82, 0xf6),
            button_hover: rgba(0x00, 0x00, 0x00, 0.06),
            row_selected: rgb(0xe4, 0xe4, 0xe7),
            row_selected_primary: rgba(0x3b, 0x82, 0xf6, 0.18),
            // Pencil-like light canvas, distinct from side panels but not stark white.
            canvas_surface: rgb(0xf3, 0xf3, 0xf3),
            user_bubble: rgb(0x5f, 0x62, 0x70),
            user_bubble_foreground: rgb(0xff, 0xff, 0xff),
            // Success green is the same in both themes.
            status_success: rgb(0x3f, 0xb9, 0x50),
            // Warning amber is the same in both themes (amber-500).
            status_warning: rgb(0xf5, 0x9e, 0x0b),
            // Slightly muted gold for light backgrounds (same hue as dark).
            speed_accent: rgb(0xd4, 0xa0, 0x10),
        }
    }

    /// High-contrast dark palette where every foreground/surface and focus-ring
    /// pairing exceeds WCAG AAA (`>= 7.0:1`, spec §4.7).
    pub const fn high_contrast_dark() -> Self {
        Self {
            background: rgb(0x00, 0x00, 0x00),
            foreground: rgb(0xff, 0xff, 0xff),
            card: rgb(0x0a, 0x0a, 0x0a),
            card_foreground: rgb(0xff, 0xff, 0xff),
            popover: rgb(0x05, 0x05, 0x05),
            popover_foreground: rgb(0xff, 0xff, 0xff),
            primary: rgb(0x60, 0xa5, 0xfa),
            primary_foreground: rgb(0x00, 0x00, 0x00),
            muted: rgb(0x14, 0x14, 0x14),
            muted_foreground: rgb(0xe0, 0xe0, 0xe0),
            border: rgb(0xd4, 0xd4, 0xd4),
            accent: rgb(0x1a, 0x1a, 0x1a),
            accent_foreground: rgb(0xff, 0xff, 0xff),
            destructive: rgb(0xff, 0x7a, 0x7a),
            destructive_foreground: rgb(0x00, 0x00, 0x00),
            secondary: rgb(0x18, 0x18, 0x18),
            secondary_foreground: rgb(0xff, 0xff, 0xff),
            input: rgb(0xc8, 0xc8, 0xc8),
            ring: rgb(0xff, 0xe6, 0x00),
            button_hover: rgba(0xff, 0xff, 0xff, 0.16),
            row_selected: rgb(0x24, 0x24, 0x24),
            row_selected_primary: rgba(0x60, 0xa5, 0xfa, 0.32),
            canvas_surface: rgb(0x08, 0x08, 0x08),
            user_bubble: rgb(0x1f, 0x29, 0x37),
            user_bubble_foreground: rgb(0xff, 0xff, 0xff),
            status_success: rgb(0x4a, 0xde, 0x80),
            status_warning: rgb(0xfd, 0xe0, 0x47),
            speed_accent: rgb(0xff, 0xe6, 0x00),
        }
    }

    /// High-contrast light palette where every foreground/surface and focus-ring
    /// pairing exceeds WCAG AAA (`>= 7.0:1`, spec §4.7).
    pub const fn high_contrast_light() -> Self {
        Self {
            background: rgb(0xff, 0xff, 0xff),
            foreground: rgb(0x00, 0x00, 0x00),
            card: rgb(0xf8, 0xf8, 0xf8),
            card_foreground: rgb(0x00, 0x00, 0x00),
            popover: rgb(0xff, 0xff, 0xff),
            popover_foreground: rgb(0x00, 0x00, 0x00),
            primary: rgb(0x00, 0x3e, 0xb3),
            primary_foreground: rgb(0xff, 0xff, 0xff),
            muted: rgb(0xed, 0xed, 0xed),
            muted_foreground: rgb(0x1f, 0x1f, 0x1f),
            border: rgb(0x26, 0x26, 0x26),
            accent: rgb(0xe5, 0xe5, 0xe5),
            accent_foreground: rgb(0x00, 0x00, 0x00),
            destructive: rgb(0x99, 0x00, 0x00),
            destructive_foreground: rgb(0xff, 0xff, 0xff),
            secondary: rgb(0xe8, 0xe8, 0xe8),
            secondary_foreground: rgb(0x00, 0x00, 0x00),
            input: rgb(0x33, 0x33, 0x33),
            ring: rgb(0x00, 0x33, 0x99),
            button_hover: rgba(0x00, 0x00, 0x00, 0.14),
            row_selected: rgb(0xd4, 0xd4, 0xd8),
            row_selected_primary: rgba(0x00, 0x3e, 0xb3, 0.22),
            canvas_surface: rgb(0xf4, 0xf4, 0xf4),
            user_bubble: rgb(0x11, 0x18, 0x27),
            user_bubble_foreground: rgb(0xff, 0xff, 0xff),
            status_success: rgb(0x14, 0x53, 0x2d),
            status_warning: rgb(0x78, 0x35, 0x0f),
            speed_accent: rgb(0x71, 0x3f, 0x12),
        }
    }

    /// Resolve a palette for `mode` and optional OS `high_contrast` preference.
    pub const fn for_mode(mode: op_editor_core::ThemeMode, high_contrast: bool) -> Self {
        match (mode, high_contrast) {
            (op_editor_core::ThemeMode::Dark, false) => Self::dark(),
            (op_editor_core::ThemeMode::Light, false) => Self::light(),
            (op_editor_core::ThemeMode::Dark, true) => Self::high_contrast_dark(),
            (op_editor_core::ThemeMode::Light, true) => Self::high_contrast_light(),
        }
    }

    /// Resolve focus-visible ring tokens for this theme. High-contrast mode
    /// enforces a `2.0px` stroke width and contrasting outer halo (spec §4.7).
    pub const fn focus_ring(&self, high_contrast: bool) -> FocusRingTokens {
        if high_contrast {
            FocusRingTokens {
                color: self.ring,
                outer_halo: self.background,
                width_px: FOCUS_RING_HIGH_CONTRAST_WIDTH_PX,
                offset_px: 2.0,
            }
        } else {
            FocusRingTokens {
                color: self.ring,
                outer_halo: rgba(0, 0, 0, 0.0),
                width_px: FOCUS_RING_DEFAULT_WIDTH_PX,
                offset_px: 1.0,
            }
        }
    }

    /// Compute the WCAG 2.1 contrast ratio `(L1 + 0.05) / (L2 + 0.05)` between
    /// two opaque sRGB colors (`1.0..=21.0`).
    pub fn wcag_contrast_ratio(fg: Color, bg: Color) -> f32 {
        let l1 = relative_luminance(fg);
        let l2 = relative_luminance(bg);
        let (lighter, darker) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (lighter + 0.05) / (darker + 0.05)
    }

    /// Whether `(fg, bg)` meets WCAG 2.1 AA (`>= 4.5:1`).
    pub fn meets_wcag_aa(fg: Color, bg: Color) -> bool {
        Self::wcag_contrast_ratio(fg, bg) >= WCAG_AA_CONTRAST_RATIO
    }

    /// Whether `(fg, bg)` meets WCAG 2.1 AAA (`>= 7.0:1`, spec §4.7).
    pub fn meets_wcag_aaa(fg: Color, bg: Color) -> bool {
        Self::wcag_contrast_ratio(fg, bg) >= WCAG_AAA_CONTRAST_RATIO
    }

    /// Bridge this OpenPencil [`Theme`] into a [`jian_kit::Theme`] with the
    /// requested [`crate::Density`] and high-contrast focus-ring width.
    pub fn to_jian_kit_theme(
        &self,
        density: crate::Density,
        high_contrast: bool,
    ) -> jian_kit::Theme {
        let is_light = relative_luminance(self.background) > 0.45;
        let mode = match (is_light, high_contrast) {
            (false, false) => jian_kit::ThemeMode::Dark,
            (true, false) => jian_kit::ThemeMode::Light,
            (false, true) => jian_kit::ThemeMode::HighContrastDark,
            (true, true) => jian_kit::ThemeMode::HighContrastLight,
        };
        let kit_density = density.to_jian_kit_density();
        let focus = self.focus_ring(high_contrast);
        let backdrop_alpha = if high_contrast {
            if is_light {
                0.60
            } else {
                0.78
            }
        } else if is_light {
            0.40
        } else {
            0.55
        };
        jian_kit::Theme {
            mode,
            density: kit_density,
            background: self.background,
            surface: self.card,
            surface_elevated: self.popover,
            surface_hover: self.accent,
            border: self.border,
            border_strong: self.input,
            text_primary: self.foreground,
            text_secondary: self.card_foreground,
            text_muted: self.muted_foreground,
            accent: self.primary,
            accent_hover: self.primary,
            accent_foreground: self.primary_foreground,
            destructive: self.destructive,
            destructive_foreground: self.destructive_foreground,
            success: self.status_success,
            warning: self.status_warning,
            focus_ring: focus.color,
            focus_ring_width: focus.width_px,
            overlay_backdrop: Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: backdrop_alpha,
            },
            radius_sm: 4.0,
            radius_md: 6.0,
            radius_lg: 10.0,
        }
    }
}

fn srgb_to_linear(channel: f32) -> f32 {
    let c = channel.clamp(0.0, 1.0);
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn relative_luminance(color: Color) -> f32 {
    0.2126 * srgb_to_linear(color.r)
        + 0.7152 * srgb_to_linear(color.g)
        + 0.0722 * srgb_to_linear(color.b)
}

impl Default for Theme {
    fn default() -> Self {
        Self::dark()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_and_light_have_distinct_backgrounds() {
        let d = Theme::dark();
        let l = Theme::light();
        assert!(d.background.r < 0.5, "dark bg should be near-black");
        assert!(l.background.r > 0.9, "light bg should be near-white");
    }

    #[test]
    fn primary_is_blue_in_both_themes() {
        // Primary stays the same accent across themes (matches TS:
        // shadcn primary doesn't flip on theme).
        let d = Theme::dark();
        let l = Theme::light();
        assert_eq!(d.primary.r, l.primary.r);
        assert_eq!(d.primary.b, l.primary.b);
    }

    #[test]
    fn light_theme_uses_pencil_like_neutral_shell() {
        let t = Theme::light();
        assert!(t.background.r > 0.90 && t.background.r < 0.97);
        assert!(t.canvas_surface.r > t.background.r);
        assert!(t.card.r > t.background.r);
        assert!(t.border.r < t.card.r);
    }

    #[test]
    fn dark_theme_uses_pencil_like_neutral_shell() {
        let t = Theme::dark();
        assert!(t.background.r > 0.05 && t.background.r < t.card.r);
        assert!(t.canvas_surface.r > t.background.r);
        assert!(t.border.r > t.card.r);
    }

    #[test]
    fn light_user_bubble_is_a_contrasting_graphite_chip() {
        let t = Theme::light();
        assert!(
            t.user_bubble.r < 0.45 && t.user_bubble.g < 0.45 && t.user_bubble.b < 0.50,
            "light user bubble should read as a graphite chip: {:?}",
            t.user_bubble
        );
        assert_eq!(t.user_bubble_foreground, Color::WHITE);
    }

    #[test]
    fn default_is_dark() {
        let t = Theme::default();
        assert!(t.background.r < 0.1, "default theme should be dark");
    }

    #[test]
    fn high_contrast_palettes_meet_wcag_aaa_7_to_1_across_all_semantic_pairs() {
        for (label, theme) in [
            ("high_contrast_dark", Theme::high_contrast_dark()),
            ("high_contrast_light", Theme::high_contrast_light()),
        ] {
            let pairs = [
                ("foreground/background", theme.foreground, theme.background),
                ("card_foreground/card", theme.card_foreground, theme.card),
                (
                    "popover_foreground/popover",
                    theme.popover_foreground,
                    theme.popover,
                ),
                (
                    "primary_foreground/primary",
                    theme.primary_foreground,
                    theme.primary,
                ),
                (
                    "muted_foreground/muted",
                    theme.muted_foreground,
                    theme.muted,
                ),
                (
                    "accent_foreground/accent",
                    theme.accent_foreground,
                    theme.accent,
                ),
                (
                    "destructive_foreground/destructive",
                    theme.destructive_foreground,
                    theme.destructive,
                ),
                (
                    "secondary_foreground/secondary",
                    theme.secondary_foreground,
                    theme.secondary,
                ),
                (
                    "user_bubble_foreground/user_bubble",
                    theme.user_bubble_foreground,
                    theme.user_bubble,
                ),
                ("ring/background", theme.ring, theme.background),
                ("ring/card", theme.ring, theme.card),
                ("border/card", theme.border, theme.card),
            ];
            for (pair_name, fg, bg) in pairs {
                let ratio = Theme::wcag_contrast_ratio(fg, bg);
                assert!(
                    Theme::meets_wcag_aaa(fg, bg),
                    "{label} {pair_name} must meet WCAG AAA >= 7.0:1, got {ratio:.2}:1"
                );
            }
            let ring = theme.focus_ring(true);
            assert_eq!(ring.width_px, 2.0);
            assert!(ring.outer_halo.a > 0.9);
            assert!(Theme::meets_wcag_aaa(ring.color, ring.outer_halo));
        }
    }

    #[test]
    fn for_mode_selects_standard_and_high_contrast_palettes() {
        let std_dark = Theme::for_mode(op_editor_core::ThemeMode::Dark, false);
        let hc_dark = Theme::for_mode(op_editor_core::ThemeMode::Dark, true);
        let hc_light = Theme::for_mode(op_editor_core::ThemeMode::Light, true);
        assert!(hc_dark.background.r < std_dark.background.r);
        assert!(hc_light.background.r > 0.99);
        assert_eq!(
            hc_dark.focus_ring(false).width_px,
            FOCUS_RING_DEFAULT_WIDTH_PX
        );
        assert_eq!(
            hc_dark.focus_ring(true).width_px,
            FOCUS_RING_HIGH_CONTRAST_WIDTH_PX
        );
    }
}
