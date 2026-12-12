//! 代码补全浮窗的状态与交互：自动弹出、`⌃Space` 手动触发、方向键导航、`Tab`/`↩` 确认展开与鼠标点击。

use winc_core::{Lines, Selection};
use winc_editor::completion::{
    CompletionItem, CompletionKind, collect_for_prefix, completion_prefix, expand_snippet,
};
use winc_editor::{Command, DocumentId};
use winit::keyboard::{Key, NamedKey};

use super::*;

mod cache;
pub(in crate::app) use cache::CompletionCache;

/// 补全浮窗同时显示的最多行数。
pub(crate) const COMPLETION_MAX_ROWS: usize = 8;
/// 补全浮窗每行的高度（逻辑像素）。
pub(crate) const COMPLETION_ROW_H: f32 = 26.0;

/// 代码补全浮窗的状态。
pub(crate) struct CompletionState {
    /// 补全所属的文档。
    pub doc: DocumentId,
    /// 当前补全前缀的起始字符偏移。
    pub anchor: usize,
    /// 排序后的候选项。
    pub items: Vec<CompletionItem>,
    /// 当前选中的候选下标。
    pub selected: usize,
    /// 列表顶部第一条可见项的下标。
    pub scroll: usize,
    /// 是否由快捷键手动触发（手动触发允许 0 字符前缀）。
    pub manual: bool,
}

impl CompletionState {
    /// 确保当前选中项在可见窗口内。
    fn clamp_scroll(&mut self) {
        let visible = COMPLETION_MAX_ROWS.min(self.items.len()).max(1);
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + visible {
            self.scroll = self.selected + 1 - visible;
        }
        let max_scroll = self.items.len().saturating_sub(visible);
        if self.scroll > max_scroll {
            self.scroll = max_scroll;
        }
    }
}

impl App {
    /// 手动触发代码补全（`⌃Space`）。
    pub(in crate::app) fn trigger_completion(&mut self) {
        if self.focus != Focus::Editor {
            return;
        }
        self.refresh_completion(true);
    }

    /// 关闭代码补全浮窗。
    pub(in crate::app) fn dismiss_completion(&mut self) {
        self.caches.completion.cancel();
        if self.overlays.completion.take().is_some() {
            self.request_redraw();
        }
    }

    /// 后台可能还没有任何本地候选；此时继续输入或退格仍要延续手动请求。
    pub(in crate::app) fn completion_mode(&self) -> Option<bool> {
        let doc = self.editor.active()?;
        self.overlays
            .completion
            .as_ref()
            .filter(|c| c.doc == doc.id)
            .map(|c| c.manual)
            .or_else(|| self.caches.completion.waiting_mode(doc))
    }

    /// 刷新代码补全候选；`manual` 为真时允许空前缀，否则至少需要 2 个标识符字符。
    pub(in crate::app) fn refresh_completion(&mut self, manual: bool) {
        self.update_completion(manual, None);
    }

    /// 后台结果只能补充仍在进行的请求，不能在移动光标、切换文档或 Esc 后重新弹出。
    pub(in crate::app) fn poll_completion(&mut self) {
        if let Some(request) = self.caches.completion.poll()
            && self.focus == Focus::Editor
            && self.editor.active().is_some_and(|doc| request.matches(doc))
            && (request.local_len == 0 || self.overlays.completion.is_some())
        {
            self.update_completion(request.manual, Some(request.local_len));
        }
    }

    fn update_completion(&mut self, manual: bool, previous_local_len: Option<usize>) {
        let Some(doc) = self.editor.active() else {
            self.dismiss_completion();
            return;
        };
        if !doc.edits_text() || doc.diff.is_some() || !doc.selection.is_empty() || doc.has_cursors()
        {
            self.dismiss_completion();
            return;
        }

        let doc_id = doc.id;
        let caret = doc.selection.head;
        let language = doc.highlighter.language();
        let Some((anchor, prefix)) =
            completion_prefix(doc.text(), caret, if manual { 0 } else { 2 })
        else {
            self.dismiss_completion();
            return;
        };

        let cache = &mut self.caches.completion;
        cache.prepare(
            &self.editor,
            doc,
            self.window.handle.as_ref(),
            &prefix,
            manual,
        );
        let (symbols, snippets) = cache.sources();
        let mut items = collect_for_prefix(
            doc.text(),
            caret,
            language,
            symbols,
            snippets,
            &prefix,
            manual,
        );
        cache.wait_for_symbols(doc, manual, items.len());
        if items.is_empty() {
            // 可能只有后台正在提取的跨文档符号命中；保留该请求。
            if self.overlays.completion.take().is_some() {
                self.request_redraw();
            }
            return;
        }

        // 若之前已选中某项且仍在列表中，尽量保持其选中。
        let prev_label = self
            .overlays
            .completion
            .as_ref()
            .filter(|c| c.doc == doc_id && c.anchor == anchor)
            .and_then(|c| c.items.get(c.selected))
            .map(|item| item.label.clone());
        // LSP 在本地候选前插入语义项。后台索引完成时保留它们，也不重复发请求。
        if let Some(len) = previous_local_len
            && let Some(state) = self.overlays.completion.as_mut()
            && state.items.len() > len
        {
            state.items.truncate(state.items.len() - len);
            let labels: HashSet<_> = state.items.iter().map(|i| i.label.as_str()).collect();
            items.retain(|i| !labels.contains(i.label.as_str()));
            state.items.append(&mut items);
            items = std::mem::take(&mut state.items);
        }
        let selected = prev_label
            .and_then(|lbl| items.iter().position(|it| it.label == lbl))
            .unwrap_or(0);

        let mut state = CompletionState {
            doc: doc_id,
            anchor,
            items,
            selected,
            scroll: 0,
            manual,
        };
        state.clamp_scroll();
        self.overlays.completion = Some(state);
        // 仅在首次出现候选时请求一次，包括本地未命中、后台首次命中的情况。
        if previous_local_len.unwrap_or_default() == 0 && cache::within_budget(doc, manual) {
            #[cfg(test)]
            {
                self.caches.completion.lsp_requests += 1;
            }
            self.lsp_request_completion();
        }
        self.request_redraw();
    }

    /// 在编辑区按下按键时优先交由补全浮窗处理；已消费时返回 `true`。
    pub(in crate::app) fn completion_key(&mut self, key: &Key) -> bool {
        let Some(state) = self.overlays.completion.as_mut() else {
            return false;
        };
        if self.editor.active().map(|d| d.id) != Some(state.doc) {
            self.overlays.completion = None;
            return false;
        }
        let len = state.items.len();
        if len == 0 {
            self.overlays.completion = None;
            return false;
        }

        match key {
            Key::Named(NamedKey::Escape) => {
                self.dismiss_completion();
                true
            }
            Key::Named(NamedKey::ArrowDown) => {
                state.selected = (state.selected + 1) % len;
                state.clamp_scroll();
                self.request_redraw();
                true
            }
            Key::Named(NamedKey::ArrowUp) => {
                state.selected = if state.selected == 0 {
                    len - 1
                } else {
                    state.selected - 1
                };
                state.clamp_scroll();
                self.request_redraw();
                true
            }
            Key::Named(NamedKey::PageDown) => {
                state.selected = (state.selected + COMPLETION_MAX_ROWS).min(len - 1);
                state.clamp_scroll();
                self.request_redraw();
                true
            }
            Key::Named(NamedKey::PageUp) => {
                state.selected = state.selected.saturating_sub(COMPLETION_MAX_ROWS);
                state.clamp_scroll();
                self.request_redraw();
                true
            }
            Key::Named(NamedKey::Enter | NamedKey::Tab) => self.accept_completion(),
            _ => false,
        }
    }

    /// 鼠标点击补全列表中的第 `index` 项：立即选中并插入。
    pub(in crate::app) fn click_completion(&mut self, index: usize) {
        if let Some(state) = self.overlays.completion.as_mut()
            && index < state.items.len()
        {
            state.selected = index;
            self.accept_completion();
        }
    }

    /// 滚轮滚动补全浮窗列表。
    pub(in crate::app) fn scroll_completion(&mut self, delta_rows: i32) {
        let Some(state) = self.overlays.completion.as_mut() else {
            return;
        };
        let visible = COMPLETION_MAX_ROWS.min(state.items.len());
        let max_scroll = state.items.len().saturating_sub(visible);
        let next = (state.scroll as i32 + delta_rows).clamp(0, max_scroll as i32) as usize;
        if next != state.scroll {
            state.scroll = next;
            self.request_redraw();
        }
    }

    /// 接受当前选中的补全项：替换前缀、展开代码片段（含缩进与 `$0` 光标落点）并关闭浮窗。
    pub(in crate::app) fn accept_completion(&mut self) -> bool {
        self.caches.completion.cancel();
        let Some(state) = self.overlays.completion.take() else {
            return false;
        };
        let Some(item) = state.items.get(state.selected) else {
            return false;
        };
        let Some(doc) = self.editor.active() else {
            return false;
        };
        if doc.id != state.doc {
            return false;
        }
        let caret = doc.selection.head;
        let anchor = state.anchor.min(caret);

        // 取当前行行首的缩进空白，使多行代码片段自动对齐当前缩进。
        let line = doc.text().line_of(anchor);
        let line_content = doc.text().line_content(line).slice().to_string();
        let indent: String = line_content
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let line_ending_chars = doc.line_ending.as_str().chars().count();

        let (expanded, cursor_lf) = if item.kind == CompletionKind::Snippet {
            expand_snippet(&item.insert, &indent)
        } else {
            let len = item.insert.chars().count();
            (item.insert.clone(), len)
        };

        // 若文档使用 CRLF，换算每个 `\n` 占用的额外字符，确保最终光标位置准确。
        let newlines_before_cursor = expanded
            .chars()
            .take(cursor_lf)
            .filter(|&c| c == '\n')
            .count();
        let cursor_offset =
            cursor_lf + newlines_before_cursor * line_ending_chars.saturating_sub(1);

        if let Some(doc) = self.editor.active_mut() {
            doc.selection = Selection::new(anchor, caret);
        }
        self.run(Command::Paste(expanded));
        if let Some(doc) = self.editor.active_mut() {
            let final_pos = (anchor + cursor_offset).min(doc.text().end_pos());
            doc.selection = Selection::point(final_pos);
            doc.goal_cell = None;
        }
        self.ensure_caret_visible();
        self.request_redraw();
        true
    }
}
