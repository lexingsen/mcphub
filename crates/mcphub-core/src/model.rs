use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// 主机环境（便于测试注入伪造的 HOME / OS / 架构）。
#[derive(Debug, Clone)]
pub struct HostEnv {
    pub home: PathBuf,
    pub os: String,
    pub arch: String,
    pub env: BTreeMap<String, String>,
}

impl HostEnv {
    pub fn current() -> Self {
        let os = if cfg!(target_os = "macos") {
            "macos"
        } else if cfg!(target_os = "windows") {
            "windows"
        } else {
            "linux"
        };
        let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
        Self {
            home: dirs_home(),
            os: os.into(),
            arch: arch.into(),
            env: std::env::vars().collect(),
        }
    }

    pub fn env_get(&self, key: &str) -> Option<&str> {
        self.env.get(key).map(|s| s.as_str())
    }

    pub fn path_sep(&self) -> char {
        if self.os == "windows" {
            '\\'
        } else {
            '/'
        }
    }
}

fn dirs_home() -> PathBuf {
    if let Ok(h) = std::env::var("MCPHUB_AGENT_HOME") {
        if !h.trim().is_empty() {
            return PathBuf::from(h);
        }
    }
    #[allow(deprecated)]
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// 回环地址上即可被 Agent 使用的规范化 MCP 配置（IR）。
/// `enabled` 为 None 表示该 Agent 不支持或不写出禁用标记。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "transport", rename_all = "lowercase")]
pub enum ServerSpec {
    Stdio {
        command: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        env: BTreeMap<String, String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        enabled: Option<bool>,
    },
    Http {
        url: String,
        #[serde(default)]
        headers: BTreeMap<String, String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        enabled: Option<bool>,
    },
    Sse {
        url: String,
        #[serde(default)]
        headers: BTreeMap<String, String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        enabled: Option<bool>,
    },
}

impl ServerSpec {
    pub fn transport(&self) -> &'static str {
        match self {
            ServerSpec::Stdio { .. } => "stdio",
            ServerSpec::Http { .. } => "http",
            ServerSpec::Sse { .. } => "sse",
        }
    }

    pub fn enabled(&self) -> Option<bool> {
        match self {
            ServerSpec::Stdio { enabled, .. }
            | ServerSpec::Http { enabled, .. }
            | ServerSpec::Sse { enabled, .. } => *enabled,
        }
    }

    pub fn set_enabled(&mut self, value: Option<bool>) {
        match self {
            ServerSpec::Stdio { enabled, .. }
            | ServerSpec::Http { enabled, .. }
            | ServerSpec::Sse { enabled, .. } => *enabled = value,
        }
    }

    /// 语义哈希：忽略纯格式差异，用于漂移判定。
    pub fn semantic_hash(&self) -> String {
        let canonical = serde_json::to_string(self).unwrap_or_default();
        let mut hasher = Sha256::new();
        hasher.update(canonical.as_bytes());
        hex::encode(hasher.finalize())
    }

    /// 不含密钥的展示摘要。
    pub fn summary(&self) -> String {
        match self {
            ServerSpec::Stdio { command, args, .. } => {
                if args.is_empty() {
                    command.clone()
                } else {
                    format!("{} {}", command, args.join(" "))
                }
            }
            ServerSpec::Http { url, .. } | ServerSpec::Sse { url, .. } => url.clone(),
        }
    }

    /// 收集 spec 中所有字符串值（用于脱敏替换）。
    pub fn all_strings(&self) -> Vec<String> {
        let mut out = Vec::new();
        match self {
            ServerSpec::Stdio { command, args, env, cwd, .. } => {
                out.push(command.clone());
                out.extend(args.iter().cloned());
                out.extend(env.values().cloned());
                if let Some(c) = cwd {
                    out.push(c.clone());
                }
            }
            ServerSpec::Http { url, headers, .. } | ServerSpec::Sse { url, headers, .. } => {
                out.push(url.clone());
                out.extend(headers.values().cloned());
            }
        }
        out
    }
}

/// 用户为某个输入选择的值来源。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputMode {
    Plain,
    Secret,
    FromEnv,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InputValue {
    pub key: String,
    pub mode: InputMode,
    #[serde(default)]
    pub value: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InputView {
    pub key: String,
    pub mode: InputMode,
    pub has_value: bool,
    /// 非密钥显示原值；密钥只显示掩码。
    pub display: String,
}

impl InputValue {
    pub fn view(&self) -> InputView {
        let has_value = !self.value.is_empty();
        let display = match (self.mode.clone(), has_value) {
            (InputMode::FromEnv, _) => format!("${{{}}}", self.value),
            (InputMode::Secret, true) => "••••••••".to_string(),
            (_, true) => self.value.clone(),
            (_, false) => String::new(),
        };
        InputView { key: self.key.clone(), mode: self.mode.clone(), has_value, display }
    }
}

pub fn now_ts() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
