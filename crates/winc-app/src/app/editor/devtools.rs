//! 开发者高频工具箱：JWT 解码、YAML ↔ JSON / Spring Properties 互转、UUID v4 / 时间戳生成、
//! MD5 / SHA-256 摘要计算以及 `camelCase` / `snake_case` / `PascalCase` / `kebab-case` 命名风格转换。
//!
//! 全部基于 `std` 与 `winc_config::Json` 零依赖实现。

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use winc_config::Json;
use winc_core::{Lines, Selection};
use winc_editor::Command;
use winc_i18n::t;

use super::*;

/// 命名风格转换的目标格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaseStyle {
    Camel,
    Snake,
    Pascal,
    Kebab,
}

/// 开发者工具文本转换类型（就地替换选区或全文）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DevTransform {
    YamlToJson,
    JsonToYaml,
    PropertiesToYaml,
    YamlToProperties,
}

/// 摘要算法种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HashKind {
    Md5,
    Sha256,
}

impl App {
    /// 解码选区（或光标所在词/剪贴板）中的 JWT，并在只读 JSON 标签中展示 Header、Payload 及过期时间。
    pub(in crate::app) fn decode_jwt_action(&mut self) {
        let candidate = self
            .editor
            .active()
            .and_then(|doc| {
                if !doc.shows_text() {
                    return None;
                }
                if !doc.selection.is_empty() {
                    Some(
                        doc.text()
                            .substring(doc.selection.from(), doc.selection.to()),
                    )
                } else {
                    token_around_caret(doc, doc.selection.head)
                }
            })
            .filter(|s| s.matches('.').count() >= 2)
            .or_else(|| self.clipboard.text());

        let Some(raw) = candidate else {
            self.flash(t!("devtools-invalid-jwt"));
            return;
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        match decode_jwt(&raw, now) {
            Ok(pretty) => {
                self.editor
                    .show_snapshot("JWT Decoded", "jwt.json", &pretty);
                self.focus = Focus::Editor;
                self.relayout();
                self.clamp_scroll();
                self.request_redraw();
            }
            Err(_) => self.flash(t!("devtools-invalid-jwt")),
        }
    }

    /// 执行 YAML / JSON / Properties 互转（有选区改选区，无选区改全文，支持一步撤销）。
    pub(in crate::app) fn apply_dev_transform(&mut self, kind: DevTransform) {
        let Some(doc) = self.editor.active() else {
            self.flash(t!("editor-no-open-file"));
            return;
        };
        if !doc.edits_text() {
            return;
        }
        let whole = doc.selection.is_empty();
        let (from, to) = if whole {
            (0, doc.text().end_pos())
        } else {
            (doc.selection.from(), doc.selection.to())
        };
        let input = doc.text().substring(from, to);
        let result = match kind {
            DevTransform::YamlToJson => yaml_to_json(&input),
            DevTransform::JsonToYaml => json_to_yaml(&input),
            DevTransform::PropertiesToYaml => properties_to_yaml(&input),
            DevTransform::YamlToProperties => yaml_to_properties(&input),
        };
        match result {
            Ok(output) => {
                if output == input {
                    return;
                }
                if let Some(doc) = self.editor.active_mut() {
                    doc.selection = Selection::new(from, to);
                }
                self.run(Command::Paste(output));
            }
            Err(err) => self.flash(err),
        }
    }

    /// 在光标处插入随机 UUID v4。
    pub(in crate::app) fn insert_uuid(&mut self) {
        if !self.editor.active().is_some_and(|d| d.edits_text()) {
            let uuid = generate_uuid_v4();
            self.clipboard.set_text(uuid.clone(), false);
            self.flash(t!("devtools-copied-value", value = uuid));
            return;
        }
        let uuid = generate_uuid_v4();
        self.run(Command::Paste(uuid));
    }

    /// 在光标处插入当前 Unix 秒级时间戳。
    pub(in crate::app) fn insert_timestamp(&mut self) {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let text = secs.to_string();
        if !self.editor.active().is_some_and(|d| d.edits_text()) {
            self.clipboard.set_text(text.clone(), false);
            self.flash(t!("devtools-copied-value", value = text));
            return;
        }
        self.run(Command::Paste(text));
    }

    /// 计算选区（或全文）的 MD5 / SHA-256 哈希，复制到剪贴板并弹出摘要提示。
    pub(in crate::app) fn hash_selection(&mut self, kind: HashKind) {
        let Some(doc) = self.editor.active() else {
            self.flash(t!("editor-no-open-file"));
            return;
        };
        if !doc.shows_text() {
            return;
        }
        let text = if doc.selection.is_empty() {
            doc.text().substring(0, doc.text().end_pos())
        } else {
            doc.text()
                .substring(doc.selection.from(), doc.selection.to())
        };
        let (label, digest) = match kind {
            HashKind::Md5 => ("MD5", md5_hex(text.as_bytes())),
            HashKind::Sha256 => ("SHA-256", sha256_hex(text.as_bytes())),
        };
        self.clipboard.set_text(digest.clone(), false);
        self.flash(t!("devtools-hash-copied", algo = label, hash = digest));
    }

    /// 将选区（无选区时取光标所在标识符）转换为指定命名风格。
    pub(in crate::app) fn convert_case_style(&mut self, style: CaseStyle) {
        let Some(doc) = self.editor.active() else {
            self.flash(t!("editor-no-open-file"));
            return;
        };
        if !doc.edits_text() {
            return;
        }
        let (from, to) = if !doc.selection.is_empty() {
            (doc.selection.from(), doc.selection.to())
        } else if let Some(range) = identifier_range_around(doc, doc.selection.head) {
            range
        } else {
            return;
        };
        let input = doc.text().substring(from, to);
        let converted = convert_case(&input, style);
        if converted == input {
            return;
        }
        if let Some(doc) = self.editor.active_mut() {
            doc.selection = Selection::new(from, to);
        }
        self.run(Command::Paste(converted));
    }
}

fn token_around_caret(doc: &winc_editor::Document, pos: usize) -> Option<String> {
    let text = doc.text();
    let line = text.line_of(pos);
    let line_start = text.line_start(line);
    let line_str = text.line_content(line).slice().to_string();
    let chars: Vec<char> = line_str.chars().collect();
    let col = pos.saturating_sub(line_start).min(chars.len());
    let is_jwt_ch = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '=');
    let mut s = col;
    while s > 0 && is_jwt_ch(chars[s - 1]) {
        s -= 1;
    }
    let mut e = col;
    while e < chars.len() && is_jwt_ch(chars[e]) {
        e += 1;
    }
    if e > s {
        Some(chars[s..e].iter().collect())
    } else {
        None
    }
}

fn identifier_range_around(doc: &winc_editor::Document, pos: usize) -> Option<(usize, usize)> {
    let text = doc.text();
    let line = text.line_of(pos);
    let line_start = text.line_start(line);
    let line_str = text.line_content(line).slice().to_string();
    let chars: Vec<char> = line_str.chars().collect();
    let col = pos.saturating_sub(line_start).min(chars.len());
    let is_ident = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    let mut s = col;
    while s > 0 && is_ident(chars[s - 1]) {
        s -= 1;
    }
    let mut e = col;
    while e < chars.len() && is_ident(chars[e]) {
        e += 1;
    }
    (e > s).then_some((line_start + s, line_start + e))
}

// ---------------------------------------------------------------------------
// JWT 解码
// ---------------------------------------------------------------------------

/// 解码 JWT（`header.payload.signature`）并返回格式化 JSON 字符串。
pub(crate) fn decode_jwt(raw: &str, now_secs: i64) -> Result<String, &'static str> {
    let token = raw
        .trim()
        .strip_prefix("Bearer ")
        .or_else(|| raw.trim().strip_prefix("bearer "))
        .unwrap_or(raw.trim())
        .trim_matches('"')
        .trim_matches('\'');
    let mut parts = token.split('.');
    let header_b64 = parts.next().ok_or("missing header")?;
    let payload_b64 = parts.next().ok_or("missing payload")?;
    let sig_b64 = parts.next().unwrap_or("");
    if header_b64.is_empty() || payload_b64.is_empty() {
        return Err("empty segment");
    }
    let header_bytes = base64url_decode(header_b64)?;
    let payload_bytes = base64url_decode(payload_b64)?;
    let header_str = std::str::from_utf8(&header_bytes).map_err(|_| "header utf8")?;
    let payload_str = std::str::from_utf8(&payload_bytes).map_err(|_| "payload utf8")?;
    let header_json = Json::parse(header_str).ok_or("header json")?;
    let payload_json = Json::parse(payload_str).ok_or("payload json")?;

    let mut meta = BTreeMap::new();
    if let Some(obj) = payload_json.as_object() {
        for field in ["iat", "nbf", "exp"] {
            if let Some(Json::Number(n)) = obj.get(field) {
                let ts = *n as i64;
                meta.insert(format!("{field}_utc"), Json::String(format_utc_secs(ts)));
                if field == "exp" {
                    meta.insert("expired".to_owned(), Json::Bool(now_secs > ts));
                }
            }
        }
    }
    meta.insert(
        "has_signature".to_owned(),
        Json::Bool(!sig_b64.trim().is_empty()),
    );

    let mut root = BTreeMap::new();
    root.insert("header".to_owned(), header_json);
    root.insert("payload".to_owned(), payload_json);
    root.insert("meta".to_owned(), Json::Object(meta));
    Ok(Json::Object(root).pretty())
}

fn base64url_decode(input: &str) -> Result<Vec<u8>, &'static str> {
    let mut vals = Vec::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_whitespace() || b == b'=' {
            continue;
        }
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return Err("invalid base64url"),
        };
        vals.push(v);
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    let mut i = 0;
    while i + 1 < vals.len() {
        let a = vals[i];
        let b = vals[i + 1];
        out.push((a << 2) | (b >> 4));
        if i + 2 < vals.len() {
            let c = vals[i + 2];
            out.push((b << 4) | (c >> 2));
            if i + 3 < vals.len() {
                let d = vals[i + 3];
                out.push((c << 6) | d);
            }
        }
        i += 4;
    }
    Ok(out)
}

fn format_utc_secs(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;
    // Howard Hinnant civil-from-days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

// ---------------------------------------------------------------------------
// YAML ↔ JSON 与 Spring Boot Properties ↔ YAML
// ---------------------------------------------------------------------------

/// 将常见配置 YAML 转换为格式化 JSON。
pub(crate) fn yaml_to_json(src: &str) -> Result<String, String> {
    let json = parse_yaml(src).ok_or_else(|| t!("devtools-invalid-yaml").to_owned())?;
    Ok(json.pretty())
}

/// 将 JSON（支持 JSONC）转换为缩进整洁的 YAML。
pub(crate) fn json_to_yaml(src: &str) -> Result<String, String> {
    let (json, _) =
        Json::parse_jsonc(src).ok_or_else(|| t!("transform-invalid-json").to_owned())?;
    Ok(emit_yaml(&json, 0))
}

/// 将 `.properties` 扁平键值（含 `a.b.c` 与 `list[0]`）转为 YAML。
pub(crate) fn properties_to_yaml(src: &str) -> Result<String, String> {
    let mut root = Json::Object(BTreeMap::new());
    let mut any = false;
    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let split = line.find('=').or_else(|| line.find(':'));
        let Some(pos) = split else {
            continue;
        };
        let key = line[..pos].trim();
        let val = line[pos + 1..].trim();
        if key.is_empty() {
            continue;
        }
        any = true;
        let segments: Vec<&str> = key.split('.').collect();
        insert_prop_path(&mut root, &segments, parse_yaml_scalar(val));
    }
    if !any {
        return Err(t!("devtools-invalid-properties").to_owned());
    }
    Ok(emit_yaml(&root, 0))
}

/// 将 YAML 转换为 Spring Boot 风格的扁平 `.properties`。
pub(crate) fn yaml_to_properties(src: &str) -> Result<String, String> {
    let json = parse_yaml(src).ok_or_else(|| t!("devtools-invalid-yaml").to_owned())?;
    let mut lines = Vec::new();
    flatten_to_properties(&json, "", &mut lines);
    if lines.is_empty() {
        return Err(t!("devtools-invalid-yaml").to_owned());
    }
    Ok(lines.join("\n"))
}

fn insert_prop_path(target: &mut Json, segments: &[&str], value: Json) {
    let Some((&head, rest)) = segments.split_first() else {
        *target = value;
        return;
    };
    if !matches!(target, Json::Object(_)) {
        *target = Json::Object(BTreeMap::new());
    }
    let Json::Object(map) = target else {
        return;
    };
    if let Some((base, idx_str)) = head.strip_suffix(']').and_then(|s| s.split_once('['))
        && let Ok(idx) = idx_str.parse::<usize>()
    {
        let entry = map
            .entry(base.to_owned())
            .or_insert_with(|| Json::Array(Vec::new()));
        if !matches!(entry, Json::Array(_)) {
            *entry = Json::Array(Vec::new());
        }
        if let Json::Array(arr) = entry {
            while arr.len() <= idx {
                arr.push(Json::Null);
            }
            if rest.is_empty() {
                arr[idx] = value;
            } else {
                insert_prop_path(&mut arr[idx], rest, value);
            }
        }
        return;
    }
    let entry = map
        .entry(head.to_owned())
        .or_insert_with(|| Json::Object(BTreeMap::new()));
    if rest.is_empty() {
        *entry = value;
    } else {
        insert_prop_path(entry, rest, value);
    }
}

fn flatten_to_properties(value: &Json, prefix: &str, out: &mut Vec<String>) {
    match value {
        Json::Object(map) => {
            for (k, v) in map {
                let next = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten_to_properties(v, &next, out);
            }
        }
        Json::Array(arr) => {
            for (i, v) in arr.iter().enumerate() {
                let next = format!("{prefix}[{i}]");
                flatten_to_properties(v, &next, out);
            }
        }
        Json::String(s) => out.push(format!("{prefix}={s}")),
        Json::Number(n) => out.push(format!("{prefix}={n}")),
        Json::Bool(b) => out.push(format!("{prefix}={b}")),
        Json::Null => out.push(format!("{prefix}=")),
    }
}

#[derive(Debug)]
struct YamlLine<'a> {
    indent: usize,
    text: &'a str,
}

fn parse_yaml(src: &str) -> Option<Json> {
    let trimmed = src.trim();
    if trimmed.is_empty() {
        return None;
    }
    if (trimmed.starts_with('{') || trimmed.starts_with('['))
        && let Some((j, _)) = Json::parse_jsonc(trimmed)
    {
        return Some(j);
    }
    let mut lines = Vec::new();
    for raw in src.lines() {
        let stripped = strip_yaml_comment(raw);
        let t = stripped.trim();
        if t.is_empty() || t == "---" || t == "..." {
            continue;
        }
        let indent = raw.bytes().take_while(|&b| b == b' ').count();
        lines.push(YamlLine { indent, text: t });
    }
    if lines.is_empty() {
        return None;
    }
    let mut idx = 0;
    parse_yaml_node(&lines, &mut idx, lines[0].indent)
}

fn strip_yaml_comment(raw: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let bytes = raw.as_bytes();
    for i in 0..bytes.len() {
        match bytes[i] {
            b'\'' if !in_double => in_single = !in_single,
            b'"' if !in_single && (i == 0 || bytes[i - 1] != b'\\') => in_double = !in_double,
            b'#' if !in_single && !in_double && (i == 0 || bytes[i - 1].is_ascii_whitespace()) => {
                return &raw[..i];
            }
            _ => {}
        }
    }
    raw
}

fn parse_yaml_node(lines: &[YamlLine<'_>], idx: &mut usize, indent: usize) -> Option<Json> {
    let cur = lines.get(*idx)?;
    if cur.text == "-" || cur.text.starts_with("- ") {
        parse_yaml_seq(lines, idx, indent)
    } else if split_yaml_kv(cur.text).is_some() {
        parse_yaml_map(lines, idx, indent)
    } else {
        *idx += 1;
        Some(parse_yaml_scalar(cur.text))
    }
}

fn parse_yaml_seq(lines: &[YamlLine<'_>], idx: &mut usize, indent: usize) -> Option<Json> {
    let mut arr = Vec::new();
    while let Some(line) = lines.get(*idx) {
        if line.indent < indent {
            break;
        }
        if line.indent > indent {
            break;
        }
        let rest = if line.text == "-" {
            ""
        } else if let Some(r) = line.text.strip_prefix("- ") {
            r.trim()
        } else {
            break;
        };
        *idx += 1;
        if rest.is_empty() {
            if let Some(next) = lines.get(*idx)
                && next.indent > indent
            {
                arr.push(parse_yaml_node(lines, idx, next.indent)?);
            } else {
                arr.push(Json::Null);
            }
        } else if let Some((k, v)) = split_yaml_kv(rest) {
            let mut map = BTreeMap::new();
            let val = if v.is_empty() {
                if let Some(next) = lines.get(*idx)
                    && next.indent > indent + 2
                {
                    parse_yaml_node(lines, idx, next.indent)?
                } else {
                    Json::Null
                }
            } else {
                parse_yaml_scalar(v)
            };
            map.insert(unquote_yaml_key(k), val);
            // 吸收同一数组元素下同缩进的后续键值对。
            while let Some(next) = lines.get(*idx) {
                if next.indent <= indent {
                    break;
                }
                let child_indent = next.indent;
                if let Some((ck, cv)) = split_yaml_kv(next.text) {
                    *idx += 1;
                    let cval = if cv.is_empty() {
                        if let Some(nn) = lines.get(*idx)
                            && nn.indent > child_indent
                        {
                            parse_yaml_node(lines, idx, nn.indent)?
                        } else {
                            Json::Null
                        }
                    } else {
                        parse_yaml_scalar(cv)
                    };
                    map.insert(unquote_yaml_key(ck), cval);
                } else {
                    break;
                }
            }
            arr.push(Json::Object(map));
        } else {
            arr.push(parse_yaml_scalar(rest));
        }
    }
    Some(Json::Array(arr))
}

fn parse_yaml_map(lines: &[YamlLine<'_>], idx: &mut usize, indent: usize) -> Option<Json> {
    let mut map = BTreeMap::new();
    while let Some(line) = lines.get(*idx) {
        if line.indent != indent {
            break;
        }
        let Some((k, v)) = split_yaml_kv(line.text) else {
            break;
        };
        *idx += 1;
        let val = if v.is_empty() {
            if let Some(next) = lines.get(*idx)
                && (next.indent > indent
                    || (next.indent == indent && (next.text == "-" || next.text.starts_with("- "))))
            {
                parse_yaml_node(lines, idx, next.indent)?
            } else {
                Json::Null
            }
        } else {
            parse_yaml_scalar(v)
        };
        map.insert(unquote_yaml_key(k), val);
    }
    Some(Json::Object(map))
}

fn split_yaml_kv(line: &str) -> Option<(&str, &str)> {
    let mut in_single = false;
    let mut in_double = false;
    let bytes = line.as_bytes();
    for i in 0..bytes.len() {
        match bytes[i] {
            b'\'' if !in_double => in_single = !in_single,
            b'"' if !in_single && (i == 0 || bytes[i - 1] != b'\\') => in_double = !in_double,
            b':' if !in_single && !in_double => {
                let after = i + 1;
                if after == bytes.len() || bytes[after].is_ascii_whitespace() {
                    let key = line[..i].trim();
                    if !key.is_empty() {
                        return Some((key, line[after..].trim()));
                    }
                }
            }
            _ => {}
        }
    }
    None
}

fn unquote_yaml_key(s: &str) -> String {
    if (s.starts_with('"') && s.ends_with('"') || s.starts_with('\'') && s.ends_with('\''))
        && s.len() >= 2
    {
        s[1..s.len() - 1].to_owned()
    } else {
        s.to_owned()
    }
}

fn parse_yaml_scalar(raw: &str) -> Json {
    let s = raw.trim();
    if s.is_empty() || s == "null" || s == "~" {
        return Json::Null;
    }
    if s == "true" {
        return Json::Bool(true);
    }
    if s == "false" {
        return Json::Bool(false);
    }
    if ((s.starts_with('[') && s.ends_with(']')) || (s.starts_with('{') && s.ends_with('}')))
        && let Some((j, _)) = Json::parse_jsonc(s)
    {
        return j;
    }
    if s.starts_with('"') && s.ends_with('"') && s.len() >= 2 {
        if let Some(Json::String(unescaped)) = Json::parse(s) {
            return Json::String(unescaped);
        }
        return Json::String(s[1..s.len() - 1].to_owned());
    }
    if s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2 {
        return Json::String(s[1..s.len() - 1].replace("''", "'"));
    }
    let looks_numeric =
        !s.starts_with('0') || s == "0" || s.starts_with("0.") || s.starts_with("-0.");
    if looks_numeric
        && let Ok(n) = s.parse::<f64>()
        && n.is_finite()
    {
        return Json::Number(n);
    }
    Json::String(s.to_owned())
}

fn emit_yaml(value: &Json, indent: usize) -> String {
    let mut out = String::new();
    write_yaml(value, indent, &mut out);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn write_yaml(value: &Json, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);
    match value {
        Json::Null => out.push_str("null"),
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Number(n) => {
            if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
                out.push_str(&format!("{}", *n as i64));
            } else {
                out.push_str(&n.to_string());
            }
        }
        Json::String(s) => out.push_str(&format_yaml_string(s)),
        Json::Array(arr) => {
            if arr.is_empty() {
                out.push_str("[]");
                return;
            }
            for (i, item) in arr.iter().enumerate() {
                if i > 0 {
                    out.push('\n');
                }
                out.push_str(&pad);
                match item {
                    Json::Object(m) if !m.is_empty() => {
                        out.push_str("-\n");
                        write_yaml(item, indent + 2, out);
                    }
                    Json::Array(a) if !a.is_empty() => {
                        out.push_str("-\n");
                        write_yaml(item, indent + 2, out);
                    }
                    _ => {
                        out.push_str("- ");
                        write_yaml(item, indent + 2, out);
                    }
                }
            }
        }
        Json::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            for (i, (k, v)) in map.iter().enumerate() {
                if i > 0 {
                    out.push('\n');
                }
                out.push_str(&pad);
                out.push_str(&format_yaml_key(k));
                match v {
                    Json::Object(m) if !m.is_empty() => {
                        out.push_str(":\n");
                        write_yaml(v, indent + 2, out);
                    }
                    Json::Array(a) if !a.is_empty() => {
                        out.push_str(":\n");
                        write_yaml(v, indent + 2, out);
                    }
                    _ => {
                        out.push_str(": ");
                        write_yaml(v, indent + 2, out);
                    }
                }
            }
        }
    }
}

fn format_yaml_key(k: &str) -> String {
    if k.is_empty()
        || k.contains(':')
        || k.contains('#')
        || k.contains(char::is_whitespace)
        || matches!(k, "true" | "false" | "null" | "~")
    {
        Json::String(k.to_owned()).compact()
    } else {
        k.to_owned()
    }
}

fn format_yaml_string(s: &str) -> String {
    let needs_quote = s.is_empty()
        || s.starts_with(char::is_whitespace)
        || s.ends_with(char::is_whitespace)
        || matches!(s, "true" | "false" | "null" | "~" | "yes" | "no")
        || s.parse::<f64>().is_ok()
        || s.chars().any(|c| {
            matches!(
                c,
                ':' | '#'
                    | '\n'
                    | '\r'
                    | '\t'
                    | '['
                    | ']'
                    | '{'
                    | '}'
                    | ','
                    | '"'
                    | '\''
                    | '&'
                    | '*'
                    | '!'
                    | '|'
                    | '>'
                    | '%'
                    | '@'
                    | '`'
            )
        });
    if needs_quote {
        Json::String(s.to_owned()).compact()
    } else {
        s.to_owned()
    }
}

// ---------------------------------------------------------------------------
// UUID v4 生成
// ---------------------------------------------------------------------------

static UUID_SEQ: AtomicU64 = AtomicU64::new(1);

/// 生成符合 RFC 4122 的随机 UUID v4 字符串（小写连字符格式）。
pub(crate) fn generate_uuid_v4() -> String {
    let mut bytes = [0u8; 16];
    let filled = read_os_random(&mut bytes);
    if !filled {
        let mut h1 = RandomState::new().build_hasher();
        let mut h2 = RandomState::new().build_hasher();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let seq = UUID_SEQ.fetch_add(1, Ordering::Relaxed);
        h1.write_u128(now);
        h1.write_u64(seq);
        h2.write_u64(seq.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        h2.write_u128(now.rotate_left(37));
        bytes[..8].copy_from_slice(&h1.finish().to_le_bytes());
        bytes[8..].copy_from_slice(&h2.finish().to_le_bytes());
    }
    bytes[6] = (bytes[6] & 0x0F) | 0x40; // version 4
    bytes[8] = (bytes[8] & 0x3F) | 0x80; // RFC 4122 variant
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15],
    )
}

#[cfg(unix)]
#[allow(
    clippy::disallowed_methods,
    reason = "从 /dev/urandom 读取 UUID 随机熵"
)]
fn read_os_random(buf: &mut [u8]) -> bool {
    use std::io::Read;
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(buf))
        .is_ok()
}

#[cfg(not(unix))]
fn read_os_random(_buf: &mut [u8]) -> bool {
    false
}

// ---------------------------------------------------------------------------
// 命名风格转换
// ---------------------------------------------------------------------------

/// 将单个标识符（或多词短语）转换为目标命名风格。
pub(crate) fn convert_case(input: &str, style: CaseStyle) -> String {
    let words = split_identifier_words(input);
    if words.is_empty() {
        return input.to_owned();
    }
    match style {
        CaseStyle::Snake => words
            .iter()
            .map(|w| w.to_ascii_lowercase())
            .collect::<Vec<_>>()
            .join("_"),
        CaseStyle::Kebab => words
            .iter()
            .map(|w| w.to_ascii_lowercase())
            .collect::<Vec<_>>()
            .join("-"),
        CaseStyle::Pascal => words.iter().map(|w| capitalize(w)).collect::<String>(),
        CaseStyle::Camel => {
            let mut out = String::new();
            for (i, w) in words.iter().enumerate() {
                if i == 0 {
                    out.push_str(&w.to_ascii_lowercase());
                } else {
                    out.push_str(&capitalize(w));
                }
            }
            out
        }
    }
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = String::new();
    for c in first.to_uppercase() {
        out.push(c);
    }
    for c in chars {
        for lc in c.to_lowercase() {
            out.push(lc);
        }
    }
    out
}

fn split_identifier_words(input: &str) -> Vec<String> {
    let chars: Vec<char> = input.chars().collect();
    let mut words = Vec::new();
    let mut cur = String::new();
    for i in 0..chars.len() {
        let c = chars[i];
        if !c.is_alphanumeric() {
            if !cur.is_empty() {
                words.push(std::mem::take(&mut cur));
            }
            continue;
        }
        if !cur.is_empty() {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            let boundary = (prev.is_lowercase() && c.is_uppercase())
                || (prev.is_uppercase() && c.is_uppercase() && next_lower)
                || (prev.is_ascii_digit() && c.is_alphabetic());
            if boundary {
                words.push(std::mem::take(&mut cur));
            }
        }
        cur.push(c);
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    words
}

// ---------------------------------------------------------------------------
// MD5 (RFC 1321) 与 SHA-256 (FIPS 180-4)
// ---------------------------------------------------------------------------

/// 计算字节切片的 32 位小写十六进制 MD5 摘要。
pub(crate) fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76a_a478,
        0xe8c7_b756,
        0x2420_70db,
        0xc1bd_ceee,
        0xf57c_0faf,
        0x4787_c62a,
        0xa830_4613,
        0xfd46_9501,
        0x6980_98d8,
        0x8b44_f7af,
        0xffff_5bb1,
        0x895c_d7be,
        0x6b90_1122,
        0xfd98_7193,
        0xa679_438e,
        0x49b4_0821,
        0xf61e_2562,
        0xc040_b340,
        0x265e_5a51,
        0xe9b6_c7aa,
        0xd62f_105d,
        0x0244_1453,
        0xd8a1_e681,
        0xe7d3_fbc8,
        0x21e1_cde6,
        0xc337_07d6,
        0xf4d5_0d87,
        0x455a_14ed,
        0xa9e3_e905,
        0xfcef_a3f8,
        0x676f_02d9,
        0x8d2a_4c8a,
        0xfffa_3942,
        0x8771_f681,
        0x6d9d_6122,
        0xfde5_380c,
        0xa4be_ea44,
        0x4bde_cfa9,
        0xf6bb_4b60,
        0xbebf_bc70,
        0x289b_7ec6,
        0xeaa1_27fa,
        0xd4ef_3085,
        0x0488_1d05,
        0xd9d4_d039,
        0xe6db_99e5,
        0x1fa2_7cf8,
        0xc4ac_5665,
        0xf429_2244,
        0x432a_ff97,
        0xab94_23a7,
        0xfc93_a039,
        0x655b_59c3,
        0x8f0c_cc92,
        0xffef_f47d,
        0x8584_5dd1,
        0x6fa8_7e4f,
        0xfe2c_e6e0,
        0xa301_4314,
        0x4e08_11a1,
        0xf753_7e82,
        0xbd3a_f235,
        0x2ad7_d2bb,
        0xeb86_d391,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let (mut a0, mut b0, mut c0, mut d0) = (
        0x6745_2301u32,
        0xefcd_ab89u32,
        0x98ba_dcfeu32,
        0x1032_5476u32,
    );
    for chunk in msg.as_chunks::<64>().0 {
        let mut m = [0u32; 16];
        for (i, w) in m.iter_mut().enumerate() {
            *w = u32::from_le_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(K[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = String::with_capacity(32);
    for word in [a0, b0, c0, d0] {
        for byte in word.to_le_bytes() {
            out.push_str(&format!("{byte:02x}"));
        }
    }
    out
}

/// 计算字节切片的 64 位小写十六进制 SHA-256 摘要。
pub(crate) fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];
    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        let next = [a, b, c, d, e, f, g, hh];
        for i in 0..8 {
            h[i] = h[i].wrapping_add(next[i]);
        }
    }
    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_match_official_rfc_vectors() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5_hex(b"message digest"),
            "f96b697d7cb7938d525a2f31aaf161d0"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn decodes_jwt_header_payload_and_expiry() {
        // {"alg":"HS256","typ":"JWT"} . {"sub":"42","exp":1700000000} . sig
        let token =
            "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiI0MiIsImV4cCI6MTcwMDAwMDAwMH0.abc";
        let decoded = decode_jwt(token, 1_700_000_010).unwrap();
        assert!(decoded.contains("\"alg\": \"HS256\""));
        assert!(decoded.contains("\"sub\": \"42\""));
        assert!(decoded.contains("\"expired\": true"));
        assert!(decoded.contains("2023-11-14T22:13:20Z"));
    }

    #[test]
    fn round_trips_yaml_json_and_properties() {
        let props = "server.port=8080\nspring.application.name=winc\nlist[0]=alpha\nlist[1]=beta\n";
        let yaml = properties_to_yaml(props).unwrap();
        assert!(yaml.contains("port: 8080"));
        assert!(yaml.contains("name: winc"));
        let json = yaml_to_json(&yaml).unwrap();
        assert!(json.contains("\"port\": 8080"));
        let back_props = yaml_to_properties(&yaml).unwrap();
        assert!(back_props.contains("server.port=8080"));
        assert!(back_props.contains("spring.application.name=winc"));
        assert!(back_props.contains("list[0]=alpha"));
        assert!(back_props.contains("list[1]=beta"));
    }

    #[test]
    fn converts_identifier_cases_and_generates_valid_uuid() {
        assert_eq!(
            convert_case("HTTPServerConfig", CaseStyle::Snake),
            "http_server_config"
        );
        assert_eq!(
            convert_case("http_server_config", CaseStyle::Camel),
            "httpServerConfig"
        );
        assert_eq!(
            convert_case("http-server-config", CaseStyle::Pascal),
            "HttpServerConfig"
        );
        assert_eq!(
            convert_case("httpServerConfig", CaseStyle::Kebab),
            "http-server-config"
        );

        let uuid = generate_uuid_v4();
        assert_eq!(uuid.len(), 36);
        assert_eq!(uuid.as_bytes()[14], b'4');
        assert!(matches!(uuid.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));
    }
}
