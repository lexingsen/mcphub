use crate::service::*;
use crate::state::*;
use crate::views;
use mcphub_adapters::{self as adapters, Scope};
use mcphub_core::diff::{compact_diff, line_diff};
use mcphub_core::*;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetSpec {
    pub agent_id: String,
    pub scope: Scope,
    #[serde(default)]
    pub workspace: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ResolvedTarget {
    pub agent_id: String,
    pub scope: Scope,
    pub workspace: Option<String>,
}

fn validate_targets(svc: &AppService, specs: Vec<TargetSpec>) -> ApiResult<Vec<ResolvedTarget>> {
    let _ = svc;
    if specs.is_empty() {
        return Err(ApiError::new(ErrorCode::InvalidInput, "请至少选择一个分发目标"));
    }
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for s in specs {
        let def = adapters::def(&s.agent_id)
            .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("未知 Agent：{}", s.agent_id)))?;
        let workspace = match s.scope {
            Scope::User => {
                if !def.supports_user_scope {
                    return Err(ApiError::new(ErrorCode::UnsupportedScope, format!("{} 不支持用户级配置", def.name)));
                }
                None
            }
            Scope::Project => {
                if !def.supports_project_scope {
                    return Err(ApiError::new(ErrorCode::UnsupportedScope, format!("{} 不支持项目级配置", def.name)));
                }
                let ws = s.workspace.unwrap_or_default().trim().to_string();
                if ws.is_empty() {
                    return Err(ApiError::new(ErrorCode::InvalidInput, format!("{} 的项目级配置需要指定工作区目录", def.name)));
                }
                let ws = normalize_workspace(&ws);
                if !std::path::Path::new(&ws).is_dir() {
                    return Err(ApiError::new(ErrorCode::InvalidInput, format!("工作区目录不存在：{ws}")));
                }
                Some(ws)
            }
        };
        let cid = column_id(&s.agent_id, s.scope, workspace.as_deref());
        if seen.insert(cid) {
            out.push(ResolvedTarget { agent_id: s.agent_id, scope: s.scope, workspace });
        }
    }
    Ok(out)
}

fn redact_value(v: &mut Value, secrets: &[String]) {
    match v {
        Value::String(s) => {
            if !secrets.is_empty() {
                *s = redact(s, secrets);
            }
        }
        Value::Array(arr) => arr.iter_mut().for_each(|x| redact_value(x, secrets)),
        Value::Object(map) => map.values_mut().for_each(|x| redact_value(x, secrets)),
        _ => {}
    }
}

/// 生成用于预览展示的脱敏 spec（密钥子串在任意字段中都会被替换为掩码）。
fn masked_spec_json(spec: &ServerSpec, secrets: &[String]) -> Value {
    let masked = mask_spec(spec, secrets);
    let mut v = serde_json::to_value(&masked).unwrap_or(Value::Null);
    redact_value(&mut v, secrets);
    v
}

fn target_json(
    t: &ResolvedTarget,
    def: &adapters::AgentDef,
    path: &str,
    action: &str,
    changed: bool,
    existed: bool,
    supported: bool,
    diff: Value,
    spec_preview: Value,
    error: Value,
) -> Value {
    json!({
        "agentId": t.agent_id,
        "agentName": def.name,
        "scope": t.scope,
        "workspace": t.workspace,
        "columnId": column_id(&t.agent_id, t.scope, t.workspace.as_deref()),
        "label": target_label(def.name, t.scope, t.workspace.as_deref()),
        "path": path,
        "action": action,
        "changed": changed,
        "existed": existed,
        "supported": supported,
        "diff": diff,
        "specPreview": spec_preview,
        "error": error,
    })
}

pub fn distribution_preview(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let state = svc.lock_state();
    let available = svc.available_runtimes();
    let instance_id_arg = opt_str(args, "instanceId");
    let existing: Option<Instance> = match &instance_id_arg {
        Some(id) => Some(
            state
                .instances
                .iter()
                .find(|i| &i.id == id)
                .cloned()
                .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "实例不存在"))?,
        ),
        None => None,
    };
    let target_specs: Vec<TargetSpec> = match args.get("targets") {
        Some(v) if !v.is_null() => serde_json::from_value(v.clone())
            .map_err(|e| ApiError::new(ErrorCode::InvalidInput, format!("targets 格式错误：{e}")))?,
        _ => vec![],
    };
    let targets = validate_targets(svc, target_specs)?;
    let mut inputs: Vec<InputValue> = match args.get("inputs") {
        Some(v) if !v.is_null() => serde_json::from_value(v.clone())
            .map_err(|e| ApiError::new(ErrorCode::InvalidInput, format!("inputs 格式错误：{e}")))?,
        _ => existing.as_ref().map(|i| i.inputs.clone()).unwrap_or_default(),
    };
    // 编辑已有实例时，密钥字段不会回传给前端；留空的 secret 输入沿用已保存的值。
    if let Some(ex) = &existing {
        for iv in inputs.iter_mut() {
            if iv.mode == InputMode::Secret && iv.value.is_empty() {
                if let Some(old) = ex.inputs.iter().find(|o| o.key == iv.key && o.mode == InputMode::Secret && !o.value.is_empty()) {
                    iv.value = old.value.clone();
                }
            }
        }
    }

    let is_adopted = existing.as_ref().map(|i| i.origin == "adopted" || i.recipe_id.is_empty()).unwrap_or(false);
    let recipe_opt: Option<&Recipe>;
    let custom_spec: Option<ServerSpec>;
    let recipe_id: String;
    let recipe_ref: String;
    let recipe_version: String;
    let variant_id: Option<String>;
    let variant_label: Option<String>;
    let transport: String;

    if is_adopted {
        let inst = existing.as_ref().unwrap();
        let spec = inst
            .custom_spec
            .clone()
            .ok_or_else(|| ApiError::new(ErrorCode::InvalidInput, "本地条目缺少配置内容"))?;
        recipe_opt = None;
        custom_spec = Some(spec.clone());
        recipe_id = String::new();
        recipe_ref = "local".into();
        recipe_version = String::new();
        variant_id = Some("local".into());
        variant_label = Some("本地条目".into());
        transport = spec.transport().to_string();
    } else {
        let rid = opt_str(args, "recipeId")
            .or_else(|| existing.as_ref().map(|i| i.recipe_id.clone()))
            .ok_or_else(|| ApiError::new(ErrorCode::InvalidInput, "缺少必填参数 recipeId"))?;
        let recipe = svc
            .catalog
            .get(&rid)
            .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("配方不存在：{rid}")))?;
        let variant_id_arg = opt_str(args, "variantId").or_else(|| existing.as_ref().and_then(|i| i.variant_id.clone()));
        let variant = select_variant(recipe, &svc.host, &available, variant_id_arg.as_deref())?;
        recipe_opt = Some(recipe);
        custom_spec = None;
        recipe_id = recipe.id.clone();
        recipe_ref = recipe.canonical_ref();
        recipe_version = recipe.version.clone();
        variant_id = Some(variant.id.clone());
        variant_label = variant.label.clone().or_else(|| Some(variant.id.clone()));
        transport = variant.transport.clone();
    }

    let name = opt_str(args, "name")
        .or_else(|| existing.as_ref().map(|i| i.name.clone()))
        .or_else(|| recipe_opt.map(|r| r.name.clone()))
        .or_else(|| existing.as_ref().map(|i| i.name.clone()))
        .unwrap_or_else(|| "未命名实例".into());
    let server_key = opt_str(args, "serverKey")
        .or_else(|| existing.as_ref().map(|i| i.server_key.clone()))
        .or_else(|| recipe_opt.map(|r| r.default_server_key()))
        .unwrap_or_else(|| "server".into());
    adapters::validate_key(&server_key).map_err(map_adapter_err)?;

    // 键名冲突检查：同一目标上已被其他实例占用
    for t in &targets {
        for b in &state.bindings {
            if b.agent_id != t.agent_id || b.scope != t.scope || b.workspace.as_deref() != t.workspace.as_deref() {
                continue;
            }
            if let Some(oi) = state.instances.iter().find(|i| i.id == b.instance_id) {
                let is_self = existing.as_ref().map(|e| e.id == oi.id).unwrap_or(false);
                if !is_self && oi.server_key == server_key {
                    return Err(ApiError::new(
                        ErrorCode::ServerKeyConflict,
                        format!(
                            "服务器键名「{server_key}」已被实例「{}」占用（{}）",
                            oi.name,
                            target_label(&AppService::agent_name(&t.agent_id), t.scope, t.workspace.as_deref())
                        ),
                    )
                    .detail(json!({ "serverKey": server_key, "conflictInstanceId": oi.id, "conflictInstanceName": oi.name }))
                    .action(Action::with_value("rename_key", "换一个键名", format!("{server_key}-2"))));
                }
            }
        }
    }

    // 预检警告
    let mut warnings: Vec<Value> = Vec::new();
    if let Some(recipe) = recipe_opt {
        let missing: Vec<String> = recipe
            .variants
            .iter()
            .find(|v| Some(&v.id) == variant_id.as_ref())
            .map(|v| {
                v.requires
                    .iter()
                    .filter(|r| r.kind == "runtime")
                    .filter_map(|r| r.name.clone())
                    .filter(|n| !available.contains(n))
                    .collect()
            })
            .unwrap_or_default();
        warnings.extend(views::warnings_for_recipe(recipe, &missing));
    }
    if let Some(inst) = &existing {
        let new_cols: std::collections::BTreeSet<String> =
            targets.iter().map(|t| column_id(&t.agent_id, t.scope, t.workspace.as_deref())).collect();
        let left_out = state
            .bindings
            .iter()
            .filter(|b| b.instance_id == inst.id)
            .filter(|b| !new_cols.contains(&column_id(&b.agent_id, b.scope, b.workspace.as_deref())))
            .count();
        if left_out > 0 {
            warnings.push(json!({
                "code": "targets.partial",
                "level": "info",
                "message": format!("有 {left_out} 个此前已绑定的目标未包含在本次分发中，将保持原状。"),
            }));
        }
    }

    let mut plan_targets: Vec<PlanTarget> = Vec::new();
    let mut target_views: Vec<Value> = Vec::new();
    let mut has_changes = false;
    let mut first_masked: Option<Value> = None;

    for t in &targets {
        let def = adapters::def(&t.agent_id).expect("target agent validated");
        let path = svc.effective_path(&state, &t.agent_id, t.scope, t.workspace.as_deref())?;
        let path_str = path.to_string_lossy().to_string();

        let resolved: Result<(ServerSpec, Vec<String>), ApiError> = if let Some(spec) = &custom_spec {
            Ok((spec.clone(), vec![]))
        } else if let Some(recipe) = recipe_opt {
            let ws_ctx = match t.scope {
                Scope::Project => t.workspace.clone().unwrap_or_default(),
                Scope::User => svc.host.home.to_string_lossy().to_string(),
            };
            let ctx = ResolveCtx {
                host: &svc.host,
                workspace: &ws_ctx,
                available_runtimes: &available,
                env_ref_syntax: def.env_ref_syntax,
                variant_id: variant_id.as_deref(),
            };
            resolve_for_target(recipe, &inputs, &ctx).map(|r| (r.spec, r.secrets))
        } else {
            Err(ApiError::new(ErrorCode::Internal, "内部错误：缺少配方与配置"))
        };

        match resolved {
            Err(e) => {
                let existed = path.exists();
                plan_targets.push(PlanTarget {
                    agent_id: t.agent_id.clone(),
                    scope: t.scope,
                    workspace: t.workspace.clone(),
                    path: path.clone(),
                    before_hash: None,
                    resolved: None,
                    normalized: None,
                    error: Some(e.clone()),
                    changed: false,
                    existed,
                    secrets: vec![],
                });
                target_views.push(target_json(t, def, &path_str, "error", false, existed, false, json!([]), Value::Null, json!(e)));
            }
            Ok((spec, secrets)) => {
                let masked = masked_spec_json(&spec, &secrets);
                if first_masked.is_none() {
                    first_masked = Some(masked.clone());
                }
                match adapters::plan_upsert(def, &path, &server_key, &spec) {
                    Ok(plan) => {
                        let mut diff = compact_diff(line_diff(plan.before.as_deref(), &plan.after), 3);
                        for line in diff.iter_mut() {
                            if !secrets.is_empty() {
                                line.text = redact(&line.text, &secrets);
                            }
                        }
                        let action = if !plan.existed {
                            "create"
                        } else if plan.changed {
                            "update"
                        } else {
                            "noop"
                        };
                        if plan.changed {
                            has_changes = true;
                        }
                        let normalized = adapters::normalize_spec(def, &spec);
                        let before_hash = plan.before.as_deref().map(AppService::sha256_hex);
                        plan_targets.push(PlanTarget {
                            agent_id: t.agent_id.clone(),
                            scope: t.scope,
                            workspace: t.workspace.clone(),
                            path: path.clone(),
                            before_hash,
                            resolved: Some(spec),
                            normalized: Some(normalized),
                            error: None,
                            changed: plan.changed,
                            existed: plan.existed,
                            secrets,
                        });
                        target_views.push(target_json(
                            t,
                            def,
                            &path_str,
                            action,
                            plan.changed,
                            plan.existed,
                            true,
                            json!(diff),
                            masked.clone(),
                            Value::Null,
                        ));
                    }
                    Err(e) => {
                        let err = map_adapter_err(e);
                        let existed = path.exists();
                        plan_targets.push(PlanTarget {
                            agent_id: t.agent_id.clone(),
                            scope: t.scope,
                            workspace: t.workspace.clone(),
                            path: path.clone(),
                            before_hash: None,
                            resolved: Some(spec),
                            normalized: None,
                            error: Some(err.clone()),
                            changed: false,
                            existed,
                            secrets,
                        });
                        target_views.push(target_json(t, def, &path_str, "error", false, existed, false, json!([]), masked, json!(err)));
                    }
                }
            }
        }
    }

    let plan_id = uuid::Uuid::new_v4().to_string();
    let expires_at = now_ms() + 10 * 60 * 1000;
    let plan = Plan {
        id: plan_id.clone(),
        expires_at,
        recipe_id: recipe_id.clone(),
        recipe_ref: recipe_ref.clone(),
        recipe_version: recipe_version.clone(),
        variant_id: variant_id.clone(),
        instance_id: existing.as_ref().map(|i| i.id.clone()),
        name: name.clone(),
        server_key: server_key.clone(),
        inputs: inputs.clone(),
        custom_spec: custom_spec.clone(),
        targets: plan_targets,
    };
    svc.put_plan(plan);

    Ok(json!({
        "planId": plan_id,
        "expiresAt": expires_at,
        "recipe": { "id": recipe_id, "ref": recipe_ref, "version": recipe_version, "name": name },
        "variant": { "id": variant_id, "label": variant_label, "transport": transport },
        "serverKey": server_key,
        "name": name,
        "instanceId": existing.as_ref().map(|i| i.id.clone()),
        "maskedSpec": first_masked,
        "warnings": warnings,
        "targets": target_views,
        "hasChanges": has_changes,
    }))
}

pub fn distribution_apply(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let plan_id = req_str(args, "planId")?;
    let plan = svc.take_plan(&plan_id)?;
    let mut state = svc.lock_state();
    let now = now_ts();
    let instance_id = plan.instance_id.clone().unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let existing_idx = state.instances.iter().position(|i| i.id == instance_id);
    let mut results: Vec<Value> = Vec::new();
    let mut ok_count = 0usize;
    let mut fail_count = 0usize;
    let mut snapshots_made = false;

    for t in &plan.targets {
        let def = match adapters::def(&t.agent_id) {
            Some(d) => d,
            None => {
                fail_count += 1;
                results.push(json!({
                    "agentId": t.agent_id, "agentName": t.agent_id, "scope": t.scope, "workspace": t.workspace,
                    "columnId": column_id(&t.agent_id, t.scope, t.workspace.as_deref()),
                    "label": t.agent_id, "path": t.path.to_string_lossy(),
                    "status": "error", "changed": false, "snapshotId": Value::Null,
                    "error": ApiError::new(ErrorCode::NotFound, "未知 Agent"),
                }));
                continue;
            }
        };
        let label = target_label(def.name, t.scope, t.workspace.as_deref());
        let path_str = t.path.to_string_lossy().to_string();
        let mut push_err = |err: ApiError| {
            fail_count += 1;
            results.push(json!({
                "agentId": t.agent_id, "agentName": def.name, "scope": t.scope, "workspace": t.workspace,
                "columnId": column_id(&t.agent_id, t.scope, t.workspace.as_deref()),
                "label": label, "path": path_str,
                "status": "error", "changed": false, "snapshotId": Value::Null,
                "error": err,
            }));
        };
        if let Some(err) = &t.error {
            push_err(err.clone());
            continue;
        }
        let Some(spec) = &t.resolved else {
            push_err(ApiError::new(ErrorCode::Internal, "内部错误：计划缺少解析结果"));
            continue;
        };
        // 冲突复查
        let conflict = state.bindings.iter().any(|b| {
            b.agent_id == t.agent_id
                && b.scope == t.scope
                && b.workspace.as_deref() == t.workspace.as_deref()
                && b.instance_id != instance_id
                && state.instances.iter().find(|i| i.id == b.instance_id).map(|i| i.server_key == plan.server_key).unwrap_or(false)
        });
        if conflict {
            push_err(ApiError::new(ErrorCode::ServerKeyConflict, format!("服务器键名「{}」已被其他实例占用", plan.server_key)));
            continue;
        }
        // 预览后文件是否被改动
        let current = std::fs::read_to_string(&t.path).ok();
        let current_hash = current.as_deref().map(AppService::sha256_hex);
        if current_hash != t.before_hash {
            push_err(
                ApiError::new(ErrorCode::FileChanged, "配置文件在预览后被修改，请重新预览")
                    .detail(json!({ "path": path_str })),
            );
            continue;
        }
        match adapters::plan_upsert(def, &t.path, &plan.server_key, spec) {
            Ok(edit) => {
                let mut snapshot_id: Option<String> = None;
                if edit.changed {
                    if let Some(before) = &edit.before {
                        match svc.create_snapshot(
                            &mut state,
                            &t.path,
                            before,
                            &t.agent_id,
                            t.scope,
                            t.workspace.as_deref(),
                            "apply",
                            Some(&instance_id),
                        ) {
                            Ok(meta) => {
                                snapshot_id = Some(meta.id);
                                snapshots_made = true;
                            }
                            Err(e) => {
                                push_err(e);
                                continue;
                            }
                        }
                    }
                    if let Err(e) = mcphub_fs::atomic_write(&t.path, edit.after.as_bytes()) {
                        push_err(io_err(e));
                        continue;
                    }
                }
                let normalized = adapters::normalize_spec(def, spec);
                let hash = normalized.semantic_hash();
                if let Some(b) = state.bindings.iter_mut().find(|b| {
                    b.instance_id == instance_id
                        && b.agent_id == t.agent_id
                        && b.scope == t.scope
                        && b.workspace.as_deref() == t.workspace.as_deref()
                }) {
                    b.enabled = true;
                    b.written_spec = normalized;
                    b.written_hash = hash;
                    b.updated_at = now;
                    b.last_applied_at = now;
                } else {
                    state.bindings.push(Binding {
                        id: uuid::Uuid::new_v4().to_string(),
                        instance_id: instance_id.clone(),
                        agent_id: t.agent_id.clone(),
                        scope: t.scope,
                        workspace: t.workspace.clone(),
                        enabled: true,
                        written_spec: normalized,
                        written_hash: hash,
                        created_at: now,
                        updated_at: now,
                        last_applied_at: now,
                    });
                }
                if t.scope == Scope::Project {
                    if let Some(ws) = &t.workspace {
                        if !state.workspaces.contains(ws) {
                            state.workspaces.push(ws.clone());
                        }
                    }
                }
                let status = if edit.changed {
                    if edit.existed {
                        "updated"
                    } else {
                        "created"
                    }
                } else {
                    "noop"
                };
                ok_count += 1;
                results.push(json!({
                    "agentId": t.agent_id, "agentName": def.name, "scope": t.scope, "workspace": t.workspace,
                    "columnId": column_id(&t.agent_id, t.scope, t.workspace.as_deref()),
                    "label": label, "path": path_str,
                    "status": status, "changed": edit.changed, "snapshotId": snapshot_id, "error": Value::Null,
                }));
            }
            Err(e) => push_err(map_adapter_err(e)),
        }
    }

    let mut instance_saved = false;
    if ok_count > 0 {
        if let Some(idx) = existing_idx {
            let inst = &mut state.instances[idx];
            inst.name = plan.name.clone();
            inst.server_key = plan.server_key.clone();
            inst.updated_at = now;
            if plan.custom_spec.is_none() {
                inst.recipe_id = plan.recipe_id.clone();
                inst.recipe_ref = plan.recipe_ref.clone();
                inst.recipe_version = plan.recipe_version.clone();
                inst.variant_id = plan.variant_id.clone();
                inst.inputs = plan.inputs.clone();
            }
        } else {
            let origin = if plan.custom_spec.is_some() { "adopted" } else { "market" };
            state.instances.push(Instance {
                id: instance_id.clone(),
                recipe_id: plan.recipe_id.clone(),
                recipe_ref: plan.recipe_ref.clone(),
                recipe_version: plan.recipe_version.clone(),
                name: plan.name.clone(),
                server_key: plan.server_key.clone(),
                inputs: plan.inputs.clone(),
                custom_spec: plan.custom_spec.clone(),
                variant_id: plan.variant_id.clone(),
                origin: origin.into(),
                notes: String::new(),
                created_at: now,
                updated_at: now,
            });
        }
        instance_saved = true;
    }
    svc.push_audit(
        &mut state,
        "apply",
        format!("分发 {}", plan.name),
        format!("成功 {ok_count} 个目标，失败 {fail_count} 个目标"),
        fail_count == 0,
        Some(&instance_id),
        None,
        None,
    );
    svc.save_state(&state)?;
    if ok_count > 0 {
        svc.emit("instances_changed", json!({ "instanceId": instance_id }));
        svc.emit("bindings_changed", json!({ "instanceId": instance_id }));
    }
    if snapshots_made {
        svc.emit("snapshots_changed", json!({}));
    }
    let view = if instance_saved {
        state.instances.iter().find(|i| i.id == instance_id).map(|i| views::instance_view(svc, &state, i))
    } else {
        None
    };
    Ok(json!({
        "planId": plan_id,
        "instanceId": if instance_saved { Some(instance_id) } else { None },
        "instance": view,
        "results": results,
        "okCount": ok_count,
        "failCount": fail_count,
    }))
}

pub fn bindings_set_enabled(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let binding_id = req_str(args, "bindingId")?;
    let enabled = args
        .get("enabled")
        .and_then(|v| v.as_bool())
        .ok_or_else(|| ApiError::new(ErrorCode::InvalidInput, "缺少必填参数 enabled"))?;
    let mut state = svc.lock_state();
    let b = state
        .bindings
        .iter()
        .find(|b| b.id == binding_id)
        .cloned()
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "绑定不存在"))?;
    let inst = state
        .instances
        .iter()
        .find(|i| i.id == b.instance_id)
        .cloned()
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "实例不存在"))?;
    let def = adapters::def(&b.agent_id).ok_or_else(|| ApiError::new(ErrorCode::NotFound, "未知 Agent"))?;
    if !def.supports_disable {
        return Err(ApiError::new(
            ErrorCode::InvalidInput,
            format!("{} 的配置不支持就地禁用服务器，请改用「移除」或「卸载」。", def.name),
        ));
    }
    let path = svc.effective_path(&state, &b.agent_id, b.scope, b.workspace.as_deref())?;
    let mut spec = b.written_spec.clone();
    spec.set_enabled(Some(enabled));
    let edit = adapters::plan_upsert(def, &path, &inst.server_key, &spec).map_err(map_adapter_err)?;
    let now = now_ts();
    if edit.changed {
        if let Some(before) = &edit.before {
            svc.create_snapshot(&mut state, &path, before, &b.agent_id, b.scope, b.workspace.as_deref(), "toggle", Some(&inst.id))?;
        }
        mcphub_fs::atomic_write(&path, edit.after.as_bytes()).map_err(io_err)?;
    }
    let normalized = adapters::normalize_spec(def, &spec);
    let hash = normalized.semantic_hash();
    if let Some(bm) = state.bindings.iter_mut().find(|x| x.id == binding_id) {
        bm.enabled = enabled;
        bm.written_spec = normalized;
        bm.written_hash = hash;
        bm.updated_at = now;
    }
    svc.push_audit(
        &mut state,
        "toggle",
        format!("{} {}", if enabled { "启用" } else { "禁用" } , inst.name),
        format!("{}（{}）", inst.server_key, target_label(def.name, b.scope, b.workspace.as_deref())),
        true,
        Some(&inst.id),
        Some(&b.agent_id),
        Some(&path),
    );
    svc.save_state(&state)?;
    svc.emit("bindings_changed", json!({ "bindingId": binding_id }));
    if edit.changed {
        svc.emit("snapshots_changed", json!({}));
    }
    Ok(json!({ "bindingId": binding_id, "enabled": enabled, "changed": edit.changed, "state": if enabled { "synced" } else { "disabled" } }))
}

fn remove_binding_entry(svc: &AppService, state: &mut StateData, b: &Binding, inst: &Instance, reason: &str) -> ApiResult<Value> {
    let def = adapters::def(&b.agent_id).ok_or_else(|| ApiError::new(ErrorCode::NotFound, "未知 Agent"))?;
    let path = svc.effective_path(state, &b.agent_id, b.scope, b.workspace.as_deref())?;
    let mut removed = false;
    let mut snapshot_id: Option<String> = None;
    if path.exists() {
        match adapters::plan_remove(def, &path, &inst.server_key) {
            Ok(plan) => {
                if plan.changed {
                    if let Some(before) = &plan.before {
                        let meta = svc.create_snapshot(state, &path, before, &b.agent_id, b.scope, b.workspace.as_deref(), reason, Some(&inst.id))?;
                        snapshot_id = Some(meta.id);
                    }
                    mcphub_fs::atomic_write(&path, plan.after.as_bytes()).map_err(io_err)?;
                    removed = true;
                }
            }
            Err(e) => {
                return Ok(json!({
                    "agentId": b.agent_id, "agentName": def.name, "scope": b.scope, "workspace": b.workspace,
                    "label": target_label(def.name, b.scope, b.workspace.as_deref()), "path": path.to_string_lossy(),
                    "status": "error", "removed": false, "snapshotId": Value::Null, "error": map_adapter_err(e),
                }));
            }
        }
    }
    Ok(json!({
        "agentId": b.agent_id, "agentName": def.name, "scope": b.scope, "workspace": b.workspace,
        "label": target_label(def.name, b.scope, b.workspace.as_deref()), "path": path.to_string_lossy(),
        "status": if removed { "removed" } else { "noop" }, "removed": removed, "snapshotId": snapshot_id, "error": Value::Null,
    }))
}

pub fn bindings_remove(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let binding_id = req_str(args, "bindingId")?;
    let mut state = svc.lock_state();
    let b = state
        .bindings
        .iter()
        .find(|b| b.id == binding_id)
        .cloned()
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "绑定不存在"))?;
    let inst = state
        .instances
        .iter()
        .find(|i| i.id == b.instance_id)
        .cloned()
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "实例不存在"))?;
    let result = remove_binding_entry(svc, &mut state, &b, &inst, "apply")?;
    let had_error = !result["error"].is_null();
    if had_error {
        return Ok(json!({ "bindingId": binding_id, "result": result, "removed": false }));
    }
    state.bindings.retain(|x| x.id != binding_id);
    let now = now_ts();
    if let Some(im) = state.instances.iter_mut().find(|i| i.id == inst.id) {
        im.updated_at = now;
    }
    svc.push_audit(
        &mut state,
        "remove",
        format!("移除 {}", inst.name),
        target_label(&AppService::agent_name(&b.agent_id), b.scope, b.workspace.as_deref()),
        true,
        Some(&inst.id),
        Some(&b.agent_id),
        None,
    );
    svc.save_state(&state)?;
    svc.emit("bindings_changed", json!({ "bindingId": binding_id }));
    svc.emit("snapshots_changed", json!({}));
    Ok(json!({ "bindingId": binding_id, "result": result, "removed": true }))
}

pub fn instances_uninstall(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let instance_id = req_str(args, "instanceId")?;
    let mut state = svc.lock_state();
    let inst = state
        .instances
        .iter()
        .find(|i| i.id == instance_id)
        .cloned()
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "实例不存在"))?;
    let bindings: Vec<Binding> = state.bindings.iter().filter(|b| b.instance_id == instance_id).cloned().collect();
    let mut results = Vec::new();
    let mut failed_bindings = Vec::new();
    let mut ok = 0usize;
    for b in &bindings {
        let r = remove_binding_entry(svc, &mut state, b, &inst, "uninstall")?;
        if r["error"].is_null() {
            ok += 1;
        } else {
            failed_bindings.push(b.id.clone());
        }
        results.push(r);
    }
    state.bindings.retain(|b| b.instance_id != instance_id || failed_bindings.contains(&b.id));
    // 若同一 (agent, target, key) 已无绑定条目移除失败，则清理实例
    if failed_bindings.is_empty() {
        state.instances.retain(|i| i.id != instance_id);
    }
    // 清理不再被任何项目级绑定引用的工作区
    let still_used: std::collections::BTreeSet<String> = state
        .bindings
        .iter()
        .filter(|b| b.scope == Scope::Project)
        .filter_map(|b| b.workspace.clone())
        .collect();
    state.workspaces.retain(|w| still_used.contains(w));
    let fail = failed_bindings.len();
    svc.push_audit(
        &mut state,
        "uninstall",
        format!("卸载 {}", inst.name),
        format!("移除 {ok} 个目标{}", if fail > 0 { format!("，{fail} 个失败") } else { String::new() }),
        fail == 0,
        Some(&instance_id),
        None,
        None,
    );
    svc.save_state(&state)?;
    svc.emit("instances_changed", json!({ "instanceId": instance_id }));
    svc.emit("bindings_changed", json!({ "instanceId": instance_id }));
    svc.emit("snapshots_changed", json!({}));
    Ok(json!({
        "instanceId": instance_id,
        "results": results,
        "removedCount": ok,
        "failedCount": fail,
        "instanceRemoved": failed_bindings.is_empty(),
    }))
}

pub fn drift_resolve(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let binding_id = req_str(args, "bindingId")?;
    let action = req_str(args, "action")?;
    let mut state = svc.lock_state();
    let b = state
        .bindings
        .iter()
        .find(|b| b.id == binding_id)
        .cloned()
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "绑定不存在"))?;
    let inst = state
        .instances
        .iter()
        .find(|i| i.id == b.instance_id)
        .cloned()
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "实例不存在"))?;
    let def = adapters::def(&b.agent_id).ok_or_else(|| ApiError::new(ErrorCode::NotFound, "未知 Agent"))?;
    let path = svc.effective_path(&state, &b.agent_id, b.scope, b.workspace.as_deref())?;
    let now = now_ts();
    match action.as_str() {
        "overwrite" => {
            let edit = adapters::plan_upsert(def, &path, &inst.server_key, &b.written_spec).map_err(map_adapter_err)?;
            let mut snapshot_id: Option<String> = None;
            if edit.changed {
                if let Some(before) = &edit.before {
                    snapshot_id = Some(svc.create_snapshot(&mut state, &path, before, &b.agent_id, b.scope, b.workspace.as_deref(), "drift_resolve", Some(&inst.id))?.id);
                }
                mcphub_fs::atomic_write(&path, edit.after.as_bytes()).map_err(io_err)?;
            }
            if let Some(bm) = state.bindings.iter_mut().find(|x| x.id == binding_id) {
                bm.updated_at = now;
                bm.last_applied_at = now;
                bm.enabled = b.written_spec.enabled().unwrap_or(b.enabled);
            }
            svc.push_audit(&mut state, "drift", format!("覆盖漂移：{}", inst.name), target_label(def.name, b.scope, b.workspace.as_deref()), true, Some(&inst.id), Some(&b.agent_id), Some(&path));
            svc.save_state(&state)?;
            svc.emit("bindings_changed", json!({ "bindingId": binding_id }));
            svc.emit("snapshots_changed", json!({}));
            Ok(json!({ "bindingId": binding_id, "action": "overwrite", "changed": edit.changed, "snapshotId": snapshot_id }))
        }
        "adopt" => {
            let entries = adapters::read_entries(def, &path).map_err(map_adapter_err)?;
            let entry = entries
                .iter()
                .find(|e| e.key == inst.server_key)
                .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "配置文件中已不存在该条目，无法采纳"))?;
            let spec = entry
                .spec
                .clone()
                .ok_or_else(|| ApiError::new(ErrorCode::ConfigUnsupportedLayout, "无法解析该条目的配置结构，无法采纳"))?;
            let normalized = adapters::normalize_spec(def, &spec);
            let hash = normalized.semantic_hash();
            if let Some(bm) = state.bindings.iter_mut().find(|x| x.id == binding_id) {
                bm.written_spec = normalized;
                bm.written_hash = hash;
                bm.enabled = spec.enabled().unwrap_or(true);
                bm.updated_at = now;
                bm.last_applied_at = now;
            }
            svc.push_audit(&mut state, "drift", format!("采纳漂移：{}", inst.name), target_label(def.name, b.scope, b.workspace.as_deref()), true, Some(&inst.id), Some(&b.agent_id), Some(&path));
            svc.save_state(&state)?;
            svc.emit("bindings_changed", json!({ "bindingId": binding_id }));
            Ok(json!({ "bindingId": binding_id, "action": "adopt", "state": "synced" }))
        }
        "unmanage" => {
            state.bindings.retain(|x| x.id != binding_id);
            svc.push_audit(&mut state, "drift", format!("取消纳管：{}", inst.name), "保留配置文件中的条目", true, Some(&inst.id), Some(&b.agent_id), Some(&path));
            svc.save_state(&state)?;
            svc.emit("bindings_changed", json!({ "bindingId": binding_id }));
            Ok(json!({ "bindingId": binding_id, "action": "unmanage" }))
        }
        other => Err(ApiError::new(ErrorCode::InvalidInput, format!("未知的漂移处理方式：{other}"))),
    }
}

pub fn adopt_observed(svc: &AppService, args: &Value) -> ApiResult<Value> {
    let agent_id = req_str(args, "agentId")?;
    let key = req_str(args, "key")?;
    let scope: Scope = match args.get("scope").and_then(|s| s.as_str()).unwrap_or("user") {
        "user" => Scope::User,
        "project" => Scope::Project,
        other => return Err(ApiError::new(ErrorCode::InvalidInput, format!("未知作用域：{other}"))),
    };
    let workspace = opt_str(args, "workspace").map(|w| normalize_workspace(&w));
    let def = adapters::def(&agent_id).ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("未知 Agent：{agent_id}")))?;
    let mut state = svc.lock_state();
    if scope == Scope::Project && workspace.is_none() {
        return Err(ApiError::new(ErrorCode::InvalidInput, "项目级条目需要 workspace"));
    }
    let path = svc.effective_path(&state, &agent_id, scope, workspace.as_deref())?;
    let entries = adapters::read_entries(def, &path).map_err(map_adapter_err)?;
    let entry = entries
        .iter()
        .find(|e| e.key == key)
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("配置文件中不存在条目 {key}")))?;
    let spec = entry
        .spec
        .clone()
        .ok_or_else(|| ApiError::new(ErrorCode::ConfigUnsupportedLayout, "该条目的结构无法解析，暂不支持纳管"))?;
    // 已被其他实例纳管？
    for b in &state.bindings {
        if b.agent_id == agent_id && b.scope == scope && b.workspace.as_deref() == workspace.as_deref() {
            if let Some(oi) = state.instances.iter().find(|i| i.id == b.instance_id) {
                if oi.server_key == key {
                    return Err(ApiError::new(ErrorCode::ServerKeyConflict, format!("条目 {key} 已被实例「{}」纳管", oi.name)));
                }
            }
        }
    }
    let now = now_ts();
    let normalized = adapters::normalize_spec(def, &spec);
    let hash = normalized.semantic_hash();
    let inst = Instance {
        id: uuid::Uuid::new_v4().to_string(),
        recipe_id: String::new(),
        recipe_ref: "local".into(),
        recipe_version: String::new(),
        name: key.clone(),
        server_key: key.clone(),
        inputs: vec![],
        custom_spec: Some(spec.clone()),
        variant_id: None,
        origin: "adopted".into(),
        notes: "从现有 Agent 配置纳管".into(),
        created_at: now,
        updated_at: now,
    };
    let binding_id = uuid::Uuid::new_v4().to_string();
    state.bindings.push(Binding {
        id: binding_id.clone(),
        instance_id: inst.id.clone(),
        agent_id: agent_id.clone(),
        scope,
        workspace: workspace.clone(),
        enabled: spec.enabled().unwrap_or(true),
        written_spec: normalized,
        written_hash: hash,
        created_at: now,
        updated_at: now,
        last_applied_at: now,
    });
    if scope == Scope::Project {
        if let Some(ws) = &workspace {
            if !state.workspaces.contains(ws) {
                state.workspaces.push(ws.clone());
            }
        }
    }
    let view = views::instance_view(svc, &state, &inst);
    state.instances.push(inst.clone());
    svc.push_audit(&mut state, "adopt_observed", format!("纳管 {}", key), target_label(def.name, scope, workspace.as_deref()), true, Some(&inst.id), Some(&agent_id), Some(&path));
    svc.save_state(&state)?;
    svc.emit("instances_changed", json!({ "instanceId": inst.id }));
    svc.emit("bindings_changed", json!({ "instanceId": inst.id }));
    Ok(json!({ "instance": view, "bindingId": binding_id }))
}
