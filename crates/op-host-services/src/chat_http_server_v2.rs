//! OpenCode 2.x chat turn.
//!
//! OpenCode 2.x replaced the 1.x server API. The shapes below follow its
//! published OpenAPI document (`packages/protocol/openapi.json`, v2.5.0):
//!
//! - `POST /api/session` → `{ data: Session.Info }`. The session carries a
//!   deny-everything permission ruleset, the 2.x way to keep this bridge a
//!   text-only completion (1.x took `tools: { "*": false }` per prompt).
//! - `POST /api/session/{id}/synthetic` with `resume: false` injects the
//!   system prompt as context without starting the agent (1.x `noReply`).
//! - `GET /api/event` streams `data: { id, type, data }` frames. A turn
//!   streams `session.text.delta` / `session.reasoning.delta` and ends with
//!   `session.execution.succeeded`, `.failed` or `.interrupted`.
//! - `POST /api/session/{id}/prompt` with `{ text, files }` starts the turn.
//! - `GET /api/session/{id}/message` lists the persisted messages; the
//!   assistant ones carry `content: [{ type: "text", text }]`.
//! - `POST /api/session/{id}/interrupt` and `DELETE /api/session/{id}`
//!   clean up.

use op_ai::chat_provider::{ChatDelta, StopReason};
use tokio::sync::{mpsc, oneshot};

use super::completion::run_cleanup_request;
use super::{
    fail, format_opencode_error, get_json, parse_sse_data_line, post_json, OpenCodeError,
    SESSION_TITLE, STREAM_TIMEOUT,
};

/// How long the event stream may take to open before the turn gives up.
/// The subscription must exist before the prompt, or early deltas are lost.
const SSE_CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// What one turn needs besides the transport.
pub(super) struct TurnInput<'a> {
    pub system_prompt: &'a str,
    /// The 1.x-shaped parts array: `{type:"image",url}` attachments ahead
    /// of one `{type:"text",text}` part.
    pub parts: Vec<serde_json::Value>,
    pub model: Option<(String, String)>,
    /// True when this turn spawned the server, which the caller kills next.
    pub owns_server: bool,
}

/// One full OpenCode 2.x turn against an identified, authenticated server.
pub(super) async fn run_turn(
    tx: &mpsc::Sender<ChatDelta>,
    ops: &reqwest::Client,
    sse: reqwest::Client,
    base: &str,
    turn: TurnInput<'_>,
) {
    // 1. Create the session. Receiver cancellation must still be able to
    // stop the turn while a reused server decides the response.
    let create_ops = ops.clone();
    let create_base = base.to_string();
    let create_body = session_create_body(turn.model.as_ref());
    let mut create_task =
        tokio::spawn(async move { create_session(&create_ops, &create_base, &create_body).await });
    let session_id = tokio::select! {
        biased;
        _ = tx.closed() => {
            if turn.owns_server {
                // The caller tears down the integration-owned server next.
                create_task.abort();
            } else {
                let cleanup_ops = ops.clone();
                let cleanup_base = base.to_string();
                tokio::spawn(async move {
                    if let Ok(Ok(session_id)) = create_task.await {
                        cleanup_session(&cleanup_ops, &cleanup_base, &session_id, true).await;
                    }
                });
            }
            return;
        }
        result = &mut create_task => match result {
            Ok(Ok(id)) => id,
            Ok(Err(e)) => return fail(tx, format!("Failed to create OpenCode session: {e}")).await,
            Err(e) => return fail(tx, format!("Failed to create OpenCode session: {e}")).await,
        },
    };

    // Every exit after session creation removes the temporary session.
    macro_rules! finish_session {
        ($abort_first:expr) => {{
            cleanup_session(ops, base, &session_id, $abort_first).await;
            return;
        }};
    }
    if tx.is_closed() {
        finish_session!(true);
    }

    // 2. Inject the system prompt as context without starting the agent.
    // Like 1.x, a failed injection is logged and the turn continues.
    let system = turn.system_prompt.trim();
    if !system.is_empty() {
        let body = serde_json::json!({ "text": system, "resume": false });
        let url = format!("{base}/api/session/{session_id}/synthetic");
        let injection = tokio::select! {
            biased;
            _ = tx.closed() => finish_session!(true),
            result = post_json(ops, &url, &body) => result,
        };
        if let Err(e) = injection {
            eprintln!("[AI] OpenCode system prompt injection failed: {e}");
        }
    }

    // 3. Subscribe to the event stream before prompting, and wait until the
    // server has accepted the subscription.
    let (events_tx, mut events_rx) = mpsc::channel::<serde_json::Value>(256);
    let (connected_tx, connected_rx) = oneshot::channel::<Result<(), String>>();
    let sse_task = tokio::spawn(read_event_stream(
        sse,
        format!("{base}/api/event"),
        connected_tx,
        events_tx,
    ));
    let connected = tokio::select! {
        biased;
        _ = tx.closed() => {
            sse_task.abort();
            finish_session!(true);
        }
        result = tokio::time::timeout(SSE_CONNECT_TIMEOUT, connected_rx) => result,
    };
    let connect_error = match connected {
        Ok(Ok(Ok(()))) => None,
        Ok(Ok(Err(message))) => Some(message),
        Ok(Err(_)) => Some("the event stream closed before it opened".to_string()),
        Err(_) => Some(format!(
            "the event stream did not open within {} seconds",
            SSE_CONNECT_TIMEOUT.as_secs()
        )),
    };
    if let Some(message) = connect_error {
        sse_task.abort();
        fail(tx, format!("OpenCode event stream failed: {message}")).await;
        finish_session!(true);
    }

    // 4. Send the prompt. It runs alongside the event loop, so a server
    // that answers only once the turn has finished still streams.
    let prompt_ops = ops.clone();
    let prompt_url = format!("{base}/api/session/{session_id}/prompt");
    let prompt_body = prompt_body(&turn.parts);
    let mut prompt_task =
        tokio::spawn(async move { post_json(&prompt_ops, &prompt_url, &prompt_body).await });
    let mut prompt_pending = true;

    // 5. Consume events until the execution ends, fails or times out.
    let deadline = tokio::time::Instant::now() + STREAM_TIMEOUT;
    let mut streamed_text = String::new();
    let mut started = false;
    let mut outcome = LoopOutcome::StreamEnded;
    loop {
        tokio::select! {
            biased;
            _ = tx.closed() => { outcome = LoopOutcome::Canceled; break }
            _ = tokio::time::sleep_until(deadline) => { outcome = LoopOutcome::TimedOut; break }
            result = &mut prompt_task, if prompt_pending => {
                prompt_pending = false;
                let error = match result {
                    Ok(Ok(_)) => None,
                    Ok(Err(e)) => Some(e.to_string()),
                    Err(e) => Some(e.to_string()),
                };
                if let Some(error) = error {
                    eprintln!("[AI] OpenCode prompt error: {error}");
                    outcome = LoopOutcome::Failed(error);
                    break;
                }
            }
            ev = events_rx.recv() => {
                let Some(event) = ev else { break };
                match classify_event(&event, &session_id) {
                    TurnEvent::Text(delta) => {
                        if tx.send(ChatDelta::TextDelta(delta.clone())).await.is_err() {
                            outcome = LoopOutcome::Canceled;
                            break;
                        }
                        streamed_text.push_str(&delta);
                    }
                    TurnEvent::Reasoning(delta) => {
                        if tx.send(ChatDelta::Thinking(delta)).await.is_err() {
                            outcome = LoopOutcome::Canceled;
                            break;
                        }
                    }
                    TurnEvent::Tool(name) => {
                        outcome = LoopOutcome::Failed(format!(
                            "OpenCode attempted the forbidden `{name}` tool during a text-only completion."
                        ));
                        break;
                    }
                    TurnEvent::Started => started = true,
                    TurnEvent::Succeeded => { outcome = LoopOutcome::Succeeded; break }
                    TurnEvent::Idle if started => { outcome = LoopOutcome::Succeeded; break }
                    TurnEvent::Failed(message) => {
                        eprintln!("[AI] OpenCode session error: {message}");
                        outcome = LoopOutcome::Failed(message);
                        break;
                    }
                    TurnEvent::Idle | TurnEvent::Other => {}
                }
            }
        }
    }
    sse_task.abort();
    if prompt_pending {
        prompt_task.abort();
    }
    match outcome {
        LoopOutcome::Canceled => finish_session!(true),
        LoopOutcome::TimedOut => {
            fail(
                tx,
                format!(
                    "OpenCode timed out after {} seconds before the session completed.",
                    STREAM_TIMEOUT.as_secs()
                ),
            )
            .await;
            finish_session!(true);
        }
        LoopOutcome::Failed(message) => {
            fail(tx, message).await;
            finish_session!(true);
        }
        LoopOutcome::Succeeded | LoopOutcome::StreamEnded => {}
    }

    // 6. Reconcile against the persisted assistant messages, as on 1.x: a
    // dropped final delta is emitted as the missing suffix.
    let messages_url = format!("{base}/api/session/{session_id}/message?type=assistant&order=asc");
    let messages = tokio::select! {
        biased;
        _ = tx.closed() => finish_session!(true),
        result = get_json(ops, &messages_url) => result,
    };
    if let Some(final_text) = messages.ok().as_ref().and_then(assistant_text) {
        let missing = if streamed_text.is_empty() {
            Some(final_text.clone())
        } else if let Some(suffix) = final_text.strip_prefix(&streamed_text) {
            Some(suffix.to_string())
        } else if final_text != streamed_text {
            fail(
                tx,
                "OpenCode stream did not match its persisted final response.".into(),
            )
            .await;
            finish_session!(true);
        } else {
            None
        };
        if let Some(missing) = missing.filter(|text| !text.is_empty()) {
            if tx.send(ChatDelta::TextDelta(missing)).await.is_err() {
                finish_session!(true);
            }
        }
        streamed_text = final_text;
    }

    if streamed_text.is_empty() {
        fail(
            tx,
            "OpenCode returned an empty response. The model may not have generated any output."
                .into(),
        )
        .await;
        finish_session!(true);
    }
    let delivered = tx
        .send(ChatDelta::Done {
            stop_reason: StopReason::EndTurn,
        })
        .await
        .is_ok();
    cleanup_session(ops, base, &session_id, !delivered).await;
}

enum LoopOutcome {
    Succeeded,
    StreamEnded,
    Canceled,
    TimedOut,
    Failed(String),
}

/// One event-stream frame, reduced to what the turn acts on.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum TurnEvent {
    Text(String),
    Reasoning(String),
    /// A tool call started; the payload is the tool name when known.
    Tool(String),
    Started,
    Succeeded,
    Idle,
    /// The execution failed or was interrupted; the payload is the message.
    Failed(String),
    Other,
}

/// Classify a `{ id, type, data }` frame. Frames for other sessions — the
/// event stream is server-wide — are `Other`.
pub(super) fn classify_event(event: &serde_json::Value, session_id: &str) -> TurnEvent {
    let Some(kind) = event.get("type").and_then(|value| value.as_str()) else {
        return TurnEvent::Other;
    };
    let data = event.get("data");
    let field = |name: &str| data.and_then(|d| d.get(name)).and_then(|v| v.as_str());
    if field("sessionID") != Some(session_id) {
        return TurnEvent::Other;
    }
    match kind {
        "session.text.delta" => TurnEvent::Text(field("delta").unwrap_or_default().to_string()),
        "session.reasoning.delta" => {
            TurnEvent::Reasoning(field("delta").unwrap_or_default().to_string())
        }
        "session.tool.input.started" | "session.tool.called" => {
            TurnEvent::Tool(field("name").unwrap_or("unknown").to_string())
        }
        "session.execution.started" => TurnEvent::Started,
        "session.execution.succeeded" => TurnEvent::Succeeded,
        "session.idle" => TurnEvent::Idle,
        "session.execution.failed" => {
            TurnEvent::Failed(format_structured_error(data.and_then(|d| d.get("error"))))
        }
        "session.execution.interrupted" => TurnEvent::Failed(format!(
            "OpenCode interrupted the turn ({}).",
            field("reason").unwrap_or("unknown reason")
        )),
        _ => TurnEvent::Other,
    }
}

/// Render a 2.x `Session.StructuredError` (`{ type, message }`) with the
/// same labels and nested-JSON unwrapping as 1.x `{ name, data.message }`.
pub(super) fn format_structured_error(error: Option<&serde_json::Value>) -> String {
    let kind = error.and_then(|e| e.get("type")).and_then(|v| v.as_str());
    let message = error
        .and_then(|e| e.get("message"))
        .and_then(|v| v.as_str());
    match (kind, message) {
        (Some(kind), Some(message)) => format_opencode_error(Some(&serde_json::json!({
            "name": kind,
            "data": { "message": message },
        }))),
        _ => format_opencode_error(error),
    }
}

/// The session-create body: a fixed title, the selected model if any, and
/// a ruleset that denies every tool.
pub(super) fn session_create_body(model: Option<&(String, String)>) -> serde_json::Value {
    let mut body = serde_json::json!({
        "title": SESSION_TITLE,
        "permissions": [{ "action": "*", "resource": "*", "effect": "deny" }],
    });
    if let Some((provider_id, model_id)) = model {
        body["model"] = serde_json::json!({ "id": model_id, "providerID": provider_id });
    }
    body
}

/// Map the 1.x parts array onto the 2.x prompt: one text plus file
/// attachments carrying the image data URLs.
pub(super) fn prompt_body(parts: &[serde_json::Value]) -> serde_json::Value {
    fn part_type(part: &serde_json::Value) -> Option<&str> {
        part.get("type").and_then(|v| v.as_str())
    }
    let text = parts
        .iter()
        .filter(|part| part_type(part) == Some("text"))
        .filter_map(|part| part.get("text").and_then(|v| v.as_str()))
        .collect::<Vec<_>>()
        .join("\n\n");
    let files: Vec<serde_json::Value> = parts
        .iter()
        .filter(|part| part_type(part) == Some("image"))
        .filter_map(|part| part.get("url").and_then(|v| v.as_str()))
        .map(|uri| serde_json::json!({ "uri": uri }))
        .collect();
    let mut body = serde_json::json!({ "text": text });
    if !files.is_empty() {
        body["files"] = serde_json::Value::Array(files);
    }
    body
}

/// The text of every assistant message in a `{ data: [...] }` listing.
/// The session is fresh, so all of them belong to this turn.
pub(super) fn assistant_text(messages: &serde_json::Value) -> Option<String> {
    let text = messages
        .get("data")?
        .as_array()?
        .iter()
        .filter(|message| message.get("type").and_then(|v| v.as_str()) == Some("assistant"))
        .filter_map(|message| message.get("content").and_then(|v| v.as_array()))
        .flatten()
        .filter(|part| part.get("type").and_then(|v| v.as_str()) == Some("text"))
        .filter_map(|part| part.get("text").and_then(|v| v.as_str()))
        .collect::<String>();
    (!text.is_empty()).then_some(text)
}

async fn create_session(
    client: &reqwest::Client,
    base: &str,
    body: &serde_json::Value,
) -> Result<String, OpenCodeError> {
    let response = post_json(client, &format!("{base}/api/session"), body).await?;
    response
        .get("data")
        .and_then(|data| data.get("id"))
        .and_then(|id| id.as_str())
        .map(str::to_string)
        .ok_or_else(|| OpenCodeError::Provider(format_opencode_error(Some(&response))))
}

/// Read `data:` frames into `events`, reporting on `connected` whether the
/// stream opened.
async fn read_event_stream(
    client: reqwest::Client,
    url: String,
    connected: oneshot::Sender<Result<(), String>>,
    events: mpsc::Sender<serde_json::Value>,
) {
    let response = match client.get(&url).send().await {
        Ok(response) if response.status().is_success() => response,
        Ok(response) => {
            let _ = connected.send(Err(format!("http {}", response.status())));
            return;
        }
        Err(error) => {
            let _ = connected.send(Err(error.to_string()));
            return;
        }
    };
    let _ = connected.send(Ok(()));
    let mut stream = response.bytes_stream();
    let mut buffer: Vec<u8> = Vec::new();
    use futures::StreamExt;
    while let Some(chunk) = stream.next().await {
        let Ok(bytes) = chunk else { break };
        buffer.extend_from_slice(&bytes);
        while let Some(newline) = buffer.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = buffer.drain(..=newline).collect();
            let line = String::from_utf8_lossy(&line);
            if let Some(value) = parse_sse_data_line(line.trim_end()) {
                if events.send(value).await.is_err() {
                    return;
                }
            }
        }
    }
}

/// Interrupt an unfinished turn when requested, then delete the session.
/// Failures are diagnostics only.
async fn cleanup_session(client: &reqwest::Client, base: &str, session_id: &str, abort: bool) {
    if abort {
        run_cleanup_request(
            "interrupt",
            client.post(format!("{base}/api/session/{session_id}/interrupt")),
        )
        .await;
    }
    run_cleanup_request(
        "delete",
        client.delete(format!("{base}/api/session/{session_id}")),
    )
    .await;
}

#[cfg(test)]
#[path = "chat_http_server_v2_tests.rs"]
mod tests;
