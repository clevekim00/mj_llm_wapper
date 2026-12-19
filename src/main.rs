use mj_local_llm_hub::{
    api::{AppState, generate_token, router_with_registry},
    cli::{self, Command},
    embeddings::EmbeddingRuntime,
    runtime::{ModelRuntime, configured_runtime},
    store::Store,
};
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::Arc,
};
use tracing::info;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "mj_local_llm_hub=info,tower_http=info".into()),
        )
        .init();

    if std::env::args().nth(1).as_deref() == Some("train") {
        let status = std::process::Command::new(
            std::env::var_os("MJ_TRAIN_PYTHON").unwrap_or_else(|| "python3".into()),
        )
        .args(["-c", include_str!("../scripts/finetune.py")])
        .args(std::env::args_os().skip(2))
        .status()?;
        if !status.success() {
            return Err("Local training failed".into());
        }
        return Ok(());
    }
    let command = cli::parse(std::env::args().skip(1))?;
    if command == Command::Help {
        cli::print_help();
        return Ok(());
    }
    let runtime = configured_runtime().await?;
    if command != Command::Serve {
        return cli::run(command, runtime).await;
    }
    serve(runtime).await
}

async fn serve(runtime: Arc<dyn ModelRuntime>) -> Result<(), Box<dyn std::error::Error>> {
    let port = std::env::var("MJ_HUB_PORT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(3210);
    let bind_ip = std::env::var("MJ_HUB_BIND")
        .ok()
        .and_then(|value| value.parse::<IpAddr>().ok())
        .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    if !bind_ip.is_loopback() {
        return Err("MVP는 loopback 바인딩만 허용합니다. Trusted Node 보안 계층 구현 후 LAN을 활성화하세요.".into());
    }
    let data_dir = std::env::var_os("MJ_HUB_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(".mj-local-llm-hub"));
    let token = Arc::new(match std::env::var("MJ_HUB_TOKEN") {
        Ok(value) if value.len() >= 32 => value,
        Ok(_) => return Err("MJ_HUB_TOKEN must contain at least 32 characters".into()),
        Err(_) => generate_token(),
    });
    let state = AppState {
        embeddings: std::env::var("MJ_EMBEDDING_URL")
            .ok()
            .map(|url| EmbeddingRuntime::new(&url, token.as_str()))
            .transpose()?,
        runtime,
        store: Arc::new(Store::open(data_dir.join("state.json")).await?),
        token: token.clone(),
    };
    let address = SocketAddr::new(bind_ip, port);
    let listener = tokio::net::TcpListener::bind(address).await?;
    info!(%address, "Local LLM Hub MVP started");
    info!("Open http://{address} — API token is injected only into the local page");
    let registry = mj_local_llm_hub::providers::Registry::configured(state.runtime.id())?
        .persistent(&data_dir.join("providers.sqlite3"), state.runtime.id())?;
    axum::serve(listener, router_with_registry(state, registry))
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async { tokio::signal::ctrl_c().await.expect("Ctrl-C handler") };
    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("signal handler")
            .recv()
            .await;
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = terminate => {} }
}
