use crate::error::{ApiError, ErrorCode};
use crate::model::{HostEnv, InputMode, InputValue, ServerSpec};
use crate::recipe::{InputDecl, Recipe, Variant};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone)]
pub struct ResolveCtx<'a> {
    pub host: &'a HostEnv,
    /// 项目级绑定为项目根；用户级为 home。
    pub workspace: &'a str,
    /// 已安装的运行时名称（node / uv / docker ...）。
    pub available_runtimes: &'a BTreeSet<String>,
    /// 适配器的环境变量引用语法模板，如 "${env:{name}}"；None 表示不支持引用。
    pub env_ref_syntax: Option<&'a str>,
    pub variant_id: Option<&'a str>,
}

#[derive(Debug, Clone)]
pub struct Resolved {
    pub spec: ServerSpec,
    pub secrets: Vec<String>,
    pub variant_id: String,
    pub transport: String,
    pub timeout_sec: u64,
}

pub fn select_variant<'a>(
    recipe: &'a Recipe,
    host: &HostEnv,
    available: &BTreeSet<String>,
    variant_id: Option<&str>,
) -> Result<&'a Variant, ApiError> {
    if let Some(id) = variant_id {
        let v = recipe
            .variants
            .iter()
            .find(|v| v.id == id)
            .ok_or_else(|| ApiError::new(ErrorCode::InvalidInput, format!("配方不存在变体 {id}")))?;
        if !platform_ok(v, &host.os, &host.arch) {
            return Err(ApiError::new(
                ErrorCode::NoVariantForPlatform,
                format!("变体 {id} 不支持当前平台 {}/{}", host.os, host.arch),
            ));
        }
        return Ok(v);
    }
    let mut candidates: Vec<&Variant> = recipe
        .variants
        .iter()
        .filter(|v| platform_ok(v, &host.os, &host.arch))
        .collect();
    if candidates.is_empty() {
        return Err(ApiError::new(
            ErrorCode::NoVariantForPlatform,
            format!("{} 没有适用于 {}/{} 的变体", recipe.name, host.os, host.arch),
        ));
    }
    // 运行时全部满足的优先；其次 requires 少的优先；再按声明顺序。
    let score = |v: &Variant| -> (u8, usize) {
        let missing = v
            .requires
            .iter()
            .filter(|r| r.kind == "runtime")
            .filter(|r| r.name.as_ref().map(|n| !available.contains(n)).unwrap_or(false))
            .count();
        (if missing == 0 { 0 } else { 1 }, missing)
    };
    candidates.sort_by_key(|v| score(v));
    Ok(candidates[0])
}

fn platform_ok(v: &Variant, os: &str, arch: &str) -> bool {
    v.platforms.os.iter().any(|o| o == os) && v.platforms.arch.iter().any(|a| a == arch)
}

/// 单目标解析：把配方 + 输入解析为规范化 IR。每个目标单独解析，
/// 因为 `from_env` 的环境变量引用语法可能因 Agent 而异。
pub fn resolve_for_target(recipe: &Recipe, inputs: &[InputValue], ctx: &ResolveCtx) -> Result<Resolved, ApiError> {
    let variant = select_variant(recipe, ctx.host, ctx.available_runtimes, ctx.variant_id)?;

    // 1. 校验输入并得到替换值
    let mut vars: BTreeMap<String, String> = BTreeMap::new();
    vars.insert("version".into(), recipe.version.clone());
    vars.insert("os".into(), ctx.host.os.clone());
    vars.insert("arch".into(), ctx.host.arch.clone());
    vars.insert("home".into(), ctx.host.home.to_string_lossy().to_string());
    vars.insert("workspace".into(), ctx.workspace.to_string());
    vars.insert("installDir".into(), String::new());

    let provided: BTreeMap<&str, &InputValue> = inputs.iter().map(|i| (i.key.as_str(), i)).collect();
    let mut secrets: Vec<String> = Vec::new();
    let mut used_keys: BTreeSet<String> = BTreeSet::new();

    for decl in &recipe.inputs {
        if !decl.applies(&variant.id) {
            continue;
        }
        let iv = provided.get(decl.key.as_str()).copied();
        let mode = iv.map(|i| i.mode.clone());
        let raw_value: Option<String> = match iv {
            Some(i) if !i.value.is_empty() => Some(i.value.clone()),
            Some(_) => None, // 空值视为未填
            None => None,
        };
        let value = match raw_value {
            Some(v) => v,
            None => {
                if let Some(default) = &decl.default {
                    default.clone()
                } else if decl.required {
                    return Err(ApiError::new(
                        ErrorCode::EnvMissing,
                        format!("缺少必填配置项「{}」({})", decl.label, decl.key),
                    )
                    .detail(serde_json::json!({ "key": decl.key, "label": decl.label })));
                } else {
                    String::new()
                }
            }
        };
        let is_from_env = mode == Some(InputMode::FromEnv);
        if is_from_env && value.trim().is_empty() {
            return Err(ApiError::new(ErrorCode::EnvMissing, format!("「{}」需要填写系统环境变量名", decl.label))
                .detail(serde_json::json!({ "key": decl.key })));
        }
        if !is_from_env && !value.is_empty() {
            validate_value(decl, &value)?;
        }
        let replacement = if is_from_env {
            match ctx.env_ref_syntax {
                Some(syntax) => syntax.replace("{name}", &value),
                None => {
                    return Err(ApiError::new(
                        ErrorCode::EnvRefUnsupported,
                        format!("当前目标 Agent 不支持环境变量引用，无法使用系统环境变量 {}。请改用「保存到本机」或取消该目标。", value),
                    )
                    .detail(serde_json::json!({ "key": decl.key, "envVar": value }))
                    .action(crate::error::Action::new("switch_mode", "改用本机保存")));
                }
            }
        } else {
            value
        };
        if decl.is_secret() && !is_from_env && !replacement.is_empty() {
            secrets.push(replacement.clone());
        }
        vars.insert(decl.key.clone(), replacement);
        used_keys.insert(decl.key.clone());
    }

    // 2. 应用 Windows 覆盖并展开占位符
    let is_windows = ctx.host.os == "windows";
    let mut command = variant.command.clone().unwrap_or_default();
    let mut args = variant.args.clone();
    let mut env = variant.env.clone();
    if is_windows {
        if let Some(w) = &variant.windows {
            if let Some(c) = &w.command {
                command = c.clone();
            }
            if let Some(a) = &w.args {
                args = a.clone();
            }
            if let Some(e) = &w.env {
                for (k, v) in e {
                    env.insert(k.clone(), v.clone());
                }
            }
        }
    }

    let expanded_command = expand(&command, &vars)?;
    let expanded_args: Vec<String> = args.iter().map(|a| expand(a, &vars)).collect::<Result<_, _>>()?;
    let expanded_env: BTreeMap<String, String> = env
        .iter()
        .map(|(k, v)| Ok((k.clone(), expand(v, &vars)?)))
        .collect::<Result<_, ApiError>>()?;

    let spec = match variant.transport.as_str() {
        "stdio" => {
            if expanded_command.is_empty() {
                return Err(ApiError::new(ErrorCode::InvalidInput, "配方变体缺少 command"));
            }
            let cwd = match &variant.cwd {
                Some(c) => Some(expand(c, &vars)?),
                None => None,
            };
            ServerSpec::Stdio {
                command: expanded_command,
                args: expanded_args,
                env: expanded_env,
                cwd,
                enabled: None,
            }
        }
        "http" | "sse" => {
            let url = expand(variant.url.as_deref().unwrap_or(""), &vars)?;
            if url.is_empty() {
                return Err(ApiError::new(ErrorCode::InvalidInput, "配方变体缺少 url"));
            }
            let headers: BTreeMap<String, String> = variant
                .headers
                .iter()
                .map(|(k, v)| Ok((k.clone(), expand(v, &vars)?)))
                .collect::<Result<_, ApiError>>()?;
            if variant.transport == "http" {
                ServerSpec::Http { url, headers, enabled: None }
            } else {
                ServerSpec::Sse { url, headers, enabled: None }
            }
        }
        other => {
            return Err(ApiError::new(ErrorCode::UnsupportedTransport, format!("不支持的传输方式 {other}")));
        }
    };

    secrets.retain(|s| !s.is_empty());
    secrets.sort();
    secrets.dedup();

    Ok(Resolved {
        spec,
        secrets,
        variant_id: variant.id.clone(),
        transport: variant.transport.clone(),
        timeout_sec: variant.timeout_sec.unwrap_or(10),
    })
}

fn validate_value(decl: &InputDecl, value: &str) -> Result<(), ApiError> {
    let fail = |msg: String| {
        Err(ApiError::new(ErrorCode::EnvPatternMismatch, format!("「{}」{}", decl.label, msg))
            .detail(serde_json::json!({ "key": decl.key })))
    };
    match decl.kind.as_str() {
        "number" => {
            if value.trim().parse::<f64>().is_err() {
                return fail("必须是数字".into());
            }
        }
        "bool" => {
            if value != "true" && value != "false" {
                return fail("必须是 true 或 false".into());
            }
        }
        "url" => {
            if !(value.starts_with("http://") || value.starts_with("https://")) {
                return fail("必须是以 http:// 或 https:// 开头的地址".into());
            }
        }
        "enum" => {
            if !decl.options.is_empty() && !decl.options.iter().any(|o| o == value) {
                return fail(format!("必须是以下之一：{}", decl.options.join(" / ")));
            }
        }
        _ => {}
    }
    if let Some(pattern) = &decl.pattern {
        if let Ok(re) = Regex::new(pattern) {
            if !re.is_match(value) {
                return fail("格式不符合要求".into());
            }
        }
    }
    Ok(())
}

/// 展开 `${NAME}` 占位符；`$$` 转义为 `$`。未知占位符报错。
pub fn expand(template: &str, vars: &BTreeMap<String, String>) -> Result<String, ApiError> {
    let mut out = String::with_capacity(template.len());
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '$' {
            match chars.peek().copied() {
                Some('$') => {
                    chars.next();
                    out.push('$');
                }
                Some('{') => {
                    chars.next();
                    let mut name = String::new();
                    let mut closed = false;
                    for ch in chars.by_ref() {
                        if ch == '}' {
                            closed = true;
                            break;
                        }
                        name.push(ch);
                    }
                    if !closed {
                        return Err(ApiError::new(ErrorCode::PlaceholderUnknown, format!("占位符未闭合：{template}")));
                    }
                    match vars.get(&name) {
                        Some(v) => out.push_str(v),
                        None => {
                            return Err(ApiError::new(
                                ErrorCode::PlaceholderUnknown,
                                format!("未知占位符 ${{{name}}}"),
                            )
                            .detail(serde_json::json!({ "placeholder": name })));
                        }
                    }
                }
                _ => out.push('$'),
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

/// 脱敏：将文本中出现的密钥值替换为掩码。
pub fn redact(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_string();
    for s in secrets {
        if s.len() >= 2 {
            out = out.replace(s.as_str(), "••••••");
        }
    }
    out
}

pub fn mask_spec(spec: &ServerSpec, secrets: &[String]) -> ServerSpec {
    let mut cloned = spec.clone();
    let mask = |v: &mut String| {
        if secrets.iter().any(|s| s == v) {
            *v = "••••••".into();
        }
    };
    match &mut cloned {
        ServerSpec::Stdio { args, env, .. } => {
            args.iter_mut().for_each(mask);
            env.values_mut().for_each(mask);
        }
        ServerSpec::Http { headers, .. } | ServerSpec::Sse { headers, .. } => {
            headers.values_mut().for_each(mask);
        }
    }
    cloned
}
