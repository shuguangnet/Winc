//! 轻量级内置 stdio LSP（Language Server Protocol）客户端。
//!
//! 零外部依赖，通过 JSON-RPC 2.0 `Content-Length` 帧与常见语言服务器（`rust-analyzer`、`gopls`、
//! `typescript-language-server`、`pyright-langserver`、`clangd`、`jdtls`）通信：
//! - `textDocument/publishDiagnostics` 实时喂入 [`App::diagnostics`]（红/琥珀波浪线、状态栏与 `F8`）
//! - `textDocument/hover` 展示悬停类型与文档说明
//! - `textDocument/definition` 跳转到精确语义定义
//! - `textDocument/completion` 将语义补全合并进实时补全浮窗
//! - `textDocument/codeAction` 在通用选择器中列出快速修复并应用 `WorkspaceEdit`

mod actions;
pub(crate) mod protocol;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use winc_config::Json;
use winc_core::Lines;
use winc_editor::Document;
use winc_editor::completion::{CompletionItem, CompletionKind};
use winc_i18n::t;

use crate::app::editor::definition::{Place, PlacesKind};
use crate::app::editor::diagnostics::Diagnostic;
use crate::app::workspace::custom_picker::{CustomPickerItem, CustomPickerKind};

use super::*;
use actions::ActionRequest;
use protocol::{
    LspCodeAction, LspCompletion, LspTextEdit, build_code_action_params, build_did_change,
    build_did_change_range, build_did_close, build_did_open, build_did_save, build_initialize,
    build_notification, build_request, build_text_doc_pos, encode_message, incremental_change,
    incremental_sync, json_f64, json_obj, parse_code_actions, parse_completion_items,
    parse_definition_locations, parse_hover_text, parse_publish_diagnostics, read_message,
};

/// 一种语言对应的 LSP 服务器启动配置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ServerSpec {
    /// 归属家族标识（如 `"rust"`、`"ts"`）。
    pub family: &'static str,
    /// 可执行文件名（在 `PATH` 中查找）。
    pub program: &'static str,
    /// 命令行参数。
    pub args: &'static [&'static str],
    /// 传给 `didOpen` 的标准 LSP `languageId`。
    pub lsp_lang: &'static str,
}

/// 根据 Winc 语言 ID 查找对应的内置 LSP 服务器配置。
pub(crate) fn server_spec_for(lang_id: &str) -> Option<ServerSpec> {
    match lang_id {
        "rust" => Some(ServerSpec {
            family: "rust",
            program: "rust-analyzer",
            args: &[],
            lsp_lang: "rust",
        }),
        "go" => Some(ServerSpec {
            family: "go",
            program: "gopls",
            args: &[],
            lsp_lang: "go",
        }),
        "typescript" => Some(ServerSpec {
            family: "ts",
            program: "typescript-language-server",
            args: &["--stdio"],
            lsp_lang: "typescript",
        }),
        "tsx" => Some(ServerSpec {
            family: "ts",
            program: "typescript-language-server",
            args: &["--stdio"],
            lsp_lang: "typescriptreact",
        }),
        "javascript" => Some(ServerSpec {
            family: "ts",
            program: "typescript-language-server",
            args: &["--stdio"],
            lsp_lang: "javascript",
        }),
        "jsx" => Some(ServerSpec {
            family: "ts",
            program: "typescript-language-server",
            args: &["--stdio"],
            lsp_lang: "javascriptreact",
        }),
        "python" => Some(ServerSpec {
            family: "python",
            program: "pyright-langserver",
            args: &["--stdio"],
            lsp_lang: "python",
        }),
        "c" => Some(ServerSpec {
            family: "c",
            program: "clangd",
            args: &[],
            lsp_lang: "c",
        }),
        "cpp" => Some(ServerSpec {
            family: "c",
            program: "clangd",
            args: &[],
            lsp_lang: "cpp",
        }),
        "java" => Some(ServerSpec {
            family: "java",
            program: "jdtls",
            args: &[],
            lsp_lang: "java",
        }),
        _ => None,
    }
}

/// revision 只在同一文档实例内有意义；关闭重开同一路径时 ID 会变化。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BufferVersion {
    id: DocumentId,
    revision: u64,
}

impl From<&Document> for BufferVersion {
    fn from(doc: &Document) -> Self {
        Self {
            id: doc.id,
            revision: doc.revision,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CompletionContext {
    buffer: BufferVersion,
    path: PathBuf,
    language: &'static str,
    caret: usize,
    anchor: usize,
    manual: bool,
}

/// 编辑器位置按字符计数，LSP 默认使用 UTF-16 码元。
fn lsp_position(text: &impl Lines, pos: usize) -> (usize, usize) {
    let (line, col) = text.pos_to_line_col(pos);
    (line, text.line_content(line).slice().char_to_utf16_cu(col))
}

/// 发出请求后等待异步响应的类型。
#[derive(Debug, Clone)]
enum PendingKind {
    Initialize,
    Hover,
    Definition,
    Completion(CompletionContext),
    CodeAction,
}

/// 后台读线程发回主线程的事件。
#[derive(Debug)]
enum Incoming {
    Diagnostics {
        path: PathBuf,
        items: Vec<Diagnostic>,
    },
    Response {
        family: &'static str,
        id: u64,
        result: Option<Json>,
    },
    Exited {
        family: &'static str,
        server: &'static str,
        detail: Option<String>,
    },
}

/// 单个正在运行的 LSP 子进程会话。
struct LspSession {
    spec: ServerSpec,
    child: Option<Child>,
    tx: mpsc::Sender<Json>,
    initialized: bool,
    save_includes_text: bool,
    next_id: u64,
    pending: HashMap<u64, PendingKind>,
    /// 已同步的文档及其（协议版本，缓冲区版本）。
    opened: HashMap<PathBuf, (i32, BufferVersion)>,
    /// 服务器接受增量 `didChange`（见 `protocol::incremental_sync`）。
    incremental: bool,
    /// 最近一次同步给服务器的文档文本，用于计算下一次增量变更。
    sent_text: HashMap<PathBuf, String>,
    /// 显式启动服务器的请求及 didOpen 需等到 initialized 之后再发送。
    deferred: Vec<Json>,
}

impl LspSession {
    fn spawn(
        spec: ServerSpec,
        root: Option<&Path>,
        incoming_tx: mpsc::Sender<Incoming>,
        proxy: Option<crate::winc::WindowProxy>,
    ) -> Result<Self, String> {
        let shell = super::tools::shell();
        let program = shell
            .find_nowait(spec.program)
            .ok_or_else(|| t!("tool-program-missing", program = spec.program))?;
        // 环境已就绪时用用户的登录 shell 环境运行；尚未就绪（应用刚启动）时直接用找到的
        // 绝对路径启动，不等待登录 shell。
        let mut cmd = if shell.is_ready() {
            shell.command(&program)
        } else {
            Command::new(&program)
        };
        cmd.args(spec.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = root {
            cmd.current_dir(dir);
        }
        let mut child = cmd.spawn().map_err(|e| format!("{}: {e}", spec.program))?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| "missing stdin".to_owned())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "missing stdout".to_owned())?;

        // 持续收集标准错误的尾部，服务器异常退出时在提示里给出原因。
        let stderr_tail = Arc::new(Mutex::new(String::new()));
        if let Some(stderr) = child.stderr.take() {
            let tail = Arc::clone(&stderr_tail);
            std::thread::spawn(move || read_stderr_tail(stderr, &tail));
        }

        let (tx, rx) = mpsc::channel::<Json>();
        // 写线程：顺序发送 JSON-RPC 帧。
        std::thread::spawn(move || {
            while let Ok(msg) = rx.recv() {
                let frame = encode_message(&msg);
                if stdin.write_all(&frame).is_err() || stdin.flush().is_err() {
                    break;
                }
            }
        });

        // 读线程：持续解析服务器通知与响应并唤醒主事件循环。
        let family = spec.family;
        let server = spec.program;
        let stderr_tail = Arc::clone(&stderr_tail);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            while let Ok(Some(msg)) = read_message(&mut reader) {
                let Some(obj) = msg.as_object() else {
                    continue;
                };
                if let Some(method) = obj.get("method").and_then(Json::as_str) {
                    if method == "textDocument/publishDiagnostics"
                        && let Some(params) = obj.get("params")
                        && let Some((path, items)) = parse_publish_diagnostics(params)
                    {
                        let _ = incoming_tx.send(Incoming::Diagnostics { path, items });
                        if let Some(p) = &proxy {
                            let _ = p.send_event(UserEvent::LspEvent);
                        }
                    }
                    continue;
                }
                if let Some(id) = obj.get("id").and_then(json_f64).map(|v| v as u64) {
                    let result = obj.get("result").cloned();
                    let _ = incoming_tx.send(Incoming::Response { family, id, result });
                    if let Some(p) = &proxy {
                        let _ = p.send_event(UserEvent::LspEvent);
                    }
                }
            }
            let detail = {
                let tail = stderr_tail.lock().unwrap_or_else(PoisonError::into_inner);
                let text = tail.trim();
                (!text.is_empty()).then(|| text.to_owned())
            };
            let _ = incoming_tx.send(Incoming::Exited {
                family,
                server,
                detail,
            });
            if let Some(p) = &proxy {
                let _ = p.send_event(UserEvent::LspEvent);
            }
        });

        let mut session = Self {
            spec,
            child: Some(child),
            tx,
            initialized: false,
            save_includes_text: false,
            next_id: 1,
            pending: HashMap::new(),
            opened: HashMap::new(),
            incremental: false,
            sent_text: HashMap::new(),
            deferred: Vec::new(),
        };
        session.send_request("initialize", PendingKind::Initialize, None, root);
        Ok(session)
    }

    fn send_request(
        &mut self,
        method: &str,
        kind: PendingKind,
        params: Option<Json>,
        root: Option<&Path>,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let msg = if method == "initialize" {
            build_initialize(id, root)
        } else {
            build_request(id, method, params.unwrap_or(Json::Null))
        };
        self.pending.insert(id, kind);
        if method == "initialize" {
            let _ = self.tx.send(msg);
        } else {
            self.send(msg);
        }
        id
    }

    fn send(&mut self, msg: Json) {
        if self.initialized {
            let _ = self.tx.send(msg);
        } else {
            self.deferred.push(msg);
        }
    }

    fn sync_document(&mut self, path: &Path, lsp_lang: &str, doc: &Document) {
        let current = BufferVersion::from(doc);
        let previous = self.opened.get(path).copied();
        if previous.is_some_and(|(_, sent)| sent == current) {
            return;
        }
        // 只在确实要发文本时展开 rope，直接把 String 移进 JSON 或保存。
        let text = doc.text().substring(0, doc.text().end_pos());
        let version = previous.map_or(1, |(v, _)| v + 1);
        self.opened.insert(path.to_path_buf(), (version, current));
        let was_open = previous.is_some();
        let keep_text = !self.initialized || self.incremental;
        if was_open
            && self.incremental
            && let Some(old) = self.sent_text.get(path)
            && let Some(change) = incremental_change(old, &text)
        {
            if keep_text {
                self.sent_text.insert(path.to_path_buf(), text);
            }
            self.send(build_did_change_range(path, version, &change));
            return;
        }
        if keep_text {
            self.sent_text.insert(path.to_path_buf(), text.clone());
        }
        self.send(if was_open {
            build_did_change(path, version, text)
        } else {
            build_did_open(path, lsp_lang, version, text)
        });
    }

    fn shutdown(&mut self) {
        let _ = self
            .tx
            .send(build_request(self.next_id, "shutdown", Json::Null));
        let _ = self.tx.send(build_notification("exit", Json::Null));
        if let Some(child) = self.child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for LspSession {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// 从 `stream` 持续读取并保留最近 4 KiB 文本，供语言服务器异常退出时提示。
fn read_stderr_tail(mut stream: impl Read, tail: &Mutex<String>) {
    const LIMIT: usize = 4 * 1024;
    let mut buffer = [0u8; 1024];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => {
                let mut text = tail.lock().unwrap_or_else(PoisonError::into_inner);
                text.push_str(&String::from_utf8_lossy(&buffer[..n]));
                if text.len() > LIMIT {
                    let mut start = text.len() - LIMIT;
                    while !text.is_char_boundary(start) {
                        start += 1;
                    }
                    text.drain(..start);
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
}

/// 工作区的 LSP 会话管理器。
pub(crate) struct LspManager {
    sessions: HashMap<&'static str, LspSession>,
    /// 本次运行中已确认未安装的服务器家族（重启 LSP 时清空）。
    unavailable: HashSet<&'static str>,
    incoming_tx: mpsc::Sender<Incoming>,
    incoming_rx: mpsc::Receiver<Incoming>,
    latest_completion: Option<(&'static str, u64)>,
    action_request: Option<ActionRequest>,
}

impl Default for LspManager {
    fn default() -> Self {
        let (incoming_tx, incoming_rx) = mpsc::channel();
        Self {
            sessions: HashMap::new(),
            unavailable: HashSet::new(),
            incoming_tx,
            incoming_rx,
            latest_completion: None,
            action_request: None,
        }
    }
}

impl LspManager {
    /// 关闭所有运行中的语言服务器。
    pub(crate) fn stop_all(&mut self) {
        // 旧读取线程仍可能发回相同 family/id 的响应或 Exited。
        *self = Self::default();
    }
}

impl App {
    /// 对已打开的 LSP 会话发送已关闭文档的 `didClose`，并释放这些文档保存的文本。
    fn close_stale_lsp_documents(&mut self) {
        if self.lsp.sessions.is_empty() {
            return;
        }
        let open: HashSet<PathBuf> = self
            .editor
            .documents
            .iter()
            .filter_map(|doc| doc.path.clone())
            .collect();
        for session in self.lsp.sessions.values_mut() {
            let closed: Vec<PathBuf> = session
                .opened
                .keys()
                .filter(|path| !open.contains(*path))
                .cloned()
                .collect();
            for path in closed {
                session.opened.remove(&path);
                session.sent_text.remove(&path);
                session.send(build_did_close(&path));
            }
        }
    }

    /// 为当前活动文档启动或复用对应语言服务器，并同步最新内容；未安装时返回 `None`。
    fn ensure_lsp_for_active(
        &mut self,
        spawn_if_missing: bool,
    ) -> Option<(&'static str, PathBuf, usize, usize)> {
        self.close_stale_lsp_documents();
        let doc = self.editor.active()?;
        if !doc.shows_text() || doc.is_pending() || doc.is_large() {
            return None;
        }
        let path = doc.path.as_deref()?;
        if winc_backend::is_remote(path) || path.to_str().is_none() {
            return None;
        }
        let lang_id = doc.highlighter.language().id;
        let spec = server_spec_for(lang_id)?;
        if !self.lsp.sessions.contains_key(spec.family) {
            if !spawn_if_missing || self.lsp.unavailable.contains(spec.family) {
                return None;
            }
            match LspSession::spawn(
                spec,
                self.editor.root(),
                self.lsp.incoming_tx.clone(),
                self.link.proxy.clone(),
            ) {
                Ok(session) => {
                    self.lsp.sessions.insert(spec.family, session);
                }
                Err(_) => {
                    // 用户 shell 的 PATH 尚未取到时找不到可能只是暂时的，不记成永久未安装。
                    if super::tools::shell().is_ready() {
                        self.lsp.unavailable.insert(spec.family);
                    }
                    return None;
                }
            }
        }
        let session = self.lsp.sessions.get_mut(spec.family)?;
        if !spawn_if_missing && !session.initialized {
            return None;
        }
        session.sync_document(path, spec.lsp_lang, doc);
        let (line, col) = lsp_position(doc.text(), doc.selection.head);
        Some((spec.family, path.to_path_buf(), line, col))
    }

    /// 文档保存时向已运行的 LSP 发送 `didSave`。
    pub(in crate::app) fn lsp_notify_save(&mut self, path: &Path) {
        let Some(doc) = self
            .editor
            .documents
            .iter()
            .find(|d| d.path.as_deref() == Some(path))
        else {
            return;
        };
        let Some(spec) = server_spec_for(doc.highlighter.language().id) else {
            return;
        };
        if let Some(session) = self.lsp.sessions.get_mut(spec.family)
            && session.initialized
            && doc.shows_text()
            && !doc.is_pending()
            && !doc.is_large()
            && !winc_backend::is_remote(path)
            && path.to_str().is_some()
        {
            session.sync_document(path, spec.lsp_lang, doc);
            let text = session
                .save_includes_text
                .then(|| doc.text().substring(0, doc.text().end_pos()));
            session.send(build_did_save(path, text));
        }
    }

    /// 请求 LSP 悬停文档（`textDocument/hover`）。
    pub(in crate::app) fn lsp_hover(&mut self) {
        let lang_id = self
            .editor
            .active()
            .map(|d| d.highlighter.language().id)
            .unwrap_or("");
        let Some(spec) = server_spec_for(lang_id) else {
            self.flash(t!("lsp-unsupported"));
            return;
        };
        let Some((family, path, line, col)) = self.ensure_lsp_for_active(true) else {
            self.flash(t!("lsp-not-installed", server = spec.program));
            return;
        };
        if let Some(session) = self.lsp.sessions.get_mut(family) {
            let params = build_text_doc_pos(&path, line, col);
            session.send_request("textDocument/hover", PendingKind::Hover, Some(params), None);
        }
    }

    /// 重启所有 LSP 语言服务器，并为当前文档立即重新拉起。
    pub(in crate::app) fn lsp_restart(&mut self) {
        self.lsp.stop_all();
        let lang_id = self
            .editor
            .active()
            .map(|d| d.highlighter.language().id)
            .unwrap_or("");
        let Some(spec) = server_spec_for(lang_id) else {
            self.flash(t!("lsp-restarted-idle"));
            return;
        };
        if self.ensure_lsp_for_active(true).is_some() {
            self.flash(t!("lsp-started", server = spec.program));
        } else {
            self.flash(t!("lsp-not-installed", server = spec.program));
        }
    }

    /// 若当前文档的 LSP 正在运行，向其发起 `textDocument/definition` 请求；否则返回 `false` 交由内置查找回退。
    pub(in crate::app) fn lsp_try_definition(&mut self) -> bool {
        let Some((family, path, line, col)) = self.ensure_lsp_for_active(false) else {
            return false;
        };
        let Some(session) = self.lsp.sessions.get_mut(family) else {
            return false;
        };
        let params = build_text_doc_pos(&path, line, col);
        session.send_request(
            "textDocument/definition",
            PendingKind::Definition,
            Some(params),
            None,
        );
        true
    }

    fn completion_context(&self) -> Option<CompletionContext> {
        let doc = self.editor.active()?;
        let popup = self.overlays.completion.as_ref()?;
        if self.focus != Focus::Editor
            || popup.doc != doc.id
            || !doc.edits_text()
            || !doc.selection.is_empty()
            || doc.has_cursors()
        {
            return None;
        }
        Some(CompletionContext {
            buffer: doc.into(),
            path: doc.path.clone()?,
            language: doc.highlighter.language().id,
            caret: doc.selection.head,
            anchor: popup.anchor,
            manual: popup.manual,
        })
    }

    /// 每次刷新都淘汰上次请求，即使光标、前缀、版本恰好未变。
    pub(in crate::app) fn lsp_request_completion(&mut self) {
        if let Some((family, id)) = self.lsp.latest_completion.take()
            && let Some(session) = self.lsp.sessions.get_mut(family)
        {
            session.pending.remove(&id);
        }
        let Some((family, path, line, col)) = self.ensure_lsp_for_active(false) else {
            return;
        };
        let Some(context) = self.completion_context() else {
            return;
        };
        let Some(session) = self.lsp.sessions.get_mut(family) else {
            return;
        };
        let params = build_text_doc_pos(&path, line, col);
        let id = session.send_request(
            "textDocument/completion",
            PendingKind::Completion(context),
            Some(params),
            None,
        );
        self.lsp.latest_completion = Some((family, id));
    }

    /// 在主线程事件循环中消费所有来自后台 LSP 线程的诊断与响应。
    pub(in crate::app) fn poll_lsp(&mut self) {
        let mut events = Vec::new();
        while let Ok(ev) = self.lsp.incoming_rx.try_recv() {
            events.push(ev);
        }
        if events.is_empty() {
            return;
        }
        for ev in events {
            match ev {
                Incoming::Diagnostics { path, items } => {
                    self.diagnostics.replace_file(&path, items);
                }
                Incoming::Exited {
                    family,
                    server,
                    detail,
                } => {
                    let was_running = self.lsp.sessions.remove(family).is_some();
                    if self.lsp.latest_completion.is_some_and(|(f, _)| f == family) {
                        self.lsp.latest_completion = None;
                    }
                    if self
                        .lsp
                        .action_request
                        .as_ref()
                        .is_some_and(|r| r.family == family)
                    {
                        self.lsp.action_request = None;
                        self.flash(t!(
                            "lsp-code-action-failed",
                            error = t!("lsp-request-failed")
                        ));
                    } else if was_running && let Some(detail) = detail {
                        let summary: String = detail
                            .lines()
                            .map(str::trim)
                            .filter(|line| !line.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · ")
                            .chars()
                            .take(200)
                            .collect();
                        if !summary.is_empty() {
                            self.flash(t!("lsp-server-exited", server = server, detail = summary));
                        }
                    }
                }
                Incoming::Response { family, id, result } => {
                    let kind = self
                        .lsp
                        .sessions
                        .get_mut(family)
                        .and_then(|s| s.pending.remove(&id));
                    let Some(kind) = kind else {
                        continue;
                    };
                    match kind {
                        PendingKind::Initialize => {
                            let Some(response) =
                                result.as_ref().filter(|v| v.as_object().is_some())
                            else {
                                self.lsp.sessions.remove(family);
                                if self
                                    .lsp
                                    .action_request
                                    .as_ref()
                                    .is_some_and(|r| r.family == family)
                                {
                                    self.lsp.action_request = None;
                                }
                                self.flash(t!("lsp-request-failed"));
                                continue;
                            };
                            if let Some(session) = self.lsp.sessions.get_mut(family) {
                                session.save_includes_text = protocol::save_includes_text(response);
                                session.incremental = incremental_sync(response);
                                if !session.incremental {
                                    session.sent_text.clear();
                                }
                                session.initialized = true;
                                session.send(build_notification("initialized", json_obj(vec![])));
                                for message in session.deferred.drain(..) {
                                    let _ = session.tx.send(message);
                                }
                                let name = session.spec.program;
                                self.flash(t!("lsp-ready", server = name));
                            }
                        }
                        PendingKind::Hover => {
                            if let Some(text) = result.as_ref().and_then(parse_hover_text) {
                                if text.lines().count() <= 2 && text.chars().count() <= 140 {
                                    self.flash(text.replace('\n', " · "));
                                } else {
                                    self.editor.show_snapshot("LSP Hover", "hover.md", &text);
                                    self.focus = Focus::Editor;
                                    self.relayout();
                                }
                            } else {
                                self.flash(t!("lsp-hover-empty"));
                            }
                        }
                        PendingKind::Definition => {
                            let locs = result
                                .as_ref()
                                .map(parse_definition_locations)
                                .unwrap_or_default();
                            if locs.len() == 1 {
                                let (path, line, col) = &locs[0];
                                self.open_path(path);
                                self.jump_to(*line, *col, 0);
                            } else if locs.len() > 1 {
                                let root = self.editor.root().map(Path::to_path_buf);
                                let items: Vec<Place> = locs
                                    .into_iter()
                                    .map(|(path, line, col)| {
                                        let relative = root
                                            .as_deref()
                                            .and_then(|r| path.strip_prefix(r).ok())
                                            .map(|p| p.to_string_lossy().into_owned())
                                            .unwrap_or_else(|| path.to_string_lossy().into_owned());
                                        Place {
                                            path,
                                            relative,
                                            line,
                                            col: Some(col),
                                            preview: format!("L{}:{}", line + 1, col + 1),
                                            marks: Vec::new(),
                                        }
                                    })
                                    .collect();
                                self.show_places(PlacesKind::Definitions, "LSP".to_owned(), items);
                            } else {
                                self.flash(t!("lsp-definition-empty"));
                            }
                        }
                        PendingKind::Completion(context) => {
                            if self.lsp.latest_completion != Some((family, id)) {
                                continue;
                            }
                            self.lsp.latest_completion = None;
                            if self.completion_context().as_ref() == Some(&context)
                                && let Some(result) = result.as_ref()
                            {
                                self.merge_lsp_completions(
                                    context.buffer.id,
                                    parse_completion_items(result),
                                );
                            }
                        }
                        PendingKind::CodeAction => {
                            self.receive_code_actions(family, id, result.as_ref())
                        }
                    }
                }
            }
        }
        self.request_redraw();
    }

    /// 将 LSP 返回的语义补全合并到当前打开的补全浮窗顶部。
    fn merge_lsp_completions(
        &mut self,
        doc_id: winc_editor::DocumentId,
        items: Vec<LspCompletion>,
    ) {
        if items.is_empty() {
            return;
        }
        let Some(comp) = self.overlays.completion.as_mut() else {
            return;
        };
        if comp.doc != doc_id {
            return;
        }
        let existing: HashSet<String> = comp.items.iter().map(|i| i.label.clone()).collect();
        let mut added = Vec::new();
        for item in items {
            if existing.contains(&item.label) {
                continue;
            }
            let kind = match item.kind {
                Some(15) => CompletionKind::Snippet,
                Some(14) => CompletionKind::Keyword,
                Some(7 | 8 | 22 | 25) => CompletionKind::Builtin,
                _ => CompletionKind::Symbol,
            };
            added.push(CompletionItem {
                label: item.label,
                insert: item.insert_text,
                kind,
                detail: (!item.detail.is_empty()).then_some(item.detail),
                score: 1000,
            });
        }
        if !added.is_empty() {
            added.append(&mut comp.items);
            comp.items = added;
            comp.selected = 0;
            comp.scroll = 0;
        }
    }
}
