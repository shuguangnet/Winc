//! 轻量级内置 stdio LSP（Language Server Protocol）客户端。
//!
//! 零外部依赖，通过 JSON-RPC 2.0 `Content-Length` 帧与常见语言服务器（`rust-analyzer`、`gopls`、
//! `typescript-language-server`、`pyright-langserver`、`clangd`、`jdtls`）通信：
//! - `textDocument/publishDiagnostics` 实时喂入 [`App::diagnostics`]（红/琥珀波浪线、状态栏与 `F8`）
//! - `textDocument/hover` 展示悬停类型与文档说明
//! - `textDocument/definition` 跳转到精确语义定义
//! - `textDocument/completion` 将语义补全合并进实时补全浮窗
//! - `textDocument/codeAction` 在通用选择器中列出快速修复并应用 `WorkspaceEdit`

pub(crate) mod protocol;

use std::collections::{HashMap, HashSet};
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;

use winc_config::Json;
use winc_core::{Lines, Selection};
use winc_editor::Command as EditorCommand;
use winc_editor::completion::{CompletionItem, CompletionKind};
use winc_i18n::t;

use crate::app::editor::definition::{Place, PlacesKind};
use crate::app::editor::diagnostics::Diagnostic;
use crate::app::workspace::custom_picker::{CustomPickerItem, CustomPickerKind};

use super::*;
use protocol::{
    LspCodeAction, LspCompletion, LspTextEdit, build_code_action_params, build_did_change,
    build_did_open, build_did_save, build_initialize, build_notification, build_request,
    build_text_doc_pos, encode_message, json_f64, json_obj, parse_code_actions,
    parse_completion_items, parse_definition_locations, parse_hover_text,
    parse_publish_diagnostics, read_message,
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

/// 发出请求后等待异步响应的类型。
#[derive(Debug, Clone)]
enum PendingKind {
    Initialize,
    Hover,
    Definition,
    Completion { doc: winc_editor::DocumentId },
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
    },
}

/// 单个正在运行的 LSP 子进程会话。
struct LspSession {
    spec: ServerSpec,
    child: Child,
    tx: mpsc::Sender<Json>,
    initialized: bool,
    next_id: u64,
    pending: HashMap<u64, PendingKind>,
    /// 已同步的文档及其 `(version, revision)`。
    opened: HashMap<PathBuf, (i32, u64)>,
}

impl LspSession {
    fn spawn(
        spec: ServerSpec,
        root: Option<&Path>,
        incoming_tx: mpsc::Sender<Incoming>,
        proxy: Option<crate::winc::WindowProxy>,
    ) -> Result<Self, String> {
        let mut cmd = Command::new(spec.program);
        cmd.args(spec.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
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
            let _ = incoming_tx.send(Incoming::Exited { family });
            if let Some(p) = &proxy {
                let _ = p.send_event(UserEvent::LspEvent);
            }
        });

        let mut session = Self {
            spec,
            child,
            tx,
            initialized: false,
            next_id: 1,
            pending: HashMap::new(),
            opened: HashMap::new(),
        };
        let init_id = session.send_request("initialize", PendingKind::Initialize, None, root);
        let _ = init_id;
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
        let _ = self.tx.send(msg);
        id
    }

    fn send_notification(&self, msg: Json) {
        let _ = self.tx.send(msg);
    }

    fn sync_document(&mut self, path: &Path, lsp_lang: &str, revision: u64, text: &str) {
        if let Some((ver, rev)) = self.opened.get_mut(path) {
            if *rev == revision {
                return;
            }
            *ver += 1;
            *rev = revision;
            let version = *ver;
            self.send_notification(build_did_change(path, version, text));
        } else {
            self.opened.insert(path.to_path_buf(), (1, revision));
            self.send_notification(build_did_open(path, lsp_lang, 1, text));
        }
    }

    fn shutdown(&mut self) {
        let _ = self
            .tx
            .send(build_request(self.next_id, "shutdown", Json::Null));
        let _ = self.tx.send(build_notification("exit", Json::Null));
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for LspSession {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// 工作区的 LSP 会话管理器。
pub(crate) struct LspManager {
    sessions: HashMap<&'static str, LspSession>,
    /// 本次运行中已确认未安装的服务器家族（重启 LSP 时清空）。
    unavailable: HashSet<&'static str>,
    incoming_tx: mpsc::Sender<Incoming>,
    incoming_rx: mpsc::Receiver<Incoming>,
    /// 最近一次返回的 Code Actions，供 `CustomPickerKind::CodeAction` 按下标执行。
    pub(crate) cached_actions: Vec<LspCodeAction>,
}

impl Default for LspManager {
    fn default() -> Self {
        let (incoming_tx, incoming_rx) = mpsc::channel();
        Self {
            sessions: HashMap::new(),
            unavailable: HashSet::new(),
            incoming_tx,
            incoming_rx,
            cached_actions: Vec::new(),
        }
    }
}

impl LspManager {
    /// 关闭所有运行中的语言服务器。
    pub(crate) fn stop_all(&mut self) {
        self.sessions.clear();
        self.unavailable.clear();
        self.cached_actions.clear();
    }
}

impl App {
    /// 为当前活动文档启动或复用对应语言服务器，并同步最新内容；未安装时返回 `None`。
    fn ensure_lsp_for_active(
        &mut self,
        spawn_if_missing: bool,
    ) -> Option<(&'static str, PathBuf, usize, usize)> {
        let doc = self.editor.active()?;
        if !doc.shows_text() {
            return None;
        }
        let path = doc.path.clone()?;
        let lang_id = doc.highlighter.language().id;
        let spec = server_spec_for(lang_id)?;
        let revision = doc.revision;
        let (line, col) = doc.text().pos_to_line_col(doc.selection.head);
        let text = doc.text().substring(0, doc.text().end_pos());
        let root = self.editor.root().map(Path::to_path_buf);

        if !self.lsp.sessions.contains_key(spec.family) {
            if !spawn_if_missing || self.lsp.unavailable.contains(spec.family) {
                return None;
            }
            match LspSession::spawn(
                spec,
                root.as_deref(),
                self.lsp.incoming_tx.clone(),
                self.link.proxy.clone(),
            ) {
                Ok(session) => {
                    self.lsp.sessions.insert(spec.family, session);
                }
                Err(_) => {
                    self.lsp.unavailable.insert(spec.family);
                    return None;
                }
            }
        }
        if let Some(session) = self.lsp.sessions.get_mut(spec.family) {
            session.sync_document(&path, spec.lsp_lang, revision, &text);
        }
        Some((spec.family, path, line, col))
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
        let revision = doc.revision;
        let text = doc.text().substring(0, doc.text().end_pos());
        if let Some(session) = self.lsp.sessions.get_mut(spec.family) {
            session.sync_document(path, spec.lsp_lang, revision, &text);
            session.send_notification(build_did_save(path, Some(&text)));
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

    /// 请求 LSP 快速修复（`textDocument/codeAction`）并在选择器中呈现。
    pub(in crate::app) fn lsp_quick_fix(&mut self) {
        let Some(doc) = self.editor.active() else {
            self.flash(t!("editor-no-open-file"));
            return;
        };
        let lang_id = doc.highlighter.language().id;
        let Some(spec) = server_spec_for(lang_id) else {
            self.flash(t!("lsp-unsupported"));
            return;
        };
        let (start_line, start_col) = doc.text().pos_to_line_col(doc.selection.from());
        let (end_line, end_col) = doc.text().pos_to_line_col(doc.selection.to());
        let Some((family, path, _, _)) = self.ensure_lsp_for_active(true) else {
            self.flash(t!("lsp-not-installed", server = spec.program));
            return;
        };
        if let Some(session) = self.lsp.sessions.get_mut(family) {
            let params = build_code_action_params(&path, start_line, start_col, end_line, end_col);
            session.send_request(
                "textDocument/codeAction",
                PendingKind::CodeAction,
                Some(params),
                None,
            );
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
        if !session.initialized {
            return false;
        }
        let params = build_text_doc_pos(&path, line, col);
        session.send_request(
            "textDocument/definition",
            PendingKind::Definition,
            Some(params),
            None,
        );
        true
    }

    /// 若当前文档的 LSP 正在运行，向其发起异步补全请求并在返回后合并到当前补全浮窗。
    pub(in crate::app) fn lsp_request_completion(&mut self) {
        let Some(doc_id) = self.editor.active().map(|d| d.id) else {
            return;
        };
        let Some((family, path, line, col)) = self.ensure_lsp_for_active(false) else {
            return;
        };
        let Some(session) = self.lsp.sessions.get_mut(family) else {
            return;
        };
        if !session.initialized {
            return;
        }
        let params = build_text_doc_pos(&path, line, col);
        session.send_request(
            "textDocument/completion",
            PendingKind::Completion { doc: doc_id },
            Some(params),
            None,
        );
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
                Incoming::Exited { family } => {
                    self.lsp.sessions.remove(family);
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
                            if let Some(session) = self.lsp.sessions.get_mut(family) {
                                session.initialized = true;
                                session.send_notification(build_notification(
                                    "initialized",
                                    json_obj(vec![]),
                                ));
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
                        PendingKind::Completion { doc } => {
                            if let Some(items) = result.as_ref().map(parse_completion_items) {
                                self.merge_lsp_completions(doc, items);
                            }
                        }
                        PendingKind::CodeAction => {
                            let actions =
                                result.as_ref().map(parse_code_actions).unwrap_or_default();
                            if actions.is_empty() {
                                self.flash(t!("lsp-code-action-empty"));
                            } else {
                                let picker_items: Vec<CustomPickerItem> = actions
                                    .iter()
                                    .enumerate()
                                    .map(|(i, act)| CustomPickerItem {
                                        title: act.title.clone(),
                                        detail: act.kind.clone(),
                                        payload: i.to_string(),
                                    })
                                    .collect();
                                self.lsp.cached_actions = actions;
                                self.open_custom_picker(
                                    CustomPickerKind::CodeAction,
                                    t!("lsp-code-action-placeholder").to_owned(),
                                    picker_items,
                                );
                            }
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

    /// 执行通用选择器中用户选中的 LSP Code Action（应用其全部 `WorkspaceEdit` 编辑）。
    pub(in crate::app) fn apply_lsp_code_action(&mut self, payload: &str) {
        let Ok(idx) = payload.parse::<usize>() else {
            return;
        };
        let Some(action) = self.lsp.cached_actions.get(idx).cloned() else {
            return;
        };
        let mut by_file: HashMap<PathBuf, Vec<LspTextEdit>> = HashMap::new();
        for edit in action.edits {
            by_file.entry(edit.path.clone()).or_default().push(edit);
        }
        let active_path = self.editor.active().and_then(|d| d.path.clone());
        let mut applied = 0usize;
        for (path, edits) in by_file {
            if active_path.as_deref() == Some(path.as_path())
                && let Some(doc) = self.editor.active()
                && doc.edits_text()
            {
                let original = doc.text().substring(0, doc.text().end_pos());
                let updated = apply_text_edits(&original, &edits);
                if updated != original {
                    let end = doc.text().end_pos();
                    if let Some(doc) = self.editor.active_mut() {
                        doc.selection = Selection::new(0, end);
                    }
                    self.run(EditorCommand::Paste(updated));
                    applied += 1;
                }
            } else if let Ok(original) = read_local_for_edit(&path) {
                let updated = apply_text_edits(&original, &edits);
                if updated != original && write_local_for_edit(&path, &updated).is_ok() {
                    applied += 1;
                }
            }
        }
        if applied > 0 {
            self.flash(t!("lsp-code-action-applied", title = action.title));
        }
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "LSP CodeAction 跨文件编辑本地工作区文件"
)]
fn read_local_for_edit(path: &Path) -> std::io::Result<String> {
    std::fs::read_to_string(path)
}

#[allow(
    clippy::disallowed_methods,
    reason = "LSP CodeAction 跨文件编辑本地工作区文件"
)]
fn write_local_for_edit(path: &Path, content: &str) -> std::io::Result<()> {
    std::fs::write(path, content)
}

/// 将一组 LSP 文本编辑按逆序（从文件尾到文件头）安全应用到文本字符串。
pub(crate) fn apply_text_edits(text: &str, edits: &[LspTextEdit]) -> String {
    let mut line_starts: Vec<usize> = vec![0];
    for (idx, b) in text.bytes().enumerate() {
        if b == b'\n' {
            line_starts.push(idx + 1);
        }
    }
    let to_byte = |line: usize, col: usize| -> usize {
        let start = *line_starts.get(line).unwrap_or(&text.len());
        let end = line_starts.get(line + 1).copied().unwrap_or(text.len());
        let slice = &text[start..end];
        let mut offset = 0;
        for (i, ch) in slice.chars().enumerate() {
            if i == col {
                break;
            }
            offset += ch.len_utf8();
        }
        (start + offset).min(text.len())
    };

    let mut sorted: Vec<(usize, usize, &str)> = edits
        .iter()
        .map(|e| {
            let s = to_byte(e.start_line, e.start_col);
            let t = to_byte(e.end_line, e.end_col).max(s);
            (s, t, e.new_text.as_str())
        })
        .collect();
    sorted.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));

    let mut out = text.to_owned();
    for (s, t, replacement) in sorted {
        out.replace_range(s..t, replacement);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_languages_to_builtin_lsp_specs() {
        assert_eq!(server_spec_for("rust").unwrap().program, "rust-analyzer");
        assert_eq!(server_spec_for("go").unwrap().program, "gopls");
        assert_eq!(
            server_spec_for("typescript").unwrap().program,
            "typescript-language-server"
        );
        assert_eq!(
            server_spec_for("python").unwrap().program,
            "pyright-langserver"
        );
        assert_eq!(server_spec_for("java").unwrap().program, "jdtls");
        assert!(server_spec_for("plaintext").is_none());
    }

    #[test]
    fn applies_multiple_lsp_text_edits_in_reverse_order() {
        let src = "fn main() {\n    let x = 1;\n}\n";
        let edits = vec![
            LspTextEdit {
                path: PathBuf::from("main.rs"),
                start_line: 0,
                start_col: 0,
                end_line: 0,
                end_col: 0,
                new_text: "use std::io;\n".into(),
            },
            LspTextEdit {
                path: PathBuf::from("main.rs"),
                start_line: 1,
                start_col: 8,
                end_line: 1,
                end_col: 9,
                new_text: "_x".into(),
            },
        ];
        assert_eq!(
            apply_text_edits(src, &edits),
            "use std::io;\nfn main() {\n    let _x = 1;\n}\n"
        );
    }
}
