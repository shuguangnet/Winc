//! 代码补全与代码片段引擎：基于当前文档标识符、打开文档的符号、语言关键字/内置名与内置/用户代码片段生成候选项。
//!
//! 用户可在配置目录的 `snippets/<language>.json` 与 `snippets/global.json` 中使用与 VS Code 相同的
//! 代码片段 JSON 格式定义自定义片段。

use std::collections::{HashMap, HashSet};
use std::path::Path;

use winc_config::Json;
use winc_core::Lines;
use winc_syntax::Language;

/// 单次返回的最大补全候选数量。
pub const MAX_COMPLETIONS: usize = 50;

/// 自动补全只看光标两侧各 8K 字符；手动补全扩大窗口。按字符而非行限制，避免读入整条压缩 JS。
const WORD_RADIUS: usize = 8 * 1024;
const MANUAL_WORD_RADIUS: usize = 64 * 1024;
/// 超长连续标识符通常是生成的内容；不截断后冒充完整的自动补全前缀。
const AUTO_PREFIX_LIMIT: usize = 128;

/// 补全候选的种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CompletionKind {
    /// 代码片段（支持 `$0`、`${1:placeholder}` 光标落点与缩进对齐）。
    Snippet,
    /// 当前文档或已打开文档中的函数、类、结构体等符号。
    Symbol,
    /// 语言关键字。
    Keyword,
    /// 语言内置类型或常量。
    Builtin,
    /// 当前文档中出现的标识符。
    Word,
}

impl CompletionKind {
    /// 返回显示在候选行左侧的短标签。
    pub fn badge(self) -> &'static str {
        match self {
            CompletionKind::Snippet => "Snip",
            CompletionKind::Symbol => "Sym",
            CompletionKind::Keyword => "Key",
            CompletionKind::Builtin => "Type",
            CompletionKind::Word => "Abc",
        }
    }
}

/// 一条代码补全候选。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    /// 列表中显示的名称（触发词或标识符）。
    pub label: String,
    /// 选中后插入的原始模板或文本（片段中可含 `$0`、`${1:text}`）。
    pub insert: String,
    /// 候选种类。
    pub kind: CompletionKind,
    /// 右侧附加说明（例如片段简介或符号类型）。
    pub detail: Option<String>,
    /// 匹配得分，越大越靠前。
    pub score: i32,
}

/// 一条自定义代码片段。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserSnippet {
    /// 触发前缀。
    pub prefix: String,
    /// 展开主体（各行用 `\n` 连接）。
    pub body: String,
    /// 说明文字。
    pub description: Option<String>,
}

/// 内置静态代码片段。
struct BuiltinSnippet {
    prefix: &'static str,
    body: &'static str,
    description: &'static str,
}

const fn snip(
    prefix: &'static str,
    body: &'static str,
    description: &'static str,
) -> BuiltinSnippet {
    BuiltinSnippet {
        prefix,
        body,
        description,
    }
}

const RUST_SNIPPETS: &[BuiltinSnippet] = &[
    snip("fn", "fn ${1:name}($2) {\n    $0\n}", "Rust function"),
    snip(
        "pubfn",
        "pub fn ${1:name}($2) -> ${3:Result<()>} {\n    $0\n}",
        "Public Rust function",
    ),
    snip("impl", "impl ${1:Type} {\n    $0\n}", "Rust impl block"),
    snip("struct", "pub struct ${1:Name} {\n    $0\n}", "Rust struct"),
    snip("enum", "pub enum ${1:Name} {\n    $0\n}", "Rust enum"),
    snip(
        "match",
        "match ${1:expr} {\n    ${2:pattern} => $0,\n}",
        "Rust match",
    ),
    snip(
        "test",
        "#[test]\nfn ${1:name}() {\n    $0\n}",
        "Rust unit test",
    ),
    snip(
        "iflet",
        "if let ${1:Some(v)} = ${2:expr} {\n    $0\n}",
        "if let block",
    ),
    snip("println", "println!(\"${1:{}}\", $0);", "println! macro"),
    snip("dbg", "dbg!($0);", "dbg! macro"),
    snip(
        "derive",
        "#[derive(Debug, Clone, PartialEq, Eq)]$0",
        "Derive common traits",
    ),
];

const JAVA_SNIPPETS: &[BuiltinSnippet] = &[
    snip("sout", "System.out.println($0);", "Print to stdout"),
    snip(
        "psvm",
        "public static void main(String[] args) {\n    $0\n}",
        "Java main method",
    ),
    snip("log", "log.info(\"${1:msg}\", $0);", "SLF4J log.info"),
    snip(
        "try",
        "try {\n    $0\n} catch (Exception e) {\n    \n}",
        "try-catch block",
    ),
    snip(
        "fori",
        "for (int i = 0; i < ${1:len}; i++) {\n    $0\n}",
        "Indexed for loop",
    ),
    snip(
        "foreach",
        "for (${1:var} ${2:item} : ${3:items}) {\n    $0\n}",
        "Enhanced for loop",
    ),
    snip("ifn", "if (${1:obj} == null) {\n    $0\n}", "If null check"),
    snip(
        "inn",
        "if (${1:obj} != null) {\n    $0\n}",
        "If not null check",
    ),
    snip(
        "class",
        "public class ${1:Name} {\n    $0\n}",
        "Public Java class",
    ),
    snip(
        "method",
        "public ${1:void} ${2:name}($3) {\n    $0\n}",
        "Public Java method",
    ),
];

const JS_TS_SNIPPETS: &[BuiltinSnippet] = &[
    snip("clg", "console.log($0);", "console.log"),
    snip(
        "afn",
        "const ${1:name} = ($2) => {\n  $0\n};",
        "Arrow function",
    ),
    snip(
        "fn",
        "function ${1:name}($2) {\n  $0\n}",
        "Function declaration",
    ),
    snip(
        "async",
        "async function ${1:name}($2) {\n  $0\n}",
        "Async function",
    ),
    snip(
        "imp",
        "import { ${1:name} } from '${2:module}';$0",
        "ES module import",
    ),
    snip(
        "try",
        "try {\n  $0\n} catch (err) {\n  console.error(err);\n}",
        "try-catch block",
    ),
    snip(
        "forof",
        "for (const ${1:item} of ${2:items}) {\n  $0\n}",
        "for-of loop",
    ),
];

const PYTHON_SNIPPETS: &[BuiltinSnippet] = &[
    snip("def", "def ${1:name}($2):\n    $0", "Python function"),
    snip(
        "class",
        "class ${1:Name}:\n    def __init__(self$2):\n        $0",
        "Python class",
    ),
    snip(
        "ifmain",
        "if __name__ == \"__main__\":\n    $0",
        "Main entry guard",
    ),
    snip(
        "try",
        "try:\n    $0\nexcept Exception as e:\n    raise",
        "try-except block",
    ),
    snip(
        "with",
        "with open(${1:path}, \"r\", encoding=\"utf-8\") as f:\n    $0",
        "with open file",
    ),
    snip("print", "print(f\"$0\")", "f-string print"),
];

const GO_SNIPPETS: &[BuiltinSnippet] = &[
    snip("func", "func ${1:name}($2) {\n\t$0\n}", "Go function"),
    snip(
        "iferr",
        "if err != nil {\n\treturn $0err\n}",
        "Error return guard",
    ),
    snip(
        "fori",
        "for i := 0; i < ${1:n}; i++ {\n\t$0\n}",
        "Indexed for loop",
    ),
    snip(
        "forr",
        "for ${1:_}, ${2:v} := range ${3:items} {\n\t$0\n}",
        "for-range loop",
    ),
    snip("fmtp", "fmt.Printf(\"${1:%v}\\n\", $0)", "fmt.Printf"),
    snip("struct", "type ${1:Name} struct {\n\t$0\n}", "Go struct"),
];

const SHELL_SNIPPETS: &[BuiltinSnippet] = &[
    snip("if", "if [ ${1:cond} ]; then\n  $0\nfi", "Shell if block"),
    snip(
        "for",
        "for ${1:item} in ${2:list}; do\n  $0\ndone",
        "Shell for loop",
    ),
    snip("func", "${1:name}() {\n  $0\n}", "Shell function"),
];

const MARKDOWN_SNIPPETS: &[BuiltinSnippet] = &[
    snip("code", "```${1:lang}\n$0\n```", "Fenced code block"),
    snip("link", "[${1:text}](${2:url})$0", "Markdown link"),
    snip(
        "table",
        "| ${1:Col1} | ${2:Col2} |\n| --- | --- |\n| $0 |  |",
        "Markdown table",
    ),
    snip("todo", "- [ ] $0", "Task list item"),
];

fn builtin_snippets(language_id: &str) -> &'static [BuiltinSnippet] {
    match language_id {
        "rust" => RUST_SNIPPETS,
        "java" => JAVA_SNIPPETS,
        "javascript" | "typescript" | "jsx" | "tsx" => JS_TS_SNIPPETS,
        "python" => PYTHON_SNIPPETS,
        "go" => GO_SNIPPETS,
        "shell" | "bash" | "sh" | "zsh" => SHELL_SNIPPETS,
        "markdown" => MARKDOWN_SNIPPETS,
        _ => &[],
    }
}

/// 字符 `c` 是否可作为代码补全标识符的一部分。
pub fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// 提取光标 `caret` 紧邻左侧的标识符前缀，返回 `(起始字符偏移, 前缀字符串)`。
pub fn extract_prefix(text: &impl Lines, caret: usize) -> (usize, String) {
    let caret = caret.min(text.end_pos());
    let mut start = caret;
    while start > 0 {
        let from = start.saturating_sub(1024);
        let chunk = text.substring(from, start);
        let len = chunk
            .chars()
            .rev()
            .take_while(|&c| is_ident_char(c))
            .count();
        start -= len;
        if start != from {
            break;
        }
    }
    (start, text.substring(start, caret))
}

/// 在读取片段、准备符号之前检查前缀。按需读取的文本也只定位一次短区间，不逐字符读行。
/// `min_prefix_len` 为 0 表示手动补全，允许空前缀并保留完整替换范围。
pub fn completion_prefix(
    text: &impl Lines,
    caret: usize,
    min_prefix_len: usize,
) -> Option<(usize, String)> {
    let caret = caret.min(text.end_pos());
    if caret < min_prefix_len {
        return None;
    }
    let mut prefix = text.substring(caret.saturating_sub(AUTO_PREFIX_LIMIT + 1), caret);
    let len = prefix
        .chars()
        .rev()
        .take_while(|&c| is_ident_char(c))
        .count();
    if len < min_prefix_len {
        return None;
    }
    if len > AUTO_PREFIX_LIMIT {
        return (min_prefix_len == 0).then(|| extract_prefix(text, caret));
    }
    // 标识符全为 ASCII，字符数也就是 UTF-8 字节数。
    prefix.drain(..prefix.len() - len);
    Some((caret - len, prefix))
}

/// 展开代码片段模板 `template`，按行缩进 `indent` 对齐后续行，并返回 `(展开后的文本, 光标相对起点的字符偏移)`。
///
/// 支持 VS Code 风格占位符：`$0`、`$1`、`${1:default}`、`$$`。
/// 若存在 `$0`，光标停在 `$0` 处；否则若存在第一个非零占位符，停在其默认值处；否则停在末尾。
pub fn expand_snippet(template: &str, indent: &str) -> (String, usize) {
    let mut out = String::with_capacity(template.len() + indent.len() * 2);
    let mut final_cursor: Option<usize> = None;
    let mut first_tabstop: Option<usize> = None;
    let mut chars = template.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '\n' {
            out.push('\n');
            out.push_str(indent);
            continue;
        }
        if c != '$' {
            out.push(c);
            continue;
        }
        match chars.peek().copied() {
            Some('$') => {
                chars.next();
                out.push('$');
            }
            Some(d) if d.is_ascii_digit() => {
                let mut num = 0u32;
                while let Some(digit) = chars.peek().copied().filter(char::is_ascii_digit) {
                    chars.next();
                    num = num
                        .saturating_mul(10)
                        .saturating_add(digit as u32 - '0' as u32);
                }
                let pos = out.chars().count();
                if num == 0 {
                    final_cursor = Some(pos);
                } else if first_tabstop.is_none() {
                    first_tabstop = Some(pos);
                }
            }
            Some('{') => {
                chars.next();
                let mut num = 0u32;
                let mut has_num = false;
                while let Some(digit) = chars.peek().copied().filter(char::is_ascii_digit) {
                    chars.next();
                    has_num = true;
                    num = num
                        .saturating_mul(10)
                        .saturating_add(digit as u32 - '0' as u32);
                }
                let mut default_text = String::new();
                if chars.peek() == Some(&':') {
                    chars.next();
                    let mut depth = 1usize;
                    for inner in chars.by_ref() {
                        if inner == '{' {
                            depth += 1;
                            default_text.push(inner);
                        } else if inner == '}' {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                            default_text.push(inner);
                        } else {
                            default_text.push(inner);
                        }
                    }
                } else if chars.peek() == Some(&'}') {
                    chars.next();
                }
                if !has_num {
                    out.push('$');
                    out.push('{');
                    out.push_str(&default_text);
                    continue;
                }
                let start_pos = out.chars().count();
                for ch in default_text.chars() {
                    if ch == '\n' {
                        out.push('\n');
                        out.push_str(indent);
                    } else {
                        out.push(ch);
                    }
                }
                let end_pos = out.chars().count();
                if num == 0 {
                    final_cursor = Some(end_pos);
                } else if first_tabstop.is_none() {
                    first_tabstop = Some(if default_text.is_empty() {
                        start_pos
                    } else {
                        end_pos
                    });
                }
            }
            _ => out.push('$'),
        }
    }

    let cursor = final_cursor
        .or(first_tabstop)
        .unwrap_or_else(|| out.chars().count());
    (out, cursor)
}

/// 解析 VS Code 风格的 JSON/JSONC 代码片段文件。
pub fn parse_snippets_json(text: &str) -> Vec<UserSnippet> {
    let Some((root, _)) = Json::parse_jsonc(text) else {
        return Vec::new();
    };
    let Some(entries) = root.as_object() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name, value) in entries {
        let Some(obj) = value.as_object() else {
            continue;
        };
        let prefixes: Vec<String> = match obj.get("prefix") {
            Some(Json::String(s)) if !s.is_empty() => vec![s.clone()],
            Some(Json::Array(arr)) => arr
                .iter()
                .filter_map(Json::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
            _ => continue,
        };
        let body = match obj.get("body") {
            Some(Json::String(s)) => s.clone(),
            Some(Json::Array(arr)) => arr
                .iter()
                .filter_map(Json::as_str)
                .collect::<Vec<_>>()
                .join("\n"),
            _ => continue,
        };
        let description = obj
            .get("description")
            .and_then(Json::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| Some(name.clone()));
        for prefix in prefixes {
            out.push(UserSnippet {
                prefix,
                body: body.clone(),
                description: description.clone(),
            });
        }
    }
    out
}

/// 从配置目录 `snippets_dir` 读取 `global.json` 和 `<language_id>.json` 中的自定义代码片段。
#[allow(
    clippy::disallowed_methods,
    reason = "用户代码片段位于本机配置目录，不经由远程工作区文件系统"
)]
pub fn load_user_snippets(snippets_dir: &Path, language_id: &str) -> Vec<UserSnippet> {
    let mut out = Vec::new();
    for name in ["global.json", &format!("{language_id}.json")] {
        let path = snippets_dir.join(name);
        if let Ok(content) = std::fs::read_to_string(&path) {
            out.extend(parse_snippets_json(&content));
        }
    }
    out
}

/// 返回本机用户代码片段目录（配置目录的 `snippets` 子目录）。
pub fn user_snippets_dir() -> Option<std::path::PathBuf> {
    winc_config::config_path().and_then(|p| p.parent().map(|dir| dir.join("snippets")))
}

/// 计算候选 `candidate` 相对前缀 `prefix` 的匹配分；不匹配时返回 `None`。
fn match_score(candidate: &str, prefix: &str, kind: CompletionKind) -> Option<i32> {
    if prefix.is_empty() {
        return Some(match kind {
            CompletionKind::Snippet => 40,
            CompletionKind::Symbol => 30,
            CompletionKind::Keyword => 20,
            CompletionKind::Builtin => 15,
            CompletionKind::Word => 10,
        });
    }
    // 除代码片段外，与已键入前缀完全相同时不再重复提示自己。
    if candidate.len() < prefix.len() || (kind != CompletionKind::Snippet && candidate == prefix) {
        return None;
    }

    let base = if candidate == prefix {
        // 代码片段精确命中触发词时置顶。
        1_200
    } else if candidate.starts_with(prefix) {
        1_000 - (candidate.len().saturating_sub(prefix.len()) as i32).min(200)
    } else {
        let cand_lower = candidate.to_ascii_lowercase();
        let pref_lower = prefix.to_ascii_lowercase();
        if cand_lower.starts_with(&pref_lower) {
            850 - (candidate.len().saturating_sub(prefix.len()) as i32).min(200)
        } else if let Some(idx) = cand_lower.find(&pref_lower) {
            600 - (idx as i32 * 4).min(200)
        } else {
            // 子序列模糊匹配（支持驼峰首字母等）。
            let mut prev_match: Option<usize> = None;
            let mut bonus = 0i32;
            let mut iter = candidate.char_indices();
            for p_ch in pref_lower.chars() {
                let mut found = None;
                for (i, c_ch) in iter.by_ref() {
                    if c_ch.to_ascii_lowercase() == p_ch {
                        found = Some((i, c_ch));
                        break;
                    }
                }
                let (idx, c_ch) = found?;
                if prev_match.is_some_and(|p| p + 1 == idx) {
                    bonus += 15;
                }
                if idx == 0 || c_ch.is_ascii_uppercase() {
                    bonus += 10;
                }
                prev_match = Some(idx);
            }
            350 + bonus - (candidate.len() as i32).min(150)
        }
    };

    let kind_bonus = match kind {
        CompletionKind::Snippet => 90,
        CompletionKind::Symbol => 60,
        CompletionKind::Keyword => 35,
        CompletionKind::Builtin => 25,
        CompletionKind::Word => 10,
    };
    Some(base + kind_bonus)
}

/// 大索引在后台按与浮窗相同的规则匹配，去重后才限制数量，文件末尾的符号也参与排名。
pub fn best_symbol_matches(
    symbols: &[crate::symbols::Symbol],
    prefix: &str,
) -> Vec<(String, String)> {
    let mut matches: Vec<_> = symbols
        .iter()
        .filter(|s| s.name.len() >= 2)
        .filter_map(|s| {
            let score = match_score(&s.name, prefix, CompletionKind::Symbol)?;
            Some((score, s))
        })
        .collect();
    matches.sort_unstable_by(|(a, left), (b, right)| {
        b.cmp(a).then_with(|| left.name.cmp(&right.name))
    });
    matches.dedup_by(|(_, a), (_, b)| a.name == b.name);
    matches
        .into_iter()
        .take(MAX_COMPLETIONS)
        .map(|(_, s)| (s.name.clone(), format!("{:?}", s.kind)))
        .collect()
}

/// 收集光标 `caret` 处的代码补全候选。
///
/// - `min_prefix_len`: 自动弹出通常传 `2`，手动触发（`⌃Space`）传 `0`。
/// - `extra_symbols`: 来自当前文档或已打开文档的 `(符号名, 种类说明)` 列表。
/// - `user_snippets`: 用户自定义片段列表。
///
/// 返回 `Some((前缀起始字符偏移, 按得分排序后的候选列表))`；前缀不足或无候选时返回 `None`。
pub fn collect_completions(
    text: &impl Lines,
    caret: usize,
    language: &Language,
    extra_symbols: &[(String, String)],
    user_snippets: &[UserSnippet],
    min_prefix_len: usize,
) -> Option<(usize, Vec<CompletionItem>)> {
    let (start, prefix) = completion_prefix(text, caret, min_prefix_len)?;
    let items = collect_for_prefix(
        text,
        caret,
        language,
        extra_symbols,
        user_snippets,
        &prefix,
        min_prefix_len == 0,
    );
    (!items.is_empty()).then_some((start, items))
}

/// 复用 [`completion_prefix`] 已检查的前缀，直接借用各文档的符号索引和用户片段。
pub fn collect_for_prefix<'a>(
    text: &impl Lines,
    caret: usize,
    language: &Language,
    extra_symbols: impl IntoIterator<Item = &'a (String, String)>,
    user_snippets: &[UserSnippet],
    prefix: &str,
    manual: bool,
) -> Vec<CompletionItem> {
    let mut items: Vec<CompletionItem> = Vec::new();
    // 非片段按 label 去重，保留最高优先级来源；片段允许与关键字同名（如 `fn`、`try`）。
    let mut seen_non_snippet: HashSet<&str> = HashSet::new();
    let mut seen_snippet: HashSet<&str> = HashSet::new();

    // 1. 用户自定义代码片段
    for s in user_snippets {
        if !seen_snippet.insert(&s.prefix) {
            continue;
        }
        if let Some(score) = match_score(&s.prefix, prefix, CompletionKind::Snippet) {
            items.push(CompletionItem {
                label: s.prefix.clone(),
                insert: s.body.clone(),
                kind: CompletionKind::Snippet,
                detail: s.description.clone(),
                score: score + 20,
            });
        }
    }

    // 2. 内置代码片段
    for s in builtin_snippets(language.id) {
        if !seen_snippet.insert(s.prefix) {
            continue;
        }
        if let Some(score) = match_score(s.prefix, prefix, CompletionKind::Snippet) {
            items.push(CompletionItem {
                label: s.prefix.to_string(),
                insert: s.body.to_string(),
                kind: CompletionKind::Snippet,
                detail: Some(s.description.to_string()),
                score,
            });
        }
    }

    // 3. 当前文档与已打开文档的符号
    for (name, detail) in extra_symbols {
        if name.len() < 2 || !seen_non_snippet.insert(name) {
            continue;
        }
        if let Some(score) = match_score(name, prefix, CompletionKind::Symbol) {
            items.push(CompletionItem {
                label: name.clone(),
                insert: name.clone(),
                kind: CompletionKind::Symbol,
                detail: (!detail.is_empty()).then(|| detail.clone()),
                score,
            });
        }
    }

    // 4. 语言关键字与内置类型
    for &kw in language.keywords {
        if seen_non_snippet.contains(kw) {
            continue;
        }
        if let Some(score) = match_score(kw, prefix, CompletionKind::Keyword) {
            seen_non_snippet.insert(kw);
            items.push(CompletionItem {
                label: kw.to_string(),
                insert: kw.to_string(),
                kind: CompletionKind::Keyword,
                detail: Some(language.name.to_string()),
                score,
            });
        }
    }
    for &bi in language.builtins {
        if seen_non_snippet.contains(bi) {
            continue;
        }
        if let Some(score) = match_score(bi, prefix, CompletionKind::Builtin) {
            seen_non_snippet.insert(bi);
            items.push(CompletionItem {
                label: bi.to_string(),
                insert: bi.to_string(),
                kind: CompletionKind::Builtin,
                detail: Some(language.name.to_string()),
                score,
            });
        }
    }

    // 5. 当前文档的标识符（按与光标的距离给近邻加分）
    let radius = if manual {
        MANUAL_WORD_RADIUS
    } else {
        WORD_RADIUS
    };
    let caret = caret.min(text.end_pos());
    let from = caret.saturating_sub(radius);
    let to = caret.saturating_add(radius).min(text.end_pos());
    let window = text.substring(from, to);
    let mut words: HashMap<&str, usize> = HashMap::new();
    let mut start = None;
    let mut line = 0usize;
    let mut prev_cr = false;
    let caret_line = text.line_of(caret) - text.line_of(from);
    // 末尾的哨兵也结算文件最后一个词。窗口两端可能是被截断的词，宁可跳过，不建议残片。
    for (offset, (byte, ch)) in window
        .char_indices()
        .chain([(window.len(), '\0')])
        .enumerate()
    {
        if is_ident_char(ch) {
            prev_cr = false;
            start.get_or_insert((byte, from + offset));
            continue;
        }
        if let Some((begin, pos)) = start.take()
            && (begin != 0 || from == 0)
            && (byte != window.len() || to == text.end_pos())
            && !(pos <= caret && caret <= from + offset)
        {
            let word = &window[begin..byte];
            if word.len() >= 2
                && !word.as_bytes()[0].is_ascii_digit()
                && !seen_non_snippet.contains(word)
            {
                let dist = line.abs_diff(caret_line);
                words
                    .entry(word)
                    .and_modify(|best| *best = (*best).min(dist))
                    .or_insert(dist);
            }
        }
        if ch == '\r' || (ch == '\n' && !prev_cr) {
            line += 1;
        }
        prev_cr = ch == '\r';
    }

    for (word, dist) in words {
        if let Some(score) = match_score(word, prefix, CompletionKind::Word) {
            let proximity = 40i32.saturating_sub((dist as i32) / 5);
            items.push(CompletionItem {
                label: word.to_owned(),
                insert: word.to_owned(),
                kind: CompletionKind::Word,
                detail: None,
                score: score + proximity,
            });
        }
    }

    items.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.kind.cmp(&b.kind))
            .then_with(|| a.label.cmp(&b.label))
    });
    items.truncate(MAX_COMPLETIONS);
    items
}

#[cfg(test)]
mod tests {
    use ropey::Rope;
    use winc_syntax::find;

    use super::*;

    #[test]
    fn prefix_limits_only_apply_to_automatic_requests() {
        let text = Rope::from_str(&format!("中文 x {}", "x".repeat(1600)));
        assert!(completion_prefix(&text, 4, 2).is_none());
        assert_eq!(completion_prefix(&text, 3, 0), Some((3, String::new())));
        assert_eq!(completion_prefix(&text, 7, 2), Some((5, "xx".to_owned())));
        assert!(completion_prefix(&text, text.len_chars(), 2).is_none());
        assert_eq!(
            completion_prefix(&text, text.len_chars(), 0),
            Some((5, "x".repeat(1600)))
        );
    }

    #[test]
    fn bounded_window_skips_partial_identifiers_and_keeps_words_near_caret() {
        let plain = winc_syntax::detect("note.txt");
        let left = format!("{}nearLeft 中文 nea", "a".repeat(WORD_RADIUS));
        let caret = left.chars().count();
        let rope = Rope::from_str(&format!(
            "{left}rSelf nearRight near{}",
            "z".repeat(WORD_RADIUS)
        ));
        let (start, items) = collect_completions(&rope, caret, plain, &[], &[], 2).unwrap();
        assert_eq!(start, caret - 3);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].label, "nearRight");
    }

    #[test]
    fn late_symbol_outranks_more_than_a_thousand_earlier_matches() {
        let rust = find("rust").unwrap();
        let mut src = "fn prefixVeryLongName() {}\n".repeat(1200);
        src.push_str("fn prefixBest() {}");
        let symbols = crate::symbols::symbols(&Rope::from_str(&src), rust);
        let items = best_symbol_matches(&symbols, "prefix");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].0, "prefixBest");
    }

    #[test]
    fn collects_words_keywords_symbols_and_snippets() {
        let src = "fn compute_total(amount: usize) -> usize {\n    let computed_value = amount * 2;\n    comp\n}\n";
        let rope = Rope::from_str(src);
        let caret = src.find("comp\n").unwrap() + 4;
        let rust = find("rust").unwrap();
        let syms = vec![("compute_total".to_string(), "fn".to_string())];
        let (start, items) = collect_completions(&rope, caret, rust, &syms, &[], 2).unwrap();
        assert_eq!(start, caret - 4);
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"compute_total"));
        assert!(labels.contains(&"computed_value"));
    }

    #[test]
    fn exact_snippet_ranks_top_and_expands_with_indent() {
        let src = "public class Demo {\n    sout\n}\n";
        let rope = Rope::from_str(src);
        let caret = src.find("sout").unwrap() + 4;
        let java = find("java").unwrap();
        let (_, items) = collect_completions(&rope, caret, java, &[], &[], 2).unwrap();
        assert_eq!(items[0].label, "sout");
        assert_eq!(items[0].kind, CompletionKind::Snippet);
        let (expanded, cursor) = expand_snippet(&items[0].insert, "    ");
        assert_eq!(expanded, "System.out.println();");
        assert_eq!(cursor, "System.out.println(".len());
    }

    #[test]
    fn expands_multiline_snippet_with_placeholders_and_indent() {
        let tpl = "for (int i = 0; i < ${1:len}; i++) {\n    $0\n}";
        let (expanded, cursor) = expand_snippet(tpl, "        ");
        assert_eq!(
            expanded,
            "for (int i = 0; i < len; i++) {\n            \n        }"
        );
        assert_eq!(
            cursor,
            "for (int i = 0; i < len; i++) {\n            "
                .chars()
                .count()
        );
    }

    #[test]
    fn parses_vscode_snippet_json() {
        let raw = r#"{
            // comment allowed
            "Log debug": {
                "prefix": ["ldbg", "logd"],
                "body": ["log.debug(\"$1\");", "$0"],
                "description": "Debug log line"
            }
        }"#;
        let snippets = parse_snippets_json(raw);
        assert_eq!(snippets.len(), 2);
        assert_eq!(snippets[0].prefix, "ldbg");
        assert_eq!(snippets[1].prefix, "logd");
        assert_eq!(snippets[0].body, "log.debug(\"$1\");\n$0");
        assert_eq!(snippets[0].description.as_deref(), Some("Debug log line"));
    }

    #[test]
    fn does_not_suggest_word_being_typed_as_only_self() {
        let src = "foobar";
        let rope = Rope::from_str(src);
        let plain = winc_syntax::detect("note.txt");
        assert!(collect_completions(&rope, 6, plain, &[], &[], 2).is_none());
    }
}
