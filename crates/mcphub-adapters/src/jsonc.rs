//! JSONC 容错解析与保格式外科手术式编辑。
//!
//! 编辑目标是 `根对象 → 若干层子对象 → 某个属性`：插入、就地合并、替换、删除。
//! 其余文本（注释、缩进、无关字段、换行风格）逐字节保留。

use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokKind {
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Colon,
    Comma,
    Str,
    Prim,
}

#[derive(Debug, Clone)]
struct Tok {
    kind: TokKind,
    start: usize,
    end: usize,
}

fn tokenize(src: &str) -> Result<Vec<Tok>, String> {
    let b = src.as_bytes();
    let mut i = 0usize;
    let mut toks = Vec::new();
    while i < b.len() {
        let c = b[i];
        match c {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'/' if i + 1 < b.len() && b[i + 1] == b'/' => {
                i += 2;
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < b.len() && b[i + 1] == b'*' => {
                i += 2;
                let mut closed = false;
                while i + 1 < b.len() {
                    if b[i] == b'*' && b[i + 1] == b'/' {
                        i += 2;
                        closed = true;
                        break;
                    }
                    i += 1;
                }
                if !closed {
                    return Err("块注释未闭合".into());
                }
            }
            b'{' => {
                toks.push(Tok { kind: TokKind::LBrace, start: i, end: i + 1 });
                i += 1;
            }
            b'}' => {
                toks.push(Tok { kind: TokKind::RBrace, start: i, end: i + 1 });
                i += 1;
            }
            b'[' => {
                toks.push(Tok { kind: TokKind::LBracket, start: i, end: i + 1 });
                i += 1;
            }
            b']' => {
                toks.push(Tok { kind: TokKind::RBracket, start: i, end: i + 1 });
                i += 1;
            }
            b':' => {
                toks.push(Tok { kind: TokKind::Colon, start: i, end: i + 1 });
                i += 1;
            }
            b',' => {
                toks.push(Tok { kind: TokKind::Comma, start: i, end: i + 1 });
                i += 1;
            }
            b'"' => {
                let start = i;
                i += 1;
                let mut closed = false;
                while i < b.len() {
                    match b[i] {
                        b'\\' => i += 2,
                        b'"' => {
                            i += 1;
                            closed = true;
                            break;
                        }
                        _ => i += 1,
                    }
                }
                if !closed || i > b.len() {
                    return Err(format!("字符串未闭合（位置 {start}）"));
                }
                toks.push(Tok { kind: TokKind::Str, start, end: i });
            }
            _ => {
                let start = i;
                while i < b.len()
                    && !matches!(
                        b[i],
                        b' ' | b'\t' | b'\r' | b'\n' | b'{' | b'}' | b'[' | b']' | b':' | b',' | b'"' | b'/'
                    )
                {
                    i += 1;
                }
                if i == start {
                    return Err(format!("无法识别的字符（位置 {start}）"));
                }
                toks.push(Tok { kind: TokKind::Prim, start, end: i });
            }
        }
    }
    Ok(toks)
}

#[derive(Debug, Clone)]
struct Prop {
    key: String,
    start: usize,
    end: usize,
    value: Node,
}

#[derive(Debug, Clone)]
struct Obj {
    lbrace: usize,
    rbrace: usize,
    props: Vec<Prop>,
}

#[derive(Debug, Clone)]
enum Node {
    Object(Obj),
    Array { start: usize, end: usize },
    Scalar { start: usize, end: usize },
}

impl Node {
    fn start(&self) -> usize {
        match self {
            Node::Object(o) => o.lbrace,
            Node::Array { start, .. } => *start,
            Node::Scalar { start, .. } => *start,
        }
    }
    fn end(&self) -> usize {
        match self {
            Node::Object(o) => o.rbrace + 1,
            Node::Array { end, .. } => *end,
            Node::Scalar { end, .. } => *end,
        }
    }
}

struct Parser<'a> {
    toks: &'a [Tok],
    src: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }
    fn next(&mut self) -> Option<&Tok> {
        let t = self.toks.get(self.pos);
        if t.is_some() {
            self.pos += 1;
        }
        t
    }
    fn err<T>(&self, msg: &str) -> Result<T, String> {
        Err(format!("{msg}（token #{}）", self.pos))
    }

    fn parse_value(&mut self) -> Result<Node, String> {
        let tok = match self.next() {
            Some(t) => t.clone(),
            None => return self.err("意外的结尾"),
        };
        match tok.kind {
            TokKind::LBrace => {
                let mut props = Vec::new();
                loop {
                    match self.peek().map(|t| t.kind) {
                        Some(TokKind::RBrace) => {
                            let rb = self.next().unwrap().clone();
                            return Ok(Node::Object(Obj { lbrace: tok.start, rbrace: rb.start, props }));
                        }
                        None => return self.err("对象未闭合"),
                        _ => {}
                    }
                    let key_tok = match self.next() {
                        Some(t) if t.kind == TokKind::Str => t.clone(),
                        _ => return self.err("对象属性名必须是字符串"),
                    };
                    let key: String = serde_json::from_str(&self.src[key_tok.start..key_tok.end])
                        .map_err(|e| format!("属性名解析失败：{e}"))?;
                    match self.next() {
                        Some(t) if t.kind == TokKind::Colon => {}
                        _ => return self.err("属性名后缺少冒号"),
                    }
                    let value = self.parse_value()?;
                    let end = value.end();
                    props.push(Prop { key, start: key_tok.start, end, value });
                    match self.peek().map(|t| t.kind) {
                        Some(TokKind::Comma) => {
                            self.next();
                        }
                        Some(TokKind::RBrace) => {}
                        _ => return self.err("属性之间缺少逗号或对象未闭合"),
                    }
                }
            }
            TokKind::LBracket => {
                loop {
                    match self.peek().map(|t| t.kind) {
                        Some(TokKind::RBracket) => {
                            let rb = self.next().unwrap().clone();
                            return Ok(Node::Array { start: tok.start, end: rb.end });
                        }
                        None => return self.err("数组未闭合"),
                        _ => {}
                    }
                    let _ = self.parse_value()?;
                    match self.peek().map(|t| t.kind) {
                        Some(TokKind::Comma) => {
                            self.next();
                        }
                        Some(TokKind::RBracket) => {}
                        _ => return self.err("数组元素之间缺少逗号或数组未闭合"),
                    }
                }
            }
            TokKind::Str | TokKind::Prim => Ok(Node::Scalar { start: tok.start, end: tok.end }),
            _ => self.err("此处不应出现该符号"),
        }
    }
}

fn parse_tree(src: &str) -> Result<Option<Node>, String> {
    let toks = tokenize(src)?;
    if toks.is_empty() {
        return Ok(None);
    }
    let mut parser = Parser { toks: &toks, src, pos: 0 };
    let node = parser.parse_value()?;
    if parser.pos != toks.len() {
        return Err("文档末尾存在多余内容".into());
    }
    Ok(Some(node))
}

fn strip_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    let mut in_str = false;
    let mut escaped = false;
    while let Some(c) = chars.next() {
        if in_str {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        if c == '"' {
            in_str = true;
            out.push(c);
            continue;
        }
        if c == '/' {
            if chars.peek() == Some(&'/') {
                chars.next();
                while let Some(&n) = chars.peek() {
                    if n == '\n' {
                        break;
                    }
                    chars.next();
                }
                continue;
            }
            if chars.peek() == Some(&'*') {
                chars.next();
                let mut prev = '\0';
                for n in chars.by_ref() {
                    if prev == '*' && n == '/' {
                        break;
                    }
                    prev = n;
                }
                out.push(' ');
                continue;
            }
        }
        out.push(c);
    }
    out
}

fn remove_trailing_commas(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut in_str = false;
    let mut escaped = false;
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if in_str {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_str = true;
            out.push(c);
            i += 1;
            continue;
        }
        if c == ',' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j < chars.len() && (chars[j] == '}' || chars[j] == ']') {
                i += 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

/// 解析为 JSON 值（容忍注释与尾随逗号）。空文档返回 None。
pub fn parse_value(src: &str) -> Result<Option<Value>, String> {
    if src.trim().is_empty() {
        return Ok(None);
    }
    let cleaned = remove_trailing_commas(&strip_comments(src));
    let v: Value = serde_json::from_str(&cleaned).map_err(|e| e.to_string())?;
    Ok(Some(v))
}

fn line_start(src: &str, pos: usize) -> usize {
    src[..pos].rfind('\n').map(|i| i + 1).unwrap_or(0)
}

fn line_indent(src: &str, pos: usize) -> String {
    let ls = line_start(src, pos);
    let prefix = &src[ls..pos];
    if prefix.chars().all(|c| c == ' ' || c == '\t') {
        prefix.to_string()
    } else {
        String::new()
    }
}

fn detect_unit(src: &str) -> String {
    for line in src.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('"') {
            let indent = &line[..line.len() - trimmed.len()];
            if !indent.is_empty() {
                return indent.to_string();
            }
        }
    }
    "  ".into()
}

fn json_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// 渲染值：首行内联，后续行以 prop_indent 起始。
fn render_value(value: &Value, prop_indent: &str, nl: &str) -> String {
    let pretty = serde_json::to_string_pretty(value).unwrap_or_else(|_| "null".into());
    let mut out = String::new();
    for (i, line) in pretty.lines().enumerate() {
        if i > 0 {
            out.push_str(nl);
            out.push_str(prop_indent);
        }
        out.push_str(line);
    }
    out
}

fn skip_ws_comments(src: &str, mut i: usize) -> usize {
    let b = src.as_bytes();
    loop {
        while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\r' | b'\n') {
            i += 1;
        }
        if i + 1 < b.len() && b[i] == b'/' && b[i + 1] == b'/' {
            i += 2;
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < b.len() && b[i] == b'/' && b[i + 1] == b'*' {
            i += 2;
            while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(b.len());
            continue;
        }
        return i;
    }
}

fn obj_indent_of(src: &str, obj: &Obj) -> String {
    let ind = line_indent(src, obj.lbrace);
    if !ind.is_empty() {
        return ind;
    }
    match obj.props.first() {
        Some(p) => {
            let pind = line_indent(src, p.start);
            if pind.is_empty() {
                String::new()
            } else {
                // 子属性缩进比对象本身深一级，这里退化为属性缩进本身
                pind
            }
        }
        None => String::new(),
    }
}

fn child_indent_of(src: &str, obj: &Obj, unit: &str) -> String {
    match obj.props.first() {
        Some(p) => {
            let ind = line_indent(src, p.start);
            if ind.is_empty() {
                format!("{}{}", obj_indent_of(src, obj), unit)
            } else {
                ind
            }
        }
        None => format!("{}{}", obj_indent_of(src, obj), unit),
    }
}

/// 在对象内插入一个属性（值为已构造的 JSON 值）。
fn insert_rendered(src: &str, obj: &Obj, key: &str, value: &Value, unit: &str, nl: &str) -> String {
    let oi = obj_indent_of(src, obj);
    let ci = if let Some(p) = obj.props.first() {
        let ind = line_indent(src, p.start);
        if ind.is_empty() {
            format!("{oi}{unit}")
        } else {
            ind
        }
    } else {
        format!("{oi}{unit}")
    };
    let entry = format!("{}: {}", json_str(key), render_value(value, &ci, nl));
    let inner_start = obj.lbrace + 1;
    let inner = &src[inner_start..obj.rbrace];
    if inner.trim().is_empty() {
        let replacement = format!("{nl}{ci}{entry}{nl}{oi}");
        let mut out = String::with_capacity(src.len() + replacement.len());
        out.push_str(&src[..inner_start]);
        out.push_str(&replacement);
        out.push_str(&src[obj.rbrace..]);
        return out;
    }
    if obj.props.is_empty() {
        // 对象内只有注释：保留注释，在右花括号前追加属性
        let insertion = format!("{nl}{ci}{entry}{nl}{oi}");
        let mut out = String::with_capacity(src.len() + insertion.len());
        out.push_str(&src[..obj.rbrace]);
        out.push_str(&insertion);
        out.push_str(&src[obj.rbrace..]);
        return out;
    }
    let last = obj.props.last().unwrap();
    let next = skip_ws_comments(src, last.end);
    let (insert_pos, insertion) = if src.as_bytes().get(next) == Some(&b',') {
        (next + 1, format!("{nl}{ci}{entry}"))
    } else {
        (last.end, format!(",{nl}{ci}{entry}"))
    };
    let mut out = String::with_capacity(src.len() + insertion.len());
    out.push_str(&src[..insert_pos]);
    out.push_str(&insertion);
    out.push_str(&src[insert_pos..]);
    out
}

enum Resolved {
    Container(Obj),
    Missing { parent: Obj, missing_index: usize },
}

/// 沿容器路径解析对象。若中途缺失，返回缺失处及其父对象。
fn resolve_container(root: &Obj, container: &[&str]) -> Result<Resolved, String> {
    let mut current: Obj = root.clone();
    for (idx, key) in container.iter().enumerate() {
        match current.props.iter().find(|p| &p.key == key) {
            Some(prop) => match &prop.value {
                Node::Object(sub) => current = sub.clone(),
                _ => return Err(format!("字段 {key} 不是对象，无法安全编辑")),
            },
            None => return Ok(Resolved::Missing { parent: current, missing_index: idx }),
        }
    }
    Ok(Resolved::Container(current))
}

fn build_chain(keys: &[&str], leaf_key: &str, value: &Value) -> Value {
    let mut v = value.clone();
    {
        let mut m = Map::new();
        m.insert(leaf_key.to_string(), v);
        v = Value::Object(m);
    }
    for k in keys.iter().rev() {
        let mut m = Map::new();
        m.insert((*k).to_string(), v);
        v = Value::Object(m);
    }
    v
}

/// 在 `container` 指向的对象下新增/更新 `key`。
fn upsert_in(
    src: &str,
    container: &[&str],
    key: &str,
    value: &Value,
    managed: &[&str],
) -> Result<String, String> {
    let nl = if !src.contains("\r\n") { "\n" } else { "\r\n" };
    let tree = parse_tree(src)?;
    let root = match tree {
        None => {
            let doc = build_chain(container, key, value);
            let pretty = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
            return Ok(format!("{}{nl}", pretty.replace('\n', nl)));
        }
        Some(Node::Object(o)) => o,
        Some(_) => return Err("配置文件顶层不是对象，无法安全编辑".into()),
    };
    let unit = detect_unit(src);
    match resolve_container(&root, container)? {
        Resolved::Container(obj) => upsert_in_obj(src, &obj, container, key, value, managed, &unit, nl),
        Resolved::Missing { parent, missing_index } => {
            let v = build_chain(&container[missing_index..], key, value);
            Ok(insert_rendered(src, &parent, container[missing_index], &v, &unit, nl))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn upsert_in_obj(
    src: &str,
    obj: &Obj,
    container: &[&str],
    key: &str,
    value: &Value,
    managed: &[&str],
    unit: &str,
    nl: &str,
) -> Result<String, String> {
    if let Some(prop) = obj.props.iter().find(|p| p.key == key) {
        if let (Node::Object(sub), Value::Object(new_map)) = (&prop.value, value) {
            // 就地合并：保留子对象内的注释与未知字段
            let mut text = src.to_string();
            let mut child_path: Vec<&str> = container.to_vec();
            child_path.push(key);
            for p in &sub.props {
                if managed.contains(&p.key.as_str()) && !new_map.contains_key(&p.key) {
                    text = remove_in(&text, &child_path, &p.key)?;
                }
            }
            for (k, v) in new_map {
                text = upsert_in(&text, &child_path, k, v, &[])?;
            }
            return Ok(text);
        }
        let prop_indent = {
            let ind = line_indent(src, prop.start);
            if ind.is_empty() {
                child_indent_of(src, obj, unit)
            } else {
                ind
            }
        };
        let rendered = render_value(value, &prop_indent, nl);
        let (vstart, vend) = (prop.value.start(), prop.value.end());
        let mut out = String::with_capacity(src.len() + rendered.len());
        out.push_str(&src[..vstart]);
        out.push_str(&rendered);
        out.push_str(&src[vend..]);
        Ok(out)
    } else {
        Ok(insert_rendered(src, obj, key, value, unit, nl))
    }
}

fn remove_in(src: &str, container: &[&str], key: &str) -> Result<String, String> {
    let tree = match parse_tree(src)? {
        Some(t) => t,
        None => return Ok(src.to_string()),
    };
    let root = match tree {
        Node::Object(o) => o,
        _ => return Err("配置文件顶层不是对象".into()),
    };
    let sub = match resolve_container(&root, container)? {
        Resolved::Container(o) => o,
        Resolved::Missing { .. } => return Ok(src.to_string()),
    };
    let idx = match sub.props.iter().position(|p| p.key == key) {
        Some(i) => i,
        None => return Ok(src.to_string()),
    };
    let nl = if src.contains("\r\n") { "\r\n" } else { "\n" };
    if sub.props.len() == 1 {
        let ind = obj_indent_of(src, &sub);
        let replacement = format!("{nl}{ind}");
        let mut out = String::with_capacity(src.len());
        out.push_str(&src[..sub.lbrace + 1]);
        out.push_str(&replacement);
        out.push_str(&src[sub.rbrace..]);
        return Ok(out);
    }
    let prop = &sub.props[idx];
    if idx + 1 < sub.props.len() {
        // 非最后一项：删除 "key": value 以及其后的逗号
        let comma = skip_ws_comments(src, prop.end);
        if src.as_bytes().get(comma) != Some(&b',') {
            return Err("内部错误：未找到属性后的逗号".into());
        }
        let mut start = prop.start;
        let ls = line_start(src, prop.start);
        if src[ls..prop.start].trim().is_empty() {
            start = ls;
        }
        let mut end = comma + 1;
        let bytes = src.as_bytes();
        let mut j = end;
        while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
            j += 1;
        }
        if j < bytes.len() && bytes[j] == b'\r' {
            j += 1;
        }
        if j >= bytes.len() {
            end = j;
        } else if bytes[j] == b'\n' {
            end = j + 1;
        }
        let mut out = String::with_capacity(src.len());
        out.push_str(&src[..start]);
        out.push_str(&src[end..]);
        return Ok(out);
    }
    // 最后一项：删除前一项之后的逗号到本项结尾
    let prev = &sub.props[idx - 1];
    let comma = skip_ws_comments(src, prev.end);
    if src.as_bytes().get(comma) != Some(&b',') {
        return Err("内部错误：未找到前一项的逗号".into());
    }
    let mut out = String::with_capacity(src.len());
    out.push_str(&src[..comma]);
    out.push_str(&src[prop.end..]);
    Ok(out)
}

/// 在 `root_key` 对象下新增或更新 `key` 属性，保留未知字段、注释与格式。
pub fn upsert(src: &str, root_key: &str, key: &str, value: &Value, managed_keys: &[&str]) -> Result<String, String> {
    upsert_in(src, &[root_key], key, value, managed_keys)
}

/// 从 `root_key` 对象中删除 `key` 属性，保留其余内容。
pub fn remove(src: &str, root_key: &str, key: &str) -> Result<String, String> {
    remove_in(src, &[root_key], key)
}
