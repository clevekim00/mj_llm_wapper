//! Loopback-only, non-streaming text adapter for Muse Inference.
use crate::providers::ChatProvider;
use crate::runtime::{RuntimeCompletion, RuntimeError, RuntimeErrorCode as Code};
use reqwest::{Client, RequestBuilder, redirect::Policy};
use serde_json::{Value, json};
use std::time::Duration;

pub(crate) struct Muse(u16);
fn err(code: Code, message: &str) -> RuntimeError {
    RuntimeError {
        code,
        message: message.into(),
    }
}
impl Muse {
    pub fn configured() -> Self {
        Self(
            std::env::var("MJ_MUSE_PORT")
                .map(|v| v.parse().unwrap_or(0))
                .unwrap_or(8000),
        )
    }
}
async fn read(request: RequestBuilder) -> Result<Value, RuntimeError> {
    let mut response = request
        .send()
        .await
        .map_err(|_| err(Code::RuntimeUnavailable, "Muse connection failed"))?;
    if !response.status().is_success() {
        return Err(err(
            match response.status().as_u16() {
                429 => Code::RateLimited,
                408 | 504 => Code::RequestTimeout,
                500 | 502 | 503 => Code::RuntimeUnavailable,
                400 | 422 => Code::InvalidRequest,
                _ => Code::UpstreamError,
            },
            "Muse request failed",
        ));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| err(Code::UpstreamError, "Muse read failed"))?
    {
        if bytes.len() + chunk.len() > 1024 * 1024 {
            return Err(err(Code::UpstreamError, "Muse response exceeds 1 MiB"));
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| err(Code::UpstreamError, "Invalid Muse response"))
}
#[async_trait::async_trait]
impl ChatProvider for Muse {
    fn identity(&self) -> (&str, String) {
        ("muse", format!("http://127.0.0.1:{}/v1", self.0))
    }
    async fn complete(&self, request: &Value) -> Result<RuntimeCompletion, RuntimeError> {
        if self.0 == 0 {
            return Err(err(Code::InvalidRequest, "Invalid MJ_MUSE_PORT"));
        }
        if request.get("stream").is_some_and(|v| v != false)
            || request.get("tools").is_some()
            || request.get("response_format").is_some()
            || request["messages"].as_array().is_none_or(|ms| {
                ms.is_empty()
                    || ms.iter().any(|m| {
                        !m["content"].is_string()
                            || !matches!(m["role"].as_str(), Some("system" | "user" | "assistant"))
                            || m.get("tool_calls").is_some()
                    })
            })
        {
            return Err(err(
                Code::ModelNotCapable,
                "Muse supports non-streaming text chat only",
            ));
        }
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|_| err(Code::RuntimeUnavailable, "Muse initialization failed"))?;
        let base = self.identity().1;
        let models = read(client.get(format!("{base}/models"))).await?;
        if !models["data"]
            .as_array()
            .is_some_and(|ms| ms.iter().any(|m| m["id"] == request["model"]))
        {
            return Err(err(
                Code::ModelNotInstalled,
                "Requested Muse model is unavailable",
            ));
        }
        let limit = request
            .get("max_tokens")
            .or_else(|| request.get("max_completion_tokens"))
            .and_then(Value::as_u64)
            .unwrap_or(500)
            .clamp(1, 500);
        let payload = json!({"model":request["model"],"messages":request["messages"],"stream":false,"max_tokens":limit,"reasoning_effort":"low"});
        let mut body = read(
            client
                .post(format!("{base}/chat/completions"))
                .json(&payload),
        )
        .await?;
        let choice = &body["choices"][0];
        if choice["finish_reason"] == "length"
            || choice["message"]["content"]
                .as_str()
                .is_none_or(|s| s.trim().is_empty())
        {
            return Err(err(
                Code::UpstreamError,
                "Missing or truncated Muse response",
            ));
        }
        body["model"] = request["model"].clone();
        Ok(RuntimeCompletion::Json(body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        Json, Router,
        routing::{get, post},
    };
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    #[tokio::test]
    #[ignore = "requires loopback socket"]
    async fn discovery_before_chat() {
        let count = Arc::new(AtomicUsize::new(0));
        let calls = count.clone();
        let app = Router::new()
            .route(
                "/v1/models",
                get(|| async { Json(json!({"data":[{"id":"local"}]})) }),
            )
            .route(
                "/v1/chat/completions",
                post(move |Json(body): Json<Value>| async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    assert_eq!(body["messages"][0]["content"], "안녕");
                    assert_eq!(body["max_tokens"], 500);
                    assert!(body.get("metadata").is_none());
                    Json(json!({"choices":[{"message":{"content":"반가워요"}}]}))
                }),
            );
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let provider = Muse(socket.local_addr().unwrap().port());
        let server = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let mut req = json!({"model":"missing","messages":[{"role":"user","content":"안녕"}]});
        assert!(provider.complete(&req).await.is_err());
        assert_eq!(count.load(Ordering::SeqCst), 0);
        req["model"] = json!("local");
        assert!(provider.complete(&req).await.is_ok());
        assert_eq!(count.load(Ordering::SeqCst), 1);
        server.abort();
    }
}
