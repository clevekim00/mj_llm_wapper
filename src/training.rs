use crate::providers::Registry;
use axum::{Extension, Json, http::StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    env,
    path::PathBuf,
    process::Stdio,
    sync::{Arc, Mutex},
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
};
type Failure = (StatusCode, Json<Value>);
fn bad(message: &str) -> Failure {
    (StatusCode::BAD_REQUEST, Json(json!({"error":message})))
}

#[derive(Deserialize)]
pub(crate) struct Upload {
    data: String,
    epochs: u32,
    rank: u32,
    device: String,
}
impl Upload {
    fn check(&self) -> Result<usize, Failure> {
        if !(1..=20).contains(&self.epochs)
            || ![2, 4, 8, 16, 32].contains(&self.rank)
            || !matches!(self.device.as_str(), "cpu" | "mps" | "cuda")
        {
            return Err(bad("학습 옵션을 확인하세요."));
        }
        let n = self.data.lines().count();
        if n == 0 || n > 10000 || self.data.len() > 1024 * 1024 {
            return Err(bad("1~10,000행, 최대 1 MiB까지 가능합니다."));
        }
        for (i, line) in self.data.lines().enumerate() {
            if !serde_json::from_str::<Value>(line).is_ok_and(|v| {
                ["prompt", "response"]
                    .iter()
                    .all(|k| v[*k].as_str().is_some_and(|s| !s.trim().is_empty()))
            }) {
                return Err(bad(&format!(
                    "{}행의 prompt와 response를 확인하세요.",
                    i + 1
                )));
            }
        }
        Ok(n)
    }
}
#[derive(Default, Clone, Serialize)]
struct Job {
    id: String,
    phase: String,
    message: String,
    step: usize,
    total: usize,
    loss: Option<f64>,
    epoch: usize,
    epochs: u32,
}
impl Job {
    fn busy(&self) -> bool {
        matches!(self.phase.as_str(), "training" | "registering")
    }
}
pub(crate) struct Trainer {
    base: PathBuf,
    root: PathBuf,
    python: PathBuf,
    ollama: PathBuf,
    host: String,
    enabled: bool,
    job: Mutex<Job>,
}
impl Trainer {
    pub(crate) fn new(runtime: &str) -> Self {
        let base = env::var_os("MJ_TRAIN_BASE")
            .map(PathBuf::from)
            .unwrap_or_default();
        let host = env::var("OLLAMA_HOST").unwrap_or_else(|_| "http://127.0.0.1:11434".into());
        let local = reqwest::Url::parse(&host).is_ok_and(|url| {
            url.scheme() == "http"
                && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
                && url.username().is_empty()
                && url.password().is_none()
                && url.path() == "/"
                && url.query().is_none()
                && url.fragment().is_none()
        });
        Self {
            enabled: runtime == "ollama" && local && base.join("config.json").is_file(),
            base,
            host,
            root: PathBuf::from(
                env::var_os("MJ_HUB_DATA_DIR").unwrap_or_else(|| ".mj-local-llm-hub".into()),
            )
            .join("training"),
            python: env::var_os("MJ_TRAIN_PYTHON")
                .unwrap_or_else(|| "python3".into())
                .into(),
            ollama: "ollama".into(),
            job: Mutex::default(),
        }
    }
    fn status(&self) -> Json<Value> {
        let job = self.job.lock().unwrap();
        Json(
            json!({"enabled":self.enabled,"base":self.base.file_name().map(|s|s.to_string_lossy()),"job":*job}),
        )
    }
    async fn fit(&self, id: &str, u: Upload) -> Result<(), &'static str> {
        tokio::fs::create_dir_all(&self.root)
            .await
            .map_err(|_| "학습 폴더 생성 실패")?;
        let data =
            tempfile::NamedTempFile::new_in(&self.root).map_err(|_| "임시 파일 생성 실패")?;
        tokio::fs::write(data.path(), u.data)
            .await
            .map_err(|_| "학습 데이터 저장 실패")?;
        let mut child = Command::new(&self.python)
            .arg("-c")
            .arg(include_str!("../scripts/finetune.py"))
            .arg("--base")
            .arg(&self.base)
            .arg("--data")
            .arg(data.path())
            .arg("--output")
            .arg(self.root.join(id))
            .arg("--epochs")
            .arg(u.epochs.to_string())
            .arg("--rank")
            .arg(u.rank.to_string())
            .arg("--device")
            .arg(u.device)
            .env_remove("OPENAI_API_KEY")
            .env_remove("GEMINI_API_KEY")
            .env_remove("MJ_HUB_TOKEN")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| "MJ_TRAIN_PYTHON 실행 실패")?;
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        while let Some(line) = lines.next_line().await.map_err(|_| "진행 상황 수신 실패")? {
            if let Some(raw) = line.strip_prefix("MJ_STEP ")
                && let Ok((step, epoch, loss)) = serde_json::from_str::<(usize, usize, f64)>(raw)
            {
                let mut j = self.job.lock().unwrap();
                j.step = step;
                j.epoch = epoch;
                j.loss = Some(loss);
            }
        }
        if !child.wait().await.is_ok_and(|s| s.success()) {
            return Err(
                "학습 실패. 서버 로그에서 모델 형식, 패키지, 메모리와 입력 길이를 확인하세요.",
            );
        }
        Ok(())
    }
    async fn register(&self, id: &str, reg: &Registry) -> Result<(), &'static str> {
        let name = format!("mj-{id}");
        for args in [
            vec!["create", name.as_str(), "-f", "Modelfile"],
            vec!["show", name.as_str()],
        ] {
            let mut cmd = Command::new(&self.ollama);
            cmd.current_dir(self.root.join(id))
                .args(args)
                .env("OLLAMA_HOST", &self.host)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .kill_on_drop(true);
            if !tokio::time::timeout(std::time::Duration::from_secs(1800), cmd.status())
                .await
                .is_ok_and(|r| r.is_ok_and(|s| s.success()))
            {
                return Err("Ollama 등록 실패. 서버 상태와 모델 호환성을 확인하고 재시도하세요.");
            }
        }
        let edit=serde_json::from_value(json!({"action":"save","alias":name,"provider":"ollama","model":self.base.file_name().unwrap_or_default().to_string_lossy(),"tuned":name,"options":{"dataset":id}})).map_err(|_|"등록 정보 오류")?;
        reg.edit("ollama", edit)
    }
    fn launch(self: Arc<Self>, reg: Arc<Registry>, id: String, upload: Option<Upload>) {
        tokio::spawn(async move {
            if let Some(u) = upload
                && let Err(msg) = self.fit(&id, u).await
            {
                let mut j = self.job.lock().unwrap();
                j.phase = "failed".into();
                j.message = msg.into();
                return;
            }
            self.job.lock().unwrap().phase = "registering".into();
            let result = self.register(&id, &reg).await;
            let mut j = self.job.lock().unwrap();
            match result {
                Ok(()) => j.phase = "ready".into(),
                Err(msg) => {
                    j.phase = "retry".into();
                    j.message = msg.into();
                }
            }
        });
    }
}
pub(crate) async fn status(Extension(t): Extension<Arc<Trainer>>) -> Json<Value> {
    t.status()
}
pub(crate) async fn start(
    Extension(t): Extension<Arc<Trainer>>,
    Extension(reg): Extension<Arc<Registry>>,
    Json(u): Json<Upload>,
) -> Result<Json<Value>, Failure> {
    if !t.enabled {
        return Err(bad("로컬 Ollama와 MJ_TRAIN_BASE 설정이 필요합니다."));
    }
    let n = u.check()?;
    let id = uuid::Uuid::new_v4().to_string();
    {
        let mut j = t.job.lock().unwrap();
        if j.busy() {
            return Err(bad("이미 진행 중인 작업이 있습니다."));
        }
        *j = Job {
            id: id.clone(),
            phase: "training".into(),
            total: n * u.epochs as usize,
            epochs: u.epochs,
            ..Default::default()
        };
    }
    t.clone().launch(reg, id, Some(u));
    Ok(t.status())
}
pub(crate) async fn retry(
    Extension(t): Extension<Arc<Trainer>>,
    Extension(reg): Extension<Arc<Registry>>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, Failure> {
    let id = {
        let mut j = t.job.lock().unwrap();
        if j.phase != "retry" || body["id"] != j.id {
            return Err(bad("재시도할 작업이 없습니다."));
        }
        j.phase = "registering".into();
        j.message.clear();
        j.id.clone()
    };
    t.clone().launch(reg, id, None);
    Ok(t.status())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn upload() -> Upload {
        Upload {
            data: r#"{"prompt":"hi","response":"hello"}"#.into(),
            device: "cpu".into(),
            epochs: 2,
            rank: 2,
        }
    }
    #[test]
    fn validate_upload() {
        let mut u = upload();
        assert_eq!(u.check().unwrap(), 1);
        u.data.push_str("\n{}");
        assert!(u.check().is_err());
        let mut u = upload();
        u.device = "../bad".into();
        assert!(u.check().is_err());
    }
    #[cfg(unix)]
    #[tokio::test]
    #[ignore = "requires Python torch and transformers"]
    async fn web_training_roundtrip() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let mut t = Trainer::new("ollama");
        t.root = tmp.path().join("jobs");
        t.base = tmp.path().join("base");
        t.enabled = true;
        assert!(
            Command::new(&t.python)
                .args(["-c", include_str!("../tests/train_fixture.py")])
                .arg(&t.base)
                .status()
                .await
                .unwrap()
                .success()
        );
        t.ollama = tmp.path().join("fake-ollama");
        std::fs::write(
            &t.ollama,
            r#"#!/bin/sh
set -eu
test -f merged/model.safetensors
test -f training.json
test "$2" = "mj-${PWD##*/}"
if [ "$1" = create ]; then
 test "$4" = Modelfile
 if [ ! -f failed ]; then touch failed; exit 1; fi
 touch created
else
 test "$1" = show && test -f created
fi
"#,
        )
        .unwrap();
        std::fs::set_permissions(&t.ollama, std::fs::Permissions::from_mode(0o700)).unwrap();
        let t = Arc::new(t);
        let reg = Arc::new(Registry::default());
        let start_job = || start(Extension(t.clone()), Extension(reg.clone()), Json(upload()));
        let result = start_job().await.unwrap().0;
        assert!(start_job().await.is_err());
        let id = result["job"]["id"].as_str().unwrap();
        for phase in ["retry", "ready"] {
            if phase == "ready" {
                let _ = retry(
                    Extension(t.clone()),
                    Extension(reg.clone()),
                    Json(json!({"id":id})),
                )
                .await
                .unwrap();
            }
            tokio::time::timeout(std::time::Duration::from_secs(150), async {
                while t.job.lock().unwrap().busy() {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
            })
            .await
            .unwrap();
            let j = t.job.lock().unwrap();
            assert_eq!(j.phase, phase, "{}", j.message);
            assert_eq!(j.step, 2);
            assert!(j.loss.is_some());
        }
        assert_eq!(
            reg.resolve(&format!("llm:mj-{id}"), &json!({}))
                .unwrap()
                .unwrap()
                .model,
            format!("mj-{id}")
        );
        assert_eq!(std::fs::read_dir(&t.root).unwrap().count(), 1);
    }
}
