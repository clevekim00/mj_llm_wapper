use crate::runtime::{
    RuntimeCompletion, RuntimeError, RuntimeErrorCode as Code, openai_sse_events,
};
use reqwest::{Client, redirect::Policy};
use serde_json::{Value, json};
use std::{collections::BTreeMap, env};

#[async_trait::async_trait]
pub trait ChatProvider: Send + Sync {
    fn identity(&self) -> (&str, String);
    async fn complete(&self, request: &Value) -> Result<RuntimeCompletion, RuntimeError>;
    async fn details(&self, _model: &str) -> Option<Value> {
        None
    }
}

#[async_trait::async_trait]
impl ChatProvider for std::sync::Arc<dyn crate::runtime::ModelRuntime> {
    fn identity(&self) -> (&str, String) {
        (self.id(), self.endpoint_id())
    }
    async fn complete(&self, request: &Value) -> Result<RuntimeCompletion, RuntimeError> {
        self.chat_completion(request).await
    }
    async fn details(&self, model: &str) -> Option<Value> {
        self.model_details(model).await.ok()
    }
}

#[derive(serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Binding {
    Plain(String),
    Tuned {
        base: String,
        fine_tuned_model: String,
    },
}

#[path = "management.rs"]
pub(crate) mod management;
#[derive(Default)]
pub struct Registry(
    BTreeMap<String, Route>,
    std::sync::Mutex<management::Console>,
);
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Route {
    managed_key: bool,
    #[serde(skip)]
    unavailable: bool,
    pub version: String,
    options: management::Options,
    pub provider: String,
    pub model: String,
    pub base_model: Option<String>,
    #[serde(skip)]
    pub cloud: Option<Cloud>,
}
#[derive(Clone)]
pub struct Cloud {
    provider: String,
    client: Client,
    url: String,
    key: String,
    #[cfg(test)]
    mock: Option<fn(reqwest::Request) -> reqwest::Response>,
}

impl Registry {
    pub fn configured(local: &str) -> Result<Self, &'static str> {
        let raw = match env::var("MJ_HUB_ROUTES") {
            Ok(value) => value,
            Err(env::VarError::NotPresent) => return Ok(Self::default()),
            Err(_) => return Err("Invalid MJ_HUB_ROUTES"),
        };
        Self::parse(local, &raw, |name| env::var(name).ok())
    }
    fn parse(
        local: &str,
        raw: &str,
        key: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, &'static str> {
        let settings: BTreeMap<String, Binding> =
            serde_json::from_str(raw).map_err(|_| "Expected MJ_HUB_ROUTES JSON object")?;
        let client = Client::builder()
            .redirect(Policy::none())
            .timeout(std::time::Duration::from_secs(600))
            .build()
            .map_err(|_| "HTTP client initialization failed")?;
        let mut registry = Self::default();
        for (alias, binding) in settings {
            let (target, tuned) = match binding {
                Binding::Plain(target) => (target, None),
                Binding::Tuned {
                    base,
                    fine_tuned_model,
                } => {
                    if fine_tuned_model.trim().is_empty() || fine_tuned_model.starts_with("llm:") {
                        return Err("Expected deployed fine-tuned model ID");
                    }
                    (base, Some(fine_tuned_model))
                }
            };
            let (provider, model) = target
                .strip_prefix("llm:")
                .and_then(|s| s.split_once(':'))
                .ok_or("Expected llm:provider:model")?;
            if alias == "auto"
                || alias.is_empty()
                || !alias
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
                || model.trim().is_empty()
            {
                return Err("Invalid route alias or model");
            }
            let cloud = match provider {
                "openai" => Some((
                    "OPENAI_API_KEY",
                    "https://api.openai.com/v1/chat/completions",
                )),
                "gemini" => Some((
                    "GEMINI_API_KEY",
                    "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
                )),
                "muse" => None,
                p if p == local => None,
                _ => return Err("Unknown provider or inactive local runtime"),
            }
            .map(|(name, url)| {
                let key = key(name)
                    .filter(|v| !v.trim().is_empty())
                    .ok_or("Missing API key for configured provider")?;
                Ok::<_, &'static str>(Cloud {
                    #[cfg(test)]
                    mock: None,
                    provider: provider.into(),
                    client: client.clone(),
                    key,
                    url: url.into(),
                })
            })
            .transpose()?;
            let route = Route {
                managed_key: false,
                unavailable: false,
                version: uuid::Uuid::new_v4().to_string(),
                options: Default::default(),
                provider: provider.into(),
                base_model: tuned.as_ref().map(|_| model.to_owned()),
                model: tuned.unwrap_or_else(|| model.into()),
                cloud,
            };
            registry.0.insert(format!("llm:{alias}"), route);
        }
        Ok(registry)
    }
    pub fn models(&self) -> impl Iterator<Item = Value> + '_ {
        self.active().into_iter().map(|(id,r)|json!({"id":id,"object":"model","owned_by":r.provider,"mj":{"provider":r.provider,"version":r.version,"external":r.cloud.is_some(),"base_model":r.base_model,"target":r.model,"capabilities":{"chat_completions":true}}}))
    }
    pub(crate) fn plan(&self, id: &str, req: &Value) -> Result<Vec<Option<Route>>, RuntimeError> {
        let invalid = || {
            error(
                Code::InvalidRequest,
                "Use failover=true for llm:auto or up to two explicit fallback aliases for non-streaming requests",
            )
        };
        let Some(mode) = req.pointer("/metadata/failover") else {
            return Ok(vec![self.resolve(id, req)?]);
        };
        if mode == false {
            return Ok(vec![self.resolve(id, req)?]);
        }
        if req["stream"] == true
            || !id.starts_with("llm:")
            || req.pointer("/metadata/version").is_some()
        {
            return Err(invalid());
        }
        let mut candidates = if id == "llm:auto" && mode == true {
            self.ranked(req)
        } else {
            let names = mode
                .as_array()
                .filter(|v| !v.is_empty() && v.len() <= 2)
                .ok_or_else(invalid)?;
            let mut routes = vec![self.resolve(id, req)?.ok_or_else(invalid)?];
            for name in names {
                let alias = name
                    .as_str()
                    .filter(|a| *a != "llm:auto")
                    .ok_or_else(invalid)?;
                routes.push(self.resolve(alias, req)?.ok_or_else(invalid)?);
            }
            routes
        };
        let mut seen = std::collections::HashSet::new();
        candidates.retain(|r| seen.insert((r.provider.clone(), r.model.clone())));
        if candidates.is_empty() {
            return Err(invalid());
        }
        Ok(candidates.into_iter().take(3).map(Some).collect())
    }
    pub fn resolve(&self, id: &str, request: &Value) -> Result<Option<Route>, RuntimeError> {
        if !id.starts_with("llm:") {
            return Ok(None);
        }
        if id == "llm:auto" {
            return self.auto(request).map(Some);
        }
        let route = self
            .active()
            .remove(id)
            .ok_or_else(|| error(Code::InvalidRequest, "Unknown model alias"))?;
        if let Some(version) = request.pointer("/metadata/version").and_then(Value::as_str)
            && version != route.version
        {
            return Err(error(
                Code::InvalidRequest,
                "Model version changed. Reload before sending.",
            ));
        }
        if route.cloud.is_some()
            && request
                .pointer("/metadata/policy_profile")
                .and_then(Value::as_str)
                != Some("external_allowed")
        {
            return Err(error(
                Code::InvalidRequest,
                "Cloud models require metadata.policy_profile=external_allowed",
            ));
        }
        Ok(Some(route))
    }
}
fn error(code: Code, message: &str) -> RuntimeError {
    RuntimeError {
        code,
        message: message.into(),
    }
}
impl Cloud {
    async fn send(&self, request: reqwest::Request) -> Result<reqwest::Response, reqwest::Error> {
        #[cfg(test)]
        if let Some(mock) = self.mock {
            return Ok(mock(request));
        }
        self.client.execute(request).await
    }
}
#[async_trait::async_trait]
impl ChatProvider for Cloud {
    fn identity(&self) -> (&str, String) {
        (&self.provider, self.provider.clone())
    }
    async fn complete(&self, request: &Value) -> Result<RuntimeCompletion, RuntimeError> {
        let outgoing = self
            .client
            .post(&self.url)
            .bearer_auth(&self.key)
            .json(request)
            .build()
            .map_err(|_| error(Code::InvalidRequest, "Cannot build cloud request"))?;
        let response = self.send(outgoing).await.map_err(|e| {
            error(
                if e.is_timeout() {
                    Code::RequestTimeout
                } else {
                    Code::RuntimeUnavailable
                },
                "Cloud request failed",
            )
        })?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            return Err(error(
                match status {
                    500 | 502 | 503 => Code::RuntimeUnavailable,
                    429 => Code::RateLimited,
                    408 | 504 => Code::RequestTimeout,
                    400 | 422 => Code::InvalidRequest,
                    _ => Code::UpstreamError,
                },
                &format!("Cloud provider returned HTTP {status}"),
            ));
        }
        if request["stream"] == true {
            return Ok(RuntimeCompletion::Stream(openai_sse_events(response)));
        }
        let body: Value = response
            .json()
            .await
            .map_err(|_| error(Code::UpstreamError, "Invalid cloud response"))?;
        if !body["choices"].is_array() {
            return Err(error(Code::UpstreamError, "Missing cloud choices"));
        }
        Ok(RuntimeCompletion::Json(body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn tuned_routes_pin_the_deployed_model() {
        let reg = Registry::parse(
            "ollama",
            r#"{"translate":{"base":"llm:ollama:qwen:7b","fine_tuned_model":"ja-ko:v2"}}"#,
            |_| None,
        )
        .unwrap();
        let r = reg.resolve("llm:translate", &Value::Null).unwrap().unwrap();
        assert_eq!(r.model, "ja-ko:v2");
        assert_eq!(r.base_model.as_deref(), Some("qwen:7b"));
        assert!(
            Registry::parse(
                "ollama",
                r#"{"x":{"base":"llm:ollama:q","fine_tuned_model":""}}"#,
                |_| None
            )
            .is_err()
        );
    }

    #[test]
    fn routes_require_permission() {
        let raw = r#"{"a":"llm:openai:gpt","b":"llm:gemini:gem","c":"llm:ollama:qwen:7b"}"#;
        assert!(Registry::parse("ollama", raw, |_| None).is_err());
        let reg = Registry::parse("ollama", raw, |n| Some(n.into())).unwrap();
        for id in ["llm:a", "llm:b"] {
            for req in [
                json!({}),
                json!({"metadata":{"policy_profile":"local_only"}}),
            ] {
                assert!(reg.resolve(id, &req).is_err());
            }
        }
        assert!(reg.resolve("llm:unknown", &Value::Null).is_err());
        assert!(reg.resolve("original", &Value::Null).unwrap().is_none());
        assert_eq!(
            reg.resolve("llm:c", &Value::Null).unwrap().unwrap().model,
            "qwen:7b"
        );
        assert!(
            !json!(reg.models().collect::<Vec<_>>())
                .to_string()
                .contains("API_KEY")
        );
    }

    #[tokio::test]
    async fn gateway_routes_both_providers() {
        let mut reg = Registry::parse(
            "ollama",
            r#"{"a":{"base":"llm:openai:original","fine_tuned_model":"OPENAI"},"b":"llm:gemini:GEMINI"}"#,
            |n| Some(n.into()),
        )
        .unwrap();
        for route in reg.0.values_mut() {
            route.cloud.as_mut().unwrap().mock = Some(|req| {
                let body: Value =
                    serde_json::from_slice(req.body().unwrap().as_bytes().unwrap()).unwrap();
                let model = body["model"].as_str().unwrap();
                assert_eq!(
                    req.headers()["authorization"],
                    format!("Bearer {model}_API_KEY")
                );
                assert_eq!(
                    req.url().as_str(),
                    match model {
                        "OPENAI" => "https://api.openai.com/v1/chat/completions",
                        "GEMINI" =>
                            "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
                        _ => panic!("unexpected model"),
                    }
                );
                assert!(body.get("metadata").is_none());
                axum::http::Response::new(
                    json!({"model":model,"choices":[{"message":{"content":"안녕"}}]}).to_string(),
                )
                .into()
            });
        }
        let dir = tempfile::tempdir().unwrap();
        let state = crate::api::AppState {
            runtime: Arc::new(crate::runtime::OllamaRuntime::new(
                "http://127.0.0.1:1".into(),
            )),
            token: Arc::new("hub-token".into()),
            embeddings: None,
            store: Arc::new(
                crate::store::Store::open(dir.path().join("state.json"))
                    .await
                    .unwrap(),
            ),
        };
        let retry = json!({"model":"llm:a","messages":[{"role":"user","content":"hi"}],"metadata":{"policy_profile":"external_allowed","failover":["llm:b"]}});
        assert!(
            reg.plan("llm:a", &json!({"metadata":{"failover":["llm:b"]}}))
                .is_err()
        );
        assert!(reg.plan("llm:a",&json!({"stream":true,"metadata":{"policy_profile":"external_allowed","failover":["llm:b"]}})).is_err());
        let cloud = reg.0.get_mut("llm:a").unwrap().cloud.as_mut().unwrap();
        let original = cloud.mock;
        cloud.mock = Some(|_| {
            axum::http::Response::builder()
                .status(503)
                .body(String::new())
                .unwrap()
                .into()
        });
        let mut reg = Arc::new(reg);
        let response = crate::api::openai_chat_completions(
            axum::Extension(reg.clone()),
            axum::extract::State(state.clone()),
            axum::Json(retry.clone()),
        )
        .await
        .unwrap();
        let result: Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 4096)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(result["mj"]["provider"], "gemini");
        assert_eq!(result["mj"]["attempts"], 2);
        Arc::get_mut(&mut reg)
            .unwrap()
            .0
            .get_mut("llm:a")
            .unwrap()
            .cloud
            .as_mut()
            .unwrap()
            .mock = Some(|_| {
            axum::http::Response::builder()
                .status(401)
                .body(String::new())
                .unwrap()
                .into()
        });
        assert!(
            crate::api::openai_chat_completions(
                axum::Extension(reg.clone()),
                axum::extract::State(state.clone()),
                axum::Json(retry)
            )
            .await
            .is_err()
        );
        Arc::get_mut(&mut reg)
            .unwrap()
            .0
            .get_mut("llm:a")
            .unwrap()
            .cloud
            .as_mut()
            .unwrap()
            .mock = original;

        for (alias, provider) in [("llm:a", "openai"), ("llm:b", "gemini")] {
            let response=crate::api::openai_chat_completions(axum::Extension(reg.clone()), axum::extract::State(state.clone()), axum::Json(json!({"model":alias,"messages":[{"role":"user","content":"hi"}],"metadata":{"policy_profile":"external_allowed"}}))).await.unwrap();
            let body: Value = serde_json::from_slice(
                &axum::body::to_bytes(response.into_body(), 4096)
                    .await
                    .unwrap(),
            )
            .unwrap();
            if alias == "llm:a" {
                assert_eq!(body["mj"]["base_model"], "original");
                assert_eq!(body["mj"]["fine_tuned_model"], "OPENAI");
            }
            assert_eq!(body["mj"]["provider"], provider);
            assert_eq!(body["mj"]["requested_model"], alias);
            assert_eq!(body["choices"][0]["message"]["content"], "안녕");
        }
    }
}
