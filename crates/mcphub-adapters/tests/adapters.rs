use mcphub_adapters::jsonc::{self, parse_value, remove, upsert};
use mcphub_adapters::{def, plan_remove, plan_upsert, read_entries, AdapterError, Flavor};
use mcphub_core::ServerSpec;
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn stdio(cmd: &str) -> ServerSpec {
    let mut env = BTreeMap::new();
    env.insert("TOKEN".into(), "abc".into());
    ServerSpec::Stdio {
        command: cmd.into(),
        args: vec!["-y".into(), "pkg".into()],
        env,
        cwd: None,
        enabled: None,
    }
}

fn tmp_path(suffix: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("mcphub-test-{}-{}.tmp", suffix, std::process::id()))
}

#[test]
fn fresh_document() {
    let out = upsert("", "mcpServers", "time", &json!({"command":"uvx","args":["mcp-server-time"]}), &["command", "args"]).unwrap();
    let v = parse_value(&out).unwrap().unwrap();
    assert_eq!(v["mcpServers"]["time"]["command"], "uvx");
}

#[test]
fn insert_into_empty_object_with_comment() {
    let src = "{\n  // keep me\n  \"mcpServers\": {}\n}\n";
    let out = upsert(src, "mcpServers", "a", &json!({"command":"x"}), &["command"]).unwrap();
    assert!(out.contains("// keep me"), "{out}");
    let v = parse_value(&out).unwrap().unwrap();
    assert_eq!(v["mcpServers"]["a"]["command"], "x");
}

#[test]
fn insert_preserves_comments_and_trailing_style() {
    let src = "{\n  // top comment\n  \"mcpServers\": {\n    \"existing\": {\n      \"command\": \"foo\" // inline\n    }\n  }\n}\n";
    let out = upsert(src, "mcpServers", "new", &json!({"command":"bar","args":["a","b"]}), &["command", "args"]).unwrap();
    assert!(out.contains("// top comment"));
    assert!(out.contains("// inline"));
    let v = parse_value(&out).unwrap().unwrap();
    assert_eq!(v["mcpServers"]["new"]["args"][1], "b");
    assert_eq!(v["mcpServers"]["existing"]["command"], "foo");
}

#[test]
fn insert_after_trailing_comma() {
    let src = "{\n  \"mcpServers\": {\n    \"a\": { \"command\": \"x\" },\n  }\n}\n";
    let out = upsert(src, "mcpServers", "b", &json!({"command":"y"}), &["command"]).unwrap();
    let v = parse_value(&out).unwrap().unwrap();
    assert_eq!(v["mcpServers"]["b"]["command"], "y");
    assert_eq!(v["mcpServers"]["a"]["command"], "x");
}

#[test]
fn update_merges_unknown_fields_and_preserves_comments() {
    let src = "{\n  \"mcpServers\": {\n    \"gh\": {\n      // user note\n      \"command\": \"old\",\n      \"args\": [\"--x\"],\n      \"autoApprove\": [\"search\"]\n    }\n  }\n}\n";
    let out = upsert(src, "mcpServers", "gh", &json!({"command":"npx","args":["-y","pkg"]}), &["command", "args"]).unwrap();
    assert!(out.contains("// user note"));
    let v = parse_value(&out).unwrap().unwrap();
    assert_eq!(v["mcpServers"]["gh"]["command"], "npx");
    assert_eq!(v["mcpServers"]["gh"]["autoApprove"][0], "search");
}

#[test]
fn remove_middle_and_last() {
    let src = "{\n  \"mcpServers\": {\n    \"a\": { \"command\": \"x\" },\n    \"b\": { \"command\": \"y\" },\n    \"c\": { \"command\": \"z\" }\n  },\n  \"other\": 1\n}\n";
    let out = remove(src, "mcpServers", "b").unwrap();
    let v = parse_value(&out).unwrap().unwrap();
    assert!(v["mcpServers"].get("b").is_none());
    assert_eq!(v["mcpServers"]["c"]["command"], "z");
    let out2 = remove(&out, "mcpServers", "c").unwrap();
    let v2 = parse_value(&out2).unwrap().unwrap();
    assert!(v2["mcpServers"].get("c").is_none());
    assert_eq!(v2["mcpServers"]["a"]["command"], "x");
    assert_eq!(v2["other"], 1);
    let out3 = remove(&out2, "mcpServers", "a").unwrap();
    let v3 = parse_value(&out3).unwrap().unwrap();
    assert!(v3["mcpServers"].as_object().unwrap().is_empty());
}

#[test]
fn crlf_preserved() {
    let src = "{\r\n  \"mcpServers\": {\r\n    \"a\": { \"command\": \"x\" }\r\n  }\r\n}\r\n";
    let out = upsert(src, "mcpServers", "b", &json!({"command":"y"}), &["command"]).unwrap();
    assert!(!out.replace("\r\n", "").contains('\n'), "pure CRLF expected: {out:?}");
    parse_value(&out).unwrap();
}

#[test]
fn claude_code_roundtrip() {
    let def = def("claude-code").unwrap();
    let tmp = tmp_path("cc");
    let _ = std::fs::remove_file(&tmp);
    let plan = plan_upsert(def, &tmp, "github", &stdio("npx")).unwrap();
    assert!(plan.changed && !plan.existed);
    std::fs::write(&tmp, &plan.after).unwrap();
    let entries = read_entries(def, &tmp).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].key, "github");
    assert_eq!(entries[0].spec.as_ref().unwrap(), &stdio("npx"));
    let plan2 = plan_upsert(def, &tmp, "github", &stdio("npx")).unwrap();
    assert!(!plan2.changed);
    let rm = plan_remove(def, &tmp, "github").unwrap();
    std::fs::write(&tmp, &rm.after).unwrap();
    assert!(read_entries(def, &tmp).unwrap().is_empty());
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn vscode_uses_servers_root_and_jsonc() {
    let def = def("vscode").unwrap();
    let tmp = tmp_path("vsc.json");
    std::fs::write(&tmp, "{\n  // my config\n  \"servers\": {\n    \"x\": { \"type\": \"stdio\", \"command\": \"z\" }\n  }\n}\n").unwrap();
    let plan = plan_upsert(def, &tmp, "time", &stdio("uvx")).unwrap();
    assert!(plan.after.contains("// my config"));
    let v = jsonc::parse_value(&plan.after).unwrap().unwrap();
    assert_eq!(v["servers"]["time"]["type"], "stdio");
    assert_eq!(v["servers"]["x"]["command"], "z");
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn http_matrix_per_adapter() {
    let spec = ServerSpec::Http { url: "https://mcp.deepwiki.com/mcp".into(), headers: BTreeMap::new(), enabled: None };
    let json_of = |id: &str| -> Result<Value, AdapterError> {
        let def = def(id).unwrap();
        let tmp = tmp_path(&format!("http-{id}"));
        let _ = std::fs::remove_file(&tmp);
        let plan = plan_upsert(def, &tmp, "deepwiki", &spec)?;
        let v = if def.flavor == Flavor::Codex { Value::Null } else { jsonc::parse_value(&plan.after).unwrap().unwrap() };
        Ok(v)
    };
    let claude = json_of("claude-code").unwrap();
    assert_eq!(claude["mcpServers"]["deepwiki"]["type"], "http");
    let vsc = json_of("vscode").unwrap();
    assert_eq!(vsc["servers"]["deepwiki"]["type"], "http");
    let gem = json_of("gemini-cli").unwrap();
    assert_eq!(gem["mcpServers"]["deepwiki"]["url"], "https://mcp.deepwiki.com/mcp");
    let ws = json_of("windsurf").unwrap();
    assert_eq!(ws["mcpServers"]["deepwiki"]["serverUrl"], "https://mcp.deepwiki.com/mcp");
    let oc = json_of("opencode").unwrap();
    assert_eq!(oc["mcp"]["deepwiki"]["type"], "remote");
    assert_eq!(oc["mcp"]["deepwiki"]["enabled"], true);
    assert!(json_of("codex").is_err());
}

#[test]
fn opencode_local_command_is_array() {
    let def = def("opencode").unwrap();
    let tmp = tmp_path("oc.json");
    let _ = std::fs::remove_file(&tmp);
    let plan = plan_upsert(def, &tmp, "time", &stdio("uvx")).unwrap();
    std::fs::write(&tmp, &plan.after).unwrap();
    let v = jsonc::parse_value(&plan.after).unwrap().unwrap();
    assert_eq!(v["mcp"]["time"]["command"][0], "uvx");
    assert_eq!(v["mcp"]["time"]["command"][1], "-y");
    let entries = read_entries(def, &tmp).unwrap();
    let s = entries[0].spec.as_ref().unwrap();
    match s {
        ServerSpec::Stdio { command, args, enabled, .. } => {
            assert_eq!(command, "uvx");
            assert_eq!(args, &vec!["-y".to_string(), "pkg".to_string()]);
            assert_eq!(*enabled, Some(true));
        }
        _ => panic!("expected stdio"),
    }
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn codex_toml_roundtrip_preserves_other_content() {
    let def = def("codex").unwrap();
    let tmp = tmp_path("codex.toml");
    std::fs::write(&tmp, "model = \"o3\"\n\n[mcp_servers.old]\ncommand = \"foo\"\n").unwrap();
    let plan = plan_upsert(def, &tmp, "time", &stdio("uvx")).unwrap();
    assert!(plan.after.contains("model = \"o3\""));
    assert!(plan.after.contains("[mcp_servers.old]"));
    std::fs::write(&tmp, &plan.after).unwrap();
    let entries = read_entries(def, &tmp).unwrap();
    assert_eq!(entries.len(), 2);
    let time = entries.iter().find(|e| e.key == "time").unwrap();
    assert_eq!(time.spec.as_ref().unwrap(), &stdio("uvx"));
    let plan2 = plan_upsert(def, &tmp, "time", &stdio("uvx")).unwrap();
    assert!(!plan2.changed, "re-upsert should be stable:\n{}\n---\n{}", plan.after, plan2.after);
    let rm = plan_remove(def, &tmp, "old").unwrap();
    assert!(!rm.after.contains("[mcp_servers.old]"));
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn env_ref_syntax_smoke() {
    assert_eq!(def("claude-code").unwrap().env_ref_syntax.unwrap().replace("{name}", "GH"), "${GH}");
    assert_eq!(def("cursor").unwrap().env_ref_syntax.unwrap().replace("{name}", "GH"), "${env:GH}");
    assert!(def("vscode").unwrap().env_ref_syntax.is_none());
}
