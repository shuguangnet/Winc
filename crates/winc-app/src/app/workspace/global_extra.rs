//! 全局搜索扩展能力：持久化搜索历史（查询词、替换词、包含/排除目录，支持重启后 `↑`/`↓` 翻阅）与「在编辑器中打开搜索结果」。

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use winc_config::Json;
use winc_i18n::t;

use super::*;

/// 每个输入框最多持久化的历史条数。
const MAX_PERSISTED_HISTORY: usize = 30;

/// 全局搜索四个输入框的持久化历史快照。
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct SearchHistory {
    pub query: Vec<String>,
    pub replace: Vec<String>,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
}

/// 返回搜索历史文件的本机路径（位于配置目录 `search-history.json`）。
fn history_path() -> Option<PathBuf> {
    winc_config::state_path().and_then(|p| p.parent().map(|d| d.join("search-history.json")))
}

/// 解析 JSON 文本为 [`SearchHistory`]。
pub(crate) fn parse_search_history(text: &str) -> SearchHistory {
    let Some((json, _)) = Json::parse_jsonc(text) else {
        return SearchHistory::default();
    };
    let Some(obj) = json.as_object() else {
        return SearchHistory::default();
    };
    let list = |key: &str| -> Vec<String> {
        obj.get(key)
            .and_then(Json::as_array)
            .map(|arr| {
                let mut v: Vec<String> = arr
                    .iter()
                    .filter_map(Json::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
                let over = v.len().saturating_sub(MAX_PERSISTED_HISTORY);
                v.drain(..over);
                v
            })
            .unwrap_or_default()
    };
    SearchHistory {
        query: list("query"),
        replace: list("replace"),
        include: list("include"),
        exclude: list("exclude"),
    }
}

/// 序列化 [`SearchHistory`] 为格式化 JSON。
pub(crate) fn serialize_search_history(history: &SearchHistory) -> String {
    let to_arr = |items: &[String]| {
        let start = items.len().saturating_sub(MAX_PERSISTED_HISTORY);
        Json::Array(
            items[start..]
                .iter()
                .map(|s| Json::String(s.clone()))
                .collect(),
        )
    };
    let mut map = BTreeMap::new();
    map.insert("query".to_owned(), to_arr(&history.query));
    map.insert("replace".to_owned(), to_arr(&history.replace));
    map.insert("include".to_owned(), to_arr(&history.include));
    map.insert("exclude".to_owned(), to_arr(&history.exclude));
    Json::Object(map).pretty()
}

impl App {
    /// 启动时从配置目录恢复全局搜索输入框的历史记录（测试中跳过，避免读写用户真实配置）。
    #[allow(
        clippy::disallowed_methods,
        reason = "搜索历史保存在本机配置目录，不涉及远程工作区文件系统"
    )]
    pub(in crate::app) fn load_search_history(&mut self) {
        if cfg!(test) {
            return;
        }
        let Some(path) = history_path() else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        self.apply_search_history(parse_search_history(&text));
    }

    /// 将 `history` 写入全局搜索四个输入框。
    pub(crate) fn apply_search_history(&mut self, history: SearchHistory) {
        self.panels.global.query.set_history(history.query);
        self.panels.global.replace.set_history(history.replace);
        self.panels.global.include.set_history(history.include);
        self.panels.global.exclude.set_history(history.exclude);
    }

    /// 导出当前全局搜索四个输入框的历史。
    pub(crate) fn snapshot_search_history(&self) -> SearchHistory {
        SearchHistory {
            query: self.panels.global.query.history().to_vec(),
            replace: self.panels.global.replace.history().to_vec(),
            include: self.panels.global.include.history().to_vec(),
            exclude: self.panels.global.exclude.history().to_vec(),
        }
    }

    /// 记住当前全局搜索非空输入并持久化到配置目录。
    pub(in crate::app) fn remember_global_search_history(&mut self) {
        self.panels.global.query.remember();
        self.panels.global.replace.remember();
        self.panels.global.include.remember();
        self.panels.global.exclude.remember();
        self.save_search_history();
    }

    /// 将全局搜索四个输入框的历史写回磁盘（测试中跳过）。
    #[allow(
        clippy::disallowed_methods,
        reason = "搜索历史保存在本机配置目录，不涉及远程工作区文件系统"
    )]
    pub(in crate::app) fn save_search_history(&self) {
        if cfg!(test) {
            return;
        }
        let Some(path) = history_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let content = serialize_search_history(&self.snapshot_search_history());
        let _ = std::fs::write(path, content);
    }

    /// 在只读编辑器标签中打开当前全局搜索结果，方便筛选、复制或进一步分析。
    pub(in crate::app) fn open_search_in_editor(&mut self) {
        let results = &self.panels.global.engine.results;
        if results.is_empty() {
            self.flash(t!("workspace-search-no-results"));
            return;
        }

        let query = self.panels.global.query.text().to_owned();
        let include = self.panels.global.include.text().trim().to_owned();
        let exclude = self.panels.global.exclude.text().trim().to_owned();
        let total_matches: usize = results.iter().map(|r| r.matches.len()).sum();
        let total_files = results.len();

        let mut out = String::new();
        let _ = writeln!(out, "# Search: {query}");
        if !include.is_empty() || !exclude.is_empty() {
            let _ = writeln!(
                out,
                "# Filters: include=\"{include}\"  exclude=\"{exclude}\""
            );
        }
        let _ = writeln!(out, "# {total_matches} results in {total_files} files\n");

        for file in results {
            let rel = self
                .relative_path(&file.path)
                .unwrap_or_else(|| file.path.to_string_lossy().into_owned());
            let _ = writeln!(out, "{rel} ({}):", file.matches.len());
            for m in &file.matches {
                let _ = writeln!(out, "  {:>5}: {}", m.line + 1, m.preview.trim_end());
            }
            out.push('\n');
        }

        let title = if query.is_empty() {
            t!("workspace-search-editor-title-empty").to_owned()
        } else {
            t!("workspace-search-editor-title", query = query)
        };
        self.editor.show_output(&title, &out);
        self.focus = Focus::Editor;
        self.relayout();
        self.clamp_scroll();
        self.request_redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_history_serializes_and_parses_round_trip() {
        let orig = SearchHistory {
            query: vec!["foo".into(), "bar".into()],
            replace: vec!["baz".into()],
            include: vec!["src/".into(), "crates/winc-app".into()],
            exclude: vec!["target".into()],
        };
        let raw = serialize_search_history(&orig);
        let parsed = parse_search_history(&raw);
        assert_eq!(parsed, orig);
    }
}
