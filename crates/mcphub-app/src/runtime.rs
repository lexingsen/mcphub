use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeInfo {
    pub name: String,
    pub label: String,
    pub available: bool,
    pub path: Option<String>,
    pub hint: String,
}

pub fn which(cmd: &str, env: &BTreeMap<String, String>, os: &str) -> Option<PathBuf> {
    if cmd.is_empty() {
        return None;
    }
    let has_sep = cmd.contains('/') || cmd.contains('\\');
    let path_var = if os == "windows" {
        env.get("PATH").or_else(|| env.get("Path")).cloned().unwrap_or_default()
    } else {
        env.get("PATH").cloned().unwrap_or_default()
    };
    if has_sep {
        let p = PathBuf::from(cmd);
        return if is_executable(&p, os) { Some(p) } else { None };
    }
    if os == "windows" {
        let exts: Vec<String> = env
            .get("PATHEXT")
            .cloned()
            .unwrap_or_else(|| ".COM;.EXE;.BAT;.CMD".into())
            .split(';')
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().to_lowercase())
            .collect();
        let lower = cmd.to_lowercase();
        for dir in path_var.split(';') {
            let dir = dir.trim().trim_matches('"');
            if dir.is_empty() {
                continue;
            }
            let base = Path::new(dir);
            if lower.ends_with(".exe") || lower.ends_with(".cmd") || lower.ends_with(".bat") || lower.ends_with(".com") {
                let p = base.join(cmd);
                if p.is_file() {
                    return Some(p);
                }
                continue;
            }
            for ext in &exts {
                let p = base.join(format!("{cmd}{ext}"));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    } else {
        for dir in path_var.split(':') {
            if dir.is_empty() {
                continue;
            }
            let p = Path::new(dir).join(cmd);
            if is_executable(&p, os) {
                return Some(p);
            }
        }
    }
    None
}

fn is_executable(p: &Path, os: &str) -> bool {
    if !p.is_file() {
        return false;
    }
    if os == "windows" {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        p.metadata().map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

const KNOWN: &[(&str, &str, &str)] = &[
    ("node", "Node.js（含 npx）", "https://nodejs.org/"),
    ("uv", "uv / uvx（Python）", "https://docs.astral.sh/uv/"),
    ("docker", "Docker", "https://docs.docker.com/get-docker/"),
    ("git", "Git", "https://git-scm.com/downloads"),
];

/// 探测已知运行时，并返回可用运行时名称集合（供配方 `requires` 判定）。
pub fn detect(env: &BTreeMap<String, String>, os: &str) -> (Vec<RuntimeInfo>, BTreeSet<String>) {
    let mut infos = Vec::new();
    let mut available = BTreeSet::new();
    for (name, label, url) in KNOWN {
        let found: Option<PathBuf>;
        match *name {
            "node" => {
                if let Some(p) = which("npx", env, os) {
                    found = Some(p);
                } else {
                    found = which("node", env, os);
                }
            }
            "uv" => {
                if let Some(p) = which("uvx", env, os) {
                    found = Some(p);
                } else {
                    found = which("uv", env, os);
                }
            }
            _ => found = which(name, env, os),
        }
        let available_flag = found.is_some();
        if available_flag {
            // 配方使用逻辑名：node / uv / docker / git
            available.insert((*name).to_string());
        }
        infos.push(RuntimeInfo {
            name: (*name).to_string(),
            label: (*label).to_string(),
            available: available_flag,
            path: found.map(|p| p.to_string_lossy().to_string()),
            hint: format!("安装地址：{url}"),
        });
    }
    (infos, available)
}
