//! 本地轻量脚本插件系统：自动发现 `~/.config/winc/scripts/`（以及工作区 `.winc/scripts/`）中的
//! `*.json` 清单或可执行 `*.sh` / `*.py` 脚本，通过通用选择器一键触发并在后台执行。
//!
//! 注入环境变量：`WINC_FILE`、`WINC_WORKSPACE`、`WINC_LINE`、`WINC_COL`、`WINC_LANG`、`WINC_SELECTION`；
//! 同时将选中文本（无选区时为全文）写入子进程 `stdin`，根据 `mode` 将 `stdout` 写回选区（支持一步撤销）、
//! 打开只读输出标签或弹出提示条。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use winc_config::Json;
use winc_core::{Lines, Selection};
use winc_editor::Command as EditorCommand;
use winc_i18n::t;

use crate::app::workspace::custom_picker::{CustomPickerItem, CustomPickerKind};

use super::*;

/// 脚本执行后的输出处理模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScriptMode {
    /// 用标准输出替换当前选区（无选区时替换全文），支持一步撤销。
    ReplaceSelection,
    /// 将标准输出展示在新的只读标签中。
    OutputTab,
    /// 在状态提示条中展示标准输出的首行摘要。
    Notify,
}

impl ScriptMode {
    fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "replace_selection" | "replace" => Self::ReplaceSelection,
            "notify" | "toast" => Self::Notify,
            _ => Self::OutputTab,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::ReplaceSelection => "replace",
            Self::OutputTab => "output",
            Self::Notify => "notify",
        }
    }
}

/// 一条已发现的用户本地脚本插件定义。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UserScript {
    pub name: String,
    pub description: String,
    pub command: String,
    pub args: Vec<String>,
    pub mode: ScriptMode,
    pub languages: Vec<String>,
    pub source_dir: PathBuf,
}

/// 脚本执行的上下文快照（跨线程安全）。
#[derive(Debug, Clone)]
pub(crate) struct ScriptContext {
    pub file: Option<PathBuf>,
    pub workspace: Option<PathBuf>,
    pub line_1: usize,
    pub col_1: usize,
    pub lang: String,
    pub input: String,
    pub target_range: Option<(usize, usize)>,
}

/// 后台脚本执行结果。
pub(crate) struct ScriptResult {
    pub name: String,
    pub mode: ScriptMode,
    pub stdout: String,
    pub target_range: Option<(usize, usize)>,
}

type ScriptSlot = Arc<Mutex<Option<Result<ScriptResult, String>>>>;

/// 本地脚本插件的运行时状态。
#[derive(Default)]
pub(crate) struct ScriptsState {
    pub running: bool,
    pub cached: Vec<UserScript>,
    pending: Option<ScriptSlot>,
}

/// 返回用户级脚本目录（`~/.config/winc/scripts`）。
pub(crate) fn user_scripts_dir() -> Option<PathBuf> {
    if let Ok(home) = std::env::var("HOME") {
        return Some(
            PathBuf::from(home)
                .join(".config")
                .join("winc")
                .join("scripts"),
        );
    }
    winc_config::state_path().and_then(|p| p.parent().map(|dir| dir.join("scripts")))
}

/// 收集全局与当前工作区的所有脚本搜索目录。
pub(crate) fn script_search_dirs(workspace_root: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(root) = workspace_root {
        dirs.push(root.join(".winc").join("scripts"));
    }
    if let Some(user_dir) = user_scripts_dir()
        && !dirs.contains(&user_dir)
    {
        dirs.push(user_dir);
    }
    if let Some(cfg_dir) =
        winc_config::state_path().and_then(|p| p.parent().map(|d| d.join("scripts")))
        && !dirs.contains(&cfg_dir)
    {
        dirs.push(cfg_dir);
    }
    dirs
}

/// 从给定目录列表扫描全部 `*.json` 清单及独立 `*.sh`/`*.py` 脚本。
#[allow(
    clippy::disallowed_methods,
    reason = "本地脚本插件目录位于用户主目录与当前工作区"
)]
pub(crate) fn discover_scripts(dirs: &[PathBuf]) -> Vec<UserScript> {
    let mut out = Vec::new();
    let mut seen_names = std::collections::HashSet::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        paths.sort();
        for path in paths {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let parsed = match ext.as_str() {
                "json" => std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|content| parse_script_manifest(&content, dir)),
                "sh" => path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(|stem| UserScript {
                        name: stem.to_owned(),
                        description: path.to_string_lossy().into_owned(),
                        command: "sh".to_owned(),
                        args: vec![path.to_string_lossy().into_owned()],
                        mode: ScriptMode::OutputTab,
                        languages: Vec::new(),
                        source_dir: dir.clone(),
                    }),
                "py" => path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(|stem| UserScript {
                        name: stem.to_owned(),
                        description: path.to_string_lossy().into_owned(),
                        command: "python3".to_owned(),
                        args: vec![path.to_string_lossy().into_owned()],
                        mode: ScriptMode::OutputTab,
                        languages: Vec::new(),
                        source_dir: dir.clone(),
                    }),
                _ => None,
            };
            if let Some(script) = parsed
                && seen_names.insert(script.name.clone())
            {
                out.push(script);
            }
        }
    }
    out
}

/// 解析单个脚本清单 JSON（支持 JSONC 注释）。
pub(crate) fn parse_script_manifest(content: &str, source_dir: &Path) -> Option<UserScript> {
    let (json, _) = Json::parse_jsonc(content)?;
    let obj = json.as_object()?;
    let name = obj.get("name")?.as_str()?.trim();
    let command = obj.get("command")?.as_str()?.trim();
    if name.is_empty() || command.is_empty() {
        return None;
    }
    let description = obj
        .get("description")
        .and_then(Json::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    let args = obj
        .get("args")
        .and_then(Json::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let mode = obj
        .get("mode")
        .and_then(Json::as_str)
        .map(ScriptMode::from_str)
        .unwrap_or(ScriptMode::OutputTab);
    let languages = obj
        .get("languages")
        .and_then(Json::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_ascii_lowercase()))
                .collect()
        })
        .unwrap_or_default();
    Some(UserScript {
        name: name.to_owned(),
        description,
        command: command.to_owned(),
        args,
        mode,
        languages,
        source_dir: source_dir.to_path_buf(),
    })
}

/// 在后台线程中执行单条用户脚本。
#[allow(
    clippy::disallowed_methods,
    reason = "本地脚本插件只在本机执行，检查脚本所在目录以设置工作目录"
)]
pub(crate) fn execute_script(
    script: &UserScript,
    ctx: &ScriptContext,
) -> Result<ScriptResult, String> {
    let mut cmd = Command::new(&script.command);
    cmd.args(&script.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(ws) = &ctx.workspace {
        cmd.current_dir(ws);
        cmd.env("WINC_WORKSPACE", ws);
    } else if script.source_dir.is_dir() {
        cmd.current_dir(&script.source_dir);
    }
    if let Some(file) = &ctx.file {
        cmd.env("WINC_FILE", file);
    }
    cmd.env("WINC_LINE", ctx.line_1.to_string())
        .env("WINC_COL", ctx.col_1.to_string())
        .env("WINC_LANG", &ctx.lang);
    // 环境变量长度受限，仅在较短时同步到 WINC_SELECTION（完整内容始终走 stdin）。
    if ctx.input.len() <= 32 * 1024 {
        cmd.env("WINC_SELECTION", &ctx.input);
    }

    let mut child = cmd.spawn().map_err(|e| {
        t!(
            "script-run-failed",
            name = &script.name,
            error = e.to_string()
        )
    })?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(ctx.input.as_bytes());
    }
    let output = child.wait_with_output().map_err(|e| {
        t!(
            "script-run-failed",
            name = &script.name,
            error = e.to_string()
        )
    })?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let detail = if err.is_empty() {
            format!("exit {}", output.status)
        } else {
            err
        };
        return Err(t!("script-run-failed", name = &script.name, error = detail));
    }
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    Ok(ScriptResult {
        name: script.name.clone(),
        mode: script.mode,
        stdout,
        target_range: ctx.target_range,
    })
}

impl App {
    /// 扫描全部脚本目录并打开本地脚本插件选择器。
    pub(in crate::app) fn open_user_scripts(&mut self) {
        let root = self.editor.root().map(Path::to_path_buf);
        let dirs = script_search_dirs(root.as_deref());
        let all = discover_scripts(&dirs);
        let lang = self
            .editor
            .active()
            .map(|d| d.highlighter.language().id.to_ascii_lowercase())
            .unwrap_or_default();
        let matching: Vec<UserScript> = all
            .into_iter()
            .filter(|s| s.languages.is_empty() || s.languages.iter().any(|l| l == &lang))
            .collect();
        if matching.is_empty() {
            self.flash(t!("script-none-found"));
            return;
        }
        let items: Vec<CustomPickerItem> = matching
            .iter()
            .enumerate()
            .map(|(idx, s)| {
                let detail = if s.description.is_empty() {
                    format!("[{}] {}", s.mode.label(), s.command)
                } else {
                    format!("[{}] {}", s.mode.label(), s.description)
                };
                CustomPickerItem {
                    title: s.name.clone(),
                    detail,
                    payload: idx.to_string(),
                }
            })
            .collect();
        self.scripts.cached = matching;
        self.open_custom_picker(
            CustomPickerKind::UserScript,
            t!("script-picker-placeholder").to_owned(),
            items,
        );
    }

    /// 重新扫描脚本目录并提示已发现的脚本数量。
    pub(in crate::app) fn reload_user_scripts(&mut self) {
        let root = self.editor.root().map(Path::to_path_buf);
        let dirs = script_search_dirs(root.as_deref());
        let scripts = discover_scripts(&dirs);
        let count = scripts.len();
        self.scripts.cached = scripts;
        self.flash(t!("script-reloaded", count = count));
    }

    /// 确保 `~/.config/winc/scripts/` 存在（空目录时写入示例清单与 README），并在编辑器中打开说明文件。
    #[allow(
        clippy::disallowed_methods,
        reason = "初始化用户本机脚本目录并生成示例插件清单"
    )]
    pub(in crate::app) fn open_scripts_folder(&mut self) {
        let Some(dir) = user_scripts_dir() else {
            self.flash(t!("script-none-found"));
            return;
        };
        if std::fs::create_dir_all(&dir).is_err() {
            self.flash(t!("script-none-found"));
            return;
        }
        let readme = dir.join("README.md");
        if !readme.exists() {
            let doc = "\
# Winc Local Script Plugins

Drop `*.json` manifests (or standalone `*.sh` / `*.py` scripts) into this folder
or `<workspace>/.winc/scripts/`, then run **Scripts: Run User Script** from the Command Palette.

## Example Manifest (`example-upper.json`)

```json
{
  \"name\": \"Uppercase Selection\",
  \"description\": \"Convert selected text to UPPERCASE via tr\",
  \"command\": \"sh\",
  \"args\": [\"-c\", \"tr '[:lower:]' '[:upper:]'\"],
  \"mode\": \"replace_selection\",
  \"languages\": []
}
```

### Environment Variables Provided
- `WINC_FILE`: Current file absolute path
- `WINC_WORKSPACE`: Current workspace root directory
- `WINC_LINE` / `WINC_COL`: 1-based caret position
- `WINC_LANG`: Language identifier (e.g. `rust`, `java`, `json`)
- `WINC_SELECTION`: Selected text (full text is always piped via `stdin`)

### Output Modes (`mode`)
- `replace_selection`: Replace selection (or document) with stdout (1-step Undo supported)
- `output_tab`: Open stdout in a read-only output tab
- `notify`: Show first line of stdout in the status toast
";
            let _ = std::fs::write(&readme, doc);
        }
        let example = dir.join("example-upper.json");
        if !example.exists() {
            let sample = "{\n  \"name\": \"Example: Uppercase Selection\",\n  \"description\": \"Convert selection to UPPERCASE via sh/tr\",\n  \"command\": \"sh\",\n  \"args\": [\"-c\", \"tr '[:lower:]' '[:upper:]'\"],\n  \"mode\": \"replace_selection\",\n  \"languages\": []\n}\n";
            let _ = std::fs::write(&example, sample);
        }
        self.open_path(&readme);
        let display = dir.to_string_lossy().into_owned();
        self.flash(t!("script-folder-opened", path = display));
    }

    /// 执行通用选择器中选中的本地脚本插件。
    pub(in crate::app) fn run_cached_user_script(&mut self, payload: &str) {
        if self.scripts.running {
            self.flash(t!("script-running"));
            return;
        }
        let Ok(idx) = payload.parse::<usize>() else {
            return;
        };
        let Some(script) = self.scripts.cached.get(idx).cloned() else {
            return;
        };

        let workspace = self.editor.root().map(Path::to_path_buf);
        let (file, line_1, col_1, lang, input, target_range) = if let Some(doc) =
            self.editor.active()
            && doc.shows_text()
        {
            let (l, c) = doc.text().pos_to_line_col(doc.selection.head);
            let (from, to) = if doc.selection.is_empty() {
                (0, doc.text().end_pos())
            } else {
                (doc.selection.from(), doc.selection.to())
            };
            (
                doc.path.clone(),
                l + 1,
                c + 1,
                doc.highlighter.language().id.to_owned(),
                doc.text().substring(from, to),
                Some((from, to)),
            )
        } else {
            (None, 1, 1, String::new(), String::new(), None)
        };

        let ctx = ScriptContext {
            file,
            workspace,
            line_1,
            col_1,
            lang,
            input,
            target_range,
        };

        self.scripts.running = true;
        let slot: ScriptSlot = Arc::new(Mutex::new(None));
        self.scripts.pending = Some(Arc::clone(&slot));
        self.flash(t!("script-starting", name = &script.name));

        self.spawn_blocking_then(UserEvent::ScriptDone, move || {
            let res = execute_script(&script, &ctx);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(res);
            }
        });
        self.request_redraw();
    }

    /// 接收后台脚本插件执行结果并按 `mode` 落地。
    pub(in crate::app) fn poll_scripts(&mut self) {
        self.scripts.running = false;
        let taken = self
            .scripts
            .pending
            .take()
            .and_then(|slot| slot.lock().ok()?.take());
        let Some(result) = taken else {
            return;
        };
        match result {
            Ok(res) => match res.mode {
                ScriptMode::ReplaceSelection => {
                    if let Some((from, to)) = res.target_range
                        && let Some(doc) = self.editor.active_mut()
                        && doc.edits_text()
                    {
                        let end = doc.text().end_pos();
                        doc.selection = Selection::new(from.min(end), to.min(end));
                        self.focus = Focus::Editor;
                        self.run(EditorCommand::Paste(res.stdout));
                    } else {
                        self.editor
                            .show_output(&format!("Script: {}", res.name), &res.stdout);
                        self.focus = Focus::Editor;
                        self.relayout();
                    }
                    self.flash(t!("script-done", name = &res.name));
                }
                ScriptMode::OutputTab => {
                    self.editor
                        .show_output(&format!("Script: {}", res.name), &res.stdout);
                    self.focus = Focus::Editor;
                    self.relayout();
                    self.clamp_scroll();
                }
                ScriptMode::Notify => {
                    let first = res.stdout.lines().next().unwrap_or("").trim();
                    if first.is_empty() {
                        self.flash(t!("script-done", name = &res.name));
                    } else {
                        self.flash(format!("{}: {first}", res.name));
                    }
                }
            },
            Err(err) => self.flash(err),
        }
        self.request_redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_and_executes_local_script_manifest() {
        let dir = std::env::temp_dir().join(format!("winc-scripts-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let manifest = r#"{
            "name": "To Upper",
            "description": "Uppercases stdin",
            "command": "sh",
            "args": ["-c", "tr 'a-z' 'A-Z'"],
            "mode": "replace_selection",
            "languages": []
        }"#;
        std::fs::write(dir.join("upper.json"), manifest).unwrap();

        let scripts = discover_scripts(std::slice::from_ref(&dir));
        assert_eq!(scripts.len(), 1);
        assert_eq!(scripts[0].name, "To Upper");
        assert_eq!(scripts[0].mode, ScriptMode::ReplaceSelection);

        let ctx = ScriptContext {
            file: None,
            workspace: Some(dir.clone()),
            line_1: 1,
            col_1: 1,
            lang: "rust".into(),
            input: "hello winc".into(),
            target_range: Some((0, 10)),
        };
        let res = execute_script(&scripts[0], &ctx).unwrap();
        assert_eq!(res.stdout, "HELLO WINC");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
