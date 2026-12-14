use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recipe {
    pub schema_version: String,
    pub id: String,
    #[serde(default)]
    pub namespace: String,
    pub version: String,
    pub name: String,
    pub summary: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon: Option<String>,
    pub author: Author,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub repository: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub trust: Trust,
    #[serde(default)]
    pub risk: Vec<String>,
    pub variants: Vec<Variant>,
    #[serde(default)]
    pub inputs: Vec<InputDecl>,
    #[serde(default)]
    pub tools: Vec<ToolDecl>,
    #[serde(default)]
    pub links: Option<serde_json::Value>,
    #[serde(default)]
    pub deprecated: Option<serde_json::Value>,
    #[serde(default)]
    pub stats: Option<Stats>,
}

impl Recipe {
    pub fn canonical_ref(&self) -> String {
        if self.namespace.is_empty() {
            self.id.clone()
        } else {
            format!("{}/{}", self.namespace, self.id)
        }
    }
    pub fn popularity(&self) -> f64 {
        self.stats.as_ref().and_then(|s| s.popularity).unwrap_or(0.0)
    }
    pub fn transports(&self) -> Vec<String> {
        let mut set = BTreeSet::new();
        for v in &self.variants {
            set.insert(v.transport.clone());
        }
        set.into_iter().collect()
    }
    pub fn runtimes(&self) -> Vec<String> {
        let mut set = BTreeSet::new();
        for v in &self.variants {
            for r in &v.requires {
                if let Some(name) = &r.name {
                    set.insert(name.clone());
                }
            }
        }
        set.into_iter().collect()
    }
    pub fn platforms_ok(&self, os: &str, arch: &str) -> bool {
        self.variants
            .iter()
            .any(|v| v.platforms.os.iter().any(|o| o == os) && v.platforms.arch.iter().any(|a| a == arch))
    }
    /// 当前平台是否有变体的运行时全部就绪。
    pub fn runnable_info(&self, os: &str, arch: &str, available: &BTreeSet<String>) -> RunnableInfo {
        let mut platforms_ok = false;
        let mut runnable = false;
        let mut missing: BTreeSet<String> = BTreeSet::new();
        for v in &self.variants {
            if !(v.platforms.os.iter().any(|o| o == os) && v.platforms.arch.iter().any(|a| a == arch)) {
                continue;
            }
            platforms_ok = true;
            let mut v_missing = Vec::new();
            for r in &v.requires {
                if r.kind == "runtime" {
                    if let Some(name) = &r.name {
                        if !available.contains(name) {
                            v_missing.push(name.clone());
                        }
                    }
                }
            }
            if v_missing.is_empty() {
                runnable = true;
            } else if missing.is_empty() || v_missing.len() < missing.len() {
                missing = v_missing.into_iter().collect();
            }
        }
        RunnableInfo {
            runnable,
            platforms_ok,
            missing_runtimes: missing.into_iter().collect(),
            transports: self.transports(),
            runtimes: self.runtimes(),
        }
    }
    pub fn default_server_key(&self) -> String {
        self.id.clone()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunnableInfo {
    pub runnable: bool,
    pub platforms_ok: bool,
    pub missing_runtimes: Vec<String>,
    pub transports: Vec<String>,
    pub runtimes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Author {
    pub name: String,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trust {
    pub level: String,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub signer: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    #[serde(default)]
    pub popularity: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolDecl {
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Variant {
    pub id: String,
    #[serde(default)]
    pub label: Option<String>,
    pub transport: String,
    #[serde(default)]
    pub platforms: Platforms,
    #[serde(default)]
    pub requires: Vec<Requirement>,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub windows: Option<WindowsOverride>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub timeout_sec: Option<u64>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Platforms {
    #[serde(default)]
    pub os: Vec<String>,
    #[serde(default)]
    pub arch: Vec<String>,
}

impl Default for Platforms {
    fn default() -> Self {
        Self { os: vec![], arch: vec![] }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Requirement {
    #[serde(default = "default_runtime")]
    pub kind: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
}

fn default_runtime() -> String {
    "runtime".into()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowsOverride {
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Option<Vec<String>>,
    #[serde(default)]
    pub env: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InputDecl {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub default: Option<String>,
    #[serde(default)]
    pub pattern: Option<String>,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub placeholder: Option<String>,
    #[serde(default)]
    pub example: Option<String>,
    #[serde(default)]
    pub applies_to: Vec<String>,
}

impl InputDecl {
    pub fn is_secret(&self) -> bool {
        self.kind == "secret"
    }
    pub fn applies(&self, variant_id: &str) -> bool {
        self.applies_to.is_empty() || self.applies_to.iter().any(|v| v == variant_id)
    }
}

pub const CATEGORIES: &[(&str, &str)] = &[
    ("files", "文件与存储"),
    ("dev", "代码与 DevOps"),
    ("database", "数据库"),
    ("web", "搜索与网页"),
    ("browser", "浏览器与自动化"),
    ("cloud", "云与基础设施"),
    ("collab", "通讯与协作"),
    ("productivity", "办公与生产力"),
    ("design", "设计与多媒体"),
    ("data", "数据与 AI"),
    ("security", "安全"),
    ("life", "生活服务"),
];

pub const RISK_LABELS: &[(&str, &str)] = &[
    ("exec", "执行本机命令"),
    ("network", "访问网络"),
    ("fs.read", "读取本地文件"),
    ("fs.write", "修改本地文件"),
    ("secrets", "需要凭据"),
    ("external.write", "可修改外部数据"),
];

pub const TRUST_LEVELS: &[(&str, &str)] = &[
    ("official", "官方"),
    ("verified", "已验证"),
    ("community", "社区"),
    ("local", "本地"),
];

pub fn category_label(id: &str) -> &str {
    CATEGORIES.iter().find(|(k, _)| *k == id).map(|(_, v)| *v).unwrap_or(id)
}
