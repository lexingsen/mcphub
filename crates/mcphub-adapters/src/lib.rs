//! mcphub-adapters：8 个 Code Agent 的 MCP 配置适配与保格式编辑。

pub mod jsonc;

use mcphub_core::{HostEnv, ServerSpec};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    User,
    Project,
}

impl Scope {
    pub fn as_str(&self) -> &'static str {
        match self {
            Scope::User => "user",
            Scope::Project => "project",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    ClaudeCode,
    Cursor,
    Vscode,
    Codex,
    Gemini,
    Windsurf,
    Cline,
    Opencode,
}

#[derive(Debug, Clone)]
pub struct AgentDef {
    pub id: &'static str,
    pub name: &'static str,
    pub vendor: &'static str,
    /// 文件格式：json / jsonc / toml
    pub format: &'static str,
    pub supports_user_scope: bool,
    pub supports_project_scope: bool,
    /// 环境变量插值语法模板，`{name}` 会被替换为环境变量名。
    pub env_ref_syntax: Option<&'static str>,
    pub supports_disable: bool,
    pub docs_url: &'static str,
    pub config_hint: &'static str,
    pub flavor: Flavor,
    pub root_key: &'static str,
}

impl AgentDef {
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "vendor": self.vendor,
            "format": self.format,
            "supportsUserScope": self.supports_user_scope,
            "supportsProjectScope": self.supports_project_scope,
            "envRefSyntax": self.env_ref_syntax,
            "supportsDisable": self.supports_disable,
            "docsUrl": self.docs_url,
            "configHint": self.config_hint,
        })
    }
    pub fn scopes(&self) -> Vec<Scope> {
        let mut v = Vec::new();
        if self.supports_user_scope {
            v.push(Scope::User);
        }
        if self.supports_project_scope {
            v.push(Scope::Project);
        }
        v
    }
}

static DEFS: &[AgentDef] = &[
    AgentDef {
        id: "claude-code",
        name: "Claude Code",
        vendor: "Anthropic",
        format: "json",
        supports_user_scope: true,
        supports_project_scope: true,
        env_ref_syntax: Some("${{name}}"),
        supports_disable: false,
        docs_url: "https://docs.anthropic.com/en/docs/claude-code/mcp",
        config_hint: "用户级 ~/.claude.json；项目级 <workspace>/.mcp.json",
        flavor: Flavor::ClaudeCode,
        root_key: "mcpServers",
    },
    AgentDef {
        id: "cursor",
        name: "Cursor",
        vendor: "Anysphere",
        format: "json",
        supports_user_scope: true,
        supports_project_scope: true,
        env_ref_syntax: Some("${env:{name}}"),
        supports_disable: false,
        docs_url: "https://docs.cursor.com/context/mcp",
        config_hint: "用户级 ~/.cursor/mcp.json；项目级 <workspace>/.cursor/mcp.json",
        flavor: Flavor::Cursor,
        root_key: "mcpServers",
    },
    AgentDef {
        id: "vscode",
        name: "VS Code",
        vendor: "Microsoft",
        format: "jsonc",
        supports_user_scope: true,
        supports_project_scope: true,
        env_ref_syntax: None,
        supports_disable: false,
        docs_url: "https://code.visualstudio.com/docs/copilot/chat/mcp-servers",
        config_hint: "用户级 Code/User/mcp.json；项目级 <workspace>/.vscode/mcp.json",
        flavor: Flavor::Vscode,
        root_key: "servers",
    },
    AgentDef {
        id: "codex",
        name: "Codex CLI",
        vendor: "OpenAI",
        format: "toml",
        supports_user_scope: true,
        supports_project_scope: true,
        env_ref_syntax: None,
        supports_disable: false,
        docs_url: "https://github.com/openai/codex",
        config_hint: "用户级 ~/.codex/config.toml；项目级 <workspace>/.codex/config.toml",
        flavor: Flavor::Codex,
        root_key: "mcp_servers",
    },
    AgentDef {
        id: "gemini-cli",
        name: "Gemini CLI",
        vendor: "Google",
        format: "json",
        supports_user_scope: true,
        supports_project_scope: true,
        env_ref_syntax: None,
        supports_disable: false,
        docs_url: "https://github.com/google-gemini/gemini-cli",
        config_hint: "用户级 ~/.gemini/settings.json；项目级 <workspace>/.gemini/settings.json",
        flavor: Flavor::Gemini,
        root_key: "mcpServers",
    },
    AgentDef {
        id: "windsurf",
        name: "Windsurf",
        vendor: "Codeium",
        format: "json",
        supports_user_scope: true,
        supports_project_scope: false,
        env_ref_syntax: None,
        supports_disable: false,
        docs_url: "https://docs.windsurf.com/windsurf/mcp",
        config_hint: "用户级 ~/.codeium/windsurf/mcp_config.json",
        flavor: Flavor::Windsurf,
        root_key: "mcpServers",
    },
    AgentDef {
        id: "cline",
        name: "Cline",
        vendor: "Cline",
        format: "json",
        supports_user_scope: true,
        supports_project_scope: false,
        env_ref_syntax: None,
        supports_disable: true,
        docs_url: "https://docs.cline.bot/mcp-servers/configuring-mcp-servers",
        config_hint: "用户级 VS Code globalStorage 下的 cline_mcp_settings.json",
        flavor: Flavor::Cline,
        root_key: "mcpServers",
    },
    AgentDef {
        id: "opencode",
        name: "OpenCode",
        vendor: "SST",
        format: "json",
        supports_user_scope: true,
        supports_project_scope: true,
        env_ref_syntax: None,
        supports_disable: true,
        docs_url: "https://opencode.ai/docs/mcp-servers/",
        config_hint: "用户级 ~/.config/opencode/opencode.json；项目级 <workspace>/opencode.json",
        flavor: Flavor::Opencode,
        root_key: "mcp",
    },
];

pub fn defs() -> &'static [AgentDef] {
    DEFS
}

pub fn def(id: &str) -> Option<&'static AgentDef> {
    DEFS.iter().find(|d| d.id == id)
}

#[derive(Debug, Clone)]
pub enum AdapterError {
    UnknownAgent(String),
    UnsupportedScope { agent: String, scope: String },
    UnsupportedTransport { agent: String, transport: String },
    WorkspaceRequired(String),
    InvalidKey(String),
    ConfigParse(String),
    Io(String),
}

impl fmt::Display for AdapterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AdapterError::UnknownAgent(a) => write!(f, "未知 Agent：{a}"),
            AdapterError::UnsupportedScope { agent, scope } => write!(f, "{agent} 不支持 {scope} 级配置"),
            AdapterError::UnsupportedTransport { agent, transport } => {
                write!(f, "{agent} 不支持 {transport} 传输方式")
            }
            AdapterError::WorkspaceRequired(a) => write!(f, "{a} 的项目级配置需要指定工作区目录"),
            AdapterError::InvalidKey(k) => write!(f, "服务器键名不合法：{k}（允许字母、数字、- 和 _，且以字母或数字开头）"),
            AdapterError::ConfigParse(m) => write!(f, "配置文件解析失败：{m}"),
            AdapterError::Io(m) => write!(f, "文件读写失败：{m}"),
        }
    }
}

fn code_user_dir(host: &HostEnv) -> PathBuf {
    match host.os.as_str() {
        "macos" => host.home.join("Library/Application Support/Code/User"),
        "windows" => {
            let base = host
                .env_get("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| host.home.join("AppData/Roaming"));
            base.join("Code/User")
        }
        _ => {
            let base = host
                .env_get("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| host.home.join(".config"));
            base.join("Code/User")
        }
    }
}

/// 计算某 Agent 在指定作用域下的配置文件路径。
pub fn config_path(
    agent_id: &str,
    host: &HostEnv,
    scope: Scope,
    workspace: Option<&Path>,
) -> Result<PathBuf, AdapterError> {
    let def = def(agent_id).ok_or_else(|| AdapterError::UnknownAgent(agent_id.into()))?;
    match scope {
        Scope::User => {
            if !def.supports_user_scope {
                return Err(AdapterError::UnsupportedScope { agent: def.name.into(), scope: "用户".into() });
            }
            Ok(match def.flavor {
                Flavor::ClaudeCode => host.home.join(".claude.json"),
                Flavor::Cursor => host.home.join(".cursor/mcp.json"),
                Flavor::Vscode => code_user_dir(host).join("mcp.json"),
                Flavor::Codex => host.home.join(".codex/config.toml"),
                Flavor::Gemini => host.home.join(".gemini/settings.json"),
                Flavor::Windsurf => host.home.join(".codeium/windsurf/mcp_config.json"),
                Flavor::Cline => code_user_dir(host)
                    .join("globalStorage/saoudrizwan.claude-dev/settings/cline_mcp_settings.json"),
                Flavor::Opencode => host.home.join(".config/opencode/opencode.json"),
            })
        }
        Scope::Project => {
            if !def.supports_project_scope {
                return Err(AdapterError::UnsupportedScope { agent: def.name.into(), scope: "项目".into() });
            }
            let ws = workspace.ok_or_else(|| AdapterError::WorkspaceRequired(def.name.into()))?;
            Ok(match def.flavor {
                Flavor::ClaudeCode => ws.join(".mcp.json"),
                Flavor::Cursor => ws.join(".cursor/mcp.json"),
                Flavor::Vscode => ws.join(".vscode/mcp.json"),
                Flavor::Codex => ws.join(".codex/config.toml"),
                Flavor::Gemini => ws.join(".gemini/settings.json"),
                Flavor::Opencode => ws.join("opencode.json"),
                Flavor::Windsurf | Flavor::Cline => {
                    return Err(AdapterError::UnsupportedScope { agent: def.name.into(), scope: "项目".into() })
                }
            })
        }
    }
}

pub fn validate_key(key: &str) -> Result<(), AdapterError> {
    let mut chars = key.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphanumeric() => {}
        _ => return Err(AdapterError::InvalidKey(key.to_string())),
    }
    if key.len() > 64 || !chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(AdapterError::InvalidKey(key.to_string()));
    }
    Ok(())
}

/// 适配器视角下的规范化 spec：不支持禁用标记的适配器清空 enabled。
pub fn normalize_spec(def: &AgentDef, spec: &ServerSpec) -> ServerSpec {
    let mut s = spec.clone();
    if def.supports_disable {
        s.set_enabled(Some(spec.enabled().unwrap_or(true)));
    } else {
        s.set_enabled(None);
    }
    s
}

fn headers_json(headers: &BTreeMap<String, String>) -> Option<Value> {
    if headers.is_empty() {
        None
    } else {
        let mut m = Map::new();
        for (k, v) in headers {
            m.insert(k.clone(), Value::String(v.clone()));
        }
        Some(Value::Object(m))
    }
}

fn env_json(env: &BTreeMap<String, String>) -> Option<Value> {
    headers_json(env)
}

fn managed_keys(flavor: Flavor) -> &'static [&'static str] {
    match flavor {
        Flavor::ClaudeCode => &["type", "command", "args", "env", "cwd", "url", "headers"],
        Flavor::Cursor => &["command", "args", "env", "url", "headers"],
        Flavor::Vscode => &["type", "command", "args", "env", "cwd", "url", "headers"],
        Flavor::Gemini => &["command", "args", "env", "cwd", "url", "httpUrl", "headers"],
        Flavor::Windsurf => &["command", "args", "env", "serverUrl", "headers"],
        Flavor::Cline => &["type", "command", "args", "env", "url", "headers", "disabled"],
        Flavor::Opencode => &["type", "command", "environment", "env", "url", "headers", "enabled"],
        Flavor::Codex => &["command", "args", "env", "cwd"],
    }
}

fn to_entry(def: &AgentDef, spec: &ServerSpec) -> Result<Value, AdapterError> {
    let unsupported = |t: &str| AdapterError::UnsupportedTransport { agent: def.name.into(), transport: t.into() };
    let mut obj = Map::new();
    match def.flavor {
        Flavor::ClaudeCode => match spec {
            ServerSpec::Stdio { command, args, env, cwd, .. } => {
                obj.insert("type".into(), json!("stdio"));
                obj.insert("command".into(), json!(command));
                if !args.is_empty() {
                    obj.insert("args".into(), json!(args));
                }
                if let Some(e) = env_json(env) {
                    obj.insert("env".into(), e);
                }
                if let Some(c) = cwd {
                    obj.insert("cwd".into(), json!(c));
                }
            }
            ServerSpec::Http { url, headers, .. } => {
                obj.insert("type".into(), json!("http"));
                obj.insert("url".into(), json!(url));
                if let Some(h) = headers_json(headers) {
                    obj.insert("headers".into(), h);
                }
            }
            ServerSpec::Sse { url, headers, .. } => {
                obj.insert("type".into(), json!("sse"));
                obj.insert("url".into(), json!(url));
                if let Some(h) = headers_json(headers) {
                    obj.insert("headers".into(), h);
                }
            }
        },
        Flavor::Cursor => match spec {
            ServerSpec::Stdio { command, args, env, .. } => {
                obj.insert("command".into(), json!(command));
                if !args.is_empty() {
                    obj.insert("args".into(), json!(args));
                }
                if let Some(e) = env_json(env) {
                    obj.insert("env".into(), e);
                }
            }
            ServerSpec::Http { url, headers, .. } | ServerSpec::Sse { url, headers, .. } => {
                obj.insert("url".into(), json!(url));
                if let Some(h) = headers_json(headers) {
                    obj.insert("headers".into(), h);
                }
            }
        },
        Flavor::Vscode => match spec {
            ServerSpec::Stdio { command, args, env, cwd, .. } => {
                obj.insert("type".into(), json!("stdio"));
                obj.insert("command".into(), json!(command));
                if !args.is_empty() {
                    obj.insert("args".into(), json!(args));
                }
                if let Some(e) = env_json(env) {
                    obj.insert("env".into(), e);
                }
                if let Some(c) = cwd {
                    obj.insert("cwd".into(), json!(c));
                }
            }
            ServerSpec::Http { url, headers, .. } => {
                obj.insert("type".into(), json!("http"));
                obj.insert("url".into(), json!(url));
                if let Some(h) = headers_json(headers) {
                    obj.insert("headers".into(), h);
                }
            }
            ServerSpec::Sse { url, headers, .. } => {
                obj.insert("type".into(), json!("sse"));
                obj.insert("url".into(), json!(url));
                if let Some(h) = headers_json(headers) {
                    obj.insert("headers".into(), h);
                }
            }
        },
        Flavor::Gemini => match spec {
            ServerSpec::Stdio { command, args, env, cwd, .. } => {
                obj.insert("command".into(), json!(command));
                if !args.is_empty() {
                    obj.insert("args".into(), json!(args));
                }
                if let Some(e) = env_json(env) {
                    obj.insert("env".into(), e);
                }
                if let Some(c) = cwd {
                    obj.insert("cwd".into(), json!(c));
                }
            }
            ServerSpec::Http { url, headers, .. } => {
                obj.insert("url".into(), json!(url));
                if let Some(h) = headers_json(headers) {
                    obj.insert("headers".into(), h);
                }
            }
            ServerSpec::Sse { url, headers, .. } => {
                obj.insert("httpUrl".into(), json!(url));
                if let Some(h) = headers_json(headers) {
                    obj.insert("headers".into(), h);
                }
            }
        },
        Flavor::Windsurf => match spec {
            ServerSpec::Stdio { command, args, env, .. } => {
                obj.insert("command".into(), json!(command));
                if !args.is_empty() {
                    obj.insert("args".into(), json!(args));
                }
                if let Some(e) = env_json(env) {
                    obj.insert("env".into(), e);
                }
            }
            ServerSpec::Http { url, headers, .. } | ServerSpec::Sse { url, headers, .. } => {
                obj.insert("serverUrl".into(), json!(url));
                if let Some(h) = headers_json(headers) {
                    obj.insert("headers".into(), h);
                }
            }
        },
        Flavor::Cline => {
            let enabled = spec.enabled().unwrap_or(true);
            match spec {
                ServerSpec::Stdio { command, args, env, .. } => {
                    obj.insert("command".into(), json!(command));
                    if !args.is_empty() {
                        obj.insert("args".into(), json!(args));
                    }
                    if let Some(e) = env_json(env) {
                        obj.insert("env".into(), e);
                    }
                }
                ServerSpec::Http { url, headers, .. } => {
                    obj.insert("type".into(), json!("streamableHttp"));
                    obj.insert("url".into(), json!(url));
                    if let Some(h) = headers_json(headers) {
                        obj.insert("headers".into(), h);
                    }
                }
                ServerSpec::Sse { url, headers, .. } => {
                    obj.insert("type".into(), json!("sse"));
                    obj.insert("url".into(), json!(url));
                    if let Some(h) = headers_json(headers) {
                        obj.insert("headers".into(), h);
                    }
                }
            }
            obj.insert("disabled".into(), json!(!enabled));
        }
        Flavor::Opencode => {
            let enabled = spec.enabled().unwrap_or(true);
            match spec {
                ServerSpec::Stdio { command, args, env, .. } => {
                    obj.insert("type".into(), json!("local"));
                    let mut cmd = vec![Value::String(command.clone())];
                    cmd.extend(args.iter().map(|a| Value::String(a.clone())));
                    obj.insert("command".into(), Value::Array(cmd));
                    if let Some(e) = env_json(env) {
                        obj.insert("environment".into(), e);
                    }
                }
                ServerSpec::Http { url, headers, .. } | ServerSpec::Sse { url, headers, .. } => {
                    obj.insert("type".into(), json!("remote"));
                    obj.insert("url".into(), json!(url));
                    if let Some(h) = headers_json(headers) {
                        obj.insert("headers".into(), h);
                    }
                }
            }
            obj.insert("enabled".into(), json!(enabled));
        }
        Flavor::Codex => match spec {
            ServerSpec::Stdio { .. } => {}
            ServerSpec::Http { .. } => return Err(unsupported("http")),
            ServerSpec::Sse { .. } => return Err(unsupported("sse")),
        },
    }
    Ok(Value::Object(obj))
}

fn json_str_array(v: Option<&Value>) -> Vec<String> {
    v.and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|i| i.as_str().map(String::from)).collect())
        .unwrap_or_default()
}

fn json_str_map(v: Option<&Value>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(m) = v.and_then(|x| x.as_object()) {
        for (k, val) in m {
            if let Some(s) = val.as_str() {
                out.insert(k.clone(), s.to_string());
            }
        }
    }
    out
}

fn value_to_spec(def: &AgentDef, v: &Value) -> Option<ServerSpec> {
    let obj = v.as_object()?;
    let enabled = match def.flavor {
        Flavor::Opencode => Some(obj.get("enabled").and_then(|b| b.as_bool()).unwrap_or(true)),
        Flavor::Cline => Some(!obj.get("disabled").and_then(|b| b.as_bool()).unwrap_or(false)),
        _ => None,
    };
    if let Some(cmd_val) = obj.get("command") {
        let (command, mut args) = if let Some(s) = cmd_val.as_str() {
            (s.to_string(), json_str_array(obj.get("args")))
        } else if let Some(arr) = cmd_val.as_array() {
            let mut iter = arr.iter().filter_map(|i| i.as_str().map(String::from));
            let first = iter.next()?;
            (first, iter.collect())
        } else {
            return None;
        };
        if obj.contains_key("args") && cmd_val.is_string() {
            args = json_str_array(obj.get("args"));
        }
        let env = if obj.contains_key("environment") {
            json_str_map(obj.get("environment"))
        } else {
            json_str_map(obj.get("env"))
        };
        let cwd = obj.get("cwd").and_then(|c| c.as_str()).map(String::from);
        return Some(ServerSpec::Stdio { command, args, env, cwd, enabled });
    }
    let kind = obj.get("type").and_then(|t| t.as_str()).unwrap_or("");
    let (url_key, url) = ["url", "serverUrl", "httpUrl"]
        .iter()
        .find_map(|k| obj.get(*k).and_then(|u| u.as_str()).map(|u| (*k, u.to_string())))?;
    let headers = json_str_map(obj.get("headers"));
    let is_sse = url_key == "httpUrl" || kind == "sse";
    if is_sse {
        Some(ServerSpec::Sse { url, headers, enabled })
    } else {
        Some(ServerSpec::Http { url, headers, enabled })
    }
}

/// 从配置文件中读出的单个服务器条目。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryInfo {
    pub key: String,
    pub transport: String,
    pub summary: String,
    pub spec_hash: Option<String>,
    pub spec: Option<ServerSpec>,
}

#[derive(Debug, Clone)]
pub struct EditPlan {
    pub path: PathBuf,
    pub existed: bool,
    pub before: Option<String>,
    pub after: String,
    pub changed: bool,
}

fn read_before(path: &Path) -> Result<Option<String>, AdapterError> {
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(AdapterError::Io(e.to_string())),
    }
}

/// 为新增/更新一个服务器条目生成编辑计划（不落盘）。
pub fn plan_upsert(def: &AgentDef, path: &Path, key: &str, spec: &ServerSpec) -> Result<EditPlan, AdapterError> {
    validate_key(key)?;
    let normalized = normalize_spec(def, spec);
    let before = read_before(path)?;
    let src = before.clone().unwrap_or_default();
    let after = match def.flavor {
        Flavor::Codex => toml_upsert(&src, key, &normalized).map_err(|e| match e {
            AdapterError::ConfigParse(m) => AdapterError::ConfigParse(m),
            AdapterError::UnsupportedTransport { .. } => e,
            other => other,
        })?,
        _ => {
            let entry = to_entry(def, &normalized)?;
            jsonc::upsert(&src, def.root_key, key, &entry, managed_keys(def.flavor))
                .map_err(AdapterError::ConfigParse)?
        }
    };
    let existed = before.is_some();
    let changed = before.as_deref() != Some(after.as_str());
    Ok(EditPlan { path: path.to_path_buf(), existed, before, after, changed })
}

/// 为删除一个服务器条目生成编辑计划（不落盘）。文件不存在时为 no-op。
pub fn plan_remove(def: &AgentDef, path: &Path, key: &str) -> Result<EditPlan, AdapterError> {
    validate_key(key)?;
    let before = read_before(path)?;
    let Some(src) = before.clone() else {
        return Ok(EditPlan { path: path.to_path_buf(), existed: false, before: None, after: String::new(), changed: false });
    };
    let after = match def.flavor {
        Flavor::Codex => toml_remove(&src, key)?,
        _ => jsonc::remove(&src, def.root_key, key).map_err(AdapterError::ConfigParse)?,
    };
    let changed = before.as_deref() != Some(after.as_str());
    Ok(EditPlan { path: path.to_path_buf(), existed: true, before, after, changed })
}

fn summarize_raw(def: &AgentDef, v: &Value) -> Option<(String, Option<ServerSpec>)> {
    if let Some(spec) = value_to_spec(def, v) {
        return Some((spec.summary(), Some(spec)));
    }
    if let Some(obj) = v.as_object() {
        if let Some(c) = obj.get("command").and_then(|c| c.as_str()) {
            return Some((c.to_string(), None));
        }
        for k in ["url", "serverUrl", "httpUrl"] {
            if let Some(u) = obj.get(k).and_then(|u| u.as_str()) {
                return Some((u.to_string(), None));
            }
        }
    }
    Some(("（无法识别的条目）".to_string(), None))
}

/// 读取配置文件中的所有服务器条目。文件不存在返回空；解析失败返回 Err。
pub fn read_entries(def: &AgentDef, path: &Path) -> Result<Vec<EntryInfo>, AdapterError> {
    let Some(src) = read_before(path)? else {
        return Ok(vec![]);
    };
    if src.trim().is_empty() {
        return Ok(vec![]);
    }
    match def.flavor {
        Flavor::Codex => toml_read(&src),
        _ => {
            let root = jsonc::parse_value(&src)
                .map_err(AdapterError::ConfigParse)?
                .unwrap_or(Value::Null);
            let Some(obj) = root.as_object() else {
                return Err(AdapterError::ConfigParse("顶层不是对象".into()));
            };
            let Some(map) = obj.get(def.root_key) else {
                return Ok(vec![]);
            };
            let Some(servers) = map.as_object() else {
                return Err(AdapterError::ConfigParse(format!("{} 不是对象", def.root_key)));
            };
            let mut out = Vec::new();
            for (key, v) in servers {
                let (summary, spec) = summarize_raw(def, v).unwrap_or_else(|| ("（无法识别）".into(), None));
                let transport = spec.as_ref().map(|s| s.transport().to_string()).unwrap_or_else(|| "unknown".into());
                let spec_hash = spec.as_ref().map(|s| normalize_spec(def, s).semantic_hash());
                out.push(EntryInfo { key: key.clone(), transport, summary, spec_hash, spec });
            }
            Ok(out)
        }
    }
}

// ---------- Codex TOML ----------

fn toml_upsert(src: &str, key: &str, spec: &ServerSpec) -> Result<String, AdapterError> {
    use toml_edit::{value, Array, DocumentMut, Item, Table};
    let (command, args, env, cwd) = match spec {
        ServerSpec::Stdio { command, args, env, cwd, .. } => (command, args, env, cwd),
        ServerSpec::Http { .. } => {
            return Err(AdapterError::UnsupportedTransport { agent: "Codex CLI".into(), transport: "http".into() })
        }
        ServerSpec::Sse { .. } => {
            return Err(AdapterError::UnsupportedTransport { agent: "Codex CLI".into(), transport: "sse".into() })
        }
    };
    let mut doc: DocumentMut = if src.trim().is_empty() {
        DocumentMut::new()
    } else {
        src.parse::<DocumentMut>().map_err(|e| AdapterError::ConfigParse(e.to_string()))?
    };
    if !doc.contains_key("mcp_servers") {
        let mut t = Table::new();
        t.set_implicit(true);
        doc.insert("mcp_servers", Item::Table(t));
    }
    let servers = doc
        .get_mut("mcp_servers")
        .and_then(|i| i.as_table_mut())
        .ok_or_else(|| AdapterError::ConfigParse("mcp_servers 不是表".into()))?;
    let mut table = match servers.get(key) {
        Some(item) => item
            .as_table()
            .cloned()
            .ok_or_else(|| AdapterError::ConfigParse(format!("mcp_servers.{key} 不是表")))?,
        None => Table::new(),
    };
    table.remove("command");
    table.remove("args");
    table.remove("env");
    table.remove("cwd");
    table.insert("command", value(command.clone()));
    if !args.is_empty() {
        let mut arr = Array::new();
        for a in args {
            arr.push(a.clone());
        }
        table.insert("args", value(arr));
    }
    if !env.is_empty() {
        let mut et = Table::new();
        for (k, v) in env {
            et.insert(k, value(v.clone()));
        }
        table.insert("env", Item::Table(et));
    }
    if let Some(c) = cwd {
        table.insert("cwd", value(c.clone()));
    }
    servers.insert(key, Item::Table(table));
    Ok(doc.to_string())
}

fn toml_remove(src: &str, key: &str) -> Result<String, AdapterError> {
    use toml_edit::DocumentMut;
    let mut doc: DocumentMut = src.parse::<DocumentMut>().map_err(|e| AdapterError::ConfigParse(e.to_string()))?;
    if let Some(servers) = doc.get_mut("mcp_servers").and_then(|i| i.as_table_mut()) {
        servers.remove(key);
        if servers.is_empty() {
            doc.remove("mcp_servers");
        }
    }
    Ok(doc.to_string())
}

fn toml_table_spec(table: &toml_edit::Table) -> Option<ServerSpec> {
    let get_str = |k: &str| table.get(k).and_then(|i| i.as_str()).map(String::from);
    if let Some(command) = get_str("command") {
        let args = table
            .get("args")
            .and_then(|i| i.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
            .unwrap_or_default();
        let env = table
            .get("env")
            .and_then(|i| i.as_table())
            .map(|t| {
                t.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.to_string(), s.to_string())))
                    .collect::<BTreeMap<_, _>>()
            })
            .unwrap_or_default();
        let cwd = get_str("cwd");
        return Some(ServerSpec::Stdio { command, args, env, cwd, enabled: None });
    }
    if let Some(url) = get_str("url") {
        let headers = table
            .get("http_headers")
            .and_then(|i| i.as_table())
            .map(|t| {
                t.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.to_string(), s.to_string())))
                    .collect::<BTreeMap<_, _>>()
            })
            .unwrap_or_default();
        return Some(ServerSpec::Http { url, headers, enabled: None });
    }
    None
}

fn toml_read(src: &str) -> Result<Vec<EntryInfo>, AdapterError> {
    use toml_edit::DocumentMut;
    let doc: DocumentMut = src.parse::<DocumentMut>().map_err(|e| AdapterError::ConfigParse(e.to_string()))?;
    let Some(servers) = doc.get("mcp_servers").and_then(|i| i.as_table()) else {
        return Ok(vec![]);
    };
    let mut out = Vec::new();
    for (key, item) in servers.iter() {
        let spec = item.as_table().and_then(toml_table_spec);
        let (transport, summary, spec_hash) = match &spec {
            Some(s) => (s.transport().to_string(), s.summary(), Some(normalize_spec(&codex_def(), s).semantic_hash())),
            None => ("unknown".to_string(), "（无法识别的条目）".to_string(), None),
        };
        out.push(EntryInfo { key: key.to_string(), transport, summary, spec_hash, spec });
    }
    Ok(out)
}

fn codex_def() -> &'static AgentDef {
    def("codex").expect("codex adapter")
}

/// 判断某 Agent 的用户级配置目录/文件是否存在（用于“已检测到安装”的弱信号）。
pub fn is_detected(agent_id: &str, host: &HostEnv) -> bool {
    let Ok(path) = config_path(agent_id, host, Scope::User, None) else {
        return false;
    };
    if path.exists() {
        return true;
    }
    match path.parent() {
        Some(p) => p.exists(),
        None => false,
    }
}
