//! 通用轻量选择器（剪贴板历史、HTTP 环境切换、LSP 快速修复、本地脚本插件）与禅模式（Zen Mode）。

use winc_editor::Command;
use winc_i18n::t;

use super::*;

/// 通用选择器中的一条可选项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CustomPickerItem {
    /// 左侧主标题。
    pub title: String,
    /// 右侧附加说明（例如行数、环境摘要、脚本路径）。
    pub detail: String,
    /// 选中后交给回调的载荷字符串。
    pub payload: String,
}

/// 通用选择器的用途分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CustomPickerKind {
    /// 剪贴板历史（回车直接粘贴到当前编辑区）。
    ClipboardHistory,
    /// `.http` 客户端环境切换。
    HttpEnv,
    /// LSP 快速修复（Code Action）。
    CodeAction,
    /// 本地脚本插件（`~/.config/winc/scripts/`）。
    UserScript,
}

/// 通用选择器的当前状态。
#[derive(Debug, Clone)]
pub(crate) struct CustomPicker {
    pub kind: CustomPickerKind,
    pub placeholder: String,
    pub items: Vec<CustomPickerItem>,
}

/// 进入禅模式前保存的界面布局状态，退出时精确还原。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ZenSnapshot {
    pub sidebar_visible: bool,
    pub terminal_open: bool,
    pub status_bar: Option<bool>,
}

impl App {
    /// 打开通用选择器并进入筛选输入。
    pub(in crate::app) fn open_custom_picker(
        &mut self,
        kind: CustomPickerKind,
        placeholder: String,
        items: Vec<CustomPickerItem>,
    ) {
        self.finish_name_input();
        self.overlays.picker.places = None;
        self.overlays.picker.branch_rows = None;
        self.overlays.picker.location_rows = None;
        self.overlays.picker.folders = false;
        self.overlays.picker.languages = false;
        self.overlays.picker.vim_list = None;
        self.overlays.picker.remote = None;
        self.overlays.picker.terminal_history = None;
        self.overlays.picker.custom = Some(CustomPicker {
            kind,
            placeholder,
            items,
        });
        self.overlays.picker.open = true;
        self.overlays.picker.doc = self.editor.active().map(|d| d.id);
        self.overlays.picker.input.set_text("");
        self.overlays.picker.input.set_caret(0, false);
        self.overlays.picker.selected = 0;
        self.overlays.picker.scroll = 0.0;
        self.focus = Focus::Picker;
        self.picker_refresh();
        self.relayout();
        self.reset_blink();
        self.request_redraw();
    }

    /// 刷新通用选择器的筛选结果。
    pub(in crate::app) fn custom_picker_refresh(&mut self) {
        let Some(custom) = &self.overlays.picker.custom else {
            return;
        };
        let query = self
            .overlays
            .picker
            .input
            .text()
            .trim()
            .to_ascii_lowercase();
        let hits: Vec<usize> = custom
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                query.is_empty()
                    || item.title.to_ascii_lowercase().contains(&query)
                    || item.detail.to_ascii_lowercase().contains(&query)
                    || item.payload.to_ascii_lowercase().contains(&query)
            })
            .map(|(i, _)| i)
            .collect();
        self.overlays.picker.hits = hits;
        if self.overlays.picker.selected >= self.overlays.picker.hits.len() {
            self.overlays.picker.selected = 0;
        }
    }

    /// 回车确认通用选择器中的选中项。
    pub(in crate::app) fn custom_picker_accept(&mut self) {
        let picked = self.overlays.picker.custom.as_ref().and_then(|custom| {
            let idx = *self
                .overlays
                .picker
                .hits
                .get(self.overlays.picker.selected)?;
            Some((custom.kind, custom.items.get(idx)?.clone()))
        });
        self.close_picker();
        let Some((kind, item)) = picked else {
            return;
        };
        match kind {
            CustomPickerKind::ClipboardHistory => {
                if self.editor.active.is_some() {
                    self.focus = Focus::Editor;
                    self.run(Command::Paste(item.payload));
                }
            }
            CustomPickerKind::HttpEnv => {
                self.set_http_environment(item.payload);
            }
            CustomPickerKind::CodeAction => {
                self.apply_lsp_code_action(&item.payload);
            }
            CustomPickerKind::UserScript => {
                self.run_cached_user_script(&item.payload);
            }
        }
    }

    /// 打开剪贴板历史浮窗（`⌥⌘V` / `Ctrl+Alt+V`），自动同步系统当前剪贴板到最前。
    pub(in crate::app) fn open_clipboard_history(&mut self) {
        if let Some(current) = self.clipboard.text() {
            self.clipboard.record_history(&current);
        }
        let entries = self.clipboard.history();
        if entries.is_empty() {
            self.flash(t!("clipboard-history-empty"));
            return;
        }
        let items: Vec<CustomPickerItem> = entries
            .iter()
            .map(|text| {
                let preview = text
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ↵ ");
                let title = if preview.is_empty() {
                    "(whitespace)".to_owned()
                } else if preview.chars().count() > 80 {
                    format!("{}…", preview.chars().take(80).collect::<String>())
                } else {
                    preview
                };
                let lines = text.lines().count().max(1);
                let chars = text.chars().count();
                let detail = if lines > 1 {
                    format!("{lines} lines · {chars} chars")
                } else {
                    format!("{chars} chars")
                };
                CustomPickerItem {
                    title,
                    detail,
                    payload: text.clone(),
                }
            })
            .collect();
        self.open_custom_picker(
            CustomPickerKind::ClipboardHistory,
            t!("clipboard-history-placeholder").to_owned(),
            items,
        );
    }

    /// 切换禅模式（`⌘K Z`）：隐藏侧栏、终端与状态栏以专注编辑，再按一次精确恢复原布局。
    pub(in crate::app) fn toggle_zen_mode(&mut self) {
        if let Some(saved) = self.panels.zen.take() {
            self.set_sidebar(saved.sidebar_visible);
            if saved.terminal_open && self.terminal_enabled() {
                self.set_terminal_open(true);
            }
            self.config.status_bar = saved.status_bar;
            self.relayout();
            self.flash(t!("zen-mode-off"));
            self.request_redraw();
            return;
        }

        let snapshot = ZenSnapshot {
            sidebar_visible: self.panels.sidebar.visible,
            terminal_open: self.terminal.open,
            status_bar: self.config.status_bar,
        };
        self.panels.zen = Some(snapshot);
        self.set_sidebar(false);
        if self.terminal.open {
            self.set_terminal_open(false);
        }
        self.config.status_bar = Some(false);
        self.focus = Focus::Editor;
        self.relayout();
        self.flash(t!("zen-mode-on"));
        self.request_redraw();
    }

    /// 供 HTTP 环境切换器回调的占位方法（在 `http_client.rs` 中覆盖前默认提示）。
    pub(in crate::app) fn set_http_environment(&mut self, env_name: String) {
        self.http.active_env = if env_name.is_empty() {
            None
        } else {
            Some(env_name.clone())
        };
        self.flash(t!("http-env-switched", env = env_name));
        self.request_redraw();
    }
}
