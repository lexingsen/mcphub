//! MCP 服务器体检：真实执行 initialize + tools/list 握手（stdio 子进程 / HTTP）。

use crate::runtime::which;
use mcphub_core::{now_ms, HostEnv, ServerSpec};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{ChildStdin, ChildStdout, Command};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub name: String,
    #[serde(default)]
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolInfo {
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthResult {
    pub instance_id: String,
    /// 不含密钥的命令/URL 摘要。
    pub target: String,
    /// ok | error
    pub status: String,
    pub latency_ms: u64,
    #[serde(default)]
    pub server_info: Option<ServerInfo>,
    #[serde(default)]
    pub protocol_version: Option<String>,
    #[serde(default)]
    pub tools: Vec<ToolInfo>,
    #[serde(default)]
    pub warning: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    pub checked_at: i64,
}

struct ProbeOutput {
    server_info: Option<ServerInfo>,
    protocol_version: Option<String>,
    tools: Vec<ToolInfo>,
    warning: Option<String>,
}

pub async fn probe(
    instance_id: &str,
    spec: &ServerSpec,
    timeout_sec: u64,
    host: &HostEnv,
) -> HealthResult {
    let dur = Duration::from_secs(timeout_sec.clamp(3, 120));
    let target = spec.summary();
    let started = Instant::now();
    let outcome = match spec {
        ServerSpec::Stdio { command, args, env, cwd, .. } => {
            tokio::time::timeout(dur + Duration::from_secs(2), probe_stdio(command, args, env, cwd.as_deref(), dur, host))
                .await
                .unwrap_or_else(|_| Err("体检超时".into()))
        }
        ServerSpec::Http { url, headers, .. } | ServerSpec::Sse { url, headers, .. } => {
            tokio::time::timeout(dur * 3 + Duration::from_secs(2), probe_http(url, headers, dur))
                .await
                .unwrap_or_else(|_| Err("体检超时".into()))
        }
    };
    let latency_ms = started.elapsed().as_millis() as u64;
    match outcome {
        Ok(out) => HealthResult {
            instance_id: instance_id.to_string(),
            target,
            status: "ok".into(),
            latency_ms,
            server_info: out.server_info,
            protocol_version: out.protocol_version,
            tools: out.tools,
            warning: out.warning,
            error: None,
            checked_at: now_ms(),
        },
        Err(e) => HealthResult {
            instance_id: instance_id.to_string(),
            target,
            status: "error".into(),
            latency_ms,
            server_info: None,
            protocol_version: None,
            tools: vec![],
            warning: None,
            error: Some(e),
            checked_at: now_ms(),
        },
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        let mut end = max;
        while !s.is_char_boundary(end) && end > 0 {
            end -= 1;
        }
        format!("{}…", &s[..end])
    }
}

fn resolve_spawn(command: &str, args: &[String], env: &BTreeMap<String, String>, os: &str) -> Result<(String, Vec<String>), String> {
    if let Some(p) = which(command, env, os) {
        let ps = p.to_string_lossy().to_string();
        if os == "windows" {
            let lower = ps.to_lowercase();
            if lower.ends_with(".cmd") || lower.ends_with(".bat") {
                let mut a = vec!["/C".to_string(), ps];
                a.extend(args.iter().cloned());
                return Ok(("cmd.exe".to_string(), a));
            }
        }
        return Ok((ps, args.to_vec()));
    }
    if command.contains('/') || command.contains('\\') {
        return Ok((command.to_string(), args.to_vec()));
    }
    Err(format!("在 PATH 中找不到可执行文件：{command}"))
}

async fn probe_stdio(
    command: &str,
    args: &[String],
    env: &BTreeMap<String, String>,
    cwd: Option<&str>,
    dur: Duration,
    host: &HostEnv,
) -> Result<ProbeOutput, String> {
    let (program, final_args) = resolve_spawn(command, args, &host.env, &host.os)?;
    let mut cmd = Command::new(&program);
    cmd.args(&final_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(c) = cwd {
        if !c.is_empty() {
            cmd.current_dir(c);
        }
    }
    cmd.envs(env);
    let mut child = cmd.spawn().map_err(|e| format!("无法启动进程 {command}：{e}"))?;
    let mut stdin = child.stdin.take().ok_or_else(|| "无法打开子进程 stdin".to_string())?;
    let stdout = child.stdout.take().ok_or_else(|| "无法打开子进程 stdout".to_string())?;
    let stderr_buf = Arc::new(Mutex::new(String::new()));
    if let Some(err) = child.stderr.take() {
        let buf = stderr_buf.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(err).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                if let Ok(mut g) = buf.lock() {
                    if g.len() < 4000 {
                        g.push_str(&l);
                        g.push('\n');
                    }
                }
            }
        });
    }
    let mut reader = BufReader::new(stdout).lines();
    let deadline = tokio::time::Instant::now() + dur;
    let res = handshake_stdio(&mut stdin, &mut reader, deadline).await;
    let _ = child.kill().await;
    let _ = child.wait().await;
    match res {
        Ok(out) => Ok(out),
        Err(e) => {
            let tail = stderr_buf.lock().map(|g| g.trim().to_string()).unwrap_or_default();
            if tail.is_empty() {
                Err(e)
            } else {
                Err(format!("{e}；stderr: {}", truncate(&tail, 500)))
            }
        }
    }
}

async fn write_line(stdin: &mut ChildStdin, v: &Value, deadline: tokio::time::Instant) -> Result<(), String> {
    let mut line = serde_json::to_string(v).map_err(|e| e.to_string())?;
    line.push('\n');
    let fut = async {
        stdin.write_all(line.as_bytes()).await?;
        stdin.flush().await
    };
    match tokio::time::timeout_at(deadline, fut).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => Err(format!("写入 stdin 失败：{e}")),
        Err(_) => Err("写入 stdin 超时".into()),
    }
}

async fn read_response(reader: &mut Lines<BufReader<ChildStdout>>, id: u64, deadline: tokio::time::Instant) -> Result<Value, String> {
    loop {
        match tokio::time::timeout_at(deadline, reader.next_line()).await {
            Err(_) => return Err("等待服务端响应超时".into()),
            Ok(Err(e)) => return Err(format!("读取 stdout 失败：{e}")),
            Ok(Ok(None)) => return Err("服务进程提前退出".into()),
            Ok(Ok(Some(line))) => {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                if let Ok(v) = serde_json::from_str::<Value>(line) {
                    if v.get("id").and_then(|i| i.as_u64()) == Some(id) {
                        return Ok(v);
                    }
                }
            }
        }
    }
}

fn parse_init_result(resp: &Value) -> Result<(Option<ServerInfo>, Option<String>), String> {
    if let Some(err) = resp.get("error") {
        return Err(format!("initialize 失败：{}", err));
    }
    let result = resp.get("result").cloned().unwrap_or(Value::Null);
    let protocol_version = result.get("protocolVersion").and_then(|v| v.as_str()).map(String::from);
    let server_info = result.get("serverInfo").map(|si| ServerInfo {
        name: si.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        version: si.get("version").and_then(|v| v.as_str()).unwrap_or("").to_string(),
    });
    Ok((server_info, protocol_version))
}

fn parse_tools(resp: &Value) -> Vec<ToolInfo> {
    resp.pointer("/result/tools")
        .and_then(|t| t.as_array())
        .map(|arr| {
            arr.iter()
                .map(|t| ToolInfo {
                    name: t.get("name").and_then(|n| n.as_str()).unwrap_or("").to_string(),
                    description: t.get("description").and_then(|d| d.as_str()).unwrap_or("").to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}

async fn handshake_stdio(
    stdin: &mut ChildStdin,
    reader: &mut Lines<BufReader<ChildStdout>>,
    deadline: tokio::time::Instant,
) -> Result<ProbeOutput, String> {
    let init = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "mcphub", "version": env!("CARGO_PKG_VERSION") }
        }
    });
    write_line(stdin, &init, deadline).await?;
    let init_resp = read_response(reader, 1, deadline).await?;
    let (server_info, protocol_version) = parse_init_result(&init_resp)?;
    let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized", "params": {} });
    write_line(stdin, &initialized, deadline).await?;
    let list = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} });
    write_line(stdin, &list, deadline).await?;
    match read_response(reader, 2, deadline).await {
        Ok(resp) => {
            let warning = resp.get("error").map(|e| format!("tools/list 返回错误：{}", truncate(&e.to_string(), 200)));
            Ok(ProbeOutput { server_info, protocol_version, tools: parse_tools(&resp), warning })
        }
        Err(e) => Ok(ProbeOutput {
            server_info,
            protocol_version,
            tools: vec![],
            warning: Some(format!("tools/list 未返回：{e}")),
        }),
    }
}

// ---------- HTTP / SSE ----------

fn extract_rpc(body: &str, id: u64) -> Option<Value> {
    let matches = |v: &Value| v.get("id").and_then(|i| i.as_u64()) == Some(id);
    if let Ok(v) = serde_json::from_str::<Value>(body.trim()) {
        if matches(&v) {
            return Some(v);
        }
        if let Some(arr) = v.as_array() {
            if let Some(found) = arr.iter().find(|x| matches(x)) {
                return Some(found.clone());
            }
        }
    }
    // SSE：按事件聚合 data: 行
    let mut data: Vec<String> = Vec::new();
    let check = |lines: &[String]| -> Option<Value> {
        let payload = lines.join("\n");
        for candidate in [payload.as_str(), payload.trim()] {
            if let Ok(v) = serde_json::from_str::<Value>(candidate) {
                if matches(&v) {
                    return Some(v);
                }
            }
        }
        None
    };
    for line in body.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(rest) = line.strip_prefix("data:") {
            data.push(rest.trim_start().to_string());
        } else if line.trim().is_empty() && !data.is_empty() {
            if let Some(found) = check(&data) {
                return Some(found);
            }
            data.clear();
        }
    }
    if !data.is_empty() {
        if let Some(found) = check(&data) {
            return Some(found);
        }
    }
    None
}

async fn post_rpc(
    client: &reqwest::Client,
    url: &str,
    headers: &BTreeMap<String, String>,
    session: &mut Option<String>,
    body: &Value,
    expect_id: Option<u64>,
    dur: Duration,
) -> Result<Option<Value>, String> {
    let mut req = client
        .post(url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .body(serde_json::to_string(body).map_err(|e| e.to_string())?);
    for (k, v) in headers {
        req = req.header(k.as_str(), v.as_str());
    }
    if let Some(sid) = session.as_deref() {
        req = req.header("mcp-session-id", sid);
    }
    let resp = match tokio::time::timeout(dur, req.send()).await {
        Err(_) => return Err("请求超时".into()),
        Ok(Err(e)) => return Err(format!("请求失败：{e}")),
        Ok(Ok(r)) => r,
    };
    let status = resp.status();
    if let Some(sid) = resp.headers().get("mcp-session-id").and_then(|h| h.to_str().ok()) {
        if !sid.is_empty() {
            *session = Some(sid.to_string());
        }
    }
    let text = match tokio::time::timeout(dur, resp.text()).await {
        Err(_) => return Err("读取响应超时".into()),
        Ok(Err(e)) => return Err(format!("读取响应失败：{e}")),
        Ok(Ok(t)) => t,
    };
    let Some(id) = expect_id else {
        if status.is_success() {
            return Ok(None);
        }
        return Err(format!("HTTP {}：{}", status.as_u16(), truncate(text.trim(), 200)));
    };
    if let Some(v) = extract_rpc(&text, id) {
        return Ok(Some(v));
    }
    if !status.is_success() {
        return Err(format!("HTTP {}：{}", status.as_u16(), truncate(text.trim(), 200)));
    }
    Err(format!("响应中没有 JSON-RPC 结果（id={id}）：{}", truncate(text.trim(), 200)))
}

async fn probe_http(url: &str, headers: &BTreeMap<String, String>, dur: Duration) -> Result<ProbeOutput, String> {
    let client = reqwest::Client::builder()
        .connect_timeout(dur)
        .build()
        .map_err(|e| format!("无法创建 HTTP 客户端：{e}"))?;
    let mut session: Option<String> = None;
    let init = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "mcphub", "version": env!("CARGO_PKG_VERSION") }
        }
    });
    let init_resp = post_rpc(&client, url, headers, &mut session, &init, Some(1), dur)
        .await?
        .ok_or_else(|| "initialize 无响应".to_string())?;
    let (server_info, protocol_version) = parse_init_result(&init_resp)?;
    let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized", "params": {} });
    let _ = post_rpc(&client, url, headers, &mut session, &initialized, None, dur).await;
    let list = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} });
    match post_rpc(&client, url, headers, &mut session, &list, Some(2), dur).await {
        Ok(Some(resp)) => {
            let warning = resp.get("error").map(|e| format!("tools/list 返回错误：{}", truncate(&e.to_string(), 200)));
            Ok(ProbeOutput { server_info, protocol_version, tools: parse_tools(&resp), warning })
        }
        Ok(None) => Ok(ProbeOutput { server_info, protocol_version, tools: vec![], warning: Some("tools/list 无响应".into()) }),
        Err(e) => Ok(ProbeOutput { server_info, protocol_version, tools: vec![], warning: Some(format!("tools/list 失败：{e}")) }),
    }
}
