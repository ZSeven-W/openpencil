//! OpenCode localhost-server identity checks and listen-line validation.
//!
//! Two server generations exist and speak different HTTP APIs:
//! - OpenCode 1.x announces `opencode server listening on <url>` and
//!   identifies itself through `GET /global/health`.
//! - OpenCode 2.x announces `server listening on <url>` and identifies
//!   itself through the unauthenticated `GET /api/info`. On 2.x,
//!   `/global/health` serves the web UI (HTML), so the two probes never
//!   both succeed against one server.

use std::time::Duration;

use tokio::sync::mpsc;

const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_PROBE_BODY_BYTES: usize = 64 * 1024;

/// Which OpenCode HTTP API a server speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenCodeApi {
    /// OpenCode 1.x: `/session`, `prompt_async`, `message.part.*` events.
    V1,
    /// OpenCode 2.x: `/api/session`, `/api/session/{id}/prompt`,
    /// `session.text.*` / `session.execution.*` events.
    V2,
}

/// A resolved OpenCode server: where it listens, which API it speaks, and
/// the password its HTTP Basic auth expects (username `opencode`), if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenCodeServer {
    pub base: String,
    pub api: OpenCodeApi,
    pub password: Option<String>,
}

/// Username both OpenCode generations expect with the server password.
pub(super) const AUTH_USERNAME: &str = "opencode";

/// Identify the OpenCode listener at `base`. Accepting any 2xx would not be
/// an identity check: 1.x must report `healthy: true` with a version, 2.x
/// must report its version and process id.
pub(super) async fn probe_server(
    client: &reqwest::Client,
    base: &str,
    password: Option<&str>,
) -> Option<OpenCodeApi> {
    tokio::time::timeout(PROBE_TIMEOUT, probe_server_inner(client, base, password))
        .await
        .unwrap_or(None)
}

/// Run the bounded identity probe only while the turn still has a receiver.
/// The outer `None` distinguishes cancellation from a probe result so callers
/// never fall through into spawning after Stop/New Chat.
pub(super) async fn probe_server_while_open<T>(
    tx: &mpsc::Sender<T>,
    client: &reqwest::Client,
    base: &str,
    password: Option<&str>,
) -> Option<Option<OpenCodeApi>> {
    tokio::select! {
        biased;
        _ = tx.closed() => None,
        api = probe_server(client, base, password) => Some(api),
    }
}

async fn probe_server_inner(
    client: &reqwest::Client,
    base: &str,
    password: Option<&str>,
) -> Option<OpenCodeApi> {
    if let Some(health) = get_bounded_json(client, &format!("{base}/global/health"), password).await
    {
        if is_v1_health(&health) {
            return Some(OpenCodeApi::V1);
        }
    }
    let info = get_bounded_json(client, &format!("{base}/api/info"), password).await?;
    is_v2_info(&info).then_some(OpenCodeApi::V2)
}

fn is_v1_health(health: &serde_json::Value) -> bool {
    health.get("healthy").and_then(|value| value.as_bool()) == Some(true) && has_version(health)
}

fn is_v2_info(info: &serde_json::Value) -> bool {
    has_version(info) && info.get("pid").is_some_and(|pid| pid.is_u64())
}

fn has_version(document: &serde_json::Value) -> bool {
    document
        .get("version")
        .and_then(|value| value.as_str())
        .is_some_and(|version| !version.trim().is_empty())
}

/// GET a small JSON document, refusing non-2xx answers and bodies over
/// [`MAX_PROBE_BODY_BYTES`] (a web UI or a foreign service on the port).
async fn get_bounded_json(
    client: &reqwest::Client,
    url: &str,
    password: Option<&str>,
) -> Option<serde_json::Value> {
    let mut request = client.get(url);
    if let Some(password) = password {
        request = request.basic_auth(AUTH_USERNAME, Some(password));
    }
    let response = match request.send().await {
        Ok(response) if response.status().is_success() => response,
        _ => return None,
    };
    if response
        .content_length()
        .is_some_and(|size| size > MAX_PROBE_BODY_BYTES as u64)
    {
        return None;
    }

    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    use futures::StreamExt;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.ok()?;
        if body.len().saturating_add(chunk.len()) > MAX_PROBE_BODY_BYTES {
            return None;
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).ok()
}

/// Parse the listen announcement, accepting only unauthenticated HTTP URLs
/// on the loopback interface OpenPencil requested in the spawn argv.
pub fn parse_server_url(line: &str) -> Option<String> {
    parse_listen_line(line).map(|(url, _)| url)
}

/// Parse the listen announcement of either OpenCode generation. The banner
/// itself tells the generations apart: 1.x prints `opencode server
/// listening on <url>`, 2.x prints `server listening on <url>`.
pub fn parse_listen_line(line: &str) -> Option<(String, OpenCodeApi)> {
    let (rest, api) = if let Some(rest) = line.strip_prefix("opencode server listening") {
        (rest, OpenCodeApi::V1)
    } else if let Some(rest) = line.strip_prefix("server listening") {
        (rest, OpenCodeApi::V2)
    } else {
        return None;
    };
    rest.split_whitespace()
        .find(|token| token.starts_with("http://") || token.starts_with("https://"))
        .filter(|url| is_loopback_http_url(url))
        .map(|url| (url.trim_end_matches('/').to_string(), api))
}

fn is_loopback_http_url(raw: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(raw) else {
        return false;
    };
    if url.scheme() != "http"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    host.eq_ignore_ascii_case("localhost")
        || host
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}
