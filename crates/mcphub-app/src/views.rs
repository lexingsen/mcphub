use crate::service::*;
use crate::state::*;
use mcphub_adapters::{self as adapters, EntryInfo, Scope};
use mcphub_core::{ServerSpec, CATEGORIES, RISK_LABELS, TRUST_LEVELS};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

pub fn labels() -> Value {
    let map = |pairs: &[(&str, &str)]| -> Value {
        let mut m = Map::new();
        for (k, v) in pairs {
            m.insert((*k).to_string(), Value::String((*v).to_string()));
        }
        Value::Object(m)
    };
    json!({
        "categories": map(CATEGORIES),
        "risks": map(RISK_LABELS),
        "trusts": map(TRUST_LEVELS),
    })
}

pub fn agent_views(svc: &AppService, state: &StateData) -> Vec<Value> {
    let mut out = Vec::new();
    for def in adapters::defs() {
        let mut v = def.to_json();
        let user_col = column_id(def.id, Scope::User, None);
        let user_path = svc.effective_path(state, def.id, Scope::User, None).ok();
        let override_path = state.path_overrides.get(&user_col).cloned();
        let detected = adapters::is_detected(def.id, &svc.host)
            || user_path.as_ref().map(|p| p.exists()).unwrap_or(false);
        if let Some(obj) = v.as_object_mut() {
            obj.insert("scopes".into(), json!(def.scopes().iter().map(|s| s.as_str()).collect::<Vec<_>>()));
            obj.insert("userPath".into(), json!(user_path.as_ref().map(|p| p.to_string_lossy().to_string())));
            obj.insert("userPathOverride".into(), override_path.map(Value::String).unwrap_or(Value::Null));
            obj.insert("detected".into(), json!(detected));
            obj.insert("userColumnId".into(), json!(user_col));
        }
        out.push(v);
    }
    out
}

fn safe_spec_summary(spec: &ServerSpec) -> String {
    match spec {
        ServerSpec::Stdio { command, .. } => command.clone(),
        ServerSpec::Http { url, .. } | ServerSpec::Sse { url, .. } => url.clone(),
    }
}

pub fn instance_view(svc: &AppService, state: &StateData, inst: &Instance) -> Value {
    let recipe = svc.catalog.get(&inst.recipe_id).map(|r| {
        json!({
            "id": r.id,
            "ref": r.canonical_ref(),
            "name": r.name,
            "summary": r.summary,
            "icon": r.icon,
            "categories": r.categories,
            "trust": r.trust,
            "risk": r.risk,
            "deprecated": r.deprecated.is_some(),
        })
    });
    let inputs: Vec<Value> = inst.inputs.iter().map(|i| json!(i.view())).collect();
    let binding_count = state.bindings.iter().filter(|b| b.instance_id == inst.id).count();
    json!({
        "id": inst.id,
        "recipeId": inst.recipe_id,
        "recipeRef": inst.recipe_ref,
        "recipeVersion": inst.recipe_version,
        "name": inst.name,
        "serverKey": inst.server_key,
        "origin": if inst.origin.is_empty() { "market" } else { inst.origin.as_str() },
        "variantId": inst.variant_id,
        "notes": inst.notes,
        "inputs": inputs,
        "createdAt": inst.created_at,
        "updatedAt": inst.updated_at,
        "recipe": recipe,
        "customSpecSummary": inst.custom_spec.as_ref().map(safe_spec_summary),
        "bindingCount": binding_count,
    })
}

#[derive(Debug, Clone)]
pub struct Column {
    pub id: String,
    pub agent_id: String,
    pub agent_name: String,
    pub scope: Scope,
    pub workspace: Option<String>,
    pub path: String,
    pub file_exists: bool,
    pub detected: bool,
    pub overridden: bool,
}

pub fn columns(svc: &AppService, state: &StateData) -> Vec<Column> {
    let mut cols = Vec::new();
    for def in adapters::defs() {
        if !def.supports_user_scope {
            continue;
        }
        let cid = column_id(def.id, Scope::User, None);
        let path = svc.effective_path(state, def.id, Scope::User, None).ok();
        let file_exists = path.as_ref().map(|p| p.exists()).unwrap_or(false);
        let detected = adapters::is_detected(def.id, &svc.host) || file_exists;
        cols.push(Column {
            id: cid.clone(),
            agent_id: def.id.to_string(),
            agent_name: def.name.to_string(),
            scope: Scope::User,
            workspace: None,
            path: path.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
            file_exists,
            detected,
            overridden: state.path_overrides.contains_key(&cid),
        });
    }
    for ws in &state.workspaces {
        for def in adapters::defs() {
            if !def.supports_project_scope {
                continue;
            }
            let cid = column_id(def.id, Scope::Project, Some(ws));
            let path = svc.effective_path(state, def.id, Scope::Project, Some(ws)).ok();
            let file_exists = path.as_ref().map(|p| p.exists()).unwrap_or(false);
            cols.push(Column {
                id: cid.clone(),
                agent_id: def.id.to_string(),
                agent_name: def.name.to_string(),
                scope: Scope::Project,
                workspace: Some(ws.clone()),
                path: path.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
                file_exists,
                detected: file_exists,
                overridden: state.path_overrides.contains_key(&cid),
            });
        }
    }
    cols
}

pub fn column_json(c: &Column) -> Value {
    json!({
        "id": c.id,
        "agentId": c.agent_id,
        "agentName": c.agent_name,
        "scope": c.scope,
        "workspace": c.workspace,
        "path": c.path,
        "fileExists": c.file_exists,
        "detected": c.detected,
        "overridden": c.overridden,
        "label": target_label(&c.agent_name, c.scope, c.workspace.as_deref()),
    })
}

fn read_column(agent_id: &str, path: &str) -> Result<Vec<EntryInfo>, String> {
    let def = adapters::def(agent_id).ok_or_else(|| "未知 Agent".to_string())?;
    adapters::read_entries(def, std::path::Path::new(path)).map_err(|e| e.to_string())
}

pub fn build_matrix(svc: &AppService, state: &StateData) -> Value {
    let cols = columns(svc, state);
    let mut col_entries: std::collections::HashMap<String, Result<Vec<EntryInfo>, String>> = std::collections::HashMap::new();
    for c in &cols {
        col_entries.insert(c.id.clone(), read_column(&c.agent_id, &c.path));
    }

    let mut rows = Vec::new();
    for inst in &state.instances {
        let mut cells = Vec::new();
        for c in &cols {
            let binding = state
                .bindings
                .iter()
                .find(|b| b.instance_id == inst.id && b.agent_id == c.agent_id && b.scope == c.scope && b.workspace.as_deref() == c.workspace.as_deref());
            let cell = match binding {
                None => json!({ "columnId": c.id, "state": "none", "bindingId": Value::Null, "message": Value::Null }),
                Some(b) => {
                    let (st, msg): (&str, Option<String>) = match col_entries.get(&c.id) {
                        Some(Err(e)) => ("error", Some(e.clone())),
                        Some(Ok(entries)) => match entries.iter().find(|e| e.key == inst.server_key) {
                            None => ("missing", None),
                            Some(e) => {
                                if e.spec_hash.as_deref() == Some(b.written_hash.as_str()) {
                                    if b.enabled {
                                        ("synced", None)
                                    } else {
                                        ("disabled", None)
                                    }
                                } else {
                                    ("drift", None)
                                }
                            }
                        },
                        None => ("error", Some("目标列不可用".into())),
                    };
                    json!({ "columnId": c.id, "state": st, "bindingId": b.id, "message": msg })
                }
            };
            cells.push(cell);
        }
        rows.push(json!({ "instance": instance_view(svc, state, inst), "cells": cells }));
    }

    // 未纳管的已观察条目
    let mut observed = Vec::new();
    for c in &cols {
        if let Some(Ok(entries)) = col_entries.get(&c.id) {
            for e in entries {
                let managed = state.bindings.iter().any(|b| {
                    b.agent_id == c.agent_id
                        && b.scope == c.scope
                        && b.workspace.as_deref() == c.workspace.as_deref()
                        && state
                            .instances
                            .iter()
                            .find(|i| i.id == b.instance_id)
                            .map(|i| i.server_key == e.key)
                            .unwrap_or(false)
                });
                if managed {
                    continue;
                }
                let def = adapters::def(&c.agent_id);
                let _ = def;
                observed.push(json!({
                    "columnId": c.id,
                    "agentId": c.agent_id,
                    "agentName": c.agent_name,
                    "scope": c.scope,
                    "workspace": c.workspace,
                    "path": c.path,
                    "key": e.key,
                    "transport": e.transport,
                    "summary": e.summary,
                    "specHash": e.spec_hash,
                    "spec": e.spec,
                }));
            }
        }
    }

    json!({
        "columns": cols.iter().map(column_json).collect::<Vec<_>>(),
        "rows": rows,
        "observed": observed,
        "generatedAt": mcphub_core::now_ms(),
    })
}

pub fn observed_entries(svc: &AppService, state: &StateData) -> Vec<Value> {
    let cols = columns(svc, state);
    let mut out = Vec::new();
    for c in &cols {
        match read_column(&c.agent_id, &c.path) {
            Ok(entries) => {
                for e in entries {
                    let managed_by: Option<String> = state.bindings.iter().find_map(|b| {
                        let inst = state.instances.iter().find(|i| i.id == b.instance_id)?;
                        if b.agent_id == c.agent_id
                            && b.scope == c.scope
                            && b.workspace.as_deref() == c.workspace.as_deref()
                            && inst.server_key == e.key
                        {
                            Some(inst.id.clone())
                        } else {
                            None
                        }
                    });
                    out.push(json!({
                        "columnId": c.id,
                        "agentId": c.agent_id,
                        "agentName": c.agent_name,
                        "scope": c.scope,
                        "workspace": c.workspace,
                        "path": c.path,
                        "key": e.key,
                        "transport": e.transport,
                        "summary": e.summary,
                        "spec": e.spec,
                        "specHash": e.spec_hash,
                        "managed": managed_by.is_some(),
                        "instanceId": managed_by,
                    }));
                }
            }
            Err(_) => continue,
        }
    }
    out
}

pub fn warnings_for_recipe(recipe: &mcphub_core::Recipe, variant_missing: &[String]) -> Vec<Value> {
    let mut warnings = Vec::new();
    if recipe.trust.level == "community" {
        warnings.push(json!({
            "code": "trust.community",
            "level": "warn",
            "message": "社区配方：请确认来源可信后再分发。",
        }));
    }
    if recipe.risk.iter().any(|r| r == "secrets") {
        warnings.push(json!({
            "code": "risk.secrets",
            "level": "info",
            "message": "该配方需要凭据。选择「系统环境变量」时，密钥不会写入 Agent 配置文件。",
        }));
    }
    if !variant_missing.is_empty() {
        warnings.push(json!({
            "code": "runtime.missing",
            "level": "warn",
            "message": format!("当前变体依赖的运行时未检测到：{}。服务可能无法启动，可在「体检」页查看安装提示。", variant_missing.join("、")),
        }));
    }
    warnings
}

pub fn collect_unique(values: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for v in values {
        if seen.insert(v.clone()) {
            out.push(v);
        }
    }
    out
}
