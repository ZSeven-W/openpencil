use super::*;

#[test]
fn inter_vf_ui_latin_subset_fits_150kib_budget_and_roundtrips_charmap() {
    let inter = load_bundled_font_bytes("Inter", None).expect("bundled Inter-VF.ttf");
    assert!(
        inter.len() > UI_LATIN_BUDGET_BYTES,
        "raw Inter-VF should exceed 150 KiB so subsetting is proven meaningful"
    );
    let subset = build_ui_latin_subset(&inter).expect("UI Latin subset");
    assert!(
        subset.bytes.len() <= UI_LATIN_BUDGET_BYTES,
        "subset {} bytes must be <= {} bytes",
        subset.bytes.len(),
        UI_LATIN_BUDGET_BYTES
    );
    let parsed = FontRef::new(&subset.bytes).expect("valid OpenType subset");
    let charmap = parsed.charmap();
    assert!(charmap.map('A').is_some(), "Latin 'A' must be mapped");
    assert!(charmap.map('0').is_some(), "Digit '0' must be mapped");
    assert!(charmap.map('—').is_some(), "Em-dash must be mapped");
}

#[test]
fn noto_sans_sc_cjk_chunk_subsets_to_compact_valid_ttf() {
    let noto = load_bundled_font_bytes("Noto Sans SC", None).expect("bundled NotoSansSC-VF");
    let chunk = cjk_chunk_for_char('设').expect("CJK chunk index");
    let ranges = cjk_chunk_ranges(chunk).expect("chunk ranges");
    let cps = expand_ranges(&ranges).expect("expand chunk");
    let subset = subset_font_for_codepoints(&noto, &cps).expect("CJK chunk subset");
    assert!(
        subset.bytes.len() < 250 * 1024,
        "256-codepoint CJK chunk should shrink 17 MiB NotoSansSC to < 250 KiB (got {} bytes)",
        subset.bytes.len()
    );
    let parsed = FontRef::new(&subset.bytes).expect("valid CJK subset OpenType");
    assert!(
        parsed.charmap().map('设').is_some(),
        "chunk subset must map requested CJK ideograph '设'"
    );
}

#[test]
fn http_font_subset_routes_emit_immutable_cache_and_etag_headers() {
    let reply = handle_font_subset_request("/api/fonts/ui-latin?family=Roboto", None)
        .expect("ui-latin route");
    assert_eq!(reply.status, "200 OK");
    assert_eq!(reply.content_type, "font/ttf");
    assert!(reply.body.len() <= UI_LATIN_BUDGET_BYTES);
    assert_eq!(reply.cache_control, Some(FONT_CACHE_CONTROL));
    assert!(reply.etag.is_some());

    let mut wire = Vec::new();
    crate::web_static::write_static_response(&mut wire, &reply, Some("*")).expect("write response");
    let head_end = wire
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("HTTP header separator");
    let headers = String::from_utf8_lossy(&wire[..head_end]);
    assert!(headers.contains("Cache-Control: public, max-age=31536000, immutable"));
    assert!(headers.contains("ETag: \""));
    assert!(headers.contains("X-Font-Unicode-Range: "));
}

#[test]
fn http_font_subset_rejects_traversal_and_invalid_ranges() {
    let traversal =
        handle_font_subset_request("/api/fonts/subset?family=../etc&chunk=0", None).expect("route");
    assert_eq!(traversal.status, "400 Bad Request");

    let bad_chunk = handle_font_subset_request("/api/fonts/subset?family=Roboto&chunk=9999", None)
        .expect("route");
    assert_eq!(bad_chunk.status, "400 Bad Request");

    let missing = handle_font_subset_request("/api/fonts/subset?family=NoSuchFont&chars=Hi", None)
        .expect("route");
    assert_eq!(missing.status, "404 Not Found");

    let manifest = handle_font_subset_request("/api/fonts/manifest", None).expect("manifest route");
    assert_eq!(manifest.status, "200 OK");
    let json: serde_json::Value = serde_json::from_slice(&manifest.body).expect("json");
    assert_eq!(json["uiLatinBudgetBytes"], UI_LATIN_BUDGET_BYTES);
    assert_eq!(json["cjkChunkCount"], cjk_chunk_count());
}
