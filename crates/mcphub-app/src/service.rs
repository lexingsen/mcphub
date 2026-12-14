use crate::health::HealthResult;
use crate::runtime;
use crate::state::*;
use mcphub_adapters::{self as adapters, AdapterError, Scope};
use mcphub_core::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tokio::sync::broadcast;

const EMBEDDED_RECIPES: &[&str] = &[
    include_str!("../../../catalog/recipes/brave-search.json"),
    include_str!("../../../catalog/recipes/context7.json"),
    include_str!("../../../catalog/recipes/deepwiki.json"),
    include_str!("../../../catalog/recipes/everything.json"),
    include_str!("../../../catalog/recipes/fetch.json"),
    include_str!("../../../catalog/recipes/filesystem.json"),
    include_str!("../../../catalog/recipes/git.json"),
    include_str!("../../../catalog/recipes/github.json"),
    include_str!("../../../catalog/recipes/memory.json"),
    include_str!("../../../catalog/recipes/playwright.json"),
    include_str!("../../../catalog/recipes/postgres.json"),
    include_str!("../../../catalog/recipes/sequential-thinking.json"),
    include_str!("../../../catalog/recipes/slack.json"),
    include_str!("../../../catalog/recipes/sqlite.json"),
    include_str!("../../../catalog/recipes/time.json"),
];

#[derive(Debug, Clone)]
pub struct PlanTarget {
    pub agent_id: String,
    pub scope: Scope,
    pub workspace: Option<String>,
    pub path: PathBuf,
    pub before_hash: Option<String>,
    pub resolved: Option<ServerSpec>,
    pub normalized: Option<ServerSpec>,
    pub error: Option<ApiError>,
    pub changed: bool,
    pub existed: bool,
    pub secrets: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub id: String,
    pub expires_at: i64,
    pub recipe_id: String,
    pub recipe_ref: String,
    pub recipe_version: String,
    pub variant_id: Option<String>,
    pub instance_id: Option<String>,
    pub name: String,
    pub server_key: String,
    pub inputs: Vec<InputValue>,
    pub custom_spec: Option<ServerSpec>,
    pub targets: Vec<PlanTarget>,
}

pub struct AppService {
    pub version: String,
    pub data_dir: PathBuf,
    pub host: HostEnv,
    state_path: PathBuf,
    pub snapshots_dir: PathBuf,
    state: Mutex<StateData>,
    pub catalog: CatalogIndex,
    pub events: broadcast::Sender<Value>,
    plans: Mutex<HashMap<String, Plan>>,
    pub health: Mutex<HashMap<String, HealthResult>>,
    pub started_at: i64,
}

fn load_recipes() -> (Vec<Recipe>, Vec<String>) {
    let mut recipes = Vec::new();
    let mut errors = Vec::new();
    if let Some(dir) = std::env::var_os("MCPHUB_CATALOG_DIR") {
        let dir = PathBuf::from(dir);
        if let Ok(rd) = std::fs::read_dir(&dir) {
            let mut files: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().map(|x| x == "json").unwrap_or(false)).collect();
            files.sort();
            for f in files {
                match std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<Recipe>(&s).map_err(|e| e.to_string())) {
                    Ok(r) => recipes.push(r),
                    Err(e) => errors.push(format!("{}: {e}", f.display())),
                }
            }
        }
        return (recipes, errors);
    }
    for raw in EMBEDDED_RECIPES {
        match serde_json::from_str::<Recipe>(raw) {
            Ok(r) => recipes.push(r),
            Err(e) => errors.push(format!("内置配方解析失败：{e}")),
        }
    }
    (recipes, errors)
}

impl AppService {
    pub fn new(data_dir: PathBuf, host: HostEnv) -> anyhow::Result<Self> {
        std::fs::create_dir_all(&data_dir)?;
        let snapshots_dir = data_dir.join("snapshots");
        std::fs::create_dir_all(&snapshots_dir)?;
        let state_path = data_dir.join("state.json");
        let state = match std::fs::read_to_string(&state_path) {
            Ok(s) => serde_json::from_str::<StateData>(&s).unwrap_or_else(|e| {
                tracing::warn!("state.json 解析失败，使用默认状态：{e}");
                StateData::default()
            }),
            Err(_) => StateData::default(),
        };
        let (recipes, errors) = load_recipes();
        for e in errors {
            tracing::warn!("配方加载：{e}");
        }
        let catalog = CatalogIndex::new(recipes);
        let (events, _) = broadcast::channel::<Value>(128);
        let svc = Self {
            version: env!("CARGO_PKG_VERSION").to_string(),
            data_dir,
            host,
            state_path,
            snapshots_dir,
            state: Mutex::new(state),
            catalog,
            events,
            plans: Mutex::new(HashMap::new()),
            health: Mutex::new(HashMap::new()),
            started_at: now_ms(),
        };
        Ok(svc)
    }

    pub fn lock_state(&self) -> std::sync::MutexGuard<'_, StateData> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn state_snapshot(&self) -> StateData {
        self.lock_state().clone()
    }

    pub fn save_state(&self, state: &StateData) -> ApiResult<()> {
        let json = serde_json::to_vec_pretty(state).map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?;
        mcphub_fs::atomic_write(&self.state_path, &json).map_err(io_err)
    }

    pub fn emit(&self, kind: &str, detail: Value) {
        let _ = self.events.send(json!({ "type": kind, "at": now_ms(), "detail": detail }));
    }

    pub fn sha256_hex(s: &str) -> String {
        let mut h = Sha256::new();
        h.update(s.as_bytes());
        hex::encode(h.finalize())
    }

    /// 写入/更新审计事件到 state（不负责保存）。
    #[allow(clippy::too_many_arguments)]
    pub fn push_audit(
        &self,
        state: &mut StateData,
        kind: &str,
        title: impl Into<String>,
        detail: impl Into<String>,
        ok: bool,
        instance_id: Option<&str>,
        agent_id: Option<&str>,
        path: Option<&Path>,
    ) {
        state.audit.insert(
            0,
            AuditEvent {
                id: uuid::Uuid::new_v4().to_string(),
                ts: now_ts(),
                kind: kind.into(),
                title: title.into(),
                detail: detail.into(),
                ok,
                instance_id: instance_id.map(String::from),
                agent_id: agent_id.map(String::from),
                path: path.map(|p| p.to_string_lossy().to_string()),
            },
        );
        state.audit.truncate(500);
    }

    pub fn effective_path(
        &self,
        state: &StateData,
        agent_id: &str,
        scope: Scope,
        workspace: Option<&str>,
    ) -> ApiResult<PathBuf> {
        let cid = column_id(agent_id, scope, workspace);
        if let Some(p) = state.path_overrides.get(&cid) {
            return Ok(PathBuf::from(p));
        }
        adapters::config_path(agent_id, &self.host, scope, workspace.map(Path::new)).map_err(map_adapter_err)
    }

    pub fn runtimes(&self) -> (Vec<runtime::RuntimeInfo>, BTreeSet<String>) {
        runtime::detect(&self.host.env, &self.host.os)
    }

    pub fn available_runtimes(&self) -> BTreeSet<String> {
        self.runtimes().1
    }

    /// 备份文件当前内容到快照目录并登记元数据。
    #[allow(clippy::too_many_arguments)]
    pub fn create_snapshot(
        &self,
        state: &mut StateData,
        path: &Path,
        content: &str,
        agent_id: &str,
        scope: Scope,
        workspace: Option<&str>,
        reason: &str,
        instance_id: Option<&str>,
    ) -> ApiResult<SnapshotMeta> {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let file_name = format!("{id}.bak");
        let snap_path = self.snapshots_dir.join(&file_name);
        mcphub_fs::atomic_write(&snap_path, content.as_bytes()).map_err(io_err)?;
        let meta = SnapshotMeta {
            id: id.clone(),
            path: path.to_string_lossy().to_string(),
            agent_id: agent_id.to_string(),
            scope,
            workspace: workspace.map(String::from),
            reason: reason.to_string(),
            created_at: now_ts(),
            existed_before: true,
            size: content.len() as u64,
            instance_id: instance_id.map(String::from),
            file_name,
        };
        state.snapshots.insert(0, meta.clone());
        state.snapshots.truncate(200);
        Ok(meta)
    }

    pub fn put_plan(&self, plan: Plan) {
        let mut plans = self.plans.lock().unwrap_or_else(|e| e.into_inner());
        let now = now_ms();
        plans.retain(|_, p| p.expires_at > now);
        plans.insert(plan.id.clone(), plan);
    }

    pub fn take_plan(&self, plan_id: &str) -> ApiResult<Plan> {
        let mut plans = self.plans.lock().unwrap_or_else(|e| e.into_inner());
        let plan = plans
            .remove(plan_id)
            .ok_or_else(|| ApiError::new(ErrorCode::PlanExpired, "分发计划不存在或已使用，请重新预览"))?;
        if plan.expires_at <= now_ms() {
            return Err(ApiError::new(ErrorCode::PlanExpired, "分发计划已过期，请重新预览"));
        }
        Ok(plan)
    }

    pub fn agent_name(agent_id: &str) -> String {
        adapters::def(agent_id).map(|d| d.name.to_string()).unwrap_or_else(|| agent_id.to_string())
    }

    /// 把适配器错误映射为稳定错误码。
    pub fn map_adapter_err_boxed(e: AdapterError) -> ApiError {
        map_adapter_err(e)
    }

    /// 当前所有已安装配方的 id 集合。
    pub fn installed_recipe_ids(state: &StateData) -> BTreeSet<String> {
        state.instances.iter().filter(|i| i.origin != "adopted" && !i.recipe_id.is_empty()).map(|i| i.recipe_id.clone()).collect()
    }

    /// 配方 id → 已分发目标标签列表。
    pub fn installed_target_map(state: &StateData) -> BTreeMap<String, Vec<String>> {
        let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for inst in &state.instances {
            if inst.origin == "adopted" || inst.recipe_id.is_empty() {
                continue;
            }
            let entry = map.entry(inst.recipe_id.clone()).or_default();
            for b in state.bindings.iter().filter(|b| b.instance_id == inst.id) {
                let label = target_label(&Self::agent_name(&b.agent_id), b.scope, b.workspace.as_deref());
                if !entry.contains(&label) {
                    entry.push(label);
                }
            }
        }
        map
    }
}

pub fn io_err(e: impl std::fmt::Display) -> ApiError {
    ApiError::new(ErrorCode::IoError, e.to_string())
}

pub fn map_adapter_err(e: AdapterError) -> ApiError {
    match e {
        AdapterError::UnknownAgent(a) => ApiError::new(ErrorCode::NotFound, format!("未知 Agent：{a}")),
        AdapterError::UnsupportedScope { agent, scope } => {
            ApiError::new(ErrorCode::UnsupportedScope, format!("{agent} 不支持 {scope} 级配置"))
        }
        AdapterError::UnsupportedTransport { agent, transport } => {
            ApiError::new(ErrorCode::UnsupportedTransport, format!("{agent} 不支持 {transport} 传输方式"))
        }
        AdapterError::WorkspaceRequired(a) => ApiError::new(ErrorCode::InvalidInput, format!("{a} 的项目级配置需要指定工作区目录")),
        AdapterError::InvalidKey(k) => ApiError::new(ErrorCode::ServerKeyInvalid, format!("服务器键名不合法：{k}")),
        AdapterError::ConfigParse(m) => ApiError::new(ErrorCode::ConfigParseError, format!("配置文件解析失败：{m}")),
        AdapterError::Io(m) => ApiError::new(ErrorCode::IoError, format!("文件读写失败：{m}")),
    }
}

/// 从 JSON 参数中取必填字符串。
pub fn req_str(args: &Value, key: &str) -> ApiResult<String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ApiError::new(ErrorCode::InvalidInput, format!("缺少必填参数 {key}")))
}

pub fn opt_str(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(|v| v.as_str()).map(|s| s.to_string()).filter(|s| !s.is_empty())
}

/// 规范化工作区路径字符串：去尾部斜杠（保留根）。
pub fn normalize_workspace(ws: &str) -> String {
    let trimmed = ws.trim();
    let t = trimmed.trim_end_matches(['/', '\\']);
    if t.is_empty() {
        trimmed.to_string()
    } else {
        t.to_string()
    }
}
