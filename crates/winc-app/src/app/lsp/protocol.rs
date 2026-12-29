//! LSP（Language Server Protocol）JSON-RPC 2.0 帧编解码、URI 转换以及请求/响应报文解析。
//!
//! 全部基于 `std` 与 `winc_config::Json` 实现，零外部依赖。

use std::collections::BTreeMap;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};

use winc_config::Json;

use crate::app::editor::diagnostics::{Diagnostic, DiagnosticLevel};

/// LSP 返回的单条文本编辑。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LspTextEdit {
    pub path: PathBuf,
    pub version: Option<i32>,
    pub start_line: usize,
    pub start_col: usize,
    pub end_line: usize,
    pub end_col: usize,
    pub new_text: String,
}

/// LSP 返回的一条 Code Action（快速修复 / 重构建议）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LspCodeAction {
    pub title: String,
    pub kind: String,
    pub edits: Vec<LspTextEdit>,
}

/// LSP 返回的一条补全候选。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LspCompletion {
    pub label: String,
    pub insert_text: String,
    pub detail: String,
    pub kind: Option<u64>,
}

/// 按 LSP 协议编码为 `Content-Length: N\r\n\r\n<json>` 字节帧。
pub(crate) fn encode_message(msg: &Json) -> Vec<u8> {
    let body = msg.compact();
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    let mut out = Vec::with_capacity(header.len() + body.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(body.as_bytes());
    out
}

/// 从带缓冲的流中读取下一帧 JSON-RPC 消息；遇到 EOF 返回 `Ok(None)`。
pub(crate) fn read_message<R: BufRead>(reader: &mut R) -> io::Result<Option<Json>> {
    let mut content_length: Option<usize> = None;
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if content_length.is_some() {
                break;
            }
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-length")
            && let Ok(len) = v.trim().parse::<usize>()
        {
            content_length = Some(len);
        }
    }
    let len = content_length.unwrap_or(0);
    if len == 0 || len > 32 * 1024 * 1024 {
        return Ok(None);
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    let text = String::from_utf8_lossy(&buf);
    Ok(Json::parse(&text))
}

/// 将本机文件路径转换为 `file://` URI（对空格与非 ASCII 字符做百分号编码）。
pub(crate) fn path_to_uri(path: &Path) -> String {
    let raw = path.to_string_lossy();
    #[cfg(windows)]
    let raw = raw.trim_start_matches(r"\\?\").replace('\\', "/");
    let mut out = String::from("file://");
    if !raw.starts_with('/') {
        out.push('/');
    }
    for byte in raw.as_bytes() {
        let keep =
            byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~' | b':');
        if keep {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// 将 `file://` URI 解码回本机路径。
pub(crate) fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') || rest.contains(['?', '#']) {
        return None;
    }
    let mut bytes = Vec::with_capacity(rest.len());
    let mut raw = rest.bytes();
    while let Some(byte) = raw.next() {
        bytes.push(if byte == b'%' {
            let h = char::from(raw.next()?).to_digit(16)?;
            let l = char::from(raw.next()?).to_digit(16)?;
            ((h << 4) | l) as u8
        } else {
            byte
        });
    }
    let decoded = String::from_utf8(bytes).ok()?;
    if decoded.contains('\0') || decoded.starts_with("//") {
        return None;
    }
    #[cfg(windows)]
    let decoded = if decoded.as_bytes().get(2) == Some(&b':') {
        &decoded[1..]
    } else {
        &decoded
    };
    Some(PathBuf::from(decoded))
}

pub(crate) fn json_f64(j: &Json) -> Option<f64> {
    match j {
        Json::Number(n) => Some(*n),
        _ => None,
    }
}

pub(crate) fn json_obj(entries: Vec<(&str, Json)>) -> Json {
    let mut map = BTreeMap::new();
    for (k, v) in entries {
        map.insert(k.to_owned(), v);
    }
    Json::Object(map)
}

pub(crate) fn build_request(id: u64, method: &str, params: Json) -> Json {
    json_obj(vec![
        ("jsonrpc", Json::String("2.0".to_owned())),
        ("id", Json::Number(id as f64)),
        ("method", Json::String(method.to_owned())),
        ("params", params),
    ])
}

pub(crate) fn build_notification(method: &str, params: Json) -> Json {
    json_obj(vec![
        ("jsonrpc", Json::String("2.0".to_owned())),
        ("method", Json::String(method.to_owned())),
        ("params", params),
    ])
}

pub(crate) fn build_initialize(id: u64, root: Option<&Path>) -> Json {
    let root_uri = root
        .map(|p| Json::String(path_to_uri(p)))
        .unwrap_or(Json::Null);
    let capabilities = json_obj(vec![(
        "textDocument",
        json_obj(vec![
            ("publishDiagnostics", json_obj(vec![])),
            (
                "hover",
                json_obj(vec![(
                    "contentFormat",
                    Json::Array(vec![
                        Json::String("markdown".to_owned()),
                        Json::String("plaintext".to_owned()),
                    ]),
                )]),
            ),
            ("definition", json_obj(vec![])),
            ("completion", json_obj(vec![])),
            ("codeAction", json_obj(vec![])),
        ]),
    )]);
    let params = json_obj(vec![
        ("processId", Json::Number(std::process::id() as f64)),
        ("rootUri", root_uri),
        ("capabilities", capabilities),
        (
            "clientInfo",
            json_obj(vec![
                ("name", Json::String("Winc".to_owned())),
                (
                    "version",
                    Json::String(env!("CARGO_PKG_VERSION").to_owned()),
                ),
            ]),
        ),
    ]);
    build_request(id, "initialize", params)
}

pub(crate) fn build_did_open(path: &Path, lang_id: &str, version: i32, text: String) -> Json {
    build_notification(
        "textDocument/didOpen",
        json_obj(vec![(
            "textDocument",
            json_obj(vec![
                ("uri", Json::String(path_to_uri(path))),
                ("languageId", Json::String(lang_id.to_owned())),
                ("version", Json::Number(f64::from(version))),
                ("text", Json::String(text)),
            ]),
        )]),
    )
}

pub(crate) fn build_did_change(path: &Path, version: i32, text: String) -> Json {
    build_notification(
        "textDocument/didChange",
        json_obj(vec![
            (
                "textDocument",
                json_obj(vec![
                    ("uri", Json::String(path_to_uri(path))),
                    ("version", Json::Number(f64::from(version))),
                ]),
            ),
            (
                "contentChanges",
                Json::Array(vec![json_obj(vec![("text", Json::String(text))])]),
            ),
        ]),
    )
}

/// 一次 `textDocument/didChange` 的增量内容：在旧文本的 `start..end` 范围替换为 `text`。
///
/// 坐标为 LSP 的（行，UTF-16 码元列），行从 0 起。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IncrementalChange {
    pub start: (usize, usize),
    pub end: (usize, usize),
    pub text: String,
}

/// 按 `change` 构造带 `range` 的 `textDocument/didChange` 增量通知。
pub(crate) fn build_did_change_range(
    path: &Path,
    version: i32,
    change: &IncrementalChange,
) -> Json {
    let position = |(line, character): (usize, usize)| {
        json_obj(vec![
            ("line", Json::Number(line as f64)),
            ("character", Json::Number(character as f64)),
        ])
    };
    build_notification(
        "textDocument/didChange",
        json_obj(vec![
            (
                "textDocument",
                json_obj(vec![
                    ("uri", Json::String(path_to_uri(path))),
                    ("version", Json::Number(f64::from(version))),
                ]),
            ),
            (
                "contentChanges",
                Json::Array(vec![json_obj(vec![
                    (
                        "range",
                        json_obj(vec![
                            ("start", position(change.start)),
                            ("end", position(change.end)),
                        ]),
                    ),
                    ("text", Json::String(change.text.clone())),
                ])]),
            ),
        ]),
    )
}

/// 构造 `textDocument/didClose` 通知。
pub(crate) fn build_did_close(path: &Path) -> Json {
    build_notification(
        "textDocument/didClose",
        json_obj(vec![(
            "textDocument",
            json_obj(vec![("uri", Json::String(path_to_uri(path)))]),
        )]),
    )
}

/// 语言服务器在 `initialize` 响应中是否要求增量同步（`textDocumentSync` 的 `change` 为 2）。
///
/// `textDocumentSync` 可以是数字（1 全文、2 增量），也可以是带 `change` 字段的对象；
/// 没有声明时按全文处理。
pub(super) fn incremental_sync(result: &Json) -> bool {
    let Some(sync) = result
        .as_object()
        .and_then(|capabilities| capabilities.get("capabilities"))
        .and_then(Json::as_object)
        .and_then(|capabilities| capabilities.get("textDocumentSync"))
    else {
        return false;
    };
    match sync {
        Json::Number(kind) => *kind as i64 == 2,
        Json::Object(fields) => fields
            .get("change")
            .and_then(json_f64)
            .is_some_and(|kind| kind as i64 == 2),
        _ => false,
    }
}

/// 返回 `old` 与 `new` 之间的最小单段替换，坐标按 `old` 计算。
///
/// 两者相同时返回 `None`；文本中含 `\r`（CRLF/CR 换行在 UTF-16 坐标里不能按字符精确表达）
/// 时也返回 `None`，调用方应发送全文。
pub(crate) fn incremental_change(old: &str, new: &str) -> Option<IncrementalChange> {
    if old == new || old.contains('\r') || new.contains('\r') {
        return None;
    }
    let old_b = old.as_bytes();
    let new_b = new.as_bytes();
    let max_prefix = old_b.len().min(new_b.len());
    let mut prefix = 0;
    while prefix < max_prefix && old_b[prefix] == new_b[prefix] {
        prefix += 1;
    }
    while prefix > 0 && (!old.is_char_boundary(prefix) || !new.is_char_boundary(prefix)) {
        prefix -= 1;
    }
    let max_suffix = (old_b.len() - prefix).min(new_b.len() - prefix);
    let mut suffix = 0;
    while suffix < max_suffix && old_b[old_b.len() - 1 - suffix] == new_b[new_b.len() - 1 - suffix]
    {
        suffix += 1;
    }
    while suffix > 0
        && (!old.is_char_boundary(old_b.len() - suffix)
            || !new.is_char_boundary(new_b.len() - suffix))
    {
        suffix -= 1;
    }
    let old_end = old_b.len() - suffix;
    let new_end = new_b.len() - suffix;
    Some(IncrementalChange {
        start: utf16_position(&old[..prefix]),
        end: utf16_position(&old[..old_end]),
        text: new[prefix..new_end].to_owned(),
    })
}

/// 返回文本 `text` 末尾在 `\n` 换行文本中的（行，UTF-16 码元列）。`text` 不能含 `\r`。
fn utf16_position(text: &str) -> (usize, usize) {
    let mut line = 0;
    let mut column = 0;
    for ch in text.chars() {
        if ch == '\n' {
            line += 1;
            column = 0;
        } else {
            column += ch.len_utf16();
        }
    }
    (line, column)
}

/// 只有服务器在 initialize 响应中要求时，didSave 才需要附带全文。
pub(super) fn save_includes_text(result: &Json) -> bool {
    ["capabilities", "textDocumentSync", "save", "includeText"]
        .into_iter()
        .try_fold(result, |json, key| json.as_object()?.get(key))
        .and_then(Json::as_bool)
        == Some(true)
}

pub(crate) fn build_did_save(path: &Path, text: Option<String>) -> Json {
    let mut entries = vec![(
        "textDocument",
        json_obj(vec![("uri", Json::String(path_to_uri(path)))]),
    )];
    if let Some(t) = text {
        entries.push(("text", Json::String(t)));
    }
    build_notification("textDocument/didSave", json_obj(entries))
}

pub(crate) fn build_text_doc_pos(path: &Path, line: usize, col: usize) -> Json {
    json_obj(vec![
        (
            "textDocument",
            json_obj(vec![("uri", Json::String(path_to_uri(path)))]),
        ),
        (
            "position",
            json_obj(vec![
                ("line", Json::Number(line as f64)),
                ("character", Json::Number(col as f64)),
            ]),
        ),
    ])
}

pub(crate) fn build_code_action_params(
    path: &Path,
    start_line: usize,
    start_col: usize,
    end_line: usize,
    end_col: usize,
) -> Json {
    json_obj(vec![
        (
            "textDocument",
            json_obj(vec![("uri", Json::String(path_to_uri(path)))]),
        ),
        (
            "range",
            json_obj(vec![
                (
                    "start",
                    json_obj(vec![
                        ("line", Json::Number(start_line as f64)),
                        ("character", Json::Number(start_col as f64)),
                    ]),
                ),
                (
                    "end",
                    json_obj(vec![
                        ("line", Json::Number(end_line as f64)),
                        ("character", Json::Number(end_col as f64)),
                    ]),
                ),
            ]),
        ),
        (
            "context",
            json_obj(vec![("diagnostics", Json::Array(vec![]))]),
        ),
    ])
}

/// 解析 `textDocument/publishDiagnostics` 通知参数。
pub(crate) fn parse_publish_diagnostics(params: &Json) -> Option<(PathBuf, Vec<Diagnostic>)> {
    let obj = params.as_object()?;
    let uri = obj.get("uri")?.as_str()?;
    let path = uri_to_path(uri)?;
    let arr = obj.get("diagnostics")?.as_array()?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(d) = item.as_object() else {
            continue;
        };
        let Some(message) = d.get("message").and_then(Json::as_str) else {
            continue;
        };
        let Some(range) = d.get("range").and_then(Json::as_object) else {
            continue;
        };
        let Some(start) = range.get("start").and_then(Json::as_object) else {
            continue;
        };
        let line = start
            .get("line")
            .and_then(json_f64)
            .map_or(0, |v| v.max(0.0) as usize);
        let col = start
            .get("character")
            .and_then(json_f64)
            .map_or(0, |v| v.max(0.0) as usize);
        let end_col = range.get("end").and_then(Json::as_object).and_then(|e| {
            let end_line = e
                .get("line")
                .and_then(json_f64)
                .map_or(line, |v| v.max(0.0) as usize);
            (end_line == line)
                .then(|| {
                    e.get("character")
                        .and_then(json_f64)
                        .map(|v| v.max(0.0) as usize)
                })
                .flatten()
        });
        let severity = d.get("severity").and_then(json_f64).map(|v| v as u32);
        let level = match severity {
            Some(1) => DiagnosticLevel::Error,
            Some(2) => DiagnosticLevel::Warning,
            _ => DiagnosticLevel::Info,
        };
        out.push(Diagnostic {
            path: path.clone(),
            line,
            col,
            end_col,
            level,
            message: message.to_owned(),
        });
    }
    Some((path, out))
}

/// 解析 `textDocument/hover` 响应的 `result` 字段为纯可读文本。
pub(crate) fn parse_hover_text(result: &Json) -> Option<String> {
    let contents = result.as_object()?.get("contents")?;
    extract_hover_contents(contents)
}

fn extract_hover_contents(val: &Json) -> Option<String> {
    match val {
        Json::String(s) => (!s.trim().is_empty()).then(|| s.trim().to_owned()),
        Json::Object(obj) => obj
            .get("value")
            .and_then(Json::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        Json::Array(arr) => {
            let parts: Vec<String> = arr.iter().filter_map(extract_hover_contents).collect();
            (!parts.is_empty()).then(|| parts.join("\n\n"))
        }
        _ => None,
    }
}

/// 解析 `textDocument/definition` 响应为 `(PathBuf, line, col)` 列表。
pub(crate) fn parse_definition_locations(result: &Json) -> Vec<(PathBuf, usize, usize)> {
    let mut out = Vec::new();
    match result {
        Json::Object(_) => {
            if let Some(loc) = parse_single_location(result) {
                out.push(loc);
            }
        }
        Json::Array(arr) => {
            for item in arr {
                if let Some(loc) = parse_single_location(item) {
                    out.push(loc);
                }
            }
        }
        _ => {}
    }
    out
}

fn parse_single_location(val: &Json) -> Option<(PathBuf, usize, usize)> {
    let obj = val.as_object()?;
    let uri = obj
        .get("uri")
        .or_else(|| obj.get("targetUri"))
        .and_then(Json::as_str)?;
    let path = uri_to_path(uri)?;
    let range = obj
        .get("range")
        .or_else(|| obj.get("targetSelectionRange"))
        .or_else(|| obj.get("targetRange"))
        .and_then(Json::as_object)?;
    let start = range.get("start").and_then(Json::as_object)?;
    let line = start
        .get("line")
        .and_then(json_f64)
        .map_or(0, |v| v.max(0.0) as usize);
    let col = start
        .get("character")
        .and_then(json_f64)
        .map_or(0, |v| v.max(0.0) as usize);
    Some((path, line, col))
}

/// 解析 `textDocument/completion` 响应（兼容数组与 `CompletionList`）。
pub(crate) fn parse_completion_items(result: &Json) -> Vec<LspCompletion> {
    let arr = match result {
        Json::Array(a) => a,
        Json::Object(o) => match o.get("items").and_then(Json::as_array) {
            Some(a) => a,
            None => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    let mut out = Vec::new();
    for item in arr.iter().take(60) {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let Some(label) = obj.get("label").and_then(Json::as_str) else {
            continue;
        };
        let insert_text = obj
            .get("insertText")
            .and_then(Json::as_str)
            .unwrap_or(label)
            .to_owned();
        let detail = obj
            .get("detail")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_owned();
        let kind = obj.get("kind").and_then(json_f64).map(|v| v as u64);
        out.push(LspCompletion {
            label: label.to_owned(),
            insert_text,
            detail,
            kind,
        });
    }
    out
}

/// 解析 `textDocument/codeAction` 响应并提取其中的 `WorkspaceEdit` 编辑操作。
pub(crate) fn parse_code_actions(result: &Json) -> Result<Vec<LspCodeAction>, ()> {
    if matches!(result, Json::Null) {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let mut invalid = false;
    for item in result.as_array().ok_or(())? {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let Some(edit) = obj.get("edit") else {
            continue;
        };
        if obj.contains_key("disabled") {
            continue;
        }
        // 不可只保留一项修复中能解析的部分（例如忽略重命名但仍修改引用）。
        let (Some(title), Some(edits)) = (
            obj.get("title").and_then(Json::as_str),
            parse_workspace_edit(edit),
        ) else {
            invalid = true;
            continue;
        };
        if !edits.is_empty() {
            out.push(LspCodeAction {
                title: title.to_owned(),
                kind: obj
                    .get("kind")
                    .and_then(Json::as_str)
                    .unwrap_or("quickfix")
                    .to_owned(),
                edits,
            });
        }
    }
    if invalid && out.is_empty() {
        Err(())
    } else {
        Ok(out)
    }
}

fn parse_workspace_edit(edit: &Json) -> Option<Vec<LspTextEdit>> {
    let obj = edit.as_object()?;
    let mut edits = Vec::new();
    match (obj.get("changes"), obj.get("documentChanges")) {
        (Some(changes), None) => {
            for (uri, list) in changes.as_object()? {
                collect_text_edits(uri, None, list, &mut edits)?;
            }
        }
        (None, Some(changes)) => {
            for change in changes.as_array()? {
                let change = change.as_object()?;
                let doc = change.get("textDocument")?.as_object()?;
                let version = match doc.get("version") {
                    None | Some(Json::Null) => None,
                    Some(value) => Some(integer(value)?),
                };
                collect_text_edits(
                    doc.get("uri")?.as_str()?,
                    version,
                    change.get("edits")?,
                    &mut edits,
                )?;
            }
        }
        _ => return None,
    }
    Some(edits)
}

fn integer(value: &Json) -> Option<i32> {
    let n = json_f64(value)?;
    let int = n as i32;
    (n == f64::from(int)).then_some(int)
}

fn collect_text_edits(
    uri: &str,
    version: Option<i32>,
    list: &Json,
    out: &mut Vec<LspTextEdit>,
) -> Option<()> {
    let path = uri_to_path(uri)?;
    let position = |value: &Json| -> Option<(usize, usize)> {
        let pos = value.as_object()?;
        Some((
            integer(pos.get("line")?)?.try_into().ok()?,
            integer(pos.get("character")?)?.try_into().ok()?,
        ))
    };
    for edit in list.as_array()? {
        let obj = edit.as_object()?;
        let range = obj.get("range")?.as_object()?;
        let (start_line, start_col) = position(range.get("start")?)?;
        let (end_line, end_col) = position(range.get("end")?)?;
        out.push(LspTextEdit {
            path: path.clone(),
            version,
            start_line,
            start_col,
            end_line,
            end_col,
            new_text: obj.get("newText")?.as_str()?.to_owned(),
        });
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn encodes_and_reads_json_rpc_content_length_frames() {
        let msg = build_initialize(1, Some(Path::new("/tmp/my project")));
        let encoded = encode_message(&msg);
        let mut cursor = Cursor::new(encoded);
        let decoded = read_message(&mut cursor).unwrap().unwrap();
        assert_eq!(
            decoded.as_object().unwrap().get("id"),
            Some(&Json::Number(1.0))
        );
        assert_eq!(read_message(&mut cursor).unwrap(), None);
    }

    #[test]
    fn incremental_changes_cover_insertions_deletions_and_utf16_positions() {
        let change = incremental_change("let x = 1;\n", "let x = 12;\n").unwrap();
        assert_eq!((change.start, change.end), ((0, 9), (0, 9)));
        assert_eq!(change.text, "2");

        let change = incremental_change("a\nb\n", "a\n\nb\n").unwrap();
        assert_eq!((change.start, change.end), ((1, 0), (1, 0)));
        assert_eq!(change.text, "\n");

        let change = incremental_change("😀 x", "😀 y").unwrap();
        assert_eq!((change.start, change.end), ((0, 3), (0, 4)));
        assert_eq!(change.text, "y");

        let change = incremental_change("hello world", "hello").unwrap();
        assert_eq!((change.start, change.end), ((0, 5), (0, 11)));
        assert!(change.text.is_empty());

        assert!(incremental_change("a\r\nb", "a\nb").is_none());
        assert!(incremental_change("same", "same").is_none());
    }

    #[test]
    fn detects_incremental_sync_and_builds_range_and_close_frames() {
        let full = Json::parse(r#"{"capabilities":{"textDocumentSync":1}}"#).unwrap();
        let incremental = Json::parse(r#"{"capabilities":{"textDocumentSync":2}}"#).unwrap();
        let object =
            Json::parse(r#"{"capabilities":{"textDocumentSync":{"openClose":true,"change":2}}}"#)
                .unwrap();
        let none = Json::parse(r#"{"capabilities":{}}"#).unwrap();
        assert!(!incremental_sync(&full));
        assert!(incremental_sync(&incremental));
        assert!(incremental_sync(&object));
        assert!(!incremental_sync(&none));

        let change = IncrementalChange {
            start: (1, 2),
            end: (1, 4),
            text: "x".into(),
        };
        let message = build_did_change_range(Path::new("/tmp/a.rs"), 3, &change).compact();
        assert!(message.contains("textDocument/didChange"));
        assert!(message.contains("\"range\""));
        assert!(message.contains("\"character\":2"));
        assert!(message.contains("\"version\":3"));
        let close = build_did_close(Path::new("/tmp/a.rs")).compact();
        assert!(close.contains("textDocument/didClose"));
    }

    #[test]
    fn round_trips_file_uri_with_spaces_and_unicode() {
        let original = PathBuf::from("/tmp/hello world/测试.rs");
        let uri = path_to_uri(&original);
        assert!(uri.starts_with("file:///tmp/hello%20world/"));
        assert_eq!(uri_to_path(&uri), Some(original));
    }

    #[test]
    fn parses_diagnostics_hover_definition_and_code_actions() {
        let diag_json = Json::parse(
            r#"{
                "uri": "file:///tmp/main.rs",
                "diagnostics": [{
                    "range": {"start": {"line": 2, "character": 4}, "end": {"line": 2, "character": 10}},
                    "severity": 1,
                    "message": "mismatched types"
                }]
            }"#,
        )
        .unwrap();
        let (path, diags) = parse_publish_diagnostics(&diag_json).unwrap();
        assert_eq!(path, PathBuf::from("/tmp/main.rs"));
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].level, DiagnosticLevel::Error);
        assert_eq!(diags[0].line, 2);
        assert_eq!(diags[0].col, 4);
        assert_eq!(diags[0].end_col, Some(10));

        let hover_json =
            Json::parse(r#"{"contents":{"kind":"markdown","value":"fn foo() -> i32"}}"#).unwrap();
        assert_eq!(
            parse_hover_text(&hover_json).as_deref(),
            Some("fn foo() -> i32")
        );

        let def_json = Json::parse(
            r#"[{"uri":"file:///tmp/lib.rs","range":{"start":{"line":9,"character":3},"end":{"line":9,"character":6}}}]"#,
        )
        .unwrap();
        assert_eq!(
            parse_definition_locations(&def_json),
            vec![(PathBuf::from("/tmp/lib.rs"), 9, 3)]
        );

        let action_json = Json::parse(
            r#"[{
                "title": "Add missing import",
                "kind": "quickfix",
                "edit": {
                    "changes": {
                        "file:///tmp/main.rs": [{
                            "range": {"start":{"line":0,"character":0},"end":{"line":0,"character":0}},
                            "newText": "use std::fmt;\n"
                        }]
                    }
                }
            }]"#,
        )
        .unwrap();
        let actions = parse_code_actions(&action_json).unwrap();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].title, "Add missing import");
        assert_eq!(actions[0].edits[0].new_text, "use std::fmt;\n");
    }
}
