use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    /// same | add | del
    pub kind: String,
    pub text: String,
}

/// 行级 LCS 差异（配置片段通常很小；超大输入降级为整块替换）。
pub fn line_diff(old: Option<&str>, new: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = old.unwrap_or("").lines().collect();
    let b: Vec<&str> = new.lines().collect();
    if old.is_none() || a.is_empty() {
        return b
            .iter()
            .map(|l| DiffLine { kind: "add".into(), text: (*l).to_string() })
            .collect();
    }
    let (n, m) = (a.len(), b.len());
    if n.saturating_mul(m) > 2_000_000 {
        let mut out = Vec::new();
        for l in &a {
            out.push(DiffLine { kind: "del".into(), text: (*l).to_string() });
        }
        for l in &b {
            out.push(DiffLine { kind: "add".into(), text: (*l).to_string() });
        }
        return out;
    }
    // dp[i][j] = LCS length of a[i..], b[j..]
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if a[i] == b[j] {
            out.push(DiffLine { kind: "same".into(), text: a[i].to_string() });
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(DiffLine { kind: "del".into(), text: a[i].to_string() });
            i += 1;
        } else {
            out.push(DiffLine { kind: "add".into(), text: b[j].to_string() });
            j += 1;
        }
    }
    while i < n {
        out.push(DiffLine { kind: "del".into(), text: a[i].to_string() });
        i += 1;
    }
    while j < m {
        out.push(DiffLine { kind: "add".into(), text: b[j].to_string() });
        j += 1;
    }
    out
}

/// 仅保留变更行及其上下文（前后各 `ctx` 行）。
pub fn compact_diff(lines: Vec<DiffLine>, ctx: usize) -> Vec<DiffLine> {
    let n = lines.len();
    let mut keep = vec![false; n];
    for (i, l) in lines.iter().enumerate() {
        if l.kind != "same" {
            let lo = i.saturating_sub(ctx);
            let hi = (i + ctx + 1).min(n);
            for k in lo..hi {
                keep[k] = true;
            }
        }
    }
    let mut out = Vec::new();
    let mut skipped = false;
    for (i, l) in lines.into_iter().enumerate() {
        if keep[i] {
            if skipped && !out.is_empty() {
                out.push(DiffLine { kind: "same".into(), text: "…".into() });
            }
            skipped = false;
            out.push(l);
        } else {
            skipped = true;
        }
    }
    out
}
