//! 多语言诊断与问题导航：运行检查命令（自动识别 `cargo`、`mvn`、`gradle`、`tsc`、`go`、`ruff` 或用户配置
//! `checkCommand`），持久化按文件索引的诊断集合，为编辑区波浪线、悬停详情、状态栏 `⊗ E ⚠ W` 计数和
//! `F8` / `⇧F8` 问题跳转提供数据。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use winc_config::Json;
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
#[allow(
    clippy::disallowed_methods,
    reason = "诊断检查只在本机工作区运行，规范化路径用于匹配已打开文档"
)]
fn normalize_path(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

impl DiagnosticsState {
    /// 替换全部诊断并重建索引与错误/警告计数。
    pub(crate) fn set(&mut self, mut list: Vec<Diagnostic>) {
        for d in &mut list {
            d.path = normalize_path(&d.path);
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
        for d in &mut list {
            d.path = norm.clone();
        }
        let mut combined: Vec<Diagnostic> = self
            .items
            .iter()
            .filter(|d| d.path != norm)
            .cloned()
            .collect();
        combined.extend(list);
        self.set(combined);
    }

    /// 清空全部诊断（例如关闭或切换目录时）。
    pub(crate) fn clear(&mut self) {
        self.items.clear();
        self.by_file.clear();
        self.errors = 0;
        self.warnings = 0;
        self.cursor = 0;
    }
}

/// 按工作区根目录内的项目标识自动选择默认检查命令。
#[allow(
    clippy::disallowed_methods,
    reason = "诊断检查命令仅在本机工作区根目录探测构建文件"
)]
pub(crate) fn detect_check_command(root: &Path) -> String {
    if root.join("Cargo.toml").is_file() {
        return "cargo check --message-format=json".to_owned();
    }
    if root.join("pom.xml").is_file() {
        return "mvn -q test-compile".to_owned();
    }
    if root.join("gradlew").is_file() {
        return "./gradlew compileJava --console=plain".to_owned();
    }
    if root.join("build.gradle").is_file() || root.join("build.gradle.kts").is_file() {
        return "gradle compileJava --console=plain".to_owned();
    }
    if root.join("tsconfig.json").is_file() {
        return "npx --no-install tsc --noEmit".to_owned();
    }
    if root.join("go.mod").is_file() {
        return "go vet ./...".to_owned();
    }
    if root.join("pyproject.toml").is_file() || root.join("ruff.toml").is_file() {
        return "ruff check --output-format=concise .".to_owned();
    }
    "cargo check --message-format=json".to_owned()
}

impl App {
    /// 运行检查命令（配置 `checkCommand`，未配置时按工作区自动探测）并解析出诊断。
    pub(in crate::app) fn run_checks(&mut self) {
        if self.editor.workspace.is_none() {
            self.flash(t!("editor-open-folder-first"));
            return;
        }
        if self.diagnostics.running {
            self.flash(t!("editor-check-running"));
            return;
        }
        let Some(root) = self.editor.root().map(Path::to_path_buf) else {
            self.flash(t!("editor-open-folder-first"));
            return;
        };
        let command = self
            .config
            .check_command
            .clone()
            .unwrap_or_else(|| detect_check_command(&root));
        self.diagnostics.running = true;
        self.flash(t!("editor-check-running"));
        let sender = self.git.log.results.0.clone();
        self.spawn_blocking_then(UserEvent::GitLog, move || {
            let result = run_check(&root, &command).map(|list| diagnostics_to_places(&root, &list));
            let _ = sender.send(Loaded::Diagnostics { result });
        });
        self.request_redraw();
    }

    /// 收到检查结果（见 [`Loaded::Diagnostics`]）：更新持久化诊断状态并弹出问题卡片。
    pub(in crate::app) fn diagnostics_arrived(&mut self, places: Vec<Place>) {
        self.diagnostics.running = false;
        let list = places_to_diagnostics(&places);
        self.diagnostics.set(list);
        if places.is_empty() {
            self.flash(t!("editor-check-clean"));
            self.request_redraw();
            return;
        }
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
            self.flash(t!("editor-check-clean"));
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
            let relative = d
                .path
                .strip_prefix(root)
                .unwrap_or(&d.path)
                .to_string_lossy()
                .replace('\\', "/");
            Place {
                path: d.path.clone(),
                relative,
                line: d.line,
                col: Some(d.col),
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

/// 从 `Place` 列表还原结构化 `Diagnostic` 集合，供编辑器波浪线与状态栏计数使用。
fn places_to_diagnostics(places: &[Place]) -> Vec<Diagnostic> {
    places
        .iter()
        .map(|place| {
            let (level, message) = if let Some(rest) = place.preview.strip_prefix("[error] ") {
                (DiagnosticLevel::Error, rest.to_owned())
            } else if let Some(rest) = place.preview.strip_prefix("[warning] ") {
                (DiagnosticLevel::Warning, rest.to_owned())
            } else if let Some(rest) = place.preview.strip_prefix("[info] ") {
                (DiagnosticLevel::Info, rest.to_owned())
            } else {
                (DiagnosticLevel::Warning, place.preview.clone())
            };
            Diagnostic {
                path: place.path.clone(),
                line: place.line,
                col: place.col.unwrap_or(0),
                end_col: None,
                level,
                message,
            }
        })
        .collect()
}

/// 运行检查命令并解析 stdout + stderr 中的多语言诊断。
fn run_check(root: &Path, command: &str) -> Result<Vec<Diagnostic>, String> {
    let mut parts = command.split_whitespace();
    let Some(program) = parts.next() else {
        return Err(t!("editor-check-invalid-command").to_owned());
    };
    let output = Command::new(program)
        .args(parts)
        .current_dir(root)
        .output()
        .map_err(|e| {
            t!(
                "editor-check-run-failed",
                command = command,
                error = e.to_string()
            )
            .to_owned()
        })?;
    let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
    if !output.stderr.is_empty() {
        combined.push('\n');
        combined.push_str(&String::from_utf8_lossy(&output.stderr));
    }
    Ok(parse_diagnostics(&combined, root))
}

fn resolve_diag_path(root: &Path, raw: &str) -> PathBuf {
    let p = PathBuf::from(raw.trim());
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
    } else if lower.starts_with("e") && msg_part.as_bytes().get(1).is_some_and(u8::is_ascii_digit) {
        // ruff / flake8 规则编号（例如 `E501 Line too long`）
        (DiagnosticLevel::Error, msg_part)
    } else if lower.starts_with("f") && msg_part.as_bytes().get(1).is_some_and(u8::is_ascii_digit) {
        (DiagnosticLevel::Error, msg_part)
    } else if lower.starts_with("w") && msg_part.as_bytes().get(1).is_some_and(u8::is_ascii_digit) {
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
}
