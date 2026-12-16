//! Yir Standard API. The payment boundary is a single idempotent POST.
use std::time::Duration;

use op_editor_core::agent_settings::ImageGenProfile;
use serde_json::{json, Value};

use super::{gemini_aspect_ratio, read_provider_body, ImageGenerateError as Error};

const PROVIDER: &str = "Yir";
const BASE: &str = "https://gateway.yir.ai/v1";

fn error(message: &str) -> Error {
    Error::Provider(format!("Yir: {message}"))
}

fn image_request(prompt: &str, model: &str, width: Option<f64>, height: Option<f64>) -> Value {
    let mut parameters = json!({});
    let ratio = match (model, width, height) {
        ("alibaba/z-image-turbo", Some(w), Some(h)) if (w / h - 1.5).abs() < 0.08 => Some("3:2"),
        ("alibaba/z-image-turbo", Some(w), Some(h)) if (h / w - 1.5).abs() < 0.08 => Some("2:3"),
        _ => gemini_aspect_ratio(width, height),
    };
    if let Some(ratio) = ratio {
        parameters["aspect_ratio"] = json!(ratio);
    }
    json!({"model": model, "input": {"type":"text","prompt":prompt}, "parameters": parameters})
}

fn quoted_amount(quote: &Value) -> Result<&str, Error> {
    quote["primary"]["amount"]
        .as_str()
        .filter(|s| {
            quote["supply"]["available"] == true
                && s.parse::<f64>().is_ok_and(|n| n.is_finite() && n > 0.0)
        })
        .ok_or_else(|| error("No available quote for this model and aspect ratio"))
}

fn job_result(job: &Value) -> Result<Option<String>, Error> {
    match job["status"].as_str() {
        Some("queued" | "running" | "delivering") => Ok(None),
        Some("succeeded") => {
            let file = &job["result"]["files"][0];
            let raw = file["url"].as_str().unwrap_or_default();
            // The host fetches this signed object without gateway credentials.
            let valid = reqwest::Url::parse(raw).is_ok_and(|url| {
                url.scheme() == "https"
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.port().is_none()
                    && url
                        .host_str()
                        .and_then(|host| host.strip_suffix(".r2.cloudflarestorage.com"))
                        .is_some_and(|account| {
                            account.len() == 32 && account.bytes().all(|b| b.is_ascii_hexdigit())
                        })
            });
            if !valid
                || job["result"]["availability"] != "available"
                || !file["media_type"]
                    .as_str()
                    .is_some_and(|mime| mime.starts_with("image/"))
            {
                return Err(Error::OutputMissing { provider: PROVIDER });
            }
            Ok(Some(raw.to_owned()))
        }
        Some(state @ ("failed" | "cancelled")) => Err(Error::PredictionFailed {
            provider: PROVIDER,
            state: state.into(),
            detail: job["error"]["code"]
                .as_str()
                .unwrap_or("generation failed")
                .chars()
                .take(100)
                .collect(),
        }),
        _ => Err(error("Unexpected job status")),
    }
}

async fn decode(response: reqwest::Response) -> Result<Value, Error> {
    let (status, body) = read_provider_body(PROVIDER, response).await?;
    if !status.is_success() {
        return Err(error(&format!("Gateway returned HTTP {status}")));
    }
    serde_json::from_str(&body).map_err(|_| error("Invalid response"))
}

/// Return a temporary image URL for the host's existing download and embedding path.
pub async fn generate_yir(
    prompt: &str,
    profile: &ImageGenProfile,
    width: Option<f64>,
    height: Option<f64>,
) -> Result<String, Error> {
    // Never replay the billable POST on a 307/308 or send a key to a custom base URL.
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("openpencil/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| error("Cannot initialize client"))?;
    let key = profile.api_key.trim();
    let mut body = image_request(prompt, profile.model.trim(), width, height);
    let quote = decode(
        client
            .post(format!("{BASE}/images/quotes"))
            .bearer_auth(key)
            .json(&body)
            .send()
            .await
            .map_err(|_| error("Quote request failed"))?,
    )
    .await?;
    body["max_cost"] = json!(quoted_amount(&quote)?);
    let mut random = [0_u8; 16];
    getrandom::fill(&mut random).map_err(|_| error("Cannot create submission ID"))?;
    let job = decode(
        client
            .post(format!("{BASE}/images/generations"))
            .bearer_auth(key)
            .header(
                "Idempotency-Key",
                format!("{:032x}", u128::from_be_bytes(random)),
            )
            .json(&body)
            .send()
            .await
            .map_err(|_| error("Submission unconfirmed. Check job history before retrying."))?,
    )
    .await?;
    if let Some(url) = job_result(&job)? {
        return Ok(url);
    }
    let id = job["id"]
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        })
        .ok_or(Error::MissingPredictionId { provider: PROVIDER })?;
    tokio::time::timeout(Duration::from_secs(120), async {
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let Ok(response) = client
                .get(format!("{BASE}/jobs/{id}"))
                .bearer_auth(key)
                .send()
                .await
            else {
                continue;
            };
            if response.status().is_server_error() || response.status().as_u16() == 429 {
                continue;
            }
            if let Some(url) = job_result(&decode(response).await?)? {
                return Ok(url);
            }
        }
    })
    .await
    .map_err(|_| Error::PredictionTimeout { provider: PROVIDER })?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_and_generation_use_the_same_model_and_input() {
        let body = image_request("cup", "alibaba/z-image-turbo", Some(1600.0), Some(900.0));
        assert_eq!(body["parameters"], json!({"aspect_ratio":"16:9"}));
        assert_eq!(body["input"], json!({"type":"text","prompt":"cup"}));
        assert_eq!(body["model"], "alibaba/z-image-turbo");
        let mut quote = json!({"primary":{"amount":"0.005","kind":"fixed"},"supply":{"available":true,"issues":[]}});
        assert_eq!(quoted_amount(&quote).unwrap(), "0.005");
        quote["supply"]["available"] = json!(false);
        assert!(quoted_amount(&quote).is_err());
    }

    #[test]
    fn preserve_photo_aspect_ratios_for_z_image() {
        for (w, h, ratio) in [
            (1500., 1000., "3:2"),
            (1000., 1500., "2:3"),
            (1200., 900., "4:3"),
        ] {
            let body = image_request("cup", "alibaba/z-image-turbo", Some(w), Some(h));
            assert_eq!(body["parameters"]["aspect_ratio"], ratio);
        }
    }

    #[test]
    fn queued_and_delivering_are_not_terminations() {
        for status in ["queued", "running", "delivering"] {
            assert!(
                job_result(&json!({"id":"job-1","status":status,"error":null}))
                    .unwrap()
                    .is_none()
            );
        }
        for status in ["failed", "cancelled", "unknown"] {
            assert!(job_result(&json!({"status":status})).is_err());
        }
    }

    #[test]
    fn only_accept_available_signed_storage_images() {
        let url =
            "https://0123456789abcdef0123456789abcdef.r2.cloudflarestorage.com/cup.png?sig=x%2Fy";
        let mut job = json!({"id":"job-1","status":"succeeded","error":null,"result":{"availability":"available","files":[{"url":url,"media_type":"image/png"}]}});
        assert_eq!(job_result(&job).unwrap().as_deref(), Some(url));
        job["result"]["files"][0]["url"] = json!("https://127.0.0.1/private");
        assert!(job_result(&job).is_err());
    }
}
