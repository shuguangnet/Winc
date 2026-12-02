//! 轻量级内置 `.http` / `.rest` 接口调试客户端：解析光标所在的 `###` 请求块、加载
//! `http-client.env.json` 与文件内 `@var = val` 变量替换 `{{var}}`，在后台通过 `curl` 发送请求，
//! 并将响应状态码、耗时、响应头和自动格式化的 JSON 响应体展示在只读结果标签中。

use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use winc_config::Json;
use winc_core::Lines;
use winc_i18n::t;

use super::*;

/// 支持的 HTTP 方法列表。
const METHODS: &[&str] = &[
    "GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", "TRACE",
];

/// 解析后的单条 HTTP 请求。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HttpRequest {
    /// 可选请求名（来自 `### 名称`）。
    pub name: Option<String>,
    /// HTTP 方法（大写）。
    pub method: String,
    /// 完整请求 URL。
    pub url: String,
    /// 请求头列表 `(Key, Value)`。
    pub headers: Vec<(String, String)>,
    /// 请求体文本。
    pub body: String,
}

/// 后台 HTTP 请求的执行结果。
pub(crate) struct HttpResult {
    pub title: String,
    pub file_hint: String,
    pub content: String,
}

/// 后台 HTTP 请求共享槽位。
type HttpSlot = Arc<Mutex<Option<Result<HttpResult, String>>>>;

/// HTTP 客户端后台运行状态。
#[derive(Default)]
pub(crate) struct HttpClientState {
    pub running: bool,
    pending: Option<HttpSlot>,
}

/// 判断文档是否为 `.http` / `.rest` 文件或包含 HTTP 请求行。
pub(crate) fn is_http_doc(doc: &winc_editor::Document) -> bool {
    if let Some(ext) = doc
        .path
        .as_deref()
        .and_then(Path::extension)
        .and_then(|s| s.to_str())
        && (ext.eq_ignore_ascii_case("http") || ext.eq_ignore_ascii_case("rest"))
    {
        return true;
    }
    false
}

/// 解析整篇 `.http` 文本中光标所在行 `caret_line`（从 0 起）对应的 HTTP 请求块，并完成变量插值。
pub(crate) fn parse_request_at(
    text: &str,
    caret_line: usize,
    env_vars: &HashMap<String, String>,
) -> Option<HttpRequest> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return None;
    }
    let caret = caret_line.min(lines.len().saturating_sub(1));

    // 收集全文件顶层 `@key = value` 变量。
    let mut vars = env_vars.clone();
    for &line in &lines {
        if let Some((k, v)) = parse_var_line(line) {
            vars.insert(k, v);
        }
    }

    // 按 `###` 将文档切分成若干请求块，找到包含 `caret` 的那一块。
    let mut block_start = 0usize;
    let mut block_end = lines.len();
    for (idx, &line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("###") {
            if idx <= caret {
                block_start = idx;
            } else {
                block_end = idx;
                break;
            }
        }
    }

    let block = &lines[block_start..block_end];
    let mut name = None;
    let mut method = None;
    let mut url = String::new();
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut body_lines: Vec<&str> = Vec::new();
    let mut in_body = false;

    for &raw in block {
        let trimmed = raw.trim();
        if !in_body {
            if let Some(rest) = trimmed.strip_prefix("###") {
                let title = rest.trim();
                if !title.is_empty() {
                    name = Some(title.to_owned());
                }
                continue;
            }
            if trimmed.starts_with('#') || trimmed.starts_with("//") {
                continue;
            }
            if method.is_none() {
                if trimmed.is_empty() || parse_var_line(trimmed).is_some() {
                    continue;
                }
                if let Some((m, u)) = parse_request_line(trimmed) {
                    method = Some(m);
                    url = u;
                }
                continue;
            }
            if trimmed.is_empty() {
                in_body = true;
                continue;
            }
            // 支持多行 URL 查询参数续行（以 `?` 或 `&` 开头）。
            if headers.is_empty() && (trimmed.starts_with('?') || trimmed.starts_with('&')) {
                url.push_str(trimmed);
                continue;
            }
            if let Some((k, v)) = trimmed.split_once(':') {
                let key = k.trim();
                if !key.is_empty() && !key.contains(char::is_whitespace) {
                    headers.push((key.to_owned(), v.trim().to_owned()));
                    continue;
                }
            }
            in_body = true;
            body_lines.push(raw);
        } else {
            body_lines.push(raw);
        }
    }

    let method = method?;
    let url = interpolate(&url, &vars);
    if url.is_empty() {
        return None;
    }
    let headers = headers
        .into_iter()
        .map(|(k, v)| (k, interpolate(&v, &vars)))
        .collect();
    let body = interpolate(body_lines.join("\n").trim(), &vars);

    Some(HttpRequest {
        name,
        method,
        url,
        headers,
        body,
    })
}

fn parse_var_line(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix('@')?;
    let (key, val) = rest.split_once('=')?;
    let key = key.trim();
    if key.is_empty() || key.contains(char::is_whitespace) {
        return None;
    }
    Some((key.to_owned(), val.trim().to_owned()))
}

fn parse_request_line(line: &str) -> Option<(String, String)> {
    let mut parts = line.split_whitespace();
    let first = parts.next()?;
    let second = parts.next();
    let upper = first.to_ascii_uppercase();
    if METHODS.contains(&upper.as_str()) {
        let url = second?;
        return Some((upper, url.to_owned()));
    }
    if first.starts_with("http://") || first.starts_with("https://") || first.starts_with("{{") {
        return Some(("GET".to_owned(), first.to_owned()));
    }
    None
}

/// 将 `{{var}}` 替换为 `vars` 中对应的值；未定义变量保持原样。
pub(crate) fn interpolate(input: &str, vars: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(open) = rest.find("{{") {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 2..];
        if let Some(close) = after_open.find("}}") {
            let key = after_open[..close].trim();
            if let Some(val) = vars.get(key) {
                out.push_str(val);
            } else {
                out.push_str("{{");
                out.push_str(&after_open[..close]);
                out.push_str("}}");
            }
            rest = &after_open[close + 2..];
        } else {
            out.push_str("{{");
            rest = after_open;
        }
    }
    out.push_str(rest);
    out
}

/// 从 `dir` 或 `workspace_root` 读取 `http-client.env.json` 与 `http-client.private.env.json`。
///
/// 若文件中定义了 `@env = <name>` 则选取对应环境，否则优先 `dev` / `local` / 第一个环境。
#[allow(
    clippy::disallowed_methods,
    reason = "HTTP 环境变量文件从当前目录与工作区根目录读取"
)]
pub(crate) fn load_http_env(
    file_dir: Option<&Path>,
    workspace_root: Option<&Path>,
    preferred_env: Option<&str>,
) -> HashMap<String, String> {
    let mut vars = HashMap::new();
    let mut dirs = Vec::new();
    if let Some(root) = workspace_root {
        dirs.push(root);
    }
    if let Some(dir) = file_dir
        && !dirs.contains(&dir)
    {
        dirs.push(dir);
    }
    for dir in dirs {
        for name in ["http-client.env.json", "http-client.private.env.json"] {
            let path = dir.join(name);
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            merge_env_json(&content, preferred_env, &mut vars);
        }
    }
    vars
}

fn merge_env_json(text: &str, preferred_env: Option<&str>, out: &mut HashMap<String, String>) {
    let Some((json, _)) = Json::parse_jsonc(text) else {
        return;
    };
    let Some(root) = json.as_object() else {
        return;
    };
    let chosen = preferred_env
        .and_then(|e| root.get(e))
        .or_else(|| root.get("dev"))
        .or_else(|| root.get("local"))
        .or_else(|| root.get("default"))
        .or_else(|| root.values().next());
    let Some(env_obj) = chosen.and_then(Json::as_object) else {
        return;
    };
    for (k, v) in env_obj {
        let val = match v {
            Json::String(s) => s.clone(),
            Json::Number(n) => n.to_string(),
            Json::Bool(b) => b.to_string(),
            _ => continue,
        };
        out.insert(k.clone(), val);
    }
}

/// 在后台通过 `curl` 执行请求并格式化输出（状态行、耗时、响应头与自动美化 JSON 响应体）。
fn execute_curl(req: &HttpRequest) -> Result<HttpResult, String> {
    let started = Instant::now();
    let mut cmd = Command::new("curl");
    cmd.args(["-sS", "-i", "--max-time", "30", "-X", &req.method]);
    for (k, v) in &req.headers {
        cmd.arg("-H").arg(format!("{k}: {v}"));
    }
    if !req.body.is_empty() {
        cmd.args(["--data-binary", "@-"]);
    }
    cmd.arg(&req.url);
    cmd.stdin(if req.body.is_empty() {
        Stdio::null()
    } else {
        Stdio::piped()
    });
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| t!("http-run-failed", error = e.to_string()).to_owned())?;
    if !req.body.is_empty()
        && let Some(mut stdin) = child.stdin.take()
    {
        let _ = stdin.write_all(req.body.as_bytes());
    }
    let output = child
        .wait_with_output()
        .map_err(|e| t!("http-run-failed", error = e.to_string()).to_owned())?;
    let elapsed_ms = started.elapsed().as_millis();

    if !output.status.success() && output.stdout.is_empty() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(t!("http-run-failed", error = err).to_owned());
    }

    let raw = String::from_utf8_lossy(&output.stdout).into_owned();
    let (headers_part, body_part) = split_http_response(&raw);
    let status_line = headers_part.lines().next().unwrap_or("HTTP").trim();

    let (pretty_body, is_json) = match Json::parse(body_part.trim()) {
        Some(json) => (json.pretty(), true),
        None => (body_part.to_owned(), false),
    };

    let mut content = String::new();
    content.push_str(&format!(
        "// {} {}  ({elapsed_ms} ms)\n",
        req.method, req.url
    ));
    if !headers_part.is_empty() {
        for line in headers_part.lines() {
            content.push_str("// ");
            content.push_str(line.trim_end());
            content.push('\n');
        }
        content.push('\n');
    }
    content.push_str(&pretty_body);
    if !content.ends_with('\n') {
        content.push('\n');
    }

    let label = req.name.as_deref().unwrap_or_else(|| short_url(&req.url));
    let title = format!("HTTP {status_line} · {elapsed_ms}ms · {label}");
    let file_hint = if is_json {
        "response.json".to_owned()
    } else {
        "response.txt".to_owned()
    };
    Ok(HttpResult {
        title,
        file_hint,
        content,
    })
}

fn split_http_response(raw: &str) -> (&str, &str) {
    // 处理 `HTTP/1.1 100 Continue` 等多段响应头：取最后一段头与正文的分界。
    let mut head_end = 0usize;
    let mut rest = raw;
    while rest.starts_with("HTTP/") {
        if let Some(pos) = rest.find("\r\n\r\n") {
            head_end += pos + 4;
            rest = &raw[head_end..];
        } else if let Some(pos) = rest.find("\n\n") {
            head_end += pos + 2;
            rest = &raw[head_end..];
        } else {
            break;
        }
    }
    if head_end == 0 {
        ("", raw)
    } else {
        (raw[..head_end].trim(), &raw[head_end..])
    }
}

fn short_url(url: &str) -> &str {
    let trimmed = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    if trimmed.len() <= 36 {
        trimmed
    } else {
        &trimmed[..36]
    }
}

impl App {
    /// 执行当前文档光标所在位置的 `.http` 请求块，结果展示在只读响应标签中。
    pub(in crate::app) fn run_http_request(&mut self) {
        if self.http.running {
            self.flash(t!("http-running"));
            return;
        }
        let Some(doc) = self.editor.active() else {
            self.flash(t!("editor-no-open-file"));
            return;
        };
        if !doc.shows_text() {
            return;
        }
        let caret_line = doc.text().line_of(doc.selection.head);
        let text = doc.text().substring(0, doc.text().end_pos());
        let file_dir = doc
            .path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        let root = self.editor.root().map(Path::to_path_buf);
        let preferred_env = text
            .lines()
            .find_map(|line| parse_var_line(line).and_then(|(k, v)| (k == "env").then_some(v)));
        let env_vars = load_http_env(
            file_dir.as_deref(),
            root.as_deref(),
            preferred_env.as_deref(),
        );
        let Some(req) = parse_request_at(&text, caret_line, &env_vars) else {
            self.flash(t!("http-no-request"));
            return;
        };

        self.http.running = true;
        let slot: HttpSlot = Arc::new(Mutex::new(None));
        self.http.pending = Some(Arc::clone(&slot));
        self.flash(t!("http-sending", method = &req.method, url = &req.url));

        self.spawn_blocking_then(UserEvent::HttpDone, move || {
            let res = execute_curl(&req);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(res);
            }
        });
        self.request_redraw();
    }

    /// 接收后台 HTTP 请求结果并打开响应标签。
    pub(in crate::app) fn poll_http(&mut self) {
        self.http.running = false;
        let taken = self
            .http
            .pending
            .take()
            .and_then(|slot| slot.lock().ok()?.take());
        let Some(result) = taken else {
            return;
        };
        match result {
            Ok(res) => {
                self.editor
                    .show_snapshot(&res.title, &res.file_hint, &res.content);
                self.focus = Focus::Editor;
                self.relayout();
                self.clamp_scroll();
            }
            Err(err) => self.flash(err),
        }
        self.request_redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_http_request_blocks_with_vars_and_env_json() {
        let mut env = HashMap::new();
        merge_env_json(
            r#"{ "dev": { "host": "https://api.example.com", "token": "secret123" } }"#,
            Some("dev"),
            &mut env,
        );
        let doc = "\
@userId = 42

### Get user
GET {{host}}/users/{{userId}}
Authorization: Bearer {{token}}

### Create order
POST {{host}}/orders
Content-Type: application/json

{\"userId\": {{userId}}}
";
        let req1 = parse_request_at(doc, 3, &env).unwrap();
        assert_eq!(req1.name.as_deref(), Some("Get user"));
        assert_eq!(req1.method, "GET");
        assert_eq!(req1.url, "https://api.example.com/users/42");
        assert_eq!(
            req1.headers,
            vec![("Authorization".into(), "Bearer secret123".into())]
        );

        let req2 = parse_request_at(doc, 8, &env).unwrap();
        assert_eq!(req2.name.as_deref(), Some("Create order"));
        assert_eq!(req2.method, "POST");
        assert_eq!(req2.url, "https://api.example.com/orders");
        assert_eq!(req2.body, "{\"userId\": 42}");
    }

    #[test]
    fn splits_http_100_continue_and_final_headers() {
        let raw = "HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"ok\":true}";
        let (head, body) = split_http_response(raw);
        assert!(head.contains("200 OK"));
        assert_eq!(body, "{\"ok\":true}");
    }
}
