//! 轻量级内置 `.sql` 查询运行器：通过本地 `sqlite3` / `mysql` / `psql` 命令行工具在后台
//! 执行当前选中 SQL 或光标所在的分号分隔语句，并将表格结果直接渲染在 Winc 原生
//! [`winc_editor::TableView`] 表格视图中（支持单元格选择、复制与按 `⌘⇧V` 切回 CSV/TSV 源码）。
//!
//! 连接配置支持以下优先级：
//! 1. 文件顶部的 `-- @dsn <url>` 注释（或 `-- @conn <name>` 引用配置文件中的命名连接）
//! 2. `<workspace>/.winc/sql.json`
//! 3. `~/.config/winc/sql.json`

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use winc_config::Json;
use winc_core::Lines;
use winc_editor::PreviewMode;
use winc_i18n::t;

use super::*;

/// 解析后的数据库连接方式。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SqlDsn {
    /// `sqlite:///abs/path.db` 或 `sqlite://./rel.db` 或 `sqlite://:memory:`。
    Sqlite(String),
    /// `mysql://user:pass@host:port/database`。
    Mysql {
        host: String,
        port: Option<String>,
        user: Option<String>,
        password: Option<String>,
        database: Option<String>,
    },
    /// `postgres://...` 或 `postgresql://...`。
    Postgres(String),
}

/// 后台 SQL 查询的执行结果。
pub(crate) struct SqlResult {
    pub title: String,
    pub file_hint: String,
    pub content: String,
    pub tabular: bool,
    pub row_count: usize,
    pub elapsed_ms: u128,
}

type SqlSlot = Arc<Mutex<Option<Result<SqlResult, String>>>>;

/// SQL 运行器的后台状态。
#[derive(Default)]
pub(crate) struct SqlClientState {
    pub running: bool,
    pending: Option<SqlSlot>,
}

/// 判断文档是否为 `.sql` 文件或 SQL 语言模式。
pub(crate) fn is_sql_doc(doc: &winc_editor::Document) -> bool {
    if doc.highlighter.language().id == "sql" {
        return true;
    }
    doc.path
        .as_deref()
        .and_then(Path::extension)
        .and_then(|s| s.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("sql"))
}

/// 从脚本文本中提取当前要执行的 SQL 语句：有选区时直接返回选区，否则按分号切分并取光标所在语句。
pub(crate) fn extract_sql_at(text: &str, caret_char_offset: usize) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let caret = caret_char_offset.min(chars.len());
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut in_single = false;
    let mut in_double = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;

    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if in_line_comment {
            if c == '\n' {
                in_line_comment = false;
            }
            i += 1;
            continue;
        }
        if in_block_comment {
            if c == '*' && next == Some('/') {
                in_block_comment = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if in_single {
            if c == '\'' {
                if next == Some('\'') {
                    i += 2;
                    continue;
                }
                in_single = false;
            }
            i += 1;
            continue;
        }
        if in_double {
            if c == '"' {
                if next == Some('"') {
                    i += 2;
                    continue;
                }
                in_double = false;
            }
            i += 1;
            continue;
        }
        if c == '-' && next == Some('-') {
            in_line_comment = true;
            i += 2;
            continue;
        }
        if c == '/' && next == Some('*') {
            in_block_comment = true;
            i += 2;
            continue;
        }
        if c == '\'' {
            in_single = true;
            i += 1;
            continue;
        }
        if c == '"' {
            in_double = true;
            i += 1;
            continue;
        }
        if c == ';' {
            ranges.push((start, i));
            start = i + 1;
        }
        i += 1;
    }
    if start < chars.len() {
        ranges.push((start, chars.len()));
    }

    let extract = |(a, b): (usize, usize)| -> Option<String> {
        let raw: String = chars[a..b].iter().collect();
        let cleaned = strip_leading_sql_comments(&raw);
        let trimmed = cleaned.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    };

    // 先找光标直接落入的语句块，若该块为空（如光标停在分号后的空白）则回退前一块或首个非空块。
    for (idx, &(a, b)) in ranges.iter().enumerate() {
        if caret >= a && caret <= b {
            if let Some(stmt) = extract((a, b)) {
                return Some(stmt);
            }
            if idx > 0
                && let Some(prev) = extract(ranges[idx - 1])
            {
                return Some(prev);
            }
        }
    }
    ranges.into_iter().find_map(extract)
}

fn strip_leading_sql_comments(raw: &str) -> &str {
    let mut rest = raw;
    loop {
        let trimmed = rest.trim_start();
        if let Some(after) = trimmed.strip_prefix("--") {
            match after.find('\n') {
                Some(nl) => rest = &after[nl + 1..],
                None => return "",
            }
        } else {
            return trimmed;
        }
    }
}

/// 解析文件内 `-- @dsn ...` 或 `-- @conn ...` 指令。
pub(crate) fn parse_inline_directives(text: &str) -> (Option<String>, Option<String>) {
    let mut dsn = None;
    let mut conn = None;
    for line in text.lines().take(40) {
        let trimmed = line.trim();
        let Some(body) = trimmed.strip_prefix("--") else {
            continue;
        };
        let body = body.trim();
        if let Some(val) = body.strip_prefix("@dsn") {
            let v = val.trim().trim_start_matches('=').trim();
            if !v.is_empty() && dsn.is_none() {
                dsn = Some(v.to_owned());
            }
        } else if let Some(val) = body.strip_prefix("@conn") {
            let v = val.trim().trim_start_matches('=').trim();
            if !v.is_empty() && conn.is_none() {
                conn = Some(v.to_owned());
            }
        }
    }
    (dsn, conn)
}

/// 解析 DSN 字符串为结构化的 [`SqlDsn`]。
pub(crate) fn parse_dsn(raw: &str, base_dir: Option<&Path>) -> Option<SqlDsn> {
    let s = raw.trim();
    if let Some(rest) = s.strip_prefix("sqlite://") {
        let path = resolve_sqlite_path(rest, base_dir);
        return Some(SqlDsn::Sqlite(path));
    }
    if let Some(rest) = s.strip_prefix("sqlite:") {
        let path = resolve_sqlite_path(rest, base_dir);
        return Some(SqlDsn::Sqlite(path));
    }
    if s.starts_with("postgres://") || s.starts_with("postgresql://") {
        return Some(SqlDsn::Postgres(s.to_owned()));
    }
    if let Some(rest) = s.strip_prefix("mysql://") {
        let (auth_host, db_part) = match rest.split_once('/') {
            Some((a, d)) => (a, Some(d.split('?').next().unwrap_or(d))),
            None => (rest, None),
        };
        let (user, password, host_port) = match auth_host.rsplit_once('@') {
            Some((creds, hp)) => match creds.split_once(':') {
                Some((u, p)) => (
                    (!u.is_empty()).then(|| u.to_owned()),
                    Some(p.to_owned()),
                    hp,
                ),
                None => ((!creds.is_empty()).then(|| creds.to_owned()), None, hp),
            },
            None => (None, None, auth_host),
        };
        let (host, port) = match host_port.rsplit_once(':') {
            Some((h, p)) => (h.to_owned(), (!p.is_empty()).then(|| p.to_owned())),
            None => (host_port.to_owned(), None),
        };
        if host.is_empty() {
            return None;
        }
        return Some(SqlDsn::Mysql {
            host,
            port,
            user,
            password,
            database: db_part.filter(|d| !d.is_empty()).map(str::to_owned),
        });
    }
    None
}

fn resolve_sqlite_path(raw: &str, base_dir: Option<&Path>) -> String {
    if raw == ":memory:" || raw.is_empty() {
        return ":memory:".to_owned();
    }
    let candidate = Path::new(raw);
    if candidate.is_absolute() {
        raw.to_owned()
    } else if let Some(dir) = base_dir {
        dir.join(candidate).to_string_lossy().into_owned()
    } else {
        raw.to_owned()
    }
}

/// 从 `<workspace>/.winc/sql.json` 或 `~/.config/winc/sql.json` 读取 DSN 字符串。
#[allow(
    clippy::disallowed_methods,
    reason = "读取本地工作区或用户配置目录中的 sql.json 连接配置"
)]
pub(crate) fn load_dsn_from_config(
    workspace_root: Option<&Path>,
    preferred_conn: Option<&str>,
) -> Option<String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(root) = workspace_root {
        candidates.push(root.join(".winc").join("sql.json"));
    }
    if let Some(dir) = winc_config::state_path().and_then(|p| p.parent().map(Path::to_path_buf)) {
        candidates.push(dir.join("sql.json"));
    }
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(
            PathBuf::from(home)
                .join(".config")
                .join("winc")
                .join("sql.json"),
        );
    }
    for path in candidates {
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Some(dsn) = extract_dsn_from_json(&content, preferred_conn) {
            return Some(dsn);
        }
    }
    None
}

/// 从 `sql.json` 文本解析目标连接 DSN。
pub(crate) fn extract_dsn_from_json(text: &str, preferred_conn: Option<&str>) -> Option<String> {
    let (json, _) = Json::parse_jsonc(text)?;
    let root = json.as_object()?;
    if let Some(Json::String(direct)) = root.get("dsn")
        && preferred_conn.is_none()
    {
        return Some(direct.clone());
    }
    let default_name = root.get("default").and_then(Json::as_str);
    let wanted = preferred_conn.or(default_name);
    if let Some(conns) = root.get("connections").and_then(Json::as_object) {
        if let Some(name) = wanted
            && let Some(Json::String(url)) = conns.get(name)
        {
            return Some(url.clone());
        }
        return conns.values().find_map(|v| v.as_str().map(str::to_owned));
    }
    if let Some(name) = wanted
        && let Some(Json::String(url)) = root.get(name)
    {
        return Some(url.clone());
    }
    root.values().find_map(|v| {
        v.as_str()
            .filter(|s| s.contains("://") || s.starts_with("sqlite:"))
            .map(str::to_owned)
    })
}

/// 在后台通过本地数据库 CLI 执行 SQL 并格式化结果。
pub(crate) fn execute_sql(dsn: &SqlDsn, sql: &str) -> Result<SqlResult, String> {
    let started = Instant::now();
    let (mut cmd, file_hint, label) = match dsn {
        SqlDsn::Sqlite(path) => {
            let mut c = Command::new("sqlite3");
            c.args(["-csv", "-header", path]);
            let name = Path::new(path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("sqlite");
            (c, "result.csv", format!("SQLite · {name}"))
        }
        SqlDsn::Mysql {
            host,
            port,
            user,
            password,
            database,
        } => {
            let mut c = Command::new("mysql");
            c.args(["--batch", "-h", host]);
            if let Some(p) = port {
                c.args(["-P", p]);
            }
            if let Some(u) = user {
                c.args(["-u", u]);
            }
            if let Some(pw) = password {
                c.env("MYSQL_PWD", pw);
            }
            if let Some(db) = database {
                c.arg(db);
            }
            let db_label = database.as_deref().unwrap_or(host.as_str());
            (c, "result.tsv", format!("MySQL · {db_label}"))
        }
        SqlDsn::Postgres(url) => {
            let mut c = Command::new("psql");
            c.args(["--csv", "-v", "ON_ERROR_STOP=1", url]);
            (c, "result.csv", "PostgreSQL".to_owned())
        }
    };

    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| t!("sql-run-failed", error = e.to_string()))?;
    if let Some(mut stdin) = child.stdin.take() {
        let mut payload = sql.trim().to_owned();
        if !payload.ends_with(';') {
            payload.push(';');
        }
        payload.push('\n');
        let _ = stdin.write_all(payload.as_bytes());
    }
    let output = child
        .wait_with_output()
        .map_err(|e| t!("sql-run-failed", error = e.to_string()))?;
    let elapsed_ms = started.elapsed().as_millis();

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let msg = if err.is_empty() {
            String::from_utf8_lossy(&output.stdout).trim().to_owned()
        } else {
            err
        };
        return Err(t!("sql-run-failed", error = msg));
    }

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Ok(SqlResult {
            title: format!("SQL ({label} · {elapsed_ms}ms)"),
            file_hint: "result.txt".to_owned(),
            content: format!("-- Query succeeded in {elapsed_ms} ms (0 rows returned)\n"),
            tabular: false,
            row_count: 0,
            elapsed_ms,
        });
    }
    let line_count = trimmed.lines().count();
    let row_count = line_count.saturating_sub(1);
    Ok(SqlResult {
        title: format!("SQL ({label} · {row_count} rows · {elapsed_ms}ms)"),
        file_hint: file_hint.to_owned(),
        content: stdout,
        tabular: true,
        row_count,
        elapsed_ms,
    })
}

impl App {
    /// 执行当前文档选中 SQL 或光标所在语句，并将结果在 Winc 原生表格视图中展示。
    pub(in crate::app) fn run_sql_query(&mut self) {
        if self.sql.running {
            self.flash(t!("sql-running"));
            return;
        }
        let Some(doc) = self.editor.active() else {
            self.flash(t!("editor-no-open-file"));
            return;
        };
        if !doc.shows_text() {
            return;
        }
        let full_text = doc.text().substring(0, doc.text().end_pos());
        let sql = if !doc.selection.is_empty() {
            doc.text()
                .substring(doc.selection.from(), doc.selection.to())
                .trim()
                .to_owned()
        } else {
            match extract_sql_at(&full_text, doc.selection.head) {
                Some(s) => s,
                None => {
                    self.flash(t!("sql-no-query"));
                    return;
                }
            }
        };
        if sql.is_empty() {
            self.flash(t!("sql-no-query"));
            return;
        }

        let file_dir = doc
            .path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        let root = self.editor.root().map(Path::to_path_buf);
        let (inline_dsn, inline_conn) = parse_inline_directives(&full_text);
        let raw_dsn =
            inline_dsn.or_else(|| load_dsn_from_config(root.as_deref(), inline_conn.as_deref()));
        let Some(raw_dsn) = raw_dsn else {
            self.flash(t!("sql-no-dsn"));
            return;
        };
        let base = file_dir.as_deref().or(root.as_deref());
        let Some(dsn) = parse_dsn(&raw_dsn, base) else {
            self.flash(t!("sql-invalid-dsn", dsn = raw_dsn));
            return;
        };

        self.sql.running = true;
        let slot: SqlSlot = Arc::new(Mutex::new(None));
        self.sql.pending = Some(Arc::clone(&slot));
        self.flash(t!("sql-executing"));

        self.spawn_blocking_then(UserEvent::SqlDone, move || {
            let res = execute_sql(&dsn, &sql);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(res);
            }
        });
        self.request_redraw();
    }

    /// 接收后台 SQL 查询结果并在原生表格视图（或文本结果标签）中打开。
    pub(in crate::app) fn poll_sql(&mut self) {
        self.sql.running = false;
        let taken = self
            .sql
            .pending
            .take()
            .and_then(|slot| slot.lock().ok()?.take());
        let Some(result) = taken else {
            return;
        };
        match result {
            Ok(res) => {
                let idx = self
                    .editor
                    .show_snapshot(&res.title, &res.file_hint, &res.content);
                if res.tabular
                    && let Some(doc) = self.editor.documents.get_mut(idx)
                {
                    let _ = doc.set_preview_mode(PreviewMode::Preview);
                }
                self.focus = Focus::Editor;
                self.relayout();
                self.clamp_scroll();
                self.flash(t!(
                    "sql-done",
                    rows = res.row_count,
                    ms = res.elapsed_ms as usize
                ));
            }
            Err(err) => self.flash(err),
        }
        self.request_redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_sql_statement_at_caret_respecting_quotes_and_comments() {
        let script = "\
-- @dsn sqlite://:memory:
SELECT 'a;b' AS col1;
/* second query */
SELECT id, name FROM users WHERE id = 1;
";
        let first_pos = script.find("'a;b'").unwrap();
        let stmt1 = extract_sql_at(script, first_pos).unwrap();
        assert_eq!(stmt1, "SELECT 'a;b' AS col1");

        let second_pos = script.find("FROM users").unwrap();
        let stmt2 = extract_sql_at(script, second_pos).unwrap();
        assert!(stmt2.contains("SELECT id, name FROM users WHERE id = 1"));
    }

    #[test]
    fn parses_inline_directives_config_json_and_dsns() {
        let (dsn, conn) = parse_inline_directives("-- @dsn sqlite://./demo.db\nSELECT 1;");
        assert_eq!(dsn.as_deref(), Some("sqlite://./demo.db"));
        assert!(conn.is_none());

        let cfg = r#"{
            "default": "local",
            "connections": {
                "local": "sqlite://:memory:",
                "mysql_dev": "mysql://root:pass@127.0.0.1:3306/app"
            }
        }"#;
        assert_eq!(
            extract_dsn_from_json(cfg, None).as_deref(),
            Some("sqlite://:memory:")
        );
        let mysql_url = extract_dsn_from_json(cfg, Some("mysql_dev")).unwrap();
        assert_eq!(
            parse_dsn(&mysql_url, None),
            Some(SqlDsn::Mysql {
                host: "127.0.0.1".into(),
                port: Some("3306".into()),
                user: Some("root".into()),
                password: Some("pass".into()),
                database: Some("app".into()),
            })
        );
    }

    #[test]
    fn executes_in_memory_sqlite_query_when_cli_available() {
        if Command::new("sqlite3").arg("--version").output().is_err() {
            return;
        }
        let dsn = SqlDsn::Sqlite(":memory:".into());
        let res = execute_sql(&dsn, "SELECT 1 AS id, 'winc' AS name").unwrap();
        assert!(res.tabular);
        assert_eq!(res.row_count, 1);
        assert!(res.content.contains("id,name"));
        assert!(res.content.contains("1,winc"));
    }
}
