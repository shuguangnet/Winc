//! 多语言诊断与问题导航：运行检查命令（自动识别 `cargo`、`mvn`、`gradle`、`tsc`、`go`、`ruff` 或用户配置
//! `checkCommand`），持久化按文件索引的诊断集合，为编辑区波浪线、悬停详情、状态栏 `⊗ E ⚠ W` 计数和
//! `F8` / `⇧F8` 问题跳转提供数据。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use winc_backend::fs;
use winc_config::Json;
use winc_editor::shell::{self, Cancel};
use winc_i18n::t;

use crate::app::editor::definition::{Place, PlacesKind};
use crate::app::git::log::Loaded;

use super::*;

/// 诊断的严重级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum DiagnosticLevel {
    /// 编译错误或严重错误（红色波浪线）。
    Error,
    /// 警告（琥珀色波浪线）。
    Warning,
    /// 提示信息。
    Info,
}

impl DiagnosticLevel {
    /// 返回用于列表展示的级别标识。
    pub(crate) fn tag(self) -> &'static str {
        match self {
            DiagnosticLevel::Error => "error",
            DiagnosticLevel::Warning => "warning",
            DiagnosticLevel::Info => "info",
        }
    }
}

/// 一条诊断：文件路径、行列（均从 0 起）、可选结束列、级别和消息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Diagnostic {
    pub path: PathBuf,
    pub line: usize,
    pub col: usize,
    pub end_col: Option<usize>,
    pub level: DiagnosticLevel,
    pub message: String,
}

/// 工作区当前的持久化诊断状态。
#[derive(Default)]
pub(crate) struct DiagnosticsState {
    /// 「检查问题」是否正在后台运行。
    pub running: bool,
    /// 每次检查使用独立的取消句柄，结果已入队后取消也能使其失效。
    check_cancel: Option<Cancel>,
    /// 上一次检查失败时，F8 也不能提示「没有发现问题」。
    check_error: Option<String>,
    /// 与检查同属当前工作区，切换目录时一起取消。
    pub(in crate::app) todo_cancel: Option<Cancel>,
    /// 全部诊断（错误在前，同级按路径与行号排序）。
    pub items: Vec<Diagnostic>,
    /// 按规范路径索引的各文件诊断，供编辑区绘制波浪线 O(1) 查询。
    pub by_file: HashMap<PathBuf, Vec<Diagnostic>>,
    /// 错误总数。
    pub errors: usize,
    /// 警告总数。
    pub warnings: usize,
    /// 上一次跳转到的诊断下标。
    pub cursor: usize,
}

/// 规范化诊断路径（处理 macOS `/var` -> `/private/var` 等符号链接），保证与打开的文档路径精确匹配。
fn normalize_path(path: &Path) -> PathBuf {
    winc_config::files::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

impl DiagnosticsState {
    /// 替换全部诊断并重建索引与错误/警告计数。
    pub(crate) fn set(&mut self, mut list: Vec<Diagnostic>) {
        // 每个文件只规范化一次：同一个文件的几十条诊断不必重复调用 canonicalize。
        let mut normalized: HashMap<PathBuf, PathBuf> = HashMap::new();
        for d in &mut list {
            let path = normalized
                .entry(d.path.clone())
                .or_insert_with(|| normalize_path(&d.path))
                .clone();
            d.path = path;
        }
        list.sort_by(|a, b| {
            a.level
                .cmp(&b.level)
                .then_with(|| a.path.cmp(&b.path))
                .then_with(|| a.line.cmp(&b.line))
                .then_with(|| a.col.cmp(&b.col))
        });
        let mut errors = 0usize;
        let mut warnings = 0usize;
        let mut by_file: HashMap<PathBuf, Vec<Diagnostic>> = HashMap::new();
        for d in &list {
            match d.level {
                DiagnosticLevel::Error => errors += 1,
                DiagnosticLevel::Warning => warnings += 1,
                DiagnosticLevel::Info => {}
            }
            by_file.entry(d.path.clone()).or_default().push(d.clone());
        }
        self.items = list;
        self.by_file = by_file;
        self.errors = errors;
        self.warnings = warnings;
        self.cursor = 0;
    }

    /// 替换单个文件的诊断并增量更新全量列表和错误/警告计数（供 LSP `publishDiagnostics` 使用）。
    pub(crate) fn replace_file(&mut self, path: &Path, mut list: Vec<Diagnostic>) {
        let norm = normalize_path(path);
        if list.is_empty() && !self.by_file.contains_key(&norm) {
            return;
        }
        for d in &mut list {
            d.path = norm.clone();
        }
        if let Some(existing) = self.by_file.get(&norm)
            && existing.as_slice() == list.as_slice()
        {
            return;
        }
        if list.is_empty() {
            self.by_file.remove(&norm);
        } else {
            self.by_file.insert(norm, list);
        }
        self.rebuild_from_files();
    }

    fn rebuild_from_files(&mut self) {
        let mut items: Vec<Diagnostic> = self
            .by_file
            .values()
            .flat_map(|v| v.iter().cloned())
            .collect();
        items.sort_by(|a, b| {
            a.level
                .cmp(&b.level)
                .then_with(|| a.path.cmp(&b.path))
                .then_with(|| a.line.cmp(&b.line))
                .then_with(|| a.col.cmp(&b.col))
        });
        let mut errors = 0usize;
        let mut warnings = 0usize;
        for d in &items {
            match d.level {
                DiagnosticLevel::Error => errors += 1,
                DiagnosticLevel::Warning => warnings += 1,
                DiagnosticLevel::Info => {}
            }
        }
        self.items = items;
        self.errors = errors;
        self.warnings = warnings;
        self.cursor = 0;
    }

    /// 清空全部诊断（例如关闭或切换目录时）。
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }
}

impl Drop for DiagnosticsState {
    fn drop(&mut self) {
        for cancel in self.check_cancel.iter().chain(&self.todo_cancel) {
            cancel.cancel();
        }
    }
}

/// 按工作区根目录内的项目标识自动选择默认检查命令（在后台探测）。
pub(crate) fn detect_check_command(root: &Path) -> String {
    const CARGO: &str = "cargo check --message-format=json";
    const GRADLE: &str = "gradle compileJava --console=plain";
    const RUFF: &str = "ruff check --output-format=concise .";
    let candidates = [
        ("Cargo.toml", CARGO),
        ("pom.xml", "mvn -q test-compile"),
        ("gradlew", "./gradlew compileJava --console=plain"),
        ("build.gradle", GRADLE),
        ("build.gradle.kts", GRADLE),
        ("tsconfig.json", "npx --no-install tsc --noEmit"),
        ("go.mod", "go vet ./..."),
        ("pyproject.toml", RUFF),
        ("ruff.toml", RUFF),
    ];
    // 远端工作区只需一次往返，仍按上面的优先级选择。
    let paths = candidates.map(|(file, _)| root.join(file));
    fs::metadata_many(&paths)
        .into_iter()
        .zip(candidates)
        .find_map(|(meta, (_, command))| meta.is_ok_and(|m| m.is_file()).then_some(command))
        .unwrap_or(CARGO)
        .to_owned()
}

impl App {
    /// 运行检查命令（配置 `checkCommand`，未配置时按工作区自动探测）并解析出诊断。
    pub(in crate::app) fn run_checks(&mut self) {
        if self.diagnostics.running {
            self.flash(t!("editor-check-running"));
            return;
        }
        let Some(root) = self.editor.root().map(Path::to_path_buf) else {
            self.flash(t!("editor-open-folder-first"));
            return;
        };
        let command = self.config.check_command.clone();
        let cancel = Cancel::default();
        self.diagnostics.check_cancel = Some(cancel.clone());
        self.diagnostics.running = true;
        self.flash(t!("editor-check-running"));
        let sender = self.git.log.results.0.clone();
        self.spawn_blocking_then(UserEvent::GitLog, move || {
            let command = command.unwrap_or_else(|| detect_check_command(&root));
            if cancel.is_cancelled() {
                return;
            }
            let result = run_check(&root, &command, &cancel);
            let _ = sender.send(Loaded::Diagnostics {
                root,
                cancel,
                result,
            });
        });
    }

    /// 取消当前检查；等候回收的旧结果不能结束用户随后发起的新检查。
    pub(in crate::app) fn cancel_check(&mut self) {
        if let Some(cancel) = self.diagnostics.check_cancel.take() {
            cancel.cancel();
            self.diagnostics.running = false;
            self.clear_scan_progress(t!("editor-check-running"));
        }
    }

    /// 完成或取消时，只收起本次进度提示，不覆盖用户随后触发的其他消息。
    pub(super) fn clear_scan_progress(&mut self, running: &str) {
        if self.status.message.as_deref() == Some(running) {
            self.clear_flash();
        }
    }

    pub(in crate::app) fn check_arrived(
        &mut self,
        root: &Path,
        cancel: &Cancel,
        result: Result<Vec<Diagnostic>, String>,
    ) {
        if cancel.is_cancelled() || self.editor.root() != Some(root) {
            return;
        }
        self.diagnostics.check_cancel = None;
        self.diagnostics.running = false;
        self.clear_scan_progress(t!("editor-check-running"));
        match result {
            Ok(list) => self.apply_diagnostics(root, list),
            Err(error) => {
                self.diagnostics.check_error = Some(error.clone());
                self.notify(NoticeKind::Error, error);
            }
        }
    }

    /// 应用结构化诊断列表（保留 `end_col`）并弹出问题卡片。
    pub(in crate::app) fn apply_diagnostics(&mut self, root: &Path, list: Vec<Diagnostic>) {
        self.diagnostics.check_error = None;
        self.diagnostics.set(list);
        if self.diagnostics.items.is_empty() {
            self.flash(t!("editor-check-clean"));
            self.request_redraw();
            return;
        }
        let places = diagnostics_to_places(root, &self.diagnostics.items);
        self.show_places(PlacesKind::Diagnostics, String::new(), places);
        self.request_redraw();
    }

    /// 点击状态栏诊断计数：已有诊断时打开问题列表，否则触发一次检查。
    pub(in crate::app) fn open_problems(&mut self) {
        if self.diagnostics.items.is_empty() {
            self.run_checks();
            return;
        }
        let root = self
            .editor
            .root()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let places = diagnostics_to_places(&root, &self.diagnostics.items);
        self.show_places(PlacesKind::Diagnostics, String::new(), places);
        self.request_redraw();
    }

    /// 跳转到下一个（`forward == true`）或上一个问题（`F8` / `⇧F8`），并在光标处弹出诊断说明气泡。
    pub(in crate::app) fn step_problem(&mut self, forward: bool) {
        let total = self.diagnostics.items.len();
        if total == 0 {
            if self.diagnostics.running {
                self.flash(t!("editor-check-running"));
            } else if let Some(error) = self.diagnostics.check_error.clone() {
                self.notify(NoticeKind::Error, error);
            } else {
                self.flash(t!("editor-check-clean"));
            }
            return;
        }
        let active_path = self
            .editor
            .active()
            .and_then(|d| d.path.as_deref())
            .map(normalize_path);
        let caret_line = self
            .editor
            .active()
            .map(|d| d.text().pos_to_line_col(d.selection.head).0)
            .unwrap_or(0);

        // 优先在当前文件中按行号找下一个/上一个；当前文件没有更靠后的问题时按全局循环。
        let next_idx = if let Some(ref cur) = active_path {
            if forward {
                self.diagnostics
                    .items
                    .iter()
                    .position(|d| d.path == *cur && d.line > caret_line)
                    .or_else(|| Some((self.diagnostics.cursor + 1) % total))
            } else {
                self.diagnostics
                    .items
                    .iter()
                    .rposition(|d| d.path == *cur && d.line < caret_line)
                    .or_else(|| {
                        Some(if self.diagnostics.cursor == 0 {
                            total - 1
                        } else {
                            self.diagnostics.cursor - 1
                        })
                    })
            }
        } else if forward {
            Some((self.diagnostics.cursor + 1) % total)
        } else {
            Some(if self.diagnostics.cursor == 0 {
                total - 1
            } else {
                self.diagnostics.cursor - 1
            })
        };

        let Some(idx) = next_idx else {
            return;
        };
        self.diagnostics.cursor = idx;
        let diag = self.diagnostics.items[idx].clone();
        let msg = format!("[{}] {}", diag.level.tag(), diag.message);
        let line = diag.line;
        let col = diag.col;
        self.open_path_then(&diag.path, move |app| {
            app.jump_to(line, col, 0);
            app.hint_at_name(msg);
        });
    }

    /// 返回路径 `path` 对应的所有诊断切片（供编辑区绘制波浪线与悬停提示）。
    pub(crate) fn diagnostics_for(&self, path: &Path) -> &[Diagnostic] {
        if let Some(list) = self.diagnostics.by_file.get(path) {
            return list;
        }
        if let Some(root) = self.editor.root()
            && let Ok(rel) = path.strip_prefix(root)
            && let Some(list) = self.diagnostics.by_file.get(rel)
        {
            return list;
        }
        &[]
    }
}

/// 将诊断列表转换为位置卡片所需的 `Place` 列表。
fn diagnostics_to_places(root: &Path, list: &[Diagnostic]) -> Vec<Place> {
    let mut places: Vec<Place> = list
        .iter()
        .map(|d| {
            let relative = winc_backend::relative_lossy(&d.path, root)
                .unwrap_or_else(|| winc_backend::native_lossy(&d.path).into_owned())
                .replace('\\', "/");
            Place {
                path: d.path.clone(),
                relative,
                line: d.line,
                col: Some(d.col),
                protocol_range: None,
                preview: format!("[{}] {}", d.level.tag(), d.message),
                marks: Vec::new(),
            }
        })
        .collect();
    places.sort_by_key(|place| {
        let rank = if place.preview.starts_with("[error]") {
            0u8
        } else if place.preview.starts_with("[warning]") {
            1u8
        } else {
            2u8
        };
        (rank, place.relative.clone(), place.line)
    });
    places
}

/// 把检查命令拆成程序与参数：空白分隔，单引号和双引号内的空白保留，双引号内 `\"` 与
/// `\\` 是转义；引号本身不进入结果。未闭合的引号延续到行尾。
fn split_command(command: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut chars = command.chars();
    while let Some(ch) = chars.next() {
        match ch {
            c if c.is_whitespace() => {
                if started {
                    parts.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            '\'' => {
                started = true;
                for c in chars.by_ref() {
                    if c == '\'' {
                        break;
                    }
                    current.push(c);
                }
            }
            '"' => {
                started = true;
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match chars.next() {
                            Some(next @ ('"' | '\\')) => current.push(next),
                            Some(next) => {
                                current.push('\\');
                                current.push(next);
                            }
                            None => current.push('\\'),
                        },
                        _ => current.push(c),
                    }
                }
            }
            _ => {
                started = true;
                current.push(ch);
            }
        }
    }
    if started {
        parts.push(current);
    }
    parts
}

/// 运行检查命令并解析 stdout + stderr 中的多语言诊断。
fn run_check(root: &Path, command: &str, cancel: &Cancel) -> Result<Vec<Diagnostic>, String> {
    const CHECK_TIMEOUT: Duration = Duration::from_secs(120);
    let parts = split_command(command);
    let Some((program, args)) = parts.split_first() else {
        return Err(t!("editor-check-invalid-command").to_owned());
    };
    let shell = crate::app::tools::shell();
    let mut cmd = crate::app::tools::command(shell, program)
        .map_err(|error| t!("editor-check-run-failed", command = command, error = error))?;
    cmd.args(args).current_dir(root);
    let output = shell::run(&mut cmd, Vec::new(), CHECK_TIMEOUT, cancel).map_err(|error| {
        t!(
            "editor-check-run-failed",
            command = command,
            error = error.to_string()
        )
    })?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut list = parse_diagnostics(&stdout, root);
    list.extend(parse_diagnostics(&stderr, root));
    // 编译器报告问题通常也以非零状态退出。只有没有可定位诊断时才把失败作为命令错误。
    if !output.status.success() && list.is_empty() {
        let detail: String = stderr
            .lines()
            .chain(stdout.lines())
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_control())
            .take(300)
            .collect();
        let error = if detail.is_empty() {
            output.status.to_string()
        } else {
            format!("{}: {detail}", output.status)
        };
        return Err(t!("editor-check-failed", command = command, error = error));
    }
    Ok(list)
}

fn resolve_diag_path(root: &Path, raw: &str) -> PathBuf {
    let raw = raw.trim();
    if let Some(at) = winc_backend::locate(root) {
        return if raw.starts_with('/') {
            winc_backend::virtual_path(&at.target, raw.as_bytes())
        } else {
            winc_backend::join(root, raw)
        };
    }
    let p = PathBuf::from(raw);
    if p.is_absolute() || root.as_os_str().is_empty() {
        p
    } else {
        root.join(p)
    }
}

/// 从 `cargo`、`mvn`/`javac`、`tsc`、`go`、`ruff`/`eslint`/`gcc` 的输出中解析各条诊断。
pub(crate) fn parse_diagnostics(output: &str, root: &Path) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(d) = parse_rustc_json(line, root)
            .or_else(|| parse_maven_line(line, root))
            .or_else(|| parse_tsc_line(line, root))
            .or_else(|| parse_colon_line(line, root))
        {
            out.push(d);
        }
    }
    out
}

fn parse_rustc_json(line: &str, root: &Path) -> Option<Diagnostic> {
    if !line.starts_with('{') {
        return None;
    }
    let json = Json::parse_jsonc(line).map(|(j, _)| j)?;
    let object = json.as_object()?;
    if object.get("reason").and_then(Json::as_str) != Some("compiler-message") {
        return None;
    }
    let message = object.get("message").and_then(Json::as_object)?;
    let spans = message.get("spans").and_then(Json::as_array)?;
    let primary = spans
        .iter()
        .filter_map(Json::as_object)
        .find(|span| span.get("is_primary").and_then(Json::as_bool) == Some(true))?;
    let file = primary.get("file_name").and_then(Json::as_str)?;
    let line_no = primary.get("line_start").and_then(Json::as_number)? as usize;
    let col_no = primary.get("column_start").and_then(Json::as_number)? as usize;
    let end_col = primary
        .get("column_end")
        .and_then(Json::as_number)
        .map(|n| (n as usize).saturating_sub(1));
    let level = match message
        .get("level")
        .and_then(Json::as_str)
        .unwrap_or("info")
    {
        "error" | "error: internal compiler error" => DiagnosticLevel::Error,
        "warning" => DiagnosticLevel::Warning,
        _ => DiagnosticLevel::Info,
    };
    let text = message.get("message").and_then(Json::as_str).unwrap_or("");
    Some(Diagnostic {
        path: resolve_diag_path(root, file),
        line: line_no.saturating_sub(1),
        col: col_no.saturating_sub(1),
        end_col,
        level,
        message: text.to_owned(),
    })
}

/// 解析 Maven / javac 格式：`[ERROR] /path/File.java:[42,13] cannot find symbol`。
fn parse_maven_line(line: &str, root: &Path) -> Option<Diagnostic> {
    let (level, rest) = if let Some(r) = line.strip_prefix("[ERROR]") {
        (DiagnosticLevel::Error, r.trim())
    } else {
        let r = line.strip_prefix("[WARNING]")?;
        (DiagnosticLevel::Warning, r.trim())
    };
    let (file_part, tail) = rest.split_once(":[")?;
    let (pos_part, msg) = tail.split_once(']')?;
    let (line_s, col_s) = match pos_part.split_once(',') {
        Some((l, c)) => (l.trim(), Some(c.trim())),
        None => (pos_part.trim(), None),
    };
    let line_no = line_s.parse::<usize>().ok().filter(|&n| n > 0)?;
    let col_no = col_s.and_then(|c| c.parse::<usize>().ok()).unwrap_or(1);
    Some(Diagnostic {
        path: resolve_diag_path(root, file_part),
        line: line_no - 1,
        col: col_no.saturating_sub(1),
        end_col: None,
        level,
        message: msg.trim().to_owned(),
    })
}

/// 解析 TypeScript / `MSBuild` 格式：`src/app.ts(42,13): error TS2322: Type ...`。
fn parse_tsc_line(line: &str, root: &Path) -> Option<Diagnostic> {
    let open = line.find('(')?;
    let close = line[open + 1..].find("):")? + open + 1;
    let file_part = line[..open].trim();
    if file_part.is_empty() || (!file_part.contains('.') && !file_part.contains('/')) {
        return None;
    }
    let pos_part = &line[open + 1..close];
    let (line_s, col_s) = pos_part.split_once(',')?;
    let line_no = line_s.trim().parse::<usize>().ok().filter(|&n| n > 0)?;
    let col_no = col_s.trim().parse::<usize>().ok().filter(|&n| n > 0)?;
    let after = line[close + 2..].trim();
    let lower = after.to_ascii_lowercase();
    let level = if lower.starts_with("error") {
        DiagnosticLevel::Error
    } else if lower.starts_with("warning") {
        DiagnosticLevel::Warning
    } else {
        return None;
    };
    Some(Diagnostic {
        path: resolve_diag_path(root, file_part),
        line: line_no - 1,
        col: col_no - 1,
        end_col: None,
        level,
        message: after.to_owned(),
    })
}

/// 解析 `file:line:col: [error|warning:] message`（兼容 `javac`、`gcc`、`eslint`、`ruff`、`go vet`）。
fn parse_colon_line(line: &str, root: &Path) -> Option<Diagnostic> {
    // 跳过 Windows 盘符冒号（例如 `C:\...`）
    let search_from = if line.as_bytes().get(1) == Some(&b':') {
        2
    } else {
        0
    };
    let first_colon = line[search_from..].find(':')? + search_from;
    let file_part = &line[..first_colon];
    if file_part.is_empty()
        || file_part.contains(char::is_whitespace)
        || (!file_part.contains('.') && !file_part.contains('/'))
    {
        return None;
    }
    let rest = &line[first_colon + 1..];
    let second_colon = rest.find(':')?;
    let line_no = rest[..second_colon]
        .parse::<usize>()
        .ok()
        .filter(|&n| n > 0)?;
    let after_line = &rest[second_colon + 1..];

    let (col_no, msg_part) = if let Some(third) = after_line.find(':')
        && let Ok(col) = after_line[..third].parse::<usize>()
        && col > 0
    {
        (col, after_line[third + 1..].trim())
    } else {
        (1, after_line.trim())
    };
    if msg_part.is_empty() {
        return None;
    }
    let lower = msg_part.to_ascii_lowercase();
    let (level, clean_msg) = if let Some(r) = lower.strip_prefix("error:") {
        let offset = msg_part.len() - r.len();
        (DiagnosticLevel::Error, msg_part[offset..].trim())
    } else if let Some(r) = lower.strip_prefix("warning:") {
        let offset = msg_part.len() - r.len();
        (DiagnosticLevel::Warning, msg_part[offset..].trim())
    } else if is_lint_rule_code(msg_part, b'E') || is_lint_rule_code(msg_part, b'F') {
        // ruff / flake8 规则编号（例如 `E501 Line too long`、`F401 ...`）
        (DiagnosticLevel::Error, msg_part)
    } else if is_lint_rule_code(msg_part, b'W') {
        (DiagnosticLevel::Warning, msg_part)
    } else if file_part.ends_with(".go") {
        // `go vet`: `main.go:12:5: fmt.Printf format ...`
        (DiagnosticLevel::Warning, msg_part)
    } else {
        return None;
    };

    Some(Diagnostic {
        path: resolve_diag_path(root, file_part),
        line: line_no - 1,
        col: col_no.saturating_sub(1),
        end_col: None,
        level,
        message: clean_msg.to_owned(),
    })
}

/// 识别 ruff / flake8 风格的大写规则码（例如 `E501`、`F401`、`W291`），避免把 `e2e test` 或 `w3c` 误判为诊断。
fn is_lint_rule_code(msg: &str, prefix: u8) -> bool {
    let bytes = msg.as_bytes();
    if bytes.first() != Some(&prefix) {
        return false;
    }
    let digits = bytes[1..].iter().take_while(|b| b.is_ascii_digit()).count();
    if digits < 3 {
        return false;
    }
    matches!(
        bytes.get(1 + digits),
        None | Some(b' ' | b'\t' | b':' | b'(')
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rustc_json_messages() {
        let stdout = r#"{"reason":"compiler-artifact","target":{"name":"winc"}}
{"reason":"compiler-message","message":{"level":"error","message":"mismatched types","spans":[{"file_name":"src/main.rs","line_start":3,"column_start":5,"column_end":12,"is_primary":true}],"rendered":"error[E0308]: mismatched types"},"children":[]}
{"reason":"compiler-message","message":{"level":"warning","message":"unused variable","spans":[{"file_name":"src/lib.rs","line_start":10,"column_start":9,"is_primary":true}]},"children":[]}
普通输出不是 JSON，跳过"#;
        let list = parse_diagnostics(stdout, Path::new(""));
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].path, PathBuf::from("src/main.rs"));
        assert_eq!(list[0].line, 2);
        assert_eq!(list[0].col, 4);
        assert_eq!(list[0].end_col, Some(11));
        assert_eq!(list[0].level, DiagnosticLevel::Error);
        assert_eq!(list[0].message, "mismatched types");
        assert_eq!(list[1].level, DiagnosticLevel::Warning);
        assert_eq!(list[1].path, PathBuf::from("src/lib.rs"));
    }

    #[test]
    fn parses_maven_tsc_javac_ruff_and_go_diagnostics() {
        let output = "\
[ERROR] /repo/src/main/java/App.java:[42,13] cannot find symbol
[WARNING] /repo/src/main/java/App.java:[10,5] deprecated API
src/index.ts(18,7): error TS2322: Type 'string' is not assignable to type 'number'.
src/app.py:7:1: F401 `os` imported but unused
pkg/server.go:25:4: unreachable code
";
        let list = parse_diagnostics(output, Path::new("/repo"));
        assert_eq!(list.len(), 5, "{list:?}");
        assert_eq!(list[0].level, DiagnosticLevel::Error);
        assert_eq!(list[0].line, 41);
        assert_eq!(list[0].col, 12);
        assert_eq!(list[1].level, DiagnosticLevel::Warning);
        assert_eq!(list[2].path, PathBuf::from("/repo/src/index.ts"));
        assert_eq!(list[2].line, 17);
        assert_eq!(list[2].col, 6);
        assert_eq!(list[3].path, PathBuf::from("/repo/src/app.py"));
        assert_eq!(list[3].level, DiagnosticLevel::Error);
        assert_eq!(list[4].path, PathBuf::from("/repo/pkg/server.go"));
    }

    #[test]
    fn diagnostics_without_a_primary_span_are_skipped() {
        let stdout = r#"{"reason":"compiler-message","message":{"level":"note","message":"help","spans":[]}}"#;
        assert!(parse_diagnostics(stdout, Path::new("")).is_empty());
    }

    #[test]
    fn splits_check_commands_respecting_quotes_and_windows_paths() {
        assert_eq!(
            split_command("cargo check --message-format=json"),
            ["cargo", "check", "--message-format=json"]
        );
        assert_eq!(
            split_command(r#"node "C:\Program Files\node\tsc.js" --noEmit -p 'my project'"#),
            [
                "node",
                r#"C:\Program Files\node\tsc.js"#,
                "--noEmit",
                "-p",
                "my project"
            ]
        );
        assert_eq!(
            split_command(r#"cmd --say "a \"quoted\" word""#),
            ["cmd", "--say", r#"a "quoted" word"#]
        );
        assert!(split_command("   ").is_empty());
    }

    #[test]
    fn colon_line_avoids_false_positive_rule_codes_and_replace_file_preserves_counts() {
        let output = "\
src/app.py:7:1: e2e test failed
src/app.py:8:1: w3c header mismatch
src/app.py:9:1: E501 line too long
src/app.py:10:1: W291 trailing whitespace
";
        let list = parse_diagnostics(output, Path::new("/repo"));
        assert_eq!(list.len(), 2, "{list:?}");
        assert_eq!(list[0].level, DiagnosticLevel::Error);
        assert_eq!(list[0].line, 8);
        assert_eq!(list[1].level, DiagnosticLevel::Warning);
        assert_eq!(list[1].line, 9);

        let mut state = DiagnosticsState::default();
        let file = Path::new("/repo/src/app.py");
        // 对未知文件推送空诊断直接早退
        state.replace_file(file, Vec::new());
        assert!(state.items.is_empty());
        state.replace_file(file, list);
        assert_eq!((state.errors, state.warnings), (1, 1));
        state.replace_file(file, Vec::new());
        assert!(state.items.is_empty());
        assert_eq!((state.errors, state.warnings), (0, 0));
    }

    #[test]
    fn check_arrived_preserves_end_col_from_rustc_diagnostics() {
        let mut editor = Editor::default();
        editor
            .open_folder(Path::new(env!("CARGO_MANIFEST_DIR")))
            .unwrap();
        let mut app = App::new(editor, None, Bench::from_env(), Config::default());
        let root = app.editor.root().unwrap().to_path_buf();
        let file = root.join("src/lib.rs");
        let cancel = Cancel::default();
        app.check_arrived(
            &root,
            &cancel,
            Ok(vec![Diagnostic {
                path: file,
                line: 4,
                col: 2,
                end_col: Some(9),
                level: DiagnosticLevel::Error,
                message: "type mismatch".into(),
            }]),
        );
        assert_eq!(app.diagnostics.items.len(), 1);
        assert_eq!(app.diagnostics.items[0].end_col, Some(9));
    }
}
