use crate::distribution;
use crate::health::{self, HealthResult};
use crate::service::*;
use crate::state::*;
use crate::views;
use mcphub_adapters::{self as adapters, Scope};
use mcphub_core::*;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::PathBuf;

pub async fn dispatch(svc: &AppService, name: &str, args: Value) -> ApiResult<Value> {
    let args = if args.is_null() { json!({}) } else { args };
    match name {
        "bootstrap" => cmd_bootstrap(svc),
        "agents_rescan" => cmd_agents_rescan(svc),
        "agents_set_path" => cmd_agents_set_path(svc, &args),
        "servers_observe" => cmd_servers_observe(svc, &args),
        "adopt_observed" => distribution::adopt_observed(svc, &args),
        "catalog_query" => cmd_catalog_query(svc, &args),
        "catalog_get" => cmd_catalog_get(svc, &args),
        "instances_list" => cmd_instances_list(svc),
        "instances_save" => cmd_instances_save(svc, &args),
        "distribution_preview" => distribution::distribution_preview(svc, &args),
        "distribution_apply" => distribution::distribution_apply(svc, &args),
        "bindings_refresh" | "matrix" => cmd_matrix(svc),
        "bindings_set_enabled" => distribution::bindings_set_enabled(svc, &args),
        "bindings_remove" => distribution::bindings_remove(svc, &args),
        "instances_uninstall" => distribution::instances_uninstall(svc, &args),
        "drift_resolve" => distribution::drift_resolve(svc, &args),
        "health_check" => cmd_health_check(svc, &args).await,
        "health_check_all" => cmd_health_check_all(svc).await,
        "doctor_run" => cmd_doctor_run(svc).await,
        "snapshots_list" => cmd_snapshots_list(svc),
        "snapshots_diff" => cmd_snapshots_diff(svc, &args),
        "snapshots_restore" => cmd_snapshots_restore(svc, &args),
        "fs_list_dirs" => cmd_fs_list_dirs(svc, &args),
        "settings_get" => cmd_settings_get(svc),
        "settings_update" => cmd_settings_update(svc, &args),
        "audit_list" => cmd_audit_list(svc, &args),
        "update_check" => Ok(json!({
            "current": svc.version,
            "latest": svc.version,
            "updateAvailable": false,
            "checkedAt": now_ms(),
            "note": "当前为本地构建，未接入更新通道。",
        })),
        other => Err(ApiError::new(ErrorCode::UnknownCommand, format!("未知命令：{other}"))),
    }
}

// ---------- bootstrap / agents ----------

fn cmd_bootstrap(svc: &AppService) -> ApiResult<Value> {
    let state = svc.state_snapshot();
    let (runtimes, _available) = svc.runtimes();
    let agents = views::agent_views(svc, &state);
    let agents_detected = agents.iter().filter(|a| a["detected"].as_bool().unwrap_or(false)).count();
    let matrix = views::build_matrix(svc, &state);
    let drift = matrix["rows"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|r| r["cells"].as_array())
                .flatten()
                .filter(|c| c["state"].as_str() == Some("drift"))
                .count()
        })
        .unwrap_or(0);
    let observed = matrix["observed"].as_array().map(|a| a.len()).unwrap_or(0);
    Ok(json!({
        "app": {
            "name": "MCPhub",
            "version": svc.version,
            "os": svc.host.os,
            "arch": svc.host.arch,
            "home": svc.host.home.to_string_lossy(),
            "dataDir": svc.data_dir.to_string_lossy(),
            "startedAt": svc.started_at,
        },
        "settings": state.settings,
        "agents": agents,
        "runtimes": runtimes,
        "labels": views::labels(),
        "stats": {
            "recipes": svc.catalog.recipes().len(),
            "instances": state.instances.len(),
            "bindings": state.bindings.len(),
            "drift": drift,
            "observed": observed,
            "agentsDetected": agents_detected,
            "snapshots": state.snapshots.len(),
            "audit": state.audit.len(),
        },
    }))
}

fn cmd_agents_rescan(svc: &AppService) -> ApiResult<Value> {
    let state = svc.state_snapshot();
    let (runtimes, _) = svc.runtimes();
    let agents = views::agent_views(svc, &state);
    svc.emit("agents_changed", json!({ "reason": "rescan" }));
    Ok(json!({ "agents": agents, "runtimes": runtimes, "scannedAt": now_ms() }))
}

fn cmd_agents_set_path(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let agent_id = req_str(args, "agentId")?;
    let def = adapters::def(&agent_id).ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("未知 Agent：{agent_id}")))?;
    let scope: Scope = match args.get("scope").and_then(|s| s.as_str()).unwrap_or("user") {
        "user" => Scope::User,
        "project" => Scope::Project,
        other => return Err(ApiError::new(ErrorCode::InvalidInput, format!("未知作用域：{other}"))),
    };
    if scope == Scope::Project && !def.supports_project_scope {
        return Err(ApiError::new(ErrorCode::UnsupportedScope, format!("{} 不支持项目级配置", def.name)));
    }
    if scope == Scope::User && !def.supports_user_scope {
        return Err(ApiError::new(ErrorCode::UnsupportedScope, format!("{} 不支持用户级配置", def.name)));
    }
    let workspace = opt_str(args, "workspace").map(|w| normalize_workspace(&w));
    if scope == Scope::Project && workspace.is_none() {
        return Err(ApiError::new(ErrorCode::InvalidInput, "项目级需要 workspace"));
    }
    let cid = column_id(&agent_id, scope, workspace.as_deref());
    let new_path = match args.get("path") {
        Some(Value::Null) | None => None,
        Some(Value::String(s)) if s.trim().is_empty() => None,
        Some(Value::String(s)) => {
            let s = s.trim().to_string();
            let p = std::path::Path::new(&s);
            if !p.is_absolute() {
                return Err(ApiError::new(ErrorCode::InvalidInput, "请填写绝对路径"));
            }
            if let Some(parent) = p.parent() {
                if !parent.exists() {
                    return Err(ApiError::new(ErrorCode::InvalidInput, format!("上级目录不存在：{}", parent.display())));
                }
            }
            Some(s)
        }
        _ => return Err(ApiError::new(ErrorCode::InvalidInput, "path 必须是字符串或 null")),
    };
    let mut state = svc.lock_state();
    match &new_path {
        Some(p) => {
            state.path_overrides.insert(cid.clone(), p.clone());
        }
        None => {
            state.path_overrides.remove(&cid);
        }
    }
    let effective = svc.effective_path(&state, &agent_id, scope, workspace.as_deref())?;
    svc.push_audit(&mut state, "agent_path", format!("修改 {} 配置路径", def.name), effective.to_string_lossy().to_string(), true, None, Some(&agent_id), Some(&effective));
    svc.save_state(&state)?;
    svc.emit("agents_changed", json!({ "columnId": cid }));
    Ok(json!({
        "columnId": cid,
        "path": effective.to_string_lossy(),
        "overridden": new_path.is_some(),
    }))
}

fn cmd_servers_observe(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let state = svc.state_snapshot();
    let mut items = views::observed_entries(svc, &state);
    if let Some(a) = opt_str(args, "agentId") {
        items.retain(|i| i["agentId"].as_str() == Some(a.as_str()));
    }
    if let Some(s) = opt_str(args, "scope") {
        items.retain(|i| i["scope"].as_str() == Some(s.as_str()));
    }
    if let Some(w) = opt_str(args, "workspace") {
        items.retain(|i| i["workspace"].as_str() == Some(w.as_str()));
    }
    Ok(json!({ "items": items, "generatedAt": now_ms() }))
}

fn cmd_matrix(svc: &AppService) -> ApiResult<Value> {
    let state = svc.state_snapshot();
    Ok(views::build_matrix(svc, &state))
}

// ---------- catalog ----------

fn cmd_catalog_query(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let q: CatalogQuery = serde_json::from_value(args.clone())
        .map_err(|e| ApiError::new(ErrorCode::InvalidInput, format!("查询参数错误：{e}")))?;
    let state = svc.state_snapshot();
    let installed = AppService::installed_recipe_ids(&state);
    let targets_map = AppService::installed_target_map(&state);
    let (_, available) = svc.runtimes();
    let mut page = svc.catalog.query(&q, &svc.host.os, &svc.host.arch, &available, &installed);
    for item in &mut page.items {
        if let Some(t) = targets_map.get(&item.id) {
            item.installed_targets = t.clone();
        }
    }
    let mut v = serde_json::to_value(page).map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?;
    if let Some(obj) = v.as_object_mut() {
        obj.insert("labels".into(), views::labels());
    }
    Ok(v)
}

fn cmd_catalog_get(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let id = req_str(args, "id")?;
    let recipe = svc
        .catalog
        .get(&id)
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("配方不存在：{id}")))?;
    let state = svc.state_snapshot();
    let (_, available) = svc.runtimes();
    let info = recipe.runnable_info(&svc.host.os, &svc.host.arch, &available);
    let variants: Vec<Value> = recipe
        .variants
        .iter()
        .map(|v| {
            let platform_ok = v.platforms.os.iter().any(|o| o == &svc.host.os) && v.platforms.arch.iter().any(|a| a == &svc.host.arch);
            let missing: Vec<String> = v
                .requires
                .iter()
                .filter(|r| r.kind == "runtime")
                .filter_map(|r| r.name.clone())
                .filter(|n| !available.contains(n))
                .collect();
            json!({
                "id": v.id,
                "label": v.label.clone().unwrap_or_else(|| v.id.clone()),
                "transport": v.transport,
                "platforms": v.platforms,
                "requires": v.requires,
                "notes": v.notes,
                "timeoutSec": v.timeout_sec,
                "platformOk": platform_ok,
                "runnable": platform_ok && missing.is_empty(),
                "missingRuntimes": missing,
                "launchHint": match v.transport.as_str() {
                    "stdio" => v.command.clone().map(|c| {
                        if v.args.is_empty() { c } else { format!("{} {}", c, v.args.join(" ")) }
                    }),
                    _ => v.url.clone(),
                },
            })
        })
        .collect();
    let installed = AppService::installed_recipe_ids(&state).contains(&recipe.id);
    let targets = AppService::installed_target_map(&state).get(&recipe.id).cloned().unwrap_or_default();
    let recipe_json = serde_json::to_value(recipe).map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?;
    let runnable_json = serde_json::to_value(&info).map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?;
    Ok(json!({
        "recipe": recipe_json,
        "runnableInfo": runnable_json,
        "variants": variants,
        "installed": installed,
        "installedTargets": targets,
        "labels": views::labels(),
    }))
}

// ---------- instances ----------

fn cmd_instances_list(svc: &AppService) -> ApiResult<Value> {
    let state = svc.state_snapshot();
    let mut items: Vec<Value> = state.instances.iter().map(|i| views::instance_view(svc, &state, i)).collect();
    items.sort_by_key(|v| -v["createdAt"].as_i64().unwrap_or(0));
    Ok(json!({ "items": items, "total": items.len() }))
}

fn cmd_instances_save(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let id = req_str(args, "instanceId")?;
    let mut state = svc.lock_state();
    let idx = state
        .instances
        .iter()
        .position(|i| i.id == id)
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "实例不存在"))?;
    let mut changed = false;
    if let Some(name) = args.get("name").and_then(|v| v.as_str()) {
        let name = name.trim();
        if name.is_empty() {
            return Err(ApiError::new(ErrorCode::InvalidInput, "名称不能为空"));
        }
        state.instances[idx].name = name.to_string();
        changed = true;
    }
    if let Some(notes) = args.get("notes").and_then(|v| v.as_str()) {
        state.instances[idx].notes = notes.to_string();
        changed = true;
    }
    if !changed {
        return Err(ApiError::new(ErrorCode::InvalidInput, "没有需要更新的字段（仅支持 name / notes）"));
    }
    state.instances[idx].updated_at = now_ts();
    let view = views::instance_view(svc, &state, &state.instances[idx]);
    svc.save_state(&state)?;
    svc.emit("instances_changed", json!({ "instanceId": id }));
    Ok(json!({ "instance": view }))
}

// ---------- snapshots ----------

fn cmd_snapshots_list(svc: &AppService) -> ApiResult<Value> {
    let state = svc.state_snapshot();
    let mut items = Vec::new();
    for m in &state.snapshots {
        let mut v = serde_json::to_value(m).map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?;
        if let Some(obj) = v.as_object_mut() {
            obj.insert("columnId".into(), json!(column_id(&m.agent_id, m.scope, m.workspace.as_deref())));
            obj.insert("agentName".into(), json!(AppService::agent_name(&m.agent_id)));
            obj.insert("label".into(), json!(target_label(&AppService::agent_name(&m.agent_id), m.scope, m.workspace.as_deref())));
            obj.insert("available".into(), json!(svc.snapshots_dir.join(&m.file_name).exists()));
        }
        items.push(v);
    }
    Ok(json!({ "items": items, "total": items.len() }))
}

fn cmd_snapshots_diff(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let id = req_str(args, "id")?;
    let state = svc.state_snapshot();
    let meta = state
        .snapshots
        .iter()
        .find(|s| s.id == id)
        .cloned()
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "快照不存在"))?;
    let backup = std::fs::read_to_string(svc.snapshots_dir.join(&meta.file_name)).map_err(io_err)?;
    let current = mcphub_fs::read_optional(std::path::Path::new(&meta.path)).map_err(io_err)?;
    let identical = current.as_deref() == Some(backup.as_str());
    let lines = compact_diff(line_diff(current.as_deref(), &backup), 3);
    Ok(json!({
        "id": meta.id,
        "path": meta.path,
        "currentExists": current.is_some(),
        "identical": identical,
        "diff": lines,
        "meta": meta,
    }))
}

fn cmd_snapshots_restore(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let id = req_str(args, "id")?;
    let mut state = svc.lock_state();
    let meta = state
        .snapshots
        .iter()
        .find(|s| s.id == id)
        .cloned()
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "快照不存在"))?;
    let backup = std::fs::read_to_string(svc.snapshots_dir.join(&meta.file_name)).map_err(io_err)?;
    let path = PathBuf::from(&meta.path);
    let current = mcphub_fs::read_optional(&path).map_err(io_err)?;
    let mut pre_id: Option<String> = None;
    if let Some(cur) = &current {
        if cur != &backup {
            let pre = svc.create_snapshot(&mut state, &path, cur, &meta.agent_id, meta.scope, meta.workspace.as_deref(), "restore", meta.instance_id.as_deref())?;
            pre_id = Some(pre.id);
        }
    }
    mcphub_fs::atomic_write(&path, backup.as_bytes()).map_err(io_err)?;
    svc.push_audit(&mut state, "restore", format!("恢复快照 {}", &meta.id[..8.min(meta.id.len())]), meta.path.clone(), true, meta.instance_id.as_deref(), Some(&meta.agent_id), Some(&path));
    svc.save_state(&state)?;
    svc.emit("snapshots_changed", json!({}));
    svc.emit("bindings_changed", json!({ "reason": "restore" }));
    Ok(json!({
        "id": id,
        "path": meta.path,
        "restored": true,
        "preRestoreSnapshotId": pre_id,
    }))
}

// ---------- fs ----------

fn cmd_fs_list_dirs(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let state = svc.state_snapshot();
    let requested = opt_str(args, "path")
        .or_else(|| state.settings.default_project_path.clone())
        .map(PathBuf::from)
        .unwrap_or_else(|| svc.host.home.clone());
    if !requested.exists() {
        return Err(ApiError::new(ErrorCode::NotFound, format!("目录不存在：{}", requested.display())));
    }
    if !requested.is_dir() {
        return Err(ApiError::new(ErrorCode::InvalidInput, format!("不是目录：{}", requested.display())));
    }
    let canonical = requested.canonicalize().unwrap_or(requested.clone());
    let mut dirs: Vec<Value> = Vec::new();
    let rd = std::fs::read_dir(&canonical).map_err(|e| ApiError::new(ErrorCode::Forbidden, format!("无法读取目录：{e}")))?;
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let ft = match entry.file_type() {
            Ok(ft) => ft,
            Err(_) => continue,
        };
        if !ft.is_dir() {
            continue;
        }
        dirs.push(json!({ "name": name, "path": entry.path().to_string_lossy() }));
        if dirs.len() >= 500 {
            break;
        }
    }
    dirs.sort_by(|a, b| a["name"].as_str().unwrap_or("").to_lowercase().cmp(&b["name"].as_str().unwrap_or("").to_lowercase()));
    let parent = canonical.parent().filter(|p| p.exists()).map(|p| p.to_string_lossy().to_string());
    let mut roots: Vec<String> = Vec::new();
    if svc.host.os == "windows" && parent.is_none() {
        for letter in b'A'..=b'Z' {
            let root = format!("{}:\\", letter as char);
            if std::path::Path::new(&root).exists() {
                roots.push(root);
            }
        }
    }
    Ok(json!({
        "path": canonical.to_string_lossy(),
        "parent": parent,
        "dirs": dirs,
        "roots": roots,
        "home": svc.host.home.to_string_lossy(),
    }))
}

// ---------- settings / audit ----------

fn cmd_settings_get(svc: &AppService) -> ApiResult<Value> {
    let state = svc.state_snapshot();
    Ok(json!({ "settings": state.settings }))
}

fn cmd_settings_update(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let mut state = svc.lock_state();
    if let Some(theme) = args.get("theme").and_then(|v| v.as_str()) {
        if !["light", "dark", "system"].contains(&theme) {
            return Err(ApiError::new(ErrorCode::InvalidInput, "theme 只能是 light / dark / system"));
        }
        state.settings.theme = theme.to_string();
    }
    if let Some(auto) = args.get("autoCheckUpdates").and_then(|v| v.as_bool()) {
        state.settings.auto_check_updates = auto;
    }
    if let Some(t) = args.get("healthTimeoutSec").and_then(|v| v.as_u64()) {
        if !(3..=120).contains(&t) {
            return Err(ApiError::new(ErrorCode::InvalidInput, "healthTimeoutSec 取值范围为 3–120"));
        }
        state.settings.health_timeout_sec = t;
    }
    match args.get("defaultProjectPath") {
        None => {}
        Some(Value::Null) => state.settings.default_project_path = None,
        Some(Value::String(s)) if s.trim().is_empty() => state.settings.default_project_path = None,
        Some(Value::String(s)) => {
            let p = PathBuf::from(s.trim());
            if !p.is_dir() {
                return Err(ApiError::new(ErrorCode::InvalidInput, format!("目录不存在：{}", p.display())));
            }
            state.settings.default_project_path = Some(p.to_string_lossy().to_string());
        }
        _ => return Err(ApiError::new(ErrorCode::InvalidInput, "defaultProjectPath 必须是字符串或 null")),
    }
    svc.save_state(&state)?;
    svc.emit("settings_changed", json!({}));
    Ok(json!({ "settings": state.settings }))
}

fn cmd_audit_list(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let state = svc.state_snapshot();
    let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(100).clamp(1, 500) as usize;
    let offset = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let total = state.audit.len();
    let items: Vec<AuditEvent> = state.audit.iter().skip(offset).take(limit).cloned().collect();
    Ok(json!({ "items": items, "total": total }))
}

// ---------- health ----------

fn substitute_env_refs_in(text: &str, env: &std::collections::BTreeMap<String, String>) -> String {
    let mut out = text.to_string();
    // ${env:NAME}
    let re_env = regex::Regex::new(r"\$\{env:([A-Za-z_][A-Za-z0-9_]*)\}").expect("regex");
    out = re_env
        .replace_all(&out, |caps: &regex::Captures| {
            let name = &caps[1];
            env.get(name).cloned().unwrap_or_else(|| caps[0].to_string())
        })
        .to_string();
    // ${NAME}
    let re_plain = regex::Regex::new(r"\$\{([A-Za-z_][A-Za-z0-9_]*)\}").expect("regex");
    out = re_plain
        .replace_all(&out, |caps: &regex::Captures| {
            let name = &caps[1];
            match env.get(name) {
                Some(v) => v.clone(),
                None => caps[0].to_string(),
            }
        })
        .to_string();
    out
}

fn substitute_env_refs(spec: &ServerSpec, env: &std::collections::BTreeMap<String, String>) -> ServerSpec {
    match spec {
        ServerSpec::Stdio { command, args, env: senv, cwd, enabled } => ServerSpec::Stdio {
            command: substitute_env_refs_in(command, env),
            args: args.iter().map(|a| substitute_env_refs_in(a, env)).collect(),
            env: senv.iter().map(|(k, v)| (k.clone(), substitute_env_refs_in(v, env))).collect(),
            cwd: cwd.clone(),
            enabled: *enabled,
        },
        ServerSpec::Http { url, headers, enabled } => ServerSpec::Http {
            url: substitute_env_refs_in(url, env),
            headers: headers.iter().map(|(k, v)| (k.clone(), substitute_env_refs_in(v, env))).collect(),
            enabled: *enabled,
        },
        ServerSpec::Sse { url, headers, enabled } => ServerSpec::Sse {
            url: substitute_env_refs_in(url, env),
            headers: headers.iter().map(|(k, v)| (k.clone(), substitute_env_refs_in(v, env))).collect(),
            enabled: *enabled,
        },
    }
}

/// 为体检准备实际可执行的 spec（真实密钥 / 解析环境变量引用）。
fn probe_spec_for(svc: &AppService, inst: &Instance, available: &BTreeSet<String>) -> ApiResult<(ServerSpec, u64)> {
    let state = svc.state_snapshot();
    let timeout = state.settings.health_timeout_sec;
    if inst.origin == "adopted" || inst.recipe_id.is_empty() {
        let spec = inst
            .custom_spec
            .clone()
            .ok_or_else(|| ApiError::new(ErrorCode::InvalidInput, "本地条目缺少配置内容"))?;
        return Ok((substitute_env_refs(&spec, &svc.host.env), timeout));
    }
    let recipe = svc
        .catalog
        .get(&inst.recipe_id)
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("配方已不存在：{}", inst.recipe_id)))?;
    let mut probe_inputs: Vec<InputValue> = Vec::new();
    for iv in &inst.inputs {
        if iv.mode == InputMode::FromEnv {
            let name = iv.value.trim();
            match svc.host.env_get(name) {
                Some(val) => probe_inputs.push(InputValue { key: iv.key.clone(), mode: InputMode::Plain, value: val.to_string() }),
                None => {
                    return Err(ApiError::new(ErrorCode::EnvMissing, format!("系统环境变量 {name} 未设置，无法体检")).detail(json!({ "key": iv.key, "envVar": name })));
                }
            }
        } else {
            probe_inputs.push(iv.clone());
        }
    }
    let home = svc.host.home.to_string_lossy().to_string();
    let ctx = ResolveCtx {
        host: &svc.host,
        workspace: &home,
        available_runtimes: available,
        env_ref_syntax: None,
        variant_id: inst.variant_id.as_deref(),
    };
    let resolved = resolve_for_target(recipe, &probe_inputs, &ctx)?;
    Ok((resolved.spec, timeout.max(resolved.timeout_sec)))
}

fn error_health(instance_id: &str, message: String) -> HealthResult {
    HealthResult {
        instance_id: instance_id.to_string(),
        target: String::new(),
        status: "error".into(),
        latency_ms: 0,
        server_info: None,
        protocol_version: None,
        tools: vec![],
        warning: None,
        error: Some(message),
        checked_at: now_ms(),
    }
}

async fn cmd_health_check(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let instance_id = req_str(args, "instanceId")?;
    let state = svc.state_snapshot();
    let inst = state
        .instances
        .iter()
        .find(|i| i.id == instance_id)
        .cloned()
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "实例不存在"))?;
    let (_, available) = svc.runtimes();
    let (spec, timeout) = probe_spec_for(svc, &inst, &available)?;
    let result = health::probe(&instance_id, &spec, timeout, &svc.host).await;
    if let Ok(mut guard) = svc.health.lock() {
        guard.insert(instance_id.clone(), result.clone());
    }
    svc.emit("health_changed", json!({ "instanceId": instance_id }));
    serde_json::to_value(result).map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))
}

async fn run_all_health(svc: &AppService) -> Vec<HealthResult> {
    let state = svc.state_snapshot();
    let (_, available) = svc.runtimes();
    let mut jobs: Vec<(String, Result<(ServerSpec, u64), ApiError>)> = Vec::new();
    for inst in &state.instances {
        jobs.push((inst.id.clone(), probe_spec_for(svc, inst, &available)));
    }
    let futs = jobs.iter().map(|(id, spec_res)| {
        let id = id.clone();
        async move {
            match spec_res {
                Ok((spec, timeout)) => health::probe(&id, spec, *timeout, &svc.host).await,
                Err(e) => error_health(&id, format!("{}：{}", match e.code {
                    ErrorCode::EnvMissing => "缺少凭据",
                    _ => "无法解析配置",
                }, e.message)),
            }
        }
    });
    let results: Vec<HealthResult> = futures_util::future::join_all(futs).await;
    if let Ok(mut guard) = svc.health.lock() {
        for r in &results {
            guard.insert(r.instance_id.clone(), r.clone());
        }
    }
    svc.emit("health_changed", json!({}));
    results
}

async fn cmd_health_check_all(svc: &AppService) -> ApiResult<Value> {
    let results = run_all_health(svc).await;
    Ok(json!({ "results": results, "checkedAt": now_ms() }))
}

async fn cmd_doctor_run(svc: &AppService) -> ApiResult<Value> {
    let (runtimes, _) = svc.runtimes();
    let results = run_all_health(svc).await;
    let ok = results.iter().filter(|r| r.status == "ok").count();
    let failed = results.len() - ok;
    let state = svc.state_snapshot();
    Ok(json!({
        "runtimes": runtimes,
        "results": results,
        "checkedAt": now_ms(),
        "summary": { "total": results.len(), "ok": ok, "error": failed },
        "bindings": state.bindings.len(),
        "instances": state.instances.len(),
    }))
}
