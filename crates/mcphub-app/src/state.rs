use mcphub_adapters::Scope;
use mcphub_core::{InputValue, ServerSpec};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// light | dark | system
    pub theme: String,
    pub auto_check_updates: bool,
    pub health_timeout_sec: u64,
    #[serde(default)]
    pub default_project_path: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { theme: "light".into(), auto_check_updates: true, health_timeout_sec: 15, default_project_path: None }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    pub id: String,
    /// 市场配方 id；采纳的本地条目为空字符串。
    #[serde(default)]
    pub recipe_id: String,
    #[serde(default)]
    pub recipe_ref: String,
    #[serde(default)]
    pub recipe_version: String,
    pub name: String,
    pub server_key: String,
    #[serde(default)]
    pub inputs: Vec<InputValue>,
    /// 采纳的本地条目自带 spec（不来自市场配方）。
    #[serde(default)]
    pub custom_spec: Option<ServerSpec>,
    #[serde(default)]
    pub variant_id: Option<String>,
    /// market | adopted
    #[serde(default)]
    pub origin: String,
    #[serde(default)]
    pub notes: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Binding {
    pub id: String,
    pub instance_id: String,
    pub agent_id: String,
    pub scope: Scope,
    #[serde(default)]
    pub workspace: Option<String>,
    pub enabled: bool,
    /// 最近一次写入该目标的规范化 spec（用于漂移检测）。
    pub written_spec: ServerSpec,
    pub written_hash: String,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default)]
    pub last_applied_at: i64,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotMeta {
    pub id: String,
    pub path: String,
    pub agent_id: String,
    pub scope: Scope,
    #[serde(default)]
    pub workspace: Option<String>,
    /// apply | uninstall | drift_resolve | restore | toggle
    pub reason: String,
    pub created_at: i64,
    pub existed_before: bool,
    pub size: u64,
    #[serde(default)]
    pub instance_id: Option<String>,
    pub file_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEvent {
    pub id: String,
    pub ts: i64,
    pub kind: String,
    pub title: String,
    pub detail: String,
    #[serde(default = "default_true")]
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateData {
    #[serde(default)]
    pub schema: u32,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub instances: Vec<Instance>,
    #[serde(default)]
    pub bindings: Vec<Binding>,
    #[serde(default)]
    pub snapshots: Vec<SnapshotMeta>,
    #[serde(default)]
    pub audit: Vec<AuditEvent>,
    /// 出现过的项目工作区（用于矩阵的项目级列）。
    #[serde(default)]
    pub workspaces: Vec<String>,
    /// 目标列 id → 自定义配置路径。
    #[serde(default)]
    pub path_overrides: BTreeMap<String, String>,
}

impl Default for StateData {
    fn default() -> Self {
        Self {
            schema: 1,
            settings: Settings::default(),
            instances: vec![],
            bindings: vec![],
            snapshots: vec![],
            audit: vec![],
            workspaces: vec![],
            path_overrides: BTreeMap::new(),
        }
    }
}

/// 矩阵/绑定目标的唯一列 id。
pub fn column_id(agent_id: &str, scope: Scope, workspace: Option<&str>) -> String {
    format!("{}|{}|{}", agent_id, scope.as_str(), workspace.unwrap_or(""))
}

pub fn target_label(agent_name: &str, scope: Scope, workspace: Option<&str>) -> String {
    match (scope, workspace) {
        (Scope::User, _) => format!("{agent_name}（用户级）"),
        (Scope::Project, Some(ws)) => {
            let short = ws.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(ws);
            format!("{agent_name}（{}）", short)
        }
        (Scope::Project, None) => format!("{agent_name}（项目级）"),
    }
}
