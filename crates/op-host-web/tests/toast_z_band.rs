//! Cross-host z-order parity for the transient notice banner.
//!
//! Split out of `paint_order.rs`, which sits at the 800-line cap. Same
//! source-position convention: the hosts' paint and press spines encode the
//! z-band in their call order, so the guard reads that order back.

/// Both hosts must paint the toast banner in the same z-band, and hit-test it
/// in the mirrored position — hit-test runs in reverse paint order, so a
/// surface painted between the diagnostics notice and the missing-font modal
/// must be pressed between the modal and the notice. Drift here is invisible
/// until a user on one platform cannot click the dismiss cross.
#[test]
fn both_hosts_place_the_toast_in_the_same_z_band() {
    let hosts = [
        format!("{}/src", env!("CARGO_MANIFEST_DIR")),
        format!("{}/../op-host-native/src", env!("CARGO_MANIFEST_DIR")),
    ];
    for host in hosts {
        // The band lives in whichever file that host keeps it in: web has it
        // inline in the paint spine, native split it into a sibling at the
        // 800-line cap. Either way it is one contiguous block.
        let paint = [
            "widget_host/paint_topmost_overlays.rs",
            "widget_host/paint.rs",
        ]
        .into_iter()
        .filter_map(|name| std::fs::read_to_string(format!("{host}/{name}")).ok())
        .find(|source| source.contains("editor_toast_flow::paint"))
        .expect("one file carries the top-most overlay band");
        let diagnostics = paint
            .find("HtmlImportDiagnosticsPanel::for_editor")
            .expect("the diagnostics notice paints");
        let toast = paint
            .find("editor_toast_flow::paint")
            .expect("the toast paints");
        let modal = paint
            .find("MissingFontsPanel::for_editor")
            .expect("the missing-font modal paints");
        assert!(
            diagnostics < toast && toast < modal,
            "{host}: the toast belongs above every panel and the diagnostics \
             notice, but under the missing-font modal"
        );

        let press = std::fs::read_to_string(format!("{host}/widget_host/press_overlay_tiers.rs"))
            .expect("press tier source is readable");
        let press_source = if press.contains("press_topmost_overlay_tiers_shared") {
            std::fs::read_to_string(format!(
                "{}/../op-editor-ui/src/widgets/host_panel_bridge.rs",
                env!("CARGO_MANIFEST_DIR")
            ))
            .expect("shared host_panel_bridge source is readable")
        } else {
            press
        };
        let modal_press = press_source
            .find("dispatch_missing_fonts_press")
            .or_else(|| press_source.find("tier_dispatch_missing_fonts"))
            .expect("the modal hit-tests");
        let toast_press = press_source
            .find("editor_toast_flow::press")
            .or_else(|| press_source.find("overlay_press_flow::press_topmost_notices"))
            .expect("the toast hit-tests");
        let diagnostics_press = press_source
            .find("dispatch_html_import_diagnostics_press")
            .expect("the diagnostics notice hit-tests");
        assert!(
            modal_press < toast_press && toast_press < diagnostics_press,
            "{host}: hit-test is reverse paint order, so the toast must be \
             pressed after the modal and before the diagnostics notice"
        );
    }

    // Confirm the shared topmost-notice helper itself presses the toast before
    // the missing-fonts notice.
    let shared_flow = std::fs::read_to_string(format!(
        "{}/../op-editor-ui/src/widgets/overlay_press_flow.rs",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("shared overlay_press_flow source is readable");
    let shared_toast = shared_flow
        .find("editor_toast_flow::press")
        .expect("shared flow presses toast");
    let shared_notice = shared_flow
        .find("missing_fonts_notice::press")
        .expect("shared flow presses missing-fonts notice");
    assert!(
        shared_toast < shared_notice,
        "shared overlay_press_flow must press toast before missing-fonts notice"
    );
}
