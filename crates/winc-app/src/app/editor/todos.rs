//! TODO / FIXME / BUG / HACK / NOTE 任务扫描与日志追踪（Log Tail）开关。

use std::path::{Path, PathBuf};

use winc_backend::fs;
use winc_core::{Lines, Selection};
use winc_i18n::t;

use crate::app::editor::definition::{Place, PlacesKind};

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
            return Some((tag, col, rest.to_owned()));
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

/// 在文件列表 `files` 中扫描所有任务注释并返回按优先级和路径排序的 [`Place`] 列表。
pub(crate) fn scan_todos(root: &Path, files: &[PathBuf]) -> Vec<Place> {
    let mut items: Vec<(u8, Place)> = Vec::new();
    let mut scanned = 0usize;

    for path in files {
        if scanned >= MAX_TODO_FILES || items.len() >= MAX_TODOS {
            break;
        }
        let Ok(meta) = fs::metadata(path) else {
            continue;
        };
        if !meta.is_file() || meta.len == 0 || meta.len > MAX_TODO_FILE_BYTES {
            continue;
        }
        scanned += 1;
        let Ok(bytes) = fs::read(path) else {
            continue;
        };
        if bytes.iter().take(1024).any(|&b| b == 0) {
            continue;
        }
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        let relative = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");

        for (line_idx, line) in text.lines().enumerate() {
            if items.len() >= MAX_TODOS {
                break;
            }
            if let Some((tag, col, preview)) = extract_todo_from_line(line) {
                let rank = match tag {
                    "FIXME" | "BUG" => 0,
                    "TODO" => 1,
                    "HACK" | "XXX" => 2,
                    _ => 3,
                };
                items.push((
                    rank,
                    Place {
                        path: path.clone(),
                        relative: relative.clone(),
                        line: line_idx,
                        col: Some(col),
                        preview,
                        marks: Vec::new(),
                    },
                ));
            }
        }
    }

    items.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.relative.cmp(&b.1.relative))
            .then_with(|| a.1.line.cmp(&b.1.line))
    });
    items.into_iter().map(|(_, p)| p).collect()
}

/// 索引未就绪时递归收集工作区文件（跳过构建与版本管理目录）。
fn collect_workspace_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if out.len() >= MAX_TODO_FILES {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= MAX_TODO_FILES {
            break;
        }
        let name = entry.name.to_string_lossy();
        if matches!(
            name.as_ref(),
            ".git" | "target" | "node_modules" | "dist" | "build" | ".idea" | "__pycache__"
        ) {
            continue;
        }
        let path = entry.path();
        if entry.kind.is_dir() {
            collect_workspace_files(&path, out);
        } else if entry.kind.is_file() {
            out.push(path);
        }
    }
}

impl App {
    /// 扫描工作区（未打开目录时扫描当前文档）中的 `TODO` / `FIXME` / `BUG` / `HACK` / `NOTE` 注释并在位置卡片中展示。
    pub(in crate::app) fn list_todos(&mut self) {
        let places = if let Some(root) = self.editor.root().map(Path::to_path_buf) {
            let mut files: Vec<PathBuf> = (0..self.overlays.picker.index.len())
                .filter_map(|i| self.overlays.picker.index.absolute(i))
                .collect();
            if files.is_empty() {
                collect_workspace_files(&root, &mut files);
            }
            scan_todos(&root, &files)
        } else if let Some(doc) = self.editor.active() {
            let path = doc
                .path
                .clone()
                .unwrap_or_else(|| PathBuf::from(doc.name().as_ref()));
            let relative = doc.name().into_owned();
            let text = doc.text().substring(0, doc.text().end_pos());
            text.lines()
                .enumerate()
                .filter_map(|(line_idx, line)| {
                    let (_, col, preview) = extract_todo_from_line(line)?;
                    Some(Place {
                        path: path.clone(),
                        relative: relative.clone(),
                        line: line_idx,
                        col: Some(col),
                        preview,
                        marks: Vec::new(),
                    })
                })
                .collect()
        } else {
            self.flash(t!("editor-no-open-file"));
            return;
        };

        if places.is_empty() {
            self.flash(t!("editor-todos-empty"));
            return;
        }
        self.show_places(PlacesKind::Todos, String::new(), places);
        self.request_redraw();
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
