//! On-demand Web font subsetting & CJK `unicode-range` lazy delivery (spec §4.5.3).
//!
//! Serves three auth-exempt static/cacheable routes from the web daemon:
//! - `GET /api/fonts/manifest` — JSON catalog of available bundled font families,
//!   the initial UI Latin route (`<= 150 KiB` budget), and the CJK `unicode-range`
//!   chunk template.
//! - `GET /api/fonts/ui-latin[?family=<name>]` — initial UI Latin subset
//!   (`<= 150 KiB`), defaulting to `Roboto-Regular.ttf`.
//! - `GET /api/fonts/subset?family=<name>&(chunk=<N>|ranges=U+...|chars=<utf8>)`
//!   — on-demand OpenType subset generated via `subsetter` + a spec-compliant
//!   Format 12 `cmap` table so `fontique`/`parley`/`skrifa` in the browser can
//!   shape text directly from the subsetted bytes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use skrifa::raw::{FontRef, TableProvider};
use skrifa::MetadataProvider;
use subsetter::GlyphRemapper;
use thiserror::Error;

use crate::web_static::StaticReply;

/// Spec §4.5.3 hard ceiling for the initial UI Latin font subset (`150 KiB`).
pub const UI_LATIN_BUDGET_BYTES: usize = 150 * 1024;

/// Route serving the JSON web-font delivery manifest.
pub const FONT_MANIFEST_ROUTE: &str = "/api/fonts/manifest";
/// Route serving the `<= 150 KiB` initial UI Latin subset.
pub const FONT_UI_LATIN_ROUTE: &str = "/api/fonts/ui-latin";
/// Route serving on-demand document subsets and CJK `unicode-range` chunks.
pub const FONT_SUBSET_ROUTE: &str = "/api/fonts/subset";

/// Immutable HTTP cache header for deterministic font subsets.
pub const FONT_CACHE_CONTROL: &str = "public, max-age=31536000, immutable";

/// CJK Unified Ideographs block start (`U+4E00`).
pub const CJK_UNIFIED_START: u32 = 0x4E00;
/// CJK Unified Ideographs block end (`U+9FFF`, inclusive).
pub const CJK_UNIFIED_END: u32 = 0x9FFF;
/// Number of codepoints per CJK `unicode-range` chunk (mirrors Google Fonts chunking).
pub const CJK_CHUNK_SIZE: u32 = 256;

/// Maximum number of codepoints allowed in a single on-demand subset request.
const MAX_SUBSET_CODEPOINTS: usize = 2048;

/// Structured errors for on-demand font subsetting and chunk resolution.
#[derive(Debug, Error)]
pub enum FontSubsetError {
    #[error("invalid font family name: {0}")]
    InvalidFamily(String),
    #[error("invalid unicode-range specification: {0}")]
    InvalidUnicodeRange(String),
    #[error("invalid CJK chunk index {chunk} (valid range: 0..{total})")]
    InvalidChunkIndex { chunk: usize, total: usize },
    #[error("subset request exceeds {max} codepoint limit (got {count})")]
    TooManyCodepoints { count: usize, max: usize },
    #[error("bundled font file not found for family '{0}'")]
    FontNotFound(String),
    #[error("failed to parse OpenType font: {0}")]
    FontParse(String),
    #[error("failed to subset OpenType font: {0}")]
    SubsetFailed(String),
    #[error("initial UI Latin subset ({actual} bytes) exceeds budget ({budget} bytes)")]
    UiLatinBudgetExceeded { actual: usize, budget: usize },
    #[error("I/O error reading bundled font: {0}")]
    Io(#[from] std::io::Error),
}

/// Output of [`subset_font_for_codepoints`].
#[derive(Debug, Clone)]
pub struct SubsettedFont {
    pub bytes: Vec<u8>,
    pub etag: String,
    pub glyph_count: usize,
    pub unicode_range: String,
}

/// Known bundled font files mapped from lowercase family alias -> filename.
const BUNDLED_FONT_TABLE: &[(&str, &str)] = &[
    ("roboto", "Roboto-Regular.ttf"),
    ("inter", "Inter-VF.ttf"),
    ("noto sans sc", "NotoSansSC-VF.ttf"),
    ("notosanssc", "NotoSansSC-VF.ttf"),
    ("noto serif sc", "NotoSerifSC-VF.ttf"),
    ("notoserifsc", "NotoSerifSC-VF.ttf"),
    ("plus jakarta sans", "PlusJakartaSans-VF.ttf"),
    ("archivo", "Archivo-VF.ttf"),
    ("libre caslon text", "LibreCaslonText-VF.ttf"),
    ("space grotesk", "SpaceGrotesk-VF.ttf"),
    ("manrope", "Manrope-VF.ttf"),
    ("outfit", "Outfit-VF.ttf"),
    ("dm sans", "DMSans-VF.ttf"),
    ("dm serif display", "DMSerifDisplay-Regular.ttf"),
    ("dm mono", "DMMono-Regular.ttf"),
    ("instrument serif", "InstrumentSerif-Regular.ttf"),
    ("jetbrains mono", "JetBrainsMono-VF.ttf"),
    ("cormorant garamond", "CormorantGaramond-VF.ttf"),
];

/// Total number of CJK `unicode-range` chunks covering `U+4E00..=U+9FFF`
/// (with chunk 0 also including CJK Symbols/Punctuation & Fullwidth ASCII forms).
pub const fn cjk_chunk_count() -> usize {
    let span = CJK_UNIFIED_END - CJK_UNIFIED_START + 1;
    span.div_ceil(CJK_CHUNK_SIZE) as usize
}

/// Deterministic chunk index for a CJK character, or `None` for non-CJK characters.
pub fn cjk_chunk_for_char(ch: char) -> Option<usize> {
    let cp = ch as u32;
    if (0x3000..=0x303F).contains(&cp) || (0xFF00..=0xFFEF).contains(&cp) {
        return Some(0);
    }
    if (CJK_UNIFIED_START..=CJK_UNIFIED_END).contains(&cp) {
        return Some(((cp - CJK_UNIFIED_START) / CJK_CHUNK_SIZE) as usize);
    }
    None
}

/// Inclusive Unicode ranges `(start, end)` belonging to CJK chunk `chunk_index`.
pub fn cjk_chunk_ranges(chunk_index: usize) -> Result<Vec<(u32, u32)>, FontSubsetError> {
    let total = cjk_chunk_count();
    if chunk_index >= total {
        return Err(FontSubsetError::InvalidChunkIndex {
            chunk: chunk_index,
            total,
        });
    }
    let mut ranges = Vec::new();
    if chunk_index == 0 {
        ranges.push((0x3000, 0x303F));
        ranges.push((0xFF00, 0xFFEF));
    }
    let start = CJK_UNIFIED_START + (chunk_index as u32) * CJK_CHUNK_SIZE;
    let end = (start + CJK_CHUNK_SIZE - 1).min(CJK_UNIFIED_END);
    ranges.push((start, end));
    Ok(ranges)
}

/// Canonical initial UI Latin codepoint set (ASCII printable, Latin-1 Supplement,
/// and core UI punctuation/symbols) designed to stay well under `150 KiB`.
pub fn ui_latin_codepoints() -> BTreeSet<u32> {
    let mut cps = BTreeSet::new();
    for cp in 0x0020u32..=0x007E {
        cps.insert(cp);
    }
    for cp in 0x00A0u32..=0x00FF {
        cps.insert(cp);
    }
    for ch in [
        '–', '—', '‘', '’', '“', '”', '•', '…', '×', '÷', '±', '←', '↑', '→', '↓', '✓', '✕', '⌘',
        '⌥', '⇧',
    ] {
        cps.insert(ch as u32);
    }
    cps
}

/// Parse a CSS `unicode-range` list such as `U+4E00-4EFF,U+3000-303F,U+0041`.
pub fn parse_unicode_ranges(spec: &str) -> Result<Vec<(u32, u32)>, FontSubsetError> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err(FontSubsetError::InvalidUnicodeRange(
            "empty range specification".to_owned(),
        ));
    }
    let mut out = Vec::new();
    for token in trimmed.split(',') {
        let token = token.trim();
        let hex = token
            .strip_prefix("U+")
            .or_else(|| token.strip_prefix("u+"))
            .ok_or_else(|| FontSubsetError::InvalidUnicodeRange(token.to_owned()))?;
        let (start_s, end_s) = match hex.split_once('-') {
            Some((a, b)) => (a, b),
            None => (hex, hex),
        };
        let start = u32::from_str_radix(start_s, 16)
            .map_err(|_| FontSubsetError::InvalidUnicodeRange(token.to_owned()))?;
        let end = u32::from_str_radix(end_s, 16)
            .map_err(|_| FontSubsetError::InvalidUnicodeRange(token.to_owned()))?;
        if start > end || end > 0x10_FFFF {
            return Err(FontSubsetError::InvalidUnicodeRange(token.to_owned()));
        }
        out.push((start, end));
    }
    Ok(out)
}

/// Expand inclusive `(start, end)` ranges into a bounded codepoint set.
pub fn expand_ranges(ranges: &[(u32, u32)]) -> Result<BTreeSet<u32>, FontSubsetError> {
    let mut cps = BTreeSet::new();
    for &(start, end) in ranges {
        for cp in start..=end {
            if char::from_u32(cp).is_some() {
                cps.insert(cp);
                if cps.len() > MAX_SUBSET_CODEPOINTS {
                    return Err(FontSubsetError::TooManyCodepoints {
                        count: cps.len(),
                        max: MAX_SUBSET_CODEPOINTS,
                    });
                }
            }
        }
    }
    Ok(cps)
}

/// Subset an OpenType/TrueType font to `codepoints` using `subsetter` and inject
/// a valid OpenType Format 12 `cmap` table so browser text engines (`fontique` /
/// `parley` / `skrifa`) can shape directly against the subsetted bytes.
pub fn subset_font_for_codepoints(
    font_bytes: &[u8],
    codepoints: &BTreeSet<u32>,
) -> Result<SubsettedFont, FontSubsetError> {
    if codepoints.len() > MAX_SUBSET_CODEPOINTS {
        return Err(FontSubsetError::TooManyCodepoints {
            count: codepoints.len(),
            max: MAX_SUBSET_CODEPOINTS,
        });
    }
    let font = FontRef::new(font_bytes).map_err(|e| FontSubsetError::FontParse(e.to_string()))?;
    let charmap = font.charmap();
    let is_variable = font.fvar().is_ok();

    let mut remapper = GlyphRemapper::new();
    // Always keep glyph 0 (.notdef).
    remapper.remap(0);
    let mut cp_to_old_gid: BTreeMap<u32, u16> = BTreeMap::new();
    for &cp in codepoints {
        if let Some(gid) = charmap.map(cp) {
            let gid_u32 = gid.to_u32();
            if let Ok(gid_u16) = u16::try_from(gid_u32) {
                remapper.remap(gid_u16);
                cp_to_old_gid.insert(cp, gid_u16);
            }
        }
    }

    let raw_subset = if is_variable {
        subsetter::subset_with_variations(font_bytes, 0, &[], &remapper)
            .or_else(|_| subsetter::subset(font_bytes, 0, &remapper))
    } else {
        subsetter::subset(font_bytes, 0, &remapper)
    }
    .map_err(|e| FontSubsetError::SubsetFailed(e.to_string()))?;

    let mut cp_to_new_gid = BTreeMap::new();
    for (cp, old_gid) in cp_to_old_gid {
        if let Some(new_gid) = remapper.get(old_gid) {
            cp_to_new_gid.insert(cp, new_gid);
        }
    }

    let cmap_bytes = build_cmap_format12_table(&cp_to_new_gid);
    let bytes = inject_sfnt_table(&raw_subset, *b"cmap", &cmap_bytes)?;
    let etag = compute_etag(&bytes);
    let unicode_range = format_unicode_range(&cp_to_new_gid.keys().copied().collect());

    Ok(SubsettedFont {
        bytes,
        etag,
        glyph_count: remapper.num_gids() as usize,
        unicode_range,
    })
}

/// Build an initial UI Latin subset and enforce the `<= 150 KiB` spec §4.5.3 budget.
pub fn build_ui_latin_subset(font_bytes: &[u8]) -> Result<SubsettedFont, FontSubsetError> {
    let cps = ui_latin_codepoints();
    let subset = subset_font_for_codepoints(font_bytes, &cps)?;
    if subset.bytes.len() > UI_LATIN_BUDGET_BYTES {
        return Err(FontSubsetError::UiLatinBudgetExceeded {
            actual: subset.bytes.len(),
            budget: UI_LATIN_BUDGET_BYTES,
        });
    }
    Ok(subset)
}

/// Handle `GET /api/fonts/*` routes (`manifest`, `ui-latin`, `subset`).
/// Returns `None` for non-font routes.
pub fn handle_font_subset_request(
    path_and_query: &str,
    bundle_dir: Option<&Path>,
) -> Option<StaticReply> {
    let (route, query) = match path_and_query.split_once('?') {
        Some((p, q)) => (p, q),
        None => (path_and_query, ""),
    };
    if route == FONT_MANIFEST_ROUTE {
        return Some(manifest_reply());
    }
    if route == FONT_UI_LATIN_ROUTE {
        let params = parse_query(query);
        let family = params.get("family").map(String::as_str).unwrap_or("Roboto");
        return Some(match serve_ui_latin(family, bundle_dir) {
            Ok(reply) => reply,
            Err(err) => error_reply(&err),
        });
    }
    if route == FONT_SUBSET_ROUTE {
        let params = parse_query(query);
        return Some(match serve_subset(&params, bundle_dir) {
            Ok(reply) => reply,
            Err(err) => error_reply(&err),
        });
    }
    None
}

fn manifest_reply() -> StaticReply {
    let families: Vec<serde_json::Value> = BUNDLED_FONT_TABLE
        .iter()
        .map(|(alias, file)| {
            serde_json::json!({
                "family": alias,
                "file": file,
            })
        })
        .collect();
    let body = serde_json::json!({
        "uiLatinRoute": FONT_UI_LATIN_ROUTE,
        "uiLatinBudgetBytes": UI_LATIN_BUDGET_BYTES,
        "subsetRoute": FONT_SUBSET_ROUTE,
        "cjkChunkSize": CJK_CHUNK_SIZE,
        "cjkChunkCount": cjk_chunk_count(),
        "families": families,
    })
    .to_string()
    .into_bytes();
    StaticReply {
        status: "200 OK",
        content_type: "application/json",
        body,
        cache_control: Some("public, max-age=3600"),
        etag: None,
        extra_headers: Vec::new(),
    }
}

fn serve_ui_latin(family: &str, bundle_dir: Option<&Path>) -> Result<StaticReply, FontSubsetError> {
    let font_bytes = load_bundled_font_bytes(family, bundle_dir)?;
    let subset = build_ui_latin_subset(&font_bytes)?;
    Ok(font_reply(subset))
}

fn serve_subset(
    params: &BTreeMap<String, String>,
    bundle_dir: Option<&Path>,
) -> Result<StaticReply, FontSubsetError> {
    let family = params
        .get("family")
        .map(String::as_str)
        .ok_or_else(|| FontSubsetError::InvalidFamily("missing 'family' parameter".to_owned()))?;
    let mut cps = BTreeSet::new();
    if let Some(chunk_str) = params.get("chunk") {
        let chunk: usize = chunk_str.parse().map_err(|_| {
            FontSubsetError::InvalidUnicodeRange(format!("invalid chunk '{chunk_str}'"))
        })?;
        let ranges = cjk_chunk_ranges(chunk)?;
        cps.extend(expand_ranges(&ranges)?);
    }
    if let Some(range_str) = params.get("ranges") {
        let ranges = parse_unicode_ranges(range_str)?;
        cps.extend(expand_ranges(&ranges)?);
    }
    if let Some(chars_str) = params.get("chars") {
        for ch in chars_str.chars() {
            cps.insert(ch as u32);
        }
    }
    if cps.is_empty() {
        return Err(FontSubsetError::InvalidUnicodeRange(
            "expected 'chunk', 'ranges', or 'chars' query parameter".to_owned(),
        ));
    }
    let font_bytes = load_bundled_font_bytes(family, bundle_dir)?;
    let subset = subset_font_for_codepoints(&font_bytes, &cps)?;
    Ok(font_reply(subset))
}

fn font_reply(subset: SubsettedFont) -> StaticReply {
    let mut extra_headers = Vec::new();
    if !subset.unicode_range.is_empty() {
        extra_headers.push(("X-Font-Unicode-Range".to_owned(), subset.unicode_range));
    }
    extra_headers.push((
        "X-Font-Glyph-Count".to_owned(),
        subset.glyph_count.to_string(),
    ));
    StaticReply {
        status: "200 OK",
        content_type: "font/ttf",
        body: subset.bytes,
        cache_control: Some(FONT_CACHE_CONTROL),
        etag: Some(subset.etag),
        extra_headers,
    }
}

fn error_reply(err: &FontSubsetError) -> StaticReply {
    let status = match err {
        FontSubsetError::FontNotFound(_) => "404 Not Found",
        FontSubsetError::InvalidFamily(_)
        | FontSubsetError::InvalidUnicodeRange(_)
        | FontSubsetError::InvalidChunkIndex { .. }
        | FontSubsetError::TooManyCodepoints { .. } => "400 Bad Request",
        _ => "500 Internal Server Error",
    };
    StaticReply {
        status,
        content_type: "application/json",
        body: serde_json::json!({ "ok": false, "error": err.to_string() })
            .to_string()
            .into_bytes(),
        cache_control: None,
        etag: None,
        extra_headers: Vec::new(),
    }
}

fn resolve_font_filename(family: &str) -> Result<&'static str, FontSubsetError> {
    let normalized = family.trim().to_ascii_lowercase();
    if normalized.is_empty()
        || normalized.contains('/')
        || normalized.contains('\\')
        || normalized.contains("..")
    {
        return Err(FontSubsetError::InvalidFamily(family.to_owned()));
    }
    BUNDLED_FONT_TABLE
        .iter()
        .find(|(alias, file)| *alias == normalized || file.eq_ignore_ascii_case(&normalized))
        .map(|(_, file)| *file)
        .ok_or_else(|| FontSubsetError::FontNotFound(family.to_owned()))
}

fn load_bundled_font_bytes(
    family: &str,
    bundle_dir: Option<&Path>,
) -> Result<Vec<u8>, FontSubsetError> {
    let filename = resolve_font_filename(family)?;
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = bundle_dir {
        candidates.push(dir.join("assets").join("fonts").join(filename));
    }
    // Dev / workspace fallback paths (mirroring `tools/stage-web-assets.sh`).
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    candidates.push(
        manifest_dir
            .join("..")
            .join("op-host-desktop")
            .join("assets")
            .join("fonts")
            .join(filename),
    );
    candidates.push(
        manifest_dir
            .join("..")
            .join("..")
            .join("packaging")
            .join("shared")
            .join("fonts")
            .join(filename),
    );
    candidates.push(
        manifest_dir
            .join("..")
            .join("op-host-native")
            .join("assets")
            .join(filename),
    );

    for path in candidates {
        if path.is_file() {
            return Ok(std::fs::read(path)?);
        }
    }
    Err(FontSubsetError::FontNotFound(family.to_owned()))
}

fn parse_query(query: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        if let (Some(key), Some(val)) = (percent_decode(k), percent_decode(v)) {
            map.insert(key, val);
        }
    }
    map
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hi = (bytes[i + 1] as char).to_digit(16)?;
                let lo = (bytes[i + 2] as char).to_digit(16)?;
                out.push(((hi << 4) | lo) as u8);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

fn compute_etag(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(20);
    for b in &digest[..10] {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    format!("\"{hex}\"")
}

fn format_unicode_range(codepoints: &BTreeSet<u32>) -> String {
    let mut out = Vec::new();
    let mut iter = codepoints.iter().copied();
    let Some(mut start) = iter.next() else {
        return String::new();
    };
    let mut end = start;
    for cp in iter {
        if cp == end + 1 {
            end = cp;
        } else {
            out.push(format_range_item(start, end));
            start = cp;
            end = cp;
        }
    }
    out.push(format_range_item(start, end));
    out.join(",")
}

fn format_range_item(start: u32, end: u32) -> String {
    if start == end {
        format!("U+{start:04X}")
    } else {
        format!("U+{start:04X}-{end:04X}")
    }
}

/// Build an OpenType `cmap` table with a single Format 12 subtable referenced by
/// both Unicode (platform 0, encoding 4) and Windows (platform 3, encoding 10)
/// encoding records.
fn build_cmap_format12_table(cp_to_gid: &BTreeMap<u32, u16>) -> Vec<u8> {
    let mut groups: Vec<(u32, u32, u32)> = Vec::new();
    for (&cp, &gid) in cp_to_gid {
        let gid_u32 = u32::from(gid);
        if let Some(last) = groups.last_mut() {
            let expected_cp = last.1 + 1;
            let expected_gid = last.2 + (last.1 - last.0 + 1);
            if cp == expected_cp && gid_u32 == expected_gid {
                last.1 = cp;
                continue;
            }
        }
        groups.push((cp, cp, gid_u32));
    }

    // Header (4) + 2 encoding records (16) = 20 bytes before subtable.
    let subtable_offset: u32 = 20;
    let subtable_len: u32 = 16 + (groups.len() as u32) * 12;
    let mut out = Vec::with_capacity((subtable_offset + subtable_len) as usize);

    // cmap header: version = 0, numTables = 2
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&2u16.to_be_bytes());
    // Record 1: Platform 0 (Unicode), Encoding 4 (Full Unicode)
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&4u16.to_be_bytes());
    out.extend_from_slice(&subtable_offset.to_be_bytes());
    // Record 2: Platform 3 (Windows), Encoding 10 (Unicode full repertoire)
    out.extend_from_slice(&3u16.to_be_bytes());
    out.extend_from_slice(&10u16.to_be_bytes());
    out.extend_from_slice(&subtable_offset.to_be_bytes());

    // Format 12 subtable
    out.extend_from_slice(&12u16.to_be_bytes()); // format
    out.extend_from_slice(&0u16.to_be_bytes()); // reserved
    out.extend_from_slice(&subtable_len.to_be_bytes()); // length
    out.extend_from_slice(&0u32.to_be_bytes()); // language
    out.extend_from_slice(&(groups.len() as u32).to_be_bytes()); // numGroups
    for (start_cp, end_cp, start_gid) in groups {
        out.extend_from_slice(&start_cp.to_be_bytes());
        out.extend_from_slice(&end_cp.to_be_bytes());
        out.extend_from_slice(&start_gid.to_be_bytes());
    }
    out
}

/// Insert or replace a single SFNT table in an OpenType/TrueType binary and
/// recompute directory search parameters, table checksums, and `head.checkSumAdjustment`.
fn inject_sfnt_table(
    sfnt: &[u8],
    tag: [u8; 4],
    table_data: &[u8],
) -> Result<Vec<u8>, FontSubsetError> {
    if sfnt.len() < 12 {
        return Err(FontSubsetError::FontParse("truncated SFNT header".into()));
    }
    let sfnt_version = &sfnt[0..4];
    let num_tables = u16::from_be_bytes([sfnt[4], sfnt[5]]) as usize;
    let dir_end = 12 + num_tables * 16;
    if sfnt.len() < dir_end {
        return Err(FontSubsetError::FontParse(
            "truncated SFNT table directory".into(),
        ));
    }

    let mut tables: BTreeMap<[u8; 4], Vec<u8>> = BTreeMap::new();
    for i in 0..num_tables {
        let rec = &sfnt[12 + i * 16..12 + (i + 1) * 16];
        let rec_tag = [rec[0], rec[1], rec[2], rec[3]];
        let offset = u32::from_be_bytes([rec[8], rec[9], rec[10], rec[11]]) as usize;
        let length = u32::from_be_bytes([rec[12], rec[13], rec[14], rec[15]]) as usize;
        if offset
            .checked_add(length)
            .is_none_or(|end| end > sfnt.len())
        {
            return Err(FontSubsetError::FontParse(
                "invalid SFNT table bounds".into(),
            ));
        }
        tables.insert(rec_tag, sfnt[offset..offset + length].to_vec());
    }
    tables.insert(tag, table_data.to_vec());

    // Zero head.checkSumAdjustment before computing checksums.
    if let Some(head) = tables.get_mut(b"head") {
        if head.len() >= 12 {
            head[8..12].copy_from_slice(&[0, 0, 0, 0]);
        }
    }

    let count = tables.len() as u16;
    let max_pow2 = count.next_power_of_two() / if count.is_power_of_two() { 1 } else { 2 };
    let search_range = max_pow2 * 16;
    let entry_selector = max_pow2.trailing_zeros() as u16;
    let range_shift = count * 16 - search_range;

    let mut out = Vec::new();
    out.extend_from_slice(sfnt_version);
    out.extend_from_slice(&count.to_be_bytes());
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&entry_selector.to_be_bytes());
    out.extend_from_slice(&range_shift.to_be_bytes());

    let mut data_offset = 12 + tables.len() * 16;
    let mut head_offset = None;
    for (&tbl_tag, data) in &tables {
        let csum = sfnt_checksum(data);
        if tbl_tag == *b"head" {
            head_offset = Some(data_offset);
        }
        out.extend_from_slice(&tbl_tag);
        out.extend_from_slice(&csum.to_be_bytes());
        out.extend_from_slice(&(data_offset as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        data_offset += (data.len() + 3) & !3;
    }
    for data in tables.values() {
        out.extend_from_slice(data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }

    if let Some(h_off) = head_offset {
        if h_off + 12 <= out.len() {
            let whole_sum = sfnt_checksum(&out);
            let adjustment = 0xB1B0_AFBAu32.wrapping_sub(whole_sum);
            out[h_off + 8..h_off + 12].copy_from_slice(&adjustment.to_be_bytes());
        }
    }
    Ok(out)
}

fn sfnt_checksum(data: &[u8]) -> u32 {
    let mut sum = 0u32;
    let mut chunks = data.chunks_exact(4);
    for chunk in &mut chunks {
        sum = sum.wrapping_add(u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    let rem = chunks.remainder();
    if !rem.is_empty() {
        let mut pad = [0u8; 4];
        pad[..rem.len()].copy_from_slice(rem);
        sum = sum.wrapping_add(u32::from_be_bytes(pad));
    }
    sum
}

#[cfg(test)]
#[path = "web_font_subset_tests.rs"]
mod tests;
