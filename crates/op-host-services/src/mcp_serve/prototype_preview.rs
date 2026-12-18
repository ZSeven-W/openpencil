use op_editor_core::{
    prototype::{connections, ConnectionVisibility},
    EditorState,
};
use op_editor_ui::{widgets::canvas_prototype_connections::Overlay, Point2D};
use op_mcp::{prototype_tools::PrototypeTool, McpTool, ToolErrorCode, ToolOutcome};
use op_preview_core::PreviewSession;
use serde_json::{json, Value};
use std::{collections::BTreeMap, rc::Rc};

type Args = BTreeMap<String, String>;
pub(super) struct Validation(pub EditorState);
pub(super) struct Simulation(pub EditorState);

#[cfg(test)]
#[test]
fn isolated_taps_follow_history_and_leave_the_source_alone() {
    let mut state = EditorState::new();
    state.doc.children=serde_json::from_value(json!([
        {"type":"frame","id":"list","screen":"/","width":240,"height":400,"children":[
            {"type":"rectangle","id":"item","width":200,"height":40,"events":{"onTap":[{"push":"\"/detail\""}]}}
        ]},
        {"type":"frame","id":"detail","screen":"/detail","x":460,"width":240,"height":400,"children":[
            {"type":"rectangle","id":"back","width":200,"height":40,"events":{"onTap":[{"pop":null}]}}
        ]}
    ])).unwrap();
    let old = state.doc.clone();
    let simulation = Simulation(state);
    let result = simulation
        .run(&Args::from([(
            "tapIds".to_string(),
            json!(["item", "back", "missing"]).to_string(),
        )]))
        .unwrap();
    assert_eq!(result["steps"][0]["after"], json!(["/", "/detail"]));
    assert_eq!(result["steps"][2]["error"], "target_not_visible");
    assert_eq!(result["history"], json!(["/"]));
    let mut args = Args::from([
        ("tapIds".into(), json!(["item", "back"]).to_string()),
        ("expectedRoutes".into(), json!(["/detail", "/"]).to_string()),
    ]);
    assert_eq!(simulation.run(&args).unwrap()["passed"], true);
    args.insert(
        "expectedRoutes".into(),
        json!(["/detail", "/detail"]).to_string(),
    );
    let mismatch = simulation.run(&args).unwrap();
    assert_eq!(mismatch["passed"], false);
    assert_eq!(mismatch["steps"][1]["actualRoute"], "/");
    args.insert("expectedRoutes".into(), json!(["/detail"]).to_string());
    assert!(simulation.run(&args).is_err());
    assert_eq!(simulation.0.doc, old);
}

#[cfg(test)]
#[test]
fn crossing_diagnostics_are_opt_in_and_read_only() {
    let mut state = EditorState::new();
    state.doc.children = serde_json::from_value(json!([
        {"type":"frame","id":"source","screen":"/","width":200,"height":100,"events":{"onTap":[{"push":"\"/end\""}]}},
        {"type":"frame","id":"middle","x":260,"width":200,"height":100},
        {"type":"frame","id":"end","screen":"/end","x":520,"width":200,"height":100}
    ])).unwrap();
    let tool = Validation(state.clone());
    let check = |args: Args| {
        let ToolOutcome::OkJson(raw) = tool.call(&args) else {
            panic!("validation failed")
        };
        serde_json::from_str::<Value>(&raw).unwrap()
    };
    let normal = check(Args::new());
    assert_eq!(normal["visualChecked"], false);
    assert_eq!(normal["visualWarnings"], json!([]));
    let report = check(Args::from([("visual".into(), "true".into())]));
    assert_eq!(report["visualWarnings"][0]["code"], "board_crossing");
    assert_eq!(report["visualWarnings"][0]["nodeId"], "middle");
    assert_eq!(state.doc, tool.0.doc);
}

impl McpTool for Validation {
    fn name(&self) -> &str {
        "validate_prototype"
    }
    fn call(&self, args: &Args) -> ToolOutcome {
        let result = PrototypeTool::Validate.snapshot(&self.0).call(args);
        let ToolOutcome::OkJson(raw) = &result else {
            return result;
        };
        let Ok(mut report) = serde_json::from_str::<Value>(raw) else {
            return result;
        };
        let visual = match args.get("visual").map(String::as_str) {
            None | Some("false") => false,
            Some("true") => true,
            _ => {
                return ToolOutcome::Err(
                    ToolErrorCode::InvalidArgument,
                    "visual must be boolean".into(),
                )
            }
        };
        report["visualChecked"] = json!(visual);
        report["visualWarnings"] = json!([]);
        if !visual {
            return ToolOutcome::OkJson(report.to_string());
        }
        let zoom = args
            .get("zoom")
            .map_or(Some(1.), |text| text.parse::<f32>().ok());
        let Some(zoom) = zoom.filter(|value| value.is_finite() && *value > 0. && *value <= 100.)
        else {
            return ToolOutcome::Err(ToolErrorCode::InvalidArgument, "Invalid zoom".into());
        };
        let scene = op_pen_loader::editor_state_to_active_page_layout_scene(&self.0);
        if let Some(page) = scene.active_page() {
            let roots = self.0.prototype_roots();
            let links = connections(&roots);
            let overlay = Overlay::new(
                &page.children,
                &links,
                ConnectionVisibility::ALL,
                Point2D::new(0., 0.),
                zoom,
            );
            report["visualWarnings"] =
                Value::Array(overlay.visual_warnings(&page.children, &roots, zoom));
        }
        ToolOutcome::OkJson(report.to_string())
    }
}

impl McpTool for Simulation {
    fn name(&self) -> &str {
        "simulate_prototype"
    }
    fn call(&self, args: &Args) -> ToolOutcome {
        match self.run(args) {
            Ok(report) => ToolOutcome::OkJson(report.to_string()),
            Err(message) => ToolOutcome::Err(ToolErrorCode::InvalidArgument, message),
        }
    }
}

impl Simulation {
    fn run(&self, args: &Args) -> Result<Value, String> {
        let taps: Vec<String> = serde_json::from_str(args.get("tapIds").ok_or("tapIds required")?)
            .map_err(|_| "tapIds must be a list of node IDs")?;
        if taps.is_empty() || taps.len() > 64 {
            return Err("Provide 1 to 64 taps".into());
        }
        let expected = args
            .get("expectedRoutes")
            .map(|raw| {
                serde_json::from_str::<Vec<String>>(raw)
                    .map_err(|_| "expectedRoutes must be a list of routes")
            })
            .transpose()?;
        if expected.as_ref().is_some_and(|routes| {
            routes.len() != taps.len() || routes.iter().any(|route| route.trim().is_empty())
        }) {
            return Err("expectedRoutes needs one non-empty route per tapId".into());
        }
        let state = &self.0;
        let mut session = PreviewSession::enter(
            &state.doc,
            (1280., 900.),
            &state.ui.variables.active_theme,
            state.ui.active_page_index,
            state.editor_ui.preserve_authored_geometry,
            false,
            Rc::new(op_pen_loader::JianTextMeasure::new()),
            0,
        )
        .map_err(|err| err.to_string())?;
        session.begin_lifecycle(0);
        if let Some(route) = args.get("startRoute") {
            if !session
                .screen_switcher_entries()
                .iter()
                .any(|(path, _)| path == route)
            {
                return Err("Unknown startRoute".into());
            }
            session.navigate_to_screen(route);
            session.reconcile(0);
        }
        session.pump(1000);
        let mut steps = Vec::new();
        for (index, id) in taps.iter().enumerate() {
            let before = session.navigation_stack();
            let Some((left, top)) = session.tap_target_center(id) else {
                steps.push(json!({"nodeId":id,"before":before,"error":"target_not_visible"}));
                break;
            };
            let now = (index as u64 + 1) * 1000;
            session.set_now_ms(now);
            let handled = session.dispatch_tap(left, top);
            session.reconcile(now);
            session.pump(now + 1000);
            steps.push(json!({"nodeId":id,"event":"tap","handled":handled,"before":before,"after":session.navigation_stack(),"diagnostics":session.take_action_diagnostics()}));
        }
        let history = session.navigation_stack();
        let mut report = json!({"history":history,"finalRoute":history.last(),"warnings":session.warnings(),"effects":session.effect_diagnostics()});
        if let Some(routes) = expected {
            let mut passed = steps.len() == routes.len();
            for (step, route) in steps.iter_mut().zip(routes) {
                let actual = step["after"]
                    .as_array()
                    .and_then(|stack| stack.last())
                    .cloned()
                    .unwrap_or(Value::Null);
                let matched = actual == route && step["handled"] == true;
                step["expectedRoute"] = json!(route);
                step["actualRoute"] = actual;
                step["passed"] = json!(matched);
                passed &= matched;
            }
            report["passed"] = json!(passed);
        }
        report["steps"] = Value::Array(steps);
        Ok(report)
    }
}
