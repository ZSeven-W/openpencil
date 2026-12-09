use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use op_ai::chat_provider::{ChatDelta, ChatProvider, ChatRequest, StopReason};

use super::super::{OpenCodeApi, OpenCodeProvider, OpenCodeServer};
use super::*;

// ---------------------------------------------------------------
// Scripted OpenCode 2.x server: `/api/*` routes, HTTP Basic auth,
// `{ id, type, data }` event frames.
// ---------------------------------------------------------------

const PASSWORD: &str = "mock-password";
/// `opencode:mock-password`, base64.
const AUTHORIZATION: &str = "Basic b3BlbmNvZGU6bW9jay1wYXNzd29yZA==";

#[derive(Clone)]
struct Scenario {
    events: Vec<String>,
    messages: String,
}

#[derive(Debug, Clone)]
struct Seen {
    method: String,
    path: String,
    body: String,
    authorized: bool,
}

type RequestLog = Arc<Mutex<Vec<Seen>>>;

struct MockServer {
    base: String,
    requests: RequestLog,
}

impl MockServer {
    fn seen(&self, method: &str, path: &str) -> Option<Seen> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .find(|seen| seen.method == method && seen.path == path)
            .cloned()
    }

    fn provider(&self) -> OpenCodeProvider {
        OpenCodeProvider::with_server(OpenCodeServer {
            base: self.base.clone(),
            api: OpenCodeApi::V2,
            password: Some(PASSWORD.into()),
        })
    }
}

fn start_mock(scenario: Scenario) -> MockServer {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock");
    let base = format!("http://{}", listener.local_addr().unwrap());
    let requests: RequestLog = Arc::default();
    let log = Arc::clone(&requests);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { break };
            let scenario = scenario.clone();
            let log = Arc::clone(&log);
            std::thread::spawn(move || handle(stream, scenario, log));
        }
    });
    MockServer { base, requests }
}

fn handle(mut stream: TcpStream, scenario: Scenario, log: RequestLog) {
    let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() {
        return;
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let path = parts.next().unwrap_or_default().to_string();
    let mut content_length = 0usize;
    let mut authorized = false;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() {
            return;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        let Some((name, value)) = trimmed.split_once(':') else {
            continue;
        };
        match name.trim().to_ascii_lowercase().as_str() {
            "content-length" => content_length = value.trim().parse().unwrap_or(0),
            "authorization" => authorized = value.trim() == AUTHORIZATION,
            _ => {}
        }
    }
    let mut body = vec![0u8; content_length];
    if content_length > 0 && reader.read_exact(&mut body).is_err() {
        return;
    }
    let body = String::from_utf8_lossy(&body).to_string();
    log.lock().unwrap().push(Seen {
        method: method.clone(),
        path: path.clone(),
        body,
        authorized,
    });
    if !authorized {
        return write_json(
            &mut stream,
            401,
            r#"{"_tag":"UnauthorizedError","message":"Unauthorized"}"#,
        );
    }
    match (method.as_str(), path.as_str()) {
        ("GET", "/api/event") => {
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            );
            let _ = stream.write_all(
                b"data: {\"id\":\"evt_0\",\"type\":\"server.connected\",\"data\":{}}\n\n",
            );
            let _ = stream.flush();
            // Let the provider send its prompt before the turn's frames.
            std::thread::sleep(std::time::Duration::from_millis(100));
            for event in &scenario.events {
                let _ = stream.write_all(format!("data: {event}\n\n").as_bytes());
            }
            let _ = stream.flush();
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        ("POST", "/api/session") => write_json(&mut stream, 200, r#"{"data":{"id":"ses_v2"}}"#),
        ("POST", "/api/session/ses_v2/synthetic") | ("POST", "/api/session/ses_v2/prompt") => {
            write_json(&mut stream, 200, r#"{"data":{}}"#)
        }
        ("POST", "/api/session/ses_v2/interrupt") => {
            write_json(&mut stream, 200, r#"{"data":{"interrupted":true}}"#)
        }
        ("DELETE", "/api/session/ses_v2") => write_json(&mut stream, 204, ""),
        ("GET", "/api/session/ses_v2/message?type=assistant&order=asc") => {
            write_json(&mut stream, 200, &scenario.messages)
        }
        _ => write_json(
            &mut stream,
            404,
            r#"{"_tag":"NotFound","message":"not found"}"#,
        ),
    }
}

fn write_json(stream: &mut TcpStream, status: u16, body: &str) {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        401 => "Unauthorized",
        _ => "Not Found",
    };
    let _ = stream.write_all(
        format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .as_bytes(),
    );
    let _ = stream.flush();
}

fn request(user_message: &str) -> ChatRequest {
    ChatRequest {
        system_prompt: "You are a design assistant.".into(),
        user_message: user_message.into(),
        ..ChatRequest::default()
    }
}

fn frame(kind: &str, data: &str) -> String {
    format!(r#"{{"id":"evt","type":"{kind}","data":{data}}}"#)
}

fn no_messages() -> String {
    r#"{"data":[],"cursor":{}}"#.into()
}

// ---------------------------------------------------------------
// End-to-end turns
// ---------------------------------------------------------------

#[test]
fn v2_turn_streams_text_and_thinking_with_basic_auth() {
    let server = start_mock(Scenario {
        events: vec![
            frame("session.execution.started", r#"{"sessionID":"ses_v2"}"#),
            // The event stream is server-wide: other sessions are ignored.
            frame(
                "session.text.delta",
                r#"{"sessionID":"ses_other","assistantMessageID":"msg_x","ordinal":0,"delta":"WRONG"}"#,
            ),
            frame(
                "session.text.delta",
                r#"{"sessionID":"ses_v2","assistantMessageID":"msg_1","ordinal":0,"delta":"Hel"}"#,
            ),
            frame(
                "session.reasoning.delta",
                r#"{"sessionID":"ses_v2","assistantMessageID":"msg_1","ordinal":0,"delta":"mull"}"#,
            ),
            frame(
                "session.text.delta",
                r#"{"sessionID":"ses_v2","assistantMessageID":"msg_1","ordinal":0,"delta":"lo"}"#,
            ),
            frame("session.execution.succeeded", r#"{"sessionID":"ses_other"}"#),
            frame("session.execution.succeeded", r#"{"sessionID":"ses_v2"}"#),
        ],
        messages: r#"{"data":[{"type":"assistant","content":[{"type":"text","text":"Hello"}]}],"cursor":{}}"#.into(),
    });
    let deltas: Vec<ChatDelta> = server.provider().send(request("Make a card")).collect();
    assert_eq!(
        deltas,
        vec![
            ChatDelta::TextDelta("Hel".into()),
            ChatDelta::Thinking("mull".into()),
            ChatDelta::TextDelta("lo".into()),
            ChatDelta::Done {
                stop_reason: StopReason::EndTurn
            },
        ]
    );

    let log = server.requests.lock().unwrap().clone();
    assert!(log.iter().all(|seen| seen.authorized), "{log:?}");
    let create = server
        .seen("POST", "/api/session")
        .expect("session created");
    let create: serde_json::Value = serde_json::from_str(&create.body).unwrap();
    assert_eq!(
        create["permissions"],
        serde_json::json!([{ "action": "*", "resource": "*", "effect": "deny" }])
    );
    let synthetic = server
        .seen("POST", "/api/session/ses_v2/synthetic")
        .expect("system prompt injected");
    let synthetic: serde_json::Value = serde_json::from_str(&synthetic.body).unwrap();
    assert_eq!(synthetic["text"], "You are a design assistant.");
    assert_eq!(synthetic["resume"], false);
    let prompt = server
        .seen("POST", "/api/session/ses_v2/prompt")
        .expect("prompt sent");
    let prompt: serde_json::Value = serde_json::from_str(&prompt.body).unwrap();
    assert_eq!(prompt["text"], "Make a card");
    assert!(server.seen("DELETE", "/api/session/ses_v2").is_some());
    assert!(
        server
            .seen("POST", "/api/session/ses_v2/interrupt")
            .is_none(),
        "a finished turn is not interrupted"
    );
}

#[test]
fn v2_execution_failure_maps_to_the_error_label() {
    let server = start_mock(Scenario {
        events: vec![frame(
            "session.execution.failed",
            r#"{"sessionID":"ses_v2","error":{"type":"ProviderAuthError","message":"bad key"}}"#,
        )],
        messages: no_messages(),
    });
    let deltas: Vec<ChatDelta> = server.provider().send(request("hi")).collect();
    assert_eq!(
        deltas,
        vec![
            ChatDelta::Error("Authentication failed — bad key".into()),
            ChatDelta::Done {
                stop_reason: StopReason::Aborted
            },
        ]
    );
    assert!(server
        .seen("POST", "/api/session/ses_v2/interrupt")
        .is_some());
    assert!(server.seen("DELETE", "/api/session/ses_v2").is_some());
}

#[test]
fn v2_empty_stream_falls_back_to_persisted_messages() {
    let server = start_mock(Scenario {
        events: vec![
            frame("session.execution.started", r#"{"sessionID":"ses_v2"}"#),
            frame("session.idle", r#"{"sessionID":"ses_v2"}"#),
        ],
        messages: r#"{"data":[{"type":"assistant","content":[{"type":"reasoning","text":"x"},{"type":"text","text":"From storage"}]}],"cursor":{}}"#.into(),
    });
    let deltas: Vec<ChatDelta> = server.provider().send(request("hi")).collect();
    assert_eq!(
        deltas,
        vec![
            ChatDelta::TextDelta("From storage".into()),
            ChatDelta::Done {
                stop_reason: StopReason::EndTurn
            },
        ]
    );
}

#[test]
fn v2_tool_call_aborts_the_text_only_turn() {
    let server = start_mock(Scenario {
        events: vec![frame(
            "session.tool.input.started",
            r#"{"sessionID":"ses_v2","assistantMessageID":"msg_1","id":"call_1","name":"bash"}"#,
        )],
        messages: no_messages(),
    });
    let deltas: Vec<ChatDelta> = server.provider().send(request("hi")).collect();
    assert_eq!(
        deltas.first(),
        Some(&ChatDelta::Error(
            "OpenCode attempted the forbidden `bash` tool during a text-only completion.".into()
        ))
    );
    assert!(server
        .seen("POST", "/api/session/ses_v2/interrupt")
        .is_some());
}

#[test]
fn v2_wrong_password_reports_the_unauthorized_error() {
    let server = start_mock(Scenario {
        events: Vec::new(),
        messages: no_messages(),
    });
    let provider = OpenCodeProvider::with_server(OpenCodeServer {
        base: server.base.clone(),
        api: OpenCodeApi::V2,
        password: Some("wrong".into()),
    });
    let deltas: Vec<ChatDelta> = provider.send(request("hi")).collect();
    assert_eq!(
        deltas.first(),
        Some(&ChatDelta::Error(
            "Failed to create OpenCode session: Unauthorized".into()
        ))
    );
}

// ---------------------------------------------------------------
// Wire mapping
// ---------------------------------------------------------------

#[test]
fn classify_event_reads_the_v2_frame_shape() {
    let event = |kind: &str, data: serde_json::Value| {
        classify_event(
            &serde_json::json!({ "id": "e", "type": kind, "data": data }),
            "ses",
        )
    };
    assert_eq!(
        event(
            "session.text.delta",
            serde_json::json!({"sessionID":"ses","delta":"a"})
        ),
        TurnEvent::Text("a".into())
    );
    assert_eq!(
        event(
            "session.text.delta",
            serde_json::json!({"sessionID":"other","delta":"a"})
        ),
        TurnEvent::Other
    );
    assert_eq!(
        event(
            "session.execution.interrupted",
            serde_json::json!({"sessionID":"ses","reason":"shutdown"})
        ),
        TurnEvent::Failed("OpenCode interrupted the turn (shutdown).".into())
    );
    assert_eq!(
        event(
            "session.tool.called",
            serde_json::json!({"sessionID":"ses","id":"c"})
        ),
        TurnEvent::Tool("unknown".into())
    );
    // A 1.x frame (`properties`, not `data`) is not mistaken for 2.x.
    assert_eq!(
        classify_event(
            &serde_json::json!({"type":"session.idle","properties":{"sessionID":"ses"}}),
            "ses"
        ),
        TurnEvent::Other
    );
}

#[test]
fn prompt_body_carries_text_and_image_files() {
    let body = prompt_body(&[
        serde_json::json!({"type":"image","url":"data:image/png;base64,AAAA"}),
        serde_json::json!({"type":"text","text":"Describe it"}),
    ]);
    assert_eq!(
        body,
        serde_json::json!({
            "text": "Describe it",
            "files": [{ "uri": "data:image/png;base64,AAAA" }],
        })
    );
    assert_eq!(
        prompt_body(&[serde_json::json!({"type":"text","text":"Only text"})]),
        serde_json::json!({ "text": "Only text" })
    );
}

#[test]
fn session_create_body_selects_the_model() {
    let body = session_create_body(Some(&("anthropic".into(), "claude-sonnet-4-5".into())));
    assert_eq!(
        body["model"],
        serde_json::json!({ "id": "claude-sonnet-4-5", "providerID": "anthropic" })
    );
    assert!(session_create_body(None).get("model").is_none());
}

#[test]
fn assistant_text_joins_every_assistant_message() {
    let listing = serde_json::json!({"data": [
        {"type": "user", "content": [{"type": "text", "text": "question"}]},
        {"type": "assistant", "content": [{"type": "text", "text": "One "}]},
        {"type": "assistant", "content": [{"type": "tool", "name": "x"}, {"type": "text", "text": "two"}]},
    ]});
    assert_eq!(assistant_text(&listing).as_deref(), Some("One two"));
    assert_eq!(assistant_text(&serde_json::json!({"data": []})), None);
}

#[test]
fn structured_errors_reuse_the_v1_labels() {
    assert_eq!(
        format_structured_error(Some(&serde_json::json!({
            "type": "APIError",
            "message": "upstream: {\"error\":{\"message\":\"overloaded\"}}",
        }))),
        "API error — upstream: overloaded"
    );
    assert_eq!(format_structured_error(None), "Unknown error");
}
