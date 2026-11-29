//! Web renderer query/config resolver (`?renderer=wgpu`, Wave 4 pure-Rust cutover).
//!
//! CanvasKit has been decommissioned; `wgpu` (WebGPU primary + WebGL2 fallback)
//! is the sole active web renderer. Legacy `?renderer=ck` / `?renderer=canvaskit`
//! bookmarks still resolve cleanly to `Wgpu` with an explanatory fallback notice
//! rather than failing mount.

use std::fmt;

use thiserror::Error;
use wasm_bindgen::prelude::*;

/// URL query parameter name selecting the browser renderer backend.
pub const RENDERER_QUERY_PARAM: &str = "renderer";

/// Active web renderer backend (`Wgpu`: WebGPU primary + WebGL2 fallback).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WebRendererKind {
    #[default]
    Wgpu,
}

impl WebRendererKind {
    /// Parse a `?renderer=` value (case-insensitive, trimmed).
    /// Empty string, `"wgpu"`, and `"webgpu"` select [`Self::Wgpu`].
    /// Legacy `"ck"` / `"canvaskit"` tokens return [`WebRendererError::CanvasKitRetired`].
    pub fn parse(raw: &str) -> Result<Self, WebRendererError> {
        let normalized = raw.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "" | "wgpu" | "webgpu" => Ok(Self::Wgpu),
            "ck" | "canvaskit" => Err(WebRendererError::CanvasKitRetired),
            _ => Err(WebRendererError::UnknownRenderer {
                value: raw.trim().to_string(),
            }),
        }
    }

    /// Canonical short token (`"wgpu"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Wgpu => "wgpu",
        }
    }

    /// Default renderer active for this build (`Wgpu`).
    pub const fn default_for_build() -> Self {
        Self::Wgpu
    }

    /// Parse `?renderer=` from a browser `window.location.search` string.
    /// Always resolves to `Wgpu`, recording a warning notice for retired or unknown tokens.
    pub fn from_query_string(search: &str) -> WebRendererResolution {
        let Some(raw) = extract_query_param(search, RENDERER_QUERY_PARAM) else {
            return WebRendererResolution::default();
        };
        match Self::parse(raw) {
            Ok(Self::Wgpu) => WebRendererResolution::default(),
            Err(WebRendererError::CanvasKitRetired) => WebRendererResolution {
                requested: Self::Wgpu,
                active: Self::Wgpu,
                fallback_reason: Some(WebRendererFallbackReason::CanvasKitRetired),
            },
            Err(WebRendererError::UnknownRenderer { value }) => WebRendererResolution {
                requested: Self::Wgpu,
                active: Self::Wgpu,
                fallback_reason: Some(WebRendererFallbackReason::InvalidQueryValue(value)),
            },
        }
    }
}

impl fmt::Display for WebRendererKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Structured error returned when parsing an explicit web renderer token fails.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WebRendererError {
    #[error("CanvasKit renderer has been retired; use 'wgpu' (WebGPU/WebGL2)")]
    CanvasKitRetired,

    #[error("unknown web renderer '{value}' (expected 'wgpu' or 'webgpu')")]
    UnknownRenderer { value: String },
}

/// Explains why a query parameter was normalized onto `Wgpu`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebRendererFallbackReason {
    /// Legacy `?renderer=ck` / `?renderer=canvaskit` was requested after CanvasKit removal.
    CanvasKitRetired,
    /// `?renderer=` contained an unrecognized token.
    InvalidQueryValue(String),
}

impl fmt::Display for WebRendererFallbackReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CanvasKitRetired => f.write_str(
                "CanvasKit has been removed; routing legacy ?renderer=ck request to wgpu (WebGPU/WebGL2)",
            ),
            Self::InvalidQueryValue(value) => write!(
                f,
                "unrecognized ?renderer={value}; defaulting to wgpu (WebGPU/WebGL2)"
            ),
        }
    }
}

/// Resolved requested + active web renderer kind for one page mount.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebRendererResolution {
    pub requested: WebRendererKind,
    pub active: WebRendererKind,
    pub fallback_reason: Option<WebRendererFallbackReason>,
}

impl Default for WebRendererResolution {
    fn default() -> Self {
        Self {
            requested: WebRendererKind::Wgpu,
            active: WebRendererKind::Wgpu,
            fallback_reason: None,
        }
    }
}

/// JS-callable canonical `?renderer=` resolver. Always returns `"wgpu"`.
#[wasm_bindgen]
pub fn resolve_web_renderer(search: &str) -> String {
    WebRendererKind::from_query_string(search)
        .active
        .as_str()
        .to_string()
}

fn extract_query_param<'a>(search: &'a str, key: &str) -> Option<&'a str> {
    let query = search.strip_prefix('?').unwrap_or(search);
    let query = query.split('#').next().unwrap_or(query);
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let mut parts = pair.splitn(2, '=');
        let name = parts.next().unwrap_or("");
        if name.eq_ignore_ascii_case(key) {
            return Some(parts.next().unwrap_or(""));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wgpu_and_reports_retired_canvaskit_cleanly() {
        assert_eq!(WebRendererKind::parse(""), Ok(WebRendererKind::Wgpu));
        assert_eq!(WebRendererKind::parse("wgpu"), Ok(WebRendererKind::Wgpu));
        assert_eq!(WebRendererKind::parse("WebGPU"), Ok(WebRendererKind::Wgpu));
        assert_eq!(
            WebRendererKind::parse("ck"),
            Err(WebRendererError::CanvasKitRetired)
        );
        assert_eq!(
            WebRendererKind::parse("CanvasKit"),
            Err(WebRendererError::CanvasKitRetired)
        );
        assert_eq!(
            WebRendererKind::parse("webgl1"),
            Err(WebRendererError::UnknownRenderer {
                value: "webgl1".to_string()
            })
        );
    }

    #[test]
    fn query_resolution_defaults_to_wgpu_and_handles_legacy_tokens() {
        assert_eq!(
            WebRendererKind::from_query_string(""),
            WebRendererResolution::default()
        );
        assert_eq!(
            WebRendererKind::from_query_string("?tenant=acme&renderer=wgpu#top"),
            WebRendererResolution::default()
        );
        assert_eq!(
            WebRendererKind::from_query_string("?embed=vscode&renderer=ck"),
            WebRendererResolution {
                requested: WebRendererKind::Wgpu,
                active: WebRendererKind::Wgpu,
                fallback_reason: Some(WebRendererFallbackReason::CanvasKitRetired),
            }
        );
        assert_eq!(
            WebRendererKind::from_query_string("?renderer=unknown"),
            WebRendererResolution {
                requested: WebRendererKind::Wgpu,
                active: WebRendererKind::Wgpu,
                fallback_reason: Some(WebRendererFallbackReason::InvalidQueryValue(
                    "unknown".into()
                )),
            }
        );
        assert_eq!(resolve_web_renderer("?renderer=ck"), "wgpu");
        assert_eq!(resolve_web_renderer("?renderer=wgpu"), "wgpu");
        assert_eq!(resolve_web_renderer(""), "wgpu");
    }
}
