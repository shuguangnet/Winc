//! 工作区全局符号索引与筛选：扫描工作区源码文件提取函数、类、结构体、方法、常量等符号，供 `⌘T` / `#` 快速跳转。

use std::path::{Path, PathBuf};

use ropey::Rope;
use winc_backend::fs;
use winc_syntax::detect;

use super::symbols::{self, SymbolKind};
use crate::workspace::tree::walker;

/// 扫描工作区符号时单文件的最大体积（字节，512 KiB）。
const MAX_FILE_BYTES: u64 = 512 * 1024;
/// 扫描工作区符号时最多读取的文件数。
const MAX_FILES: usize = 2_000;
/// 扫描工作区符号时最多保留的符号总数。
const MAX_SYMBOLS: usize = 25_000;

/// 工作区中的一条符号记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceSymbol {
    /// 符号名称。
    pub name: String,
    /// 符号种类（函数、方法、类型等）。
    pub kind: SymbolKind,
    /// 所属文件的绝对路径。
    pub path: PathBuf,
    /// 相对工作区根目录的展示路径。
    pub rel_path: String,
    /// 符号所在行号（从 0 起）。
    pub line: usize,
}

/// 当文件索引尚未建立时，直接遍历工作区目录 `root` 并扫描其中的代码符号。
pub fn scan_workspace_root(root: &Path) -> Vec<WorkspaceSymbol> {
    let mut files = Vec::new();
    for entry in walker(root).build().flatten() {
        if files.len() >= MAX_FILES * 2 {
            break;
        }
        if entry.file_type().is_some_and(|ft| ft.is_file()) {
            files.push(entry.into_path());
        }
    }
    scan_workspace_symbols(root, &files)
}

/// 扫描 `files`（路径均位于 `root` 下）并提取其中的代码符号。
pub fn scan_workspace_symbols(root: &Path, files: &[PathBuf]) -> Vec<WorkspaceSymbol> {
    let mut out = Vec::new();
    let mut scanned = 0usize;

    for path in files {
        if scanned >= MAX_FILES || out.len() >= MAX_SYMBOLS {
            break;
        }
        let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let lang = detect(file_name);
        // 纯文本与无符号规则的文件跳过，减少无效磁盘读取。
        if lang.id == "plain" {
            continue;
        }
        let Ok(meta) = fs::metadata(path) else {
            continue;
        };
        if !meta.is_file() || meta.len == 0 || meta.len > MAX_FILE_BYTES {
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
        let rope = Rope::from_str(&text);
        let rel_path = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");

        for sym in symbols::symbols(&rope, lang) {
            if out.len() >= MAX_SYMBOLS {
                break;
            }
            out.push(WorkspaceSymbol {
                name: sym.name,
                kind: sym.kind,
                path: path.clone(),
                rel_path: rel_path.clone(),
                line: sym.line,
            });
        }
    }

    out
}

/// 按查询词 `query` 筛选工作区符号，返回按匹配度降序排列的下标列表（最多 `limit` 条）。
pub fn filter_workspace_symbols(
    items: &[WorkspaceSymbol],
    query: &str,
    limit: usize,
) -> Vec<usize> {
    let query = query.trim();
    if query.is_empty() {
        return (0..items.len().min(limit)).collect();
    }
    let query_lower = query.to_ascii_lowercase();
    let mut scored: Vec<(i32, usize)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, sym)| score_symbol(&sym.name, query, &query_lower).map(|score| (score, i)))
        .collect();
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| items[a.1].name.len().cmp(&items[b.1].name.len()))
            .then_with(|| a.1.cmp(&b.1))
    });
    scored.truncate(limit);
    scored.into_iter().map(|(_, i)| i).collect()
}

/// 计算符号名相对查询词的匹配得分；不匹配时返回 `None`。
fn score_symbol(name: &str, query: &str, query_lower: &str) -> Option<i32> {
    if name == query {
        return Some(1_200);
    }
    if name.starts_with(query) {
        return Some(1_000 - (name.len().saturating_sub(query.len()) as i32).min(200));
    }
    let lower = name.to_ascii_lowercase();
    if lower.starts_with(query_lower) {
        return Some(880 - (name.len().saturating_sub(query.len()) as i32).min(200));
    }
    if let Some(pos) = lower.find(query_lower) {
        return Some(650 - (pos as i32 * 4).min(200));
    }
    // 驼峰/子序列匹配
    let mut prev: Option<usize> = None;
    let mut bonus = 0i32;
    let mut chars = name.char_indices();
    for q in query_lower.chars() {
        let mut found = None;
        for (idx, c) in chars.by_ref() {
            if c.to_ascii_lowercase() == q {
                found = Some((idx, c));
                break;
            }
        }
        let (idx, c) = found?;
        if prev.is_some_and(|p| p + 1 == idx) {
            bonus += 15;
        }
        if idx == 0 || c.is_ascii_uppercase() || c == '_' {
            bonus += 12;
        }
        prev = Some(idx);
    }
    Some(400 + bonus - (name.len() as i32).min(150))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_and_filters_symbols_across_languages() {
        let dir = std::env::temp_dir().join("winc-ws-symbols-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        let rs = dir.join("src/engine.rs");
        let java = dir.join("src/OrderService.java");
        std::fs::write(
            &rs,
            "pub struct OrderEngine {}\npub fn process_order() {}\n",
        )
        .unwrap();
        std::fs::write(
            &java,
            "public class OrderService {\n    public void createOrder() {\n    }\n}\n",
        )
        .unwrap();

        let syms = scan_workspace_symbols(&dir, &[rs, java]);
        let names: Vec<&str> = syms.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"OrderEngine"));
        assert!(names.contains(&"process_order"));
        assert!(names.contains(&"OrderService"));
        assert!(names.contains(&"createOrder"));

        let hits = filter_workspace_symbols(&syms, "Order", 20);
        assert!(!hits.is_empty());
        assert!(syms[hits[0]].name.starts_with("Order"));

        let camel = filter_workspace_symbols(&syms, "cO", 20);
        assert!(camel.iter().any(|&i| syms[i].name == "createOrder"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
