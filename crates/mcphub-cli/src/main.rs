use anyhow::Context;
use clap::Parser;
use mcphub_app::AppService;
use mcphub_core::HostEnv;
use mcphub_server::{serve, AuthConfig, ServerState};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::Notify;

const DEFAULT_PORT: u16 = 43110;

#[derive(Parser, Debug)]
#[command(name = "mcphub", version, about = "MCPhub — 本地多 Code Agent MCP 市场与分发中心")]
struct Cli {
    /// 监听端口（默认 43110，占用时自动尝试后续端口）
    #[arg(long)]
    port: Option<u16>,
    /// 启动后不自动打开浏览器
    #[arg(long)]
    no_open: bool,
    /// 数据目录（默认使用系统应用数据目录下的 mcphub）
    #[arg(long)]
    data_dir: Option<PathBuf>,
    /// 覆盖 Agent 用户主目录（用于隔离/演示，也可用环境变量 MCPHUB_AGENT_HOME）
    #[arg(long)]
    home: Option<PathBuf>,
    /// 额外允许的浏览器 Origin（逗号分隔，开发模式使用，例如 http://localhost:5173）
    #[arg(long, value_delimiter = ',')]
    dev_origins: Vec<String>,
}

fn generate_token() -> String {
    // 两个 UUID v4（各自 122 bit OS 随机熵）拼接为 64 位十六进制令牌
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}

fn default_data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("MCPHUB_DATA_DIR") {
        if !d.trim().is_empty() {
            return PathBuf::from(d);
        }
    }
    dirs::data_local_dir()
        .or_else(dirs::data_dir)
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("mcphub")
}

fn open_browser(url: &str) {
    #[cfg(target_os = "windows")]
    let spawned = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(target_os = "macos")]
    let spawned = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let spawned = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(not(any(windows, target_os = "macos", unix)))]
    let spawned: std::io::Result<std::process::Child> = Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "unsupported"));
    if let Err(e) = spawned {
        eprintln!("无法自动打开浏览器（{e}），请手动复制上面的访问链接。");
    }
}

async fn bind_listener(preferred: u16) -> anyhow::Result<(TcpListener, u16)> {
    let mut last_err = None;
    for offset in 0..20u16 {
        let port = preferred.saturating_add(offset);
        if port == 0 {
            break;
        }
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        match TcpListener::bind(addr).await {
            Ok(l) => return Ok((l, port)),
            Err(e) => last_err = Some(e),
        }
    }
    Err(anyhow::anyhow!("无法绑定本地端口（从 {preferred} 起尝试 20 个）：{:?}", last_err))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    if let Some(home) = &cli.home {
        std::env::set_var("MCPHUB_AGENT_HOME", home);
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("mcphub=info")),
        )
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();

    let host = HostEnv::current();
    let data_dir = cli.data_dir.clone().unwrap_or_else(default_data_dir);
    let svc = Arc::new(AppService::new(data_dir.clone(), host).context("初始化应用服务失败")?);

    let preferred_port = cli
        .port
        .or_else(|| std::env::var("MCPHUB_PORT").ok().and_then(|p| p.parse().ok()))
        .unwrap_or(DEFAULT_PORT);
    let (listener, port) = bind_listener(preferred_port).await?;

    let token = generate_token();
    let auth = AuthConfig::new(token.clone(), cli.dev_origins.clone());
    let shutdown = Arc::new(Notify::new());
    let state = Arc::new(ServerState { svc: svc.clone(), auth, port, shutdown: shutdown.clone() });

    // 写入运行时信息（不含令牌）
    let runtime_path = data_dir.join("runtime.json");
    let runtime_info = serde_json::json!({
        "pid": std::process::id(),
        "port": port,
        "version": svc.version,
        "startedAt": mcphub_core::now_ms(),
    });
    let _ = mcphub_fs::atomic_write(&runtime_path, serde_json::to_vec_pretty(&runtime_info).unwrap_or_default().as_slice());

    let base = format!("http://127.0.0.1:{port}");
    let login_url = format!("{base}/auth?token={token}");

    println!("MCPhub {} 已启动", svc.version);
    println!("  本地地址 : {base}");
    println!("  访问链接 : {login_url}");
    println!("  数据目录 : {}", data_dir.display());
    println!("  Agent 主目录 : {}", svc.host.home.display());
    #[cfg(debug_assertions)]
    println!("  （调试构建：前端资源内嵌自构建时的 src/dist）");
    println!("  按 Ctrl+C 或执行 server_shutdown 停止服务");
    println!();

    if !cli.no_open {
        open_browser(&login_url);
    }

    let shutdown_sig = shutdown.clone();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        shutdown_sig.notify_waiters();
    });

    let result = serve(state, listener).await;

    let _ = std::fs::remove_file(&runtime_path);
    // 若 runtime.json 已被新进程覆盖（端口回退场景），仅在 pid 匹配时删除
    if let Ok(text) = std::fs::read_to_string(&runtime_path) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
            if v["pid"].as_u64() == Some(std::process::id() as u64) {
                let _ = std::fs::remove_file(&runtime_path);
            }
        }
    }
    result
}
