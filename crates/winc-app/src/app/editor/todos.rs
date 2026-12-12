//! TODO / FIXME / BUG / HACK / NOTE 任务扫描与日志追踪（Log Tail）开关。

use std::io::{self, Read};
use std::path::{Path, PathBuf};

use winc_backend::fs;
use winc_core::{Lines, Selection};
use winc_editor::shell::Cancel;
use winc_i18n::t;

use crate::app::editor::definition::{Place, PlacesKind};
use crate::app::git::log::Loaded;

use super::*;

/// 扫描任务注释时单文件最大体积（512 KiB）。
const MAX_TODO_FILE_BYTES: u64 = 512 * 1024;
/// 最多扫描的文件数。
const MAX_TODO_FILES: usize = 2_000;
/// 最多列出的任务数。
const MAX_TODOS: usize = 1_000;

/// 支持识别的任务标签（按优先级排序）。
const TODO_TAGS: &[&str] = &["FIXME", "BUG", "TODO", "HACK", "XXX", "NOTE"];

/// 提取单行代码注释中的任务标签与说明文本；不是任务注释时返回 `None`。
pub(crate) fn extract_todo_from_line(line: &str) -> Option<(&'static str, usize, String)> {
    // 只在注释起始符之后匹配，避免把普通代码变量/字符串误报为任务。
    let comment_start = ["//", "/*", "--", "#", ";"]
        .iter()
        .filter_map(|marker| line.find(marker))
        .min();
    let search_from = match comment_start {
        Some(pos) => pos,
        None if line.trim_start().starts_with('*') => line.find('*').unwrap_or(0),
        None => return None,
    };
    let tail = &line[search_from..];
    for &tag in TODO_TAGS {
        if let Some(rel) = find_whole_tag(tail, tag) {
            let col = line[..search_from + rel].chars().count();
            let rest = tail[rel..].trim().trim_end_matches("*/").trim();
            // 限制单条预览，避免把超长行带回界面线程排版。
            let preview = match rest.char_indices().nth(240) {
                Some((end, _)) => format!("{}…", &rest[..end]),
                None => rest.to_owned(),
            };
            return Some((tag, col, preview));
        }
    }
    None
}

/// 在 `text` 中按词边界查找全大写的任务标签 `tag`（要求其后紧跟 `:`、`(` 或空白/行尾）。
fn find_whole_tag(text: &str, tag: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut from = 0;
    while let Some(pos) = text[from..].find(tag) {
        let abs = from + pos;
        let before_ok =
            abs == 0 || !(bytes[abs - 1].is_ascii_alphanumeric() || bytes[abs - 1] == b'_');
        let after = abs + tag.len();
        let after_ok = match bytes.get(after) {
            None => true,
            Some(&b) => matches!(b, b':' | b'(' | b' ' | b'\t' | b'-'),
        };
        if before_ok && after_ok {
            return Some(abs);
        }
        from = abs + 1;
    }
    None
}

/// 读取部分失败或触及上限时仍保留已找到的任务，但不把结果当成一次完整扫描。
#[derive(Default)]
pub(in crate::app) struct TodoResult {
    items: Vec<(u8, Place)>,
    warning: Option<String>,
}

impl TodoResult {
    fn failed(&mut self, path: &Path, error: io::Error) {
        self.warning.get_or_insert_with(|| {
            t!(
                "editor-todos-failed",
                path = winc_backend::native_lossy(path).into_owned(),
                error = error.to_string()
            )
        });
    }

    fn limited(&mut self) {
        self.warning
            .get_or_insert_with(|| t!("editor-todos-limited").to_owned());
    }

    fn scan_text(&mut self, path: &Path, relative: &str, text: &str) {
        for (line_idx, line) in text.lines().enumerate() {
            if self.items.len() >= MAX_TODOS {
                self.limited();
                break;
            }
            if let Some((tag, col, preview)) = extract_todo_from_line(line) {
                let rank = match tag {
                    "FIXME" | "BUG" => 0,
                    "TODO" => 1,
                    "HACK" | "XXX" => 2,
                    _ => 3,
                };
                self.items.push((
                    rank,
                    Place {
                        path: path.to_path_buf(),
                        relative: relative.to_owned(),
                        line: line_idx,
                        col: Some(col),
                        preview,
                        marks: Vec::new(),
                    },
                ));
            }
        }
    }

    fn scan_file(&mut self, root: &Path, path: &Path) -> io::Result<()> {
        // 即使 metadata 之后文件增大，也不允许无上限地读入。
        let mut file = fs::open(path, 0)?;
        let mut bytes = Vec::new();
        file.reader()?
            .take(MAX_TODO_FILE_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 <= MAX_TODO_FILE_BYTES
            && !bytes.iter().take(1024).any(|&b| b == 0)
            && let Ok(text) = std::str::from_utf8(&bytes)
        {
            let relative = winc_backend::relative_lossy(path, root)
                .unwrap_or_else(|| winc_backend::native_lossy(path).into_owned())
                .replace('\\', "/");
            self.scan_text(path, &relative, text);
        }
        Ok(())
    }

    /// 索引未就绪时在后台遍历，不跟随符号链接；空目录也计入遍历预算。
    fn collect_files(&mut self, root: &Path, files: &mut Vec<PathBuf>, cancel: &Cancel) {
        let mut dirs = vec![root.to_path_buf()];
        let mut remaining_dirs = MAX_TODO_FILES - 1;
        while let Some(dir) = dirs.pop() {
            if cancel.is_cancelled() {
                return;
            }
            let entries = match fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(error) => {
                    self.failed(&dir, error);
                    continue;
                }
            };
            for entry in entries {
                if cancel.is_cancelled() || files.len() > MAX_TODO_FILES {
                    return;
                }
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(error) => {
                        self.failed(&dir, error);
                        continue;
                    }
                };
                if matches!(
                    entry.name.to_string_lossy().as_ref(),
                    ".git" | "target" | "node_modules" | "dist" | "build" | ".idea" | "__pycache__"
                ) {
                    continue;
                }
                if entry.kind.is_dir() {
                    if remaining_dirs == 0 {
                        self.limited();
                    } else {
                        remaining_dirs -= 1;
                        dirs.push(entry.path());
                    }
                } else if entry.kind.is_file() {
                    files.push(entry.path());
                }
            }
        }
    }

    fn scan_workspace(&mut self, root: &Path, mut files: Vec<PathBuf>, cancel: &Cancel) {
        if files.is_empty() {
            self.collect_files(root, &mut files, cancel);
        }
        if files.len() > MAX_TODO_FILES {
            files.truncate(MAX_TODO_FILES);
            self.limited();
        }
        // 远端批量取得文件信息，避免逐文件等待两次往返。不可读、过大和二进制也计入文件预算。
        for batch in files.chunks(64) {
            if cancel.is_cancelled() {
                return;
            }
            for (path, meta) in batch.iter().zip(fs::metadata_many(batch)) {
                if cancel.is_cancelled() {
                    return;
                }
                if self.items.len() >= MAX_TODOS {
                    self.limited();
                    return;
                }
                match meta {
                    Err(error) => self.failed(path, error),
                    Ok(m) if m.is_file() && (1..=MAX_TODO_FILE_BYTES).contains(&m.len) => {
                        if let Err(error) = self.scan_file(root, path) {
                            self.failed(path, error);
                        }
                    }
                    Ok(_) => {}
                }
            }
        }
    }
}

impl App {
    /// 只在界面线程取有界的索引快照或克隆 `Rope`。远端目录由 `spawn_then` 转交独立的阻塞线程。
    pub(in crate::app) fn list_todos(&mut self) {
        if let Some(previous) = self.diagnostics.todo_cancel.take() {
            previous.cancel();
        }
        let root = self.editor.root().map(Path::to_path_buf);
        let mut files = Vec::new();
        let mut snapshot = None;
        if let Some(root) = &root {
            let index = &self.overlays.picker.index;
            if index.root() == Some(root) {
                files = (0..index.len().min(MAX_TODO_FILES + 1))
                    .filter_map(|i| index.absolute(i))
                    .collect();
            }
        } else if let Some(doc) = self.editor.active() {
            let Some(text) = doc
                .text()
                .rope()
                .filter(|r| r.len_bytes() as u64 <= MAX_TODO_FILE_BYTES)
            else {
                self.flash(t!("editor-todos-too-large"));
                return;
            };
            let relative = doc.name().into_owned();
            let path = doc.path.clone().unwrap_or_else(|| PathBuf::from(&relative));
            snapshot = Some(((doc.id, doc.revision), path, relative, text.clone()));
        } else {
            self.flash(t!("editor-no-open-file"));
            return;
        }
        let cancel = Cancel::default();
        self.diagnostics.todo_cancel = Some(cancel.clone());
        self.flash(t!("editor-todos-running"));
        let sender = self.git.log.results.0.clone();
        self.spawn_then(UserEvent::GitLog, move || {
            let mut result = TodoResult::default();
            let doc = if let Some((doc, path, relative, text)) = snapshot {
                result.scan_text(&path, &relative, &text.to_string());
                Some(doc)
            } else {
                if let Some(root) = &root {
                    result.scan_workspace(root, files, &cancel);
                }
                None
            };
            if cancel.is_cancelled() {
                return;
            }
            result.items.sort_by(|a, b| {
                a.0.cmp(&b.0)
                    .then_with(|| a.1.relative.cmp(&b.1.relative))
                    .then_with(|| a.1.line.cmp(&b.1.line))
            });
            let _ = sender.send(Loaded::Todos {
                root,
                doc,
                cancel,
                result,
            });
        });
    }

    pub(in crate::app) fn todos_arrived(
        &mut self,
        root: Option<&Path>,
        doc: Option<(DocumentId, u64)>,
        cancel: &Cancel,
        result: TodoResult,
    ) {
        if cancel.is_cancelled() || root != self.editor.root() {
            return;
        }
        self.diagnostics.todo_cancel = None;
        self.clear_scan_progress(t!("editor-todos-running"));
        if doc.is_some() && doc != self.editor.active().map(|d| (d.id, d.revision)) {
            return;
        }
        if let Some(warning) = result.warning {
            self.notify(warning);
        } else if result.items.is_empty() {
            self.flash(t!("editor-todos-empty"));
        }
        if !result.items.is_empty() {
            let places = result.items.into_iter().map(|(_, place)| place).collect();
            self.show_places(PlacesKind::Todos, String::new(), places);
            self.request_redraw();
        }
    }

    /// 切换当前文档的日志追踪模式（自动锁定滚动到文件末尾 + `ERROR`/`WARN` 日志行着色）。
    pub(in crate::app) fn toggle_log_tail(&mut self) {
        let Some(doc) = self.editor.active_mut() else {
            self.flash(t!("editor-no-open-file"));
            return;
        };
        if !doc.shows_text() {
            return;
        }
        doc.tail_follow = !doc.tail_follow;
        let on = doc.tail_follow;
        if on {
            let end = doc.text().end_pos();
            doc.selection = Selection::point(end);
        }
        if on {
            self.ensure_caret_visible();
            self.flash(t!("editor-log-tail-on"));
        } else {
            self.flash(t!("editor-log-tail-off"));
        }
        self.request_redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todo_scan_bounds_files_entries_and_preview_chars() {
        let root = std::env::temp_dir().join(format!("winc-todo-limits-{}", std::process::id()));
        std::fs::create_dir_all(root.join("target")).unwrap();
        let text = root.join("text.rs");
        let binary = root.join("binary");
        std::fs::write(&text, format!("// TODO: {}", "文".repeat(500))).unwrap();
        std::fs::write(&binary, b"\0// TODO: binary").unwrap();
        std::fs::write(root.join("target/generated"), "// TODO: generated").unwrap();
        std::fs::write(
            root.join("large"),
            format!("// TODO: {}", "a".repeat(MAX_TODO_FILE_BYTES as usize)),
        )
        .unwrap();
        let mut result = TodoResult::default();
        result.scan_workspace(&root, Vec::new(), &Cancel::default());
        assert_eq!(result.items.len(), 1);
        assert!(result.warning.is_none());
        assert_eq!(result.items[0].1.preview.chars().count(), 241);

        let mut files = vec![root.clone(); MAX_TODO_FILES];
        files.push(text.clone());
        let mut result = TodoResult::default();
        result.scan_workspace(&root, files, &Cancel::default());
        assert!(result.items.is_empty() && result.warning.is_some());
        let mut result = TodoResult::default();
        result.scan_text(&text, "text.rs", &"# TODO: line\n".repeat(MAX_TODOS + 1));
        assert_eq!(result.items.len(), MAX_TODOS);
        assert!(result.warning.is_some());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn extracts_comment_todos_and_ignores_plain_code() {
        assert_eq!(
            extract_todo_from_line("    // TODO(dev): handle retry").map(|(t, _, m)| (t, m)),
            Some(("TODO", "TODO(dev): handle retry".into()))
        );
        assert_eq!(
            extract_todo_from_line("# FIXME: race condition").map(|(t, _, m)| (t, m)),
            Some(("FIXME", "FIXME: race condition".into()))
        );
        assert_eq!(extract_todo_from_line("let TODO_COUNT = 5;"), None);
    }
}
