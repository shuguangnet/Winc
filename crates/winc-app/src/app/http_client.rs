//! 轻量级内置 `.http` / `.rest` 接口调试客户端：解析光标所在的 `###` 请求块、加载
//! `http-client.env.json` 与文件内 `@var = val` 变量替换 `{{var}}`，在后台通过 `curl` 发送请求，
//! 并将响应状态码、耗时、响应头和自动格式化的 JSON 响应体展示在只读结果标签中。

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use winc_config::Json;
use winc_core::Lines;
use winc_editor::shell::{self, Cancel};
use winc_i18n::t;

use super::scripts::ToolJob;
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

/// HTTP 客户端后台运行状态。
#[derive(Default)]
pub(crate) struct HttpClientState {
    /// 当前会话手动覆盖的环境名（来自 `http-client.env.json`）。
    pub active_env: Option<String>,
    pub(super) pending: Option<ToolJob<HttpResult>>,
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
fn execute_curl(req: HttpRequest, cancel: &Cancel) -> Result<HttpResult, String> {
    let started = Instant::now();
    // 和更新器、Arthas 上传共用同一份 curl 设置：Windows 上不创建控制台窗口，并跟随系统代理。
    let mut cmd = crate::web::curl();
    cmd.args(["-sS", "-i", "--max-time", "30", "-X", &req.method]);
    for (k, v) in &req.headers {
        cmd.arg("-H").arg(format!("{k}: {v}"));
    }
    if !req.body.is_empty() {
        cmd.args(["--data-binary", "@-"]);
    }
    cmd.arg("--").arg(&req.url);
    // 优先让 curl 在 30 秒时给出具体错误；独立的进程超时兜底。
    let output = shell::run(
        &mut cmd,
        req.body.into_bytes(),
        Duration::from_secs(35),
        cancel,
    )
    .map_err(|e| t!("http-run-failed", error = e.to_string()))?;
    let elapsed_ms = started.elapsed().as_millis();

    let raw = curl_response(&output)?;
    let (headers_part, body_part) = split_http_response(&raw);
    let status_line = headers_part.lines().next().unwrap_or("HTTP").trim();

    let (pretty_body, is_json) = match Json::parse(body_part.trim()) {
        Some(json) => (Cow::Owned(json.pretty()), true),
        None => (Cow::Borrowed(body_part), false),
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

/// curl 可能先写出 200 响应头和部分正文，随后才发现连接中断；不能把半份响应当作成功。
fn curl_response(output: &shell::Output) -> Result<Cow<'_, str>, String> {
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let error = if stderr.trim().is_empty() {
            output.status.to_string()
        } else {
            stderr.trim().to_owned()
        };
        return Err(t!("http-run-failed", error = error));
    }
    Ok(String::from_utf8_lossy(&output.stdout))
}

/// 解析 `text` 开头的一段 HTTP 响应头，返回（头的字节长度，状态码）。
///
/// 不是以 `HTTP/` 状态行开头、没有状态码或找不到头部结束的空行时返回 `None`。
fn http_head(text: &str) -> Option<(usize, u16)> {
    let rest = text.strip_prefix("HTTP/")?;
    let line_end = rest.find('\n')?;
    let mut parts = rest[..line_end].split(' ');
    let _version = parts.next()?;
    let code = parts.next()?.trim().parse::<u16>().ok()?;
    let len = if let Some(pos) = text.find("\r\n\r\n") {
        pos + 4
    } else {
        text.find("\n\n")? + 2
    };
    Some((len, code))
}

fn split_http_response(raw: &str) -> (&str, &str) {
    // 中间响应（1xx，如 `100 Continue`）之后可能还有最终响应头；最终响应头之后就是正文。
    // 只看 1xx 之后的状态行，避免把正文里恰好以 `HTTP/1.1 200 ...` 开头的一行当成新的响应头。
    let mut head_end = 0usize;
    while let Some((len, code)) = http_head(&raw[head_end..]) {
        head_end += len;
        if !(100..200).contains(&code) {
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
    // 标题最多显示 36 个字符；字节偏移可能落在中文或 emoji 内部。
    trimmed
        .char_indices()
        .nth(36)
        .map_or(trimmed, |(end, _)| &trimmed[..end])
}

/// 判断单行文本是否为 `.http` 请求起始行（例如 `GET https://...` 或 `POST {{host}}/api`）。
pub(crate) fn is_request_line(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('#')
        || trimmed.starts_with("//")
        || trimmed.starts_with('@')
    {
        return false;
    }
    parse_request_line(trimmed).is_some()
}

/// 列出 `http-client.env.json` 与 `http-client.private.env.json` 中定义的全部环境名及其变量个数。
#[allow(
    clippy::disallowed_methods,
    reason = "读取工作区和当前目录的 HTTP 环境配置"
)]
pub(crate) fn list_http_environments(
    file_dir: Option<&Path>,
    workspace_root: Option<&Path>,
) -> Vec<(String, usize)> {
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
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
            let Some((json, _)) = Json::parse_jsonc(&content) else {
                continue;
            };
            let Some(root) = json.as_object() else {
                continue;
            };
            for (env_name, val) in root {
                if let Some(obj) = val.as_object() {
                    let entry = counts.entry(env_name.clone()).or_insert(0);
                    *entry = (*entry).max(obj.len());
                }
            }
        }
    }
    counts.into_iter().collect()
}

/// 将单条 [`HttpRequest`] 格式化为可直接粘贴到终端执行的 `curl` 命令。
pub(crate) fn format_as_curl(req: &HttpRequest) -> String {
    let mut parts = Vec::new();
    parts.push(format!("curl -X {}", req.method));
    for (k, v) in &req.headers {
        parts.push(format!("-H {}", shell_quote(&format!("{k}: {v}"))));
    }
    if !req.body.is_empty() {
        parts.push(format!("--data-raw {}", shell_quote(&req.body)));
    }
    parts.push(shell_quote(&req.url));
    parts.join(" \\\n  ")
}

fn shell_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for ch in s.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

/// 将一条 `curl ...` 命令解析并转换为标准 `.http` 请求块文本。
pub(crate) fn parse_curl_command(raw: &str) -> Option<String> {
    let cleaned = raw.replace("\\\r\n", " ").replace("\\\n", " ");
    let tokens = tokenize_shell(&cleaned);
    if tokens.is_empty() {
        return None;
    }
    let mut idx = 0usize;
    if tokens[0].eq_ignore_ascii_case("curl") {
        idx = 1;
    }
    let mut method: Option<String> = None;
    let mut url: Option<String> = None;
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut bodies: Vec<String> = Vec::new();

    while idx < tokens.len() {
        let tok = tokens[idx].as_str();
        match tok {
            "-X" | "--request" => {
                if let Some(m) = tokens.get(idx + 1) {
                    method = Some(m.to_ascii_uppercase());
                    idx += 2;
                    continue;
                }
            }
            "-H" | "--header" => {
                if let Some(h) = tokens.get(idx + 1) {
                    if let Some((k, v)) = h.split_once(':') {
                        headers.push((k.trim().to_owned(), v.trim().to_owned()));
                    }
                    idx += 2;
                    continue;
                }
            }
            "-d" | "--data" | "--data-raw" | "--data-binary" | "--data-urlencode"
            | "--data-ascii" => {
                if let Some(d) = tokens.get(idx + 1) {
                    bodies.push(d.clone());
                    idx += 2;
                    continue;
                }
            }
            "--url" => {
                if let Some(u) = tokens.get(idx + 1) {
                    url = Some(u.clone());
                    idx += 2;
                    continue;
                }
            }
            "-G" | "--get" => {
                method = Some("GET".to_owned());
            }
            "-A" | "--user-agent" => {
                if let Some(ua) = tokens.get(idx + 1) {
                    headers.push(("User-Agent".to_owned(), ua.clone()));
                    idx += 2;
                    continue;
                }
            }
            "-u" | "--user" => {
                if let Some(creds) = tokens.get(idx + 1) {
                    headers.push(("Authorization".to_owned(), format!("Basic {creds}")));
                    idx += 2;
                    continue;
                }
            }
            // 跳过带一个参数的其他 curl 开关。
            "-o" | "--output" | "--max-time" | "-m" | "--connect-timeout" | "-x" | "--proxy"
            | "-b" | "--cookie" | "-e" | "--referer" => {
                idx += 2;
                continue;
            }
            _ if tok.starts_with('-') => {}
            _ => {
                if url.is_none()
                    && (tok.starts_with("http://")
                        || tok.starts_with("https://")
                        || tok.contains("://")
                        || tok.contains('.'))
                {
                    url = Some(tok.to_owned());
                }
            }
        }
        idx += 1;
    }

    let url = url?;
    let method = method.unwrap_or_else(|| {
        if bodies.is_empty() {
            "GET".to_owned()
        } else {
            "POST".to_owned()
        }
    });

    let mut out = String::new();
    out.push_str("### Imported from cURL\n");
    out.push_str(&format!("{method} {url}\n"));
    for (k, v) in &headers {
        out.push_str(&format!("{k}: {v}\n"));
    }
    if !bodies.is_empty() {
        out.push('\n');
        let joined = bodies.join("&");
        if let Some(json) = Json::parse(joined.trim()) {
            out.push_str(&json.pretty());
        } else {
            out.push_str(&joined);
        }
        out.push('\n');
    }
    Some(out)
}

fn tokenize_shell(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = input.chars().peekable();
    let mut in_single = false;
    let mut in_double = false;
    let mut has_token = false;

    while let Some(ch) = chars.next() {
        if in_single {
            if ch == '\'' {
                in_single = false;
            } else {
                cur.push(ch);
            }
            continue;
        }
        if in_double {
            if ch == '"' {
                in_double = false;
            } else if ch == '\\' {
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            } else {
                cur.push(ch);
            }
            continue;
        }
        match ch {
            '\'' => {
                in_single = true;
                has_token = true;
            }
            '"' => {
                in_double = true;
                has_token = true;
            }
            '\\' => {
                if let Some(next) = chars.next() {
                    cur.push(next);
                    has_token = true;
                }
            }
            c if c.is_whitespace() => {
                if has_token {
                    out.push(std::mem::take(&mut cur));
                    has_token = false;
                }
            }
            c => {
                cur.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        out.push(cur);
    }
    out
}

impl App {
    /// 解析当前文档指定行（从 0 起）处的 `.http` 请求（优先使用会话手动选择的环境）。
    fn resolve_http_request_at(&self, target_line: usize) -> Option<HttpRequest> {
        let doc = self.editor.active()?;
        if !doc.shows_text() {
            return None;
        }
        let text = doc.text().substring(0, doc.text().end_pos());
        let file_dir = doc
            .path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        let root = self.editor.root().map(Path::to_path_buf);
        let preferred_env = self.http.active_env.clone().or_else(|| {
            text.lines()
                .find_map(|line| parse_var_line(line).and_then(|(k, v)| (k == "env").then_some(v)))
        });
        let env_vars = load_http_env(
            file_dir.as_deref(),
            root.as_deref(),
            preferred_env.as_deref(),
        );
        parse_request_at(&text, target_line, &env_vars)
    }

    /// 执行当前文档光标所在位置的 `.http` 请求块，结果展示在只读响应标签中。
    pub(in crate::app) fn run_http_request(&mut self) {
        let Some(doc) = self.editor.active() else {
            self.flash(t!("editor-no-open-file"));
            return;
        };
        if !doc.shows_text() {
            return;
        }
        let caret_line = doc.text().line_of(doc.selection.head);
        self.run_http_request_at_line(caret_line);
    }

    /// 执行当前文档中指定行（从 0 起）对应的 `.http` 请求块。
    pub(in crate::app) fn run_http_request_at_line(&mut self, line: usize) {
        if self.http.pending.is_some() {
            self.flash(t!("http-running"));
            return;
        }
        if self.editor.active().is_none() {
            self.flash(t!("editor-no-open-file"));
            return;
        }
        let Some(req) = self.resolve_http_request_at(line) else {
            self.flash(t!("http-no-request"));
            return;
        };

        self.flash(t!("http-sending", method = &req.method, url = &req.url));
        let (job, run) = ToolJob::new(move |cancel| execute_curl(req, cancel));
        self.http.pending = Some(job);
        self.spawn_blocking_then(UserEvent::HttpDone, run);
        self.request_redraw();
    }

    /// 将光标所在 `.http` 请求块导出为 `curl` 命令并复制到剪贴板。
    pub(in crate::app) fn copy_http_as_curl(&mut self) {
        let Some(doc) = self.editor.active() else {
            self.flash(t!("editor-no-open-file"));
            return;
        };
        if !doc.shows_text() {
            return;
        }
        let caret_line = doc.text().line_of(doc.selection.head);
        let Some(req) = self.resolve_http_request_at(caret_line) else {
            self.flash(t!("http-no-request"));
            return;
        };
        let curl = format_as_curl(&req);
        self.clipboard.set_text(curl, false);
        self.flash(t!("http-copied-curl"));
    }

    /// 从选区或剪贴板导入 `curl` 命令并转换为 `.http` 请求块插入当前编辑器。
    pub(in crate::app) fn import_curl_to_http(&mut self) {
        let selected = self.editor.active().and_then(|doc| {
            if doc.shows_text() && !doc.selection.is_empty() {
                Some(
                    doc.text()
                        .substring(doc.selection.from(), doc.selection.to()),
                )
            } else {
                None
            }
        });
        let raw = match selected {
            Some(s) if !s.trim().is_empty() => s,
            _ => self.clipboard.text().unwrap_or_default(),
        };
        let Some(block) = parse_curl_command(&raw) else {
            self.flash(t!("http-invalid-curl"));
            return;
        };
        if self.editor.active().is_some_and(|d| d.shows_text()) {
            self.run(winc_editor::Command::Paste(block));
        } else {
            self.editor
                .show_snapshot("Imported HTTP", "imported.http", &block);
            self.focus = Focus::Editor;
            self.relayout();
        }
        self.flash(t!("http-imported-curl"));
    }

    /// 打开选择器切换 `http-client.env.json` 中的活动环境。
    pub(in crate::app) fn select_http_environment(&mut self) {
        let file_dir = self
            .editor
            .active()
            .and_then(|d| d.path.as_deref())
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        let root = self.editor.root().map(Path::to_path_buf);
        let envs = list_http_environments(file_dir.as_deref(), root.as_deref());
        if envs.is_empty() {
            self.flash(t!("http-env-none"));
            return;
        }
        let current = self.http.active_env.as_deref();
        let items: Vec<crate::app::workspace::custom_picker::CustomPickerItem> = envs
            .into_iter()
            .map(|(name, count)| {
                let title = if current == Some(name.as_str()) {
                    format!("● {name}")
                } else {
                    name.clone()
                };
                crate::app::workspace::custom_picker::CustomPickerItem {
                    title,
                    detail: t!("http-env-vars-count", count = count),
                    payload: name,
                }
            })
            .collect();
        self.open_custom_picker(
            crate::app::workspace::custom_picker::CustomPickerKind::HttpEnv,
            t!("http-env-placeholder").to_owned(),
            items,
        );
    }

    /// 接收后台 HTTP 请求结果并打开响应标签。
    pub(in crate::app) fn poll_http(&mut self) {
        let Some(result) = ToolJob::poll(&mut self.http.pending) else {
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
    fn short_url_stops_at_character_boundaries() {
        // 35 个 ASCII 字符后接多字节字符，旧的第 36 字节正落在字符中间。
        let prefix = "a".repeat(35);
        for ch in ['中', '🌐'] {
            let label = format!("{prefix}{ch}");
            assert_eq!(short_url(&format!("https://{label}/test")), label);
            assert_eq!(short_url(&format!("http://{label}")), label);
        }
        assert_eq!(short_url(&"界".repeat(37)), "界".repeat(36));
        assert_eq!(short_url("https://例子.测试/你好"), "例子.测试/你好");
        assert_eq!(short_url(&"a".repeat(37)), "a".repeat(36));
    }

    #[test]
    fn nonzero_curl_exit_rejects_even_a_partial_200_response() {
        #[cfg(unix)]
        use std::os::unix::process::ExitStatusExt;
        #[cfg(windows)]
        use std::os::windows::process::ExitStatusExt;
        let mut output = shell::Output {
            status: std::process::ExitStatus::from_raw(18 << 8),
            stdout: b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\n\r\npartial".to_vec(),
            stderr: b"curl: (18) transfer closed".to_vec(),
        };
        assert!(
            curl_response(&output)
                .unwrap_err()
                .contains("transfer closed")
        );
        output.stderr.clear();
        assert!(
            curl_response(&output)
                .unwrap_err()
                .contains(&output.status.to_string())
        );
        output.status = std::process::ExitStatus::from_raw(0);
        output.stdout = b"HTTP/1.1 404 Not Found\r\n\r\nmissing".to_vec();
        assert!(curl_response(&output).unwrap().contains("404 Not Found"));
    }

    #[test]
    fn splits_http_100_continue_and_final_headers() {
        let raw = "HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"ok\":true}";
        let (head, body) = split_http_response(raw);
        assert!(head.contains("200 OK"));
        assert_eq!(body, "{\"ok\":true}");
    }

    #[test]
    fn body_starting_with_a_status_line_is_not_eaten_as_a_header() {
        let raw = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\nHTTP/1.1 200 is part of the body\r\n\r\nstill body";
        let (head, body) = split_http_response(raw);
        assert!(head.contains("200 OK"));
        assert_eq!(body, "HTTP/1.1 200 is part of the body\r\n\r\nstill body");
        assert_eq!(split_http_response("plain body"), ("", "plain body"));
    }

    #[test]
    fn round_trips_curl_export_and_import() {
        let req = HttpRequest {
            name: Some("Create".into()),
            method: "POST".into(),
            url: "https://api.example.com/v1/items".into(),
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("Authorization".into(), "Bearer tok".into()),
            ],
            body: r#"{"name":"winc"}"#.into(),
        };
        let curl = format_as_curl(&req);
        assert!(curl.contains("curl -X POST"));
        assert!(curl.contains("Authorization: Bearer tok"));
        assert!(curl.contains("https://api.example.com/v1/items"));

        let imported = parse_curl_command(&curl).unwrap();
        assert!(imported.contains("POST https://api.example.com/v1/items"));
        assert!(imported.contains("Content-Type: application/json"));
        assert!(imported.contains("Authorization: Bearer tok"));
        assert!(imported.contains("\"name\": \"winc\""));

        assert!(is_request_line("GET https://example.com"));
        assert!(is_request_line("POST {{host}}/users"));
        assert!(!is_request_line("### comment"));
        assert!(!is_request_line("@host = https://example.com"));
    }
}
