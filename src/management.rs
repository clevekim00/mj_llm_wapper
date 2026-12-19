use super::*;
#[path = "persistence.rs"]
mod persistence;
use axum::{Extension, Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Default, Serialize, Deserialize, Clone)]
struct Usage {
    requests: u64,
    failures: u64,
    tokens: u64,
    missing: u64,
    millis: u64,
    usd: f64,
}
#[derive(Default)]
pub(super) struct Console {
    storage: Option<persistence::Storage>,
    versions: BTreeMap<String, Vec<Route>>,
    usage: BTreeMap<String, Usage>,
}
#[derive(Deserialize)]
pub(crate) struct Edit {
    action: String,
    alias: String,
    #[serde(default)]
    provider: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    tuned: String,
    #[serde(default)]
    key: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    options: Options,
}
#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct Options {
    group: String,
    dataset: String,
    score: Option<f64>,
    input: Option<f64>,
    output: Option<f64>,
}
impl Registry {
    pub(super) fn active(&self) -> BTreeMap<String, Route> {
        let mut all = self.0.clone();
        for (id, list) in &self.1.lock().unwrap().versions {
            if let Some(r) = list.last().filter(|r| !r.unavailable) {
                all.insert(id.clone(), r.clone());
            }
        }
        all
    }
    pub(crate) fn edit(&self, local: &str, e: Edit) -> Result<(), &'static str> {
        let id = format!("llm:{}", e.alias);
        if self.0.contains_key(&id) || id == "llm:auto" {
            return Err("예약된 별칭 또는 환경변수로 등록한 별칭입니다.");
        }
        let mut c = self.1.lock().unwrap();
        let old = c.versions.get(&id).cloned().unwrap_or_default();
        let mut next = old.clone();
        match e.action.as_str() {
            "delete" => {
                if old.is_empty() {
                    return Err("Unknown alias");
                }
                next.clear();
            }
            "activate" => {
                let list = &mut next;
                let i = list
                    .iter()
                    .position(|r| r.version == e.version)
                    .ok_or("Unknown version")?;
                let r = list.remove(i);
                list.push(r);
            }
            "save" => {
                if ![local, "openai", "gemini"].contains(&e.provider.as_str())
                    || e.model.trim().is_empty()
                {
                    return Err("공급자와 모델을 확인하세요.");
                }
                if [e.options.input, e.options.output]
                    .into_iter()
                    .flatten()
                    .any(|v| !(0.0..=1e9).contains(&v))
                {
                    return Err("Invalid price");
                }
                let prior = c.versions.get(&id).and_then(|v| v.last());
                let target = format!("llm:{}:{}", e.provider, e.model);
                let binding = if e.tuned.is_empty() {
                    json!(target)
                } else {
                    json!({"base":target,"fine_tuned_model":e.tuned})
                };
                let mut reg =
                    Self::parse(local, &json!({(e.alias):binding}).to_string(), |name| {
                        if !e.key.is_empty() {
                            return Some(e.key.clone());
                        }
                        prior
                            .filter(|p| p.provider == e.provider)
                            .and_then(|p| p.cloud.as_ref())
                            .map(|p| p.key.clone())
                            .or_else(|| env::var(name).ok())
                    })?;
                let mut r = reg.0.remove(&id).ok_or("Invalid alias")?;
                r.options = e.options;
                r.managed_key = r.cloud.is_some()
                    && (!e.key.is_empty()
                        || prior.is_some_and(|p| {
                            p.provider == e.provider && p.managed_key && p.cloud.is_some()
                        }));
                next.push(r);
            }
            _ => return Err("Unknown action"),
        }
        if let Some(store) = &mut c.storage {
            store.save(&id, &old, &next)?;
        }
        if next.is_empty() {
            c.versions.remove(&id);
            for r in old {
                c.usage.remove(&r.version);
            }
        } else {
            c.versions.insert(id, next);
        }
        Ok(())
    }
    pub(super) fn auto(&self, req: &Value) -> Result<Route, RuntimeError> {
        self.ranked(req).into_iter().next().ok_or_else(|| {
            error(
                Code::InvalidRequest,
                "No eligible model for group and strategy",
            )
        })
    }
    pub(super) fn ranked(&self, req: &Value) -> Vec<Route> {
        let group = req
            .pointer("/metadata/group")
            .and_then(Value::as_str)
            .unwrap_or("");
        let external = req.pointer("/metadata/policy_profile") == Some(&json!("external_allowed"));
        let strategy = req
            .pointer("/metadata/strategy")
            .and_then(Value::as_str)
            .unwrap_or("cost");
        let all = self.active();
        let c = self.1.lock().unwrap();
        let mut ranked: Vec<_> = all
            .into_values()
            .filter(|r| {
                !group.is_empty() && r.options.group == group && (external || r.cloud.is_none())
            })
            .filter_map(|r| {
                let u = c.usage.get(&r.version);
                let rank = match strategy {
                    "cost" => r.options.input? + r.options.output?,
                    "latency" => {
                        let u = u?;
                        if u.requests == u.failures {
                            return None;
                        }
                        u.millis as f64 / (u.requests - u.failures) as f64
                    }
                    "quality" => -r.options.score?,
                    _ => return None,
                };
                Some((rank, r))
            })
            .collect();
        ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
        ranked.into_iter().map(|(_, r)| r).collect()
    }
    pub(crate) fn record(&self, r: &Route, ms: u64, body: Option<&Value>) {
        let mut c = self.1.lock().unwrap();
        let Console {
            storage,
            usage,
            versions,
        } = &mut *c;
        if !self
            .0
            .values()
            .chain(versions.values().flatten())
            .any(|v| v.version == r.version)
        {
            return;
        }
        let u = usage.entry(r.version.clone()).or_default();
        Self::update_usage(r, u, ms, body);
        if let Some(s) = storage
            && s.record(&r.version, u).is_err()
        {
            tracing::error!("Failed to persist provider usage");
        }
    }
    fn update_usage(r: &Route, u: &mut Usage, ms: u64, body: Option<&Value>) {
        u.requests += 1;
        let Some(body) = body else {
            u.failures += 1;
            return;
        };
        u.millis += ms;
        let usage = &body["usage"];
        let a = usage["prompt_tokens"].as_u64();
        let b = usage["completion_tokens"].as_u64();
        u.tokens = u.tokens.saturating_add(
            usage["total_tokens"]
                .as_u64()
                .unwrap_or_else(|| a.unwrap_or_default().saturating_add(b.unwrap_or_default())),
        );
        if let (Some(a), Some(b), Some(x), Some(y)) = (a, b, r.options.input, r.options.output) {
            u.usd += (a as f64 * x + b as f64 * y) / 1e6;
        } else {
            u.missing += 1
        }
    }
    fn snapshot(&self) -> Value {
        let c = self.1.lock().unwrap();
        let mut rows = vec![];
        for (id, r) in &self.0 {
            rows.push(row(id, r, true, true, &c));
        }
        for (id, list) in &c.versions {
            for (i, r) in list.iter().rev().enumerate() {
                rows.push(row(id, r, i == 0, false, &c));
            }
        }
        json!(rows)
    }
}
fn row(id: &str, r: &Route, active: bool, locked: bool, c: &Console) -> Value {
    json!({"id":id,"active":active,"unavailable":r.unavailable,"locked":locked,"provider":r.provider,"model":r.model,"base":r.base_model,"version":r.version,"options":r.options,"usage":c.usage.get(&r.version).cloned().unwrap_or_default()})
}
pub(crate) async fn list(Extension(reg): Extension<Arc<Registry>>) -> Json<Value> {
    Json(reg.snapshot())
}
pub(crate) async fn change(
    State(state): State<crate::api::AppState>,
    Extension(reg): Extension<Arc<Registry>>,
    Json(edit): Json<Edit>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    reg.edit(state.runtime.id(), edit)
        .map_err(|msg| (StatusCode::BAD_REQUEST, Json(json!({"error":msg}))))?;
    Ok(Json(reg.snapshot()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn edit(reg: &Registry, data: Value) {
        reg.edit("ollama", serde_json::from_value(data).unwrap())
            .unwrap()
    }
    #[test]
    fn versions_policy_and_usage() {
        let reg = Registry::default();
        let auto = |strategy: &str, policy: &str| json!({"metadata":{"group":"translation","strategy":strategy,"policy_profile":policy}});
        let local = auto("cost", "local_only");
        edit(
            &reg,
            json!({"action":"save","alias":"a","provider":"ollama","model":"base","tuned":"ja:v1","options":{"group":"translation","input":2,"output":4,"score":8}}),
        );
        let old = reg.auto(&local).unwrap();
        reg.record(
            &old,
            50,
            Some(&json!({"usage":{"prompt_tokens":100,"completion_tokens":200}})),
        );
        reg.record(&old, 1, None);
        let row = &reg.snapshot()[0];
        assert_eq!(row["usage"]["tokens"], 300);
        assert_eq!(row["usage"]["usd"], 0.001);
        assert_eq!(row["usage"]["failures"], 1);
        edit(
            &reg,
            json!({"action":"save","alias":"b","provider":"openai","model":"public","key":"secret-key","options":{"group":"translation","input":1,"output":2,"score":5}}),
        );
        assert!(!reg.snapshot().to_string().contains("secret-key"));
        let mut plan = auto("cost", "external_allowed");
        plan["metadata"]["failover"] = json!(true);
        assert_eq!(reg.plan("llm:auto", &plan).unwrap().len(), 2);
        plan["metadata"]["policy_profile"] = json!("local_only");
        assert_eq!(reg.plan("llm:auto", &plan).unwrap().len(), 1);
        assert_eq!(reg.auto(&local).unwrap().model, "ja:v1");
        assert_eq!(
            reg.auto(&auto("cost", "external_allowed")).unwrap().model,
            "public"
        );
        assert_eq!(
            reg.auto(&auto("quality", "external_allowed"))
                .unwrap()
                .model,
            "ja:v1"
        );
        assert_eq!(
            reg.auto(&auto("latency", "external_allowed"))
                .unwrap()
                .model,
            "ja:v1"
        );
        edit(
            &reg,
            json!({"action":"save","alias":"a","provider":"ollama","model":"ja:v2"}),
        );
        assert!(
            reg.resolve("llm:a", &json!({"metadata":{"version":old.version}}))
                .is_err()
        );
        assert!(reg.auto(&local).is_err());
        edit(
            &reg,
            json!({"action":"activate","alias":"a","version":old.version}),
        );
        assert_eq!(reg.auto(&local).unwrap().model, "ja:v1");
        edit(&reg, json!({"action":"delete","alias":"a"}));
        assert!(reg.resolve("llm:a", &local).is_err());
    }
}

pub(crate) async fn preview(
    Extension(reg): Extension<Arc<Registry>>,
    Json(request): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let route = reg.auto(&request).map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"그룹과 선택 기준에 맞는 활성 모델이 없습니다."})),
        )
    })?;
    Ok(Json(json!({"version":route.version})))
}
