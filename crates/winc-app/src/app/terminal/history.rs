//! 终端历史命令检索面板：合并当前会话的命令块、本窗口已结束标签记录以及本机 shell 历史，
//! 按当前目录优先并支持模糊筛选。
//!
//! 选中后按 `↩` 将命令填入终端提示符（方便修改参数），按 `⌘↩` / `Ctrl+Enter` / `⇧↩` 立即执行。

use std::collections::HashSet;
#[cfg(not(test))]
use std::fs::File;
#[cfg(not(test))]
use std::io::{Read, Seek, SeekFrom};
#[cfg(not(test))]
use std::path::{Path, PathBuf};

use winc_pty::input;
use winc_pty::protocol::Modes;

use super::App;
use super::Focus;
use super::blocks::rerun_bytes;
use crate::app::input::palette::{matched, needle, rate};

/// 内存中跨标签保留的历史命令条数上限（条）。
const MAX_RECORDED_COMMANDS: usize = 500;
/// 读取本机 shell 历史文件末尾的字节上限（256 KiB），避免超大历史文件拖慢面板打开。
#[cfg(not(test))]
const MAX_HISTORY_BYTES: u64 = 256 * 1024;
/// 面板最多展示的历史命令条数（条）。
const MAX_HISTORY_ENTRIES: usize = 1000;

/// 会话期间在 Winc 终端里执行过的命令记录（标签关闭后仍保留）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecordedCommand {
    /// 完整的命令行文本。
    pub command: String,
    /// 命令执行时的工作目录（若已知）。
    pub cwd: Option<String>,
    /// 命令退出码（若已知）。
    pub exit: Option<i32>,
    /// 命令耗时（毫秒，若已知）。
    pub duration: Option<u32>,
}

/// 终端历史命令检索面板中的一条记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HistoryEntry {
    /// 完整的命令行文本。
    pub command: String,
    /// 命令执行时的工作目录（若已知）。
    pub cwd: Option<String>,
    /// 是否属于当前终端目录（或当前工作区目录）。
    pub same_dir: bool,
    /// 命令退出码（若已知）。
    pub exit: Option<i32>,
    /// 命令耗时（毫秒，若已知）。
    pub duration: Option<u32>,
}

/// 终端历史命令面板的状态。
#[derive(Debug, Clone)]
pub(crate) struct TerminalHistoryList {
    /// 去重并按“当前目录优先 + 最近优先”排好的全部候选。
    pub items: Vec<HistoryEntry>,
    /// 关闭面板（例如按 Esc）时应恢复的焦点。
    pub return_focus: Focus,
}

impl App {
    /// 把一条刚完成的命令记入内存历史，使标签关闭后仍可在历史面板中检索。
    pub(super) fn record_terminal_command(
        &mut self,
        command: &str,
        cwd: Option<String>,
        exit: Option<i32>,
        duration: Option<u32>,
    ) {
        let trimmed = command.trim();
        if trimmed.is_empty() {
            return;
        }
        let history = &mut self.terminal.command_history;
        history.retain(|item| item.command != trimmed || item.cwd != cwd);
        history.push(RecordedCommand {
            command: trimmed.to_owned(),
            cwd: cwd.clone(),
            exit,
            duration,
        });
        if history.len() > MAX_RECORDED_COMMANDS {
            let drop = history.len() - MAX_RECORDED_COMMANDS;
            history.drain(..drop);
        }
        let persisted_cwd = cwd.as_deref().unwrap_or("");
        self.update_state(|state| state.remember_terminal_command(trimmed, persisted_cwd));
    }

    /// 打开终端历史命令检索面板；面板已经打开且正在列终端历史时再次触发则关闭。
    pub(in crate::app) fn open_terminal_history(&mut self) {
        if !self.terminal_enabled() {
            self.flash(winc_i18n::t!("terminal-module-disabled"));
            return;
        }
        if self.overlays.picker.open && self.overlays.picker.terminal_history.is_some() {
            self.close_picker();
            return;
        }
        self.finish_name_input();
        let return_focus = if self.focus == Focus::Terminal {
            Focus::Terminal
        } else {
            Focus::Editor
        };
        let items = self.collect_terminal_history();
        let picker = &mut self.overlays.picker;
        picker.places = None;
        picker.branch_rows = None;
        picker.location_rows = None;
        picker.folders = false;
        picker.languages = false;
        picker.vim_list = None;
        picker.remote = None;
        picker.terminal_history = Some(TerminalHistoryList {
            items,
            return_focus,
        });
        picker.open = true;
        picker.doc = self.editor.active().map(|d| d.id);
        picker.input.set_text("");
        picker.selected = 0;
        picker.scroll = 0.0;
        self.focus = Focus::Picker;
        self.picker_refresh();
        self.relayout();
        self.picker_reveal();
        self.reset_blink();
        self.request_redraw();
    }

    /// 按输入文字模糊筛选终端历史命令：无查询时保持“当前目录优先 + 最近优先”；
    /// 有查询时按模糊匹配质量排序，当前目录命令略有优先。
    pub(in crate::app) fn terminal_history_refresh(&mut self) {
        let Some(list) = &self.overlays.picker.terminal_history else {
            self.overlays.picker.hits.clear();
            return;
        };
        let needle = needle(self.overlays.picker.input.text());
        if needle.is_empty() {
            self.overlays.picker.hits = (0..list.items.len()).collect();
            return;
        }
        let mut ranked: Vec<((u8, u32, u8), usize)> = list
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| {
                let score = rate(&needle, &item.command)?;
                let tier = if score < 1000 { 0 } else { 1 };
                let dir_bias = u8::from(!item.same_dir);
                Some(((tier, score, dir_bias), i))
            })
            .collect();
        ranked.sort_by_key(|&(rank, i)| (rank, i));
        self.overlays.picker.hits = ranked.into_iter().map(|(_, i)| i).collect();
    }

    /// 第 `row` 行（`Picker::hits` 中的下标）命令里命中查询的字符下标，绘制时标出。
    pub(crate) fn terminal_history_matched(&self, row: usize) -> Vec<usize> {
        let needle = needle(self.overlays.picker.input.text());
        let Some(list) = &self.overlays.picker.terminal_history else {
            return Vec::new();
        };
        self.overlays
            .picker
            .hits
            .get(row)
            .and_then(|&index| list.items.get(index))
            .map_or_else(Vec::new, |item| matched(&needle, &item.command))
    }

    /// 选中一条历史命令：`run` 为 `false` 时填入终端提示符，`true` 时直接执行。
    pub(in crate::app) fn terminal_history_accept(&mut self, run: bool) {
        let command = self
            .overlays
            .picker
            .hits
            .get(self.overlays.picker.selected)
            .and_then(|&index| {
                self.overlays
                    .picker
                    .terminal_history
                    .as_ref()?
                    .items
                    .get(index)
                    .map(|item| item.command.clone())
            });
        let Some(command) = command else {
            return;
        };
        self.close_picker();
        self.send_history_command(&command, run);
    }

    /// 把历史命令送到当前终端；终端尚未打开时自动展开并聚焦。
    fn send_history_command(&mut self, command: &str, run: bool) {
        if !self.terminal.open {
            self.set_terminal_open(true);
            self.relayout();
        }
        self.focus = Focus::Terminal;
        self.reset_blink();

        let Some(tab) = self.terminal.tab() else {
            let mut bytes = Vec::new();
            input::paste(command, Modes::default(), &mut bytes);
            if run {
                bytes.push(b'\r');
            }
            self.terminal.pending_input = Some(bytes);
            if self.terminal.want.is_empty() {
                self.new_terminal_tab();
            }
            self.request_redraw();
            return;
        };

        let modes = tab.modes;
        let at_prompt = self.terminal_at_prompt();
        let bytes = if run {
            if at_prompt {
                rerun_bytes(command, modes)
            } else {
                let mut bytes = Vec::new();
                input::paste(command, modes, &mut bytes);
                bytes.push(b'\r');
                bytes
            }
        } else {
            let mut bytes = Vec::new();
            if at_prompt {
                // 在明确的 shell 提示符下先清掉未敲完的行，避免与历史命令拼在一起。
                bytes.push(0x15);
            }
            input::paste(command, modes, &mut bytes);
            bytes
        };
        self.terminal_input(bytes);
        self.request_redraw();
    }

    /// 汇总当前会话、已关闭标签记录及本机 shell 历史，去重并按当前目录优先排序。
    fn collect_terminal_history(&self) -> Vec<HistoryEntry> {
        let current_dir = self.active_terminal_dir();
        let mut seen = HashSet::new();
        let mut local = Vec::new();
        let mut global = Vec::new();

        let mut push =
            |cmd: &str, cwd: Option<String>, exit: Option<i32>, duration: Option<u32>| {
                let trimmed = cmd.trim();
                if trimmed.is_empty() || !seen.insert(trimmed.to_owned()) {
                    return;
                }
                let same_dir = match (&current_dir, &cwd) {
                    (Some(cur), Some(dir)) => normalize_dir(cur) == normalize_dir(dir),
                    _ => false,
                };
                let entry = HistoryEntry {
                    command: trimmed.to_owned(),
                    cwd,
                    same_dir,
                    exit,
                    duration,
                };
                if same_dir {
                    local.push(entry);
                } else {
                    global.push(entry);
                }
            };

        // 1. 当前活动标签的命令块优先，其次是其他打开的标签。
        if let Some(active) = self.terminal.tab() {
            let cwd = cwd_string(&active.cwd);
            for block in active.blocks.iter().rev() {
                if !block.text.trim().is_empty() {
                    push(&block.text, cwd.clone(), block.exit, block.duration);
                }
            }
        }
        for (i, tab) in self.terminal.tabs.iter().enumerate() {
            if i == self.terminal.active {
                continue;
            }
            let cwd = cwd_string(&tab.cwd);
            for block in tab.blocks.iter().rev() {
                if !block.text.trim().is_empty() {
                    push(&block.text, cwd.clone(), block.exit, block.duration);
                }
            }
        }

        // 2. 本次运行期间已记录的命令（包括已关闭标签里执行过的）。
        for rec in self.terminal.command_history.iter().rev() {
            push(&rec.command, rec.cwd.clone(), rec.exit, rec.duration);
        }

        // 3. 跨重启持久化的终端历史命令（保留各目录上下文）。
        for (cmd, cwd) in &self.state.terminal_history {
            let dir = (!cwd.is_empty()).then(|| cwd.clone());
            push(cmd, dir, None, None);
        }

        // 4. 本机 shell 历史文件（测试环境跳过，避免受宿主机器历史影响）。
        #[cfg(not(test))]
        for cmd in read_shell_history_files() {
            push(&cmd, None, None, None);
        }

        local.extend(global);
        local.truncate(MAX_HISTORY_ENTRIES);
        local
    }

    /// 返回当前终端所在目录；终端未上报 OSC 7 时回退到工作区根目录。
    fn active_terminal_dir(&self) -> Option<String> {
        self.terminal
            .tab()
            .and_then(|tab| cwd_string(&tab.cwd))
            .or_else(|| {
                self.editor
                    .root()
                    .map(|root| root.to_string_lossy().into_owned())
            })
    }
}

/// 把标签的 OSC 7 字节串转成目录文本（去掉尾部斜杠），空时返回 `None`。
pub(super) fn cwd_string(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return None;
    }
    let text = String::from_utf8_lossy(bytes).trim().to_owned();
    if text.is_empty() { None } else { Some(text) }
}

fn normalize_dir(path: &str) -> &str {
    let trimmed = path.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() { path } else { trimmed }
}

/// 读取常见 shell 历史文件（zsh / bash / fish / PowerShell），按最新在前返回。
#[cfg(not(test))]
fn read_shell_history_files() -> Vec<String> {
    let mut out = Vec::new();
    let home = home_dir();

    let mut candidates: Vec<(PathBuf, HistoryFormat)> = Vec::new();
    if let Ok(histfile) = std::env::var("HISTFILE")
        && !histfile.trim().is_empty()
    {
        let path = PathBuf::from(histfile);
        let fmt = if path.to_string_lossy().contains("zsh") {
            HistoryFormat::Zsh
        } else {
            HistoryFormat::Bash
        };
        candidates.push((path, fmt));
    }
    if let Some(home) = &home {
        candidates.push((home.join(".zsh_history"), HistoryFormat::Zsh));
        candidates.push((home.join(".bash_history"), HistoryFormat::Bash));
        candidates.push((
            home.join(".local/share/fish/fish_history"),
            HistoryFormat::Fish,
        ));
    }
    #[cfg(windows)]
    if let Ok(appdata) = std::env::var("APPDATA") {
        candidates.push((
            PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("PowerShell")
                .join("PSReadLine")
                .join("ConsoleHost_history.txt"),
            HistoryFormat::Plain,
        ));
    }

    let mut visited = HashSet::new();
    for (path, fmt) in candidates {
        if !visited.insert(path.clone()) {
            continue;
        }
        if let Some(bytes) = read_tail(&path, MAX_HISTORY_BYTES) {
            let parsed = match fmt {
                HistoryFormat::Zsh => parse_zsh_history(&bytes),
                HistoryFormat::Bash => parse_bash_history(&bytes),
                HistoryFormat::Fish => parse_fish_history(&bytes),
                #[cfg(windows)]
                HistoryFormat::Plain => parse_plain_history(&bytes),
            };
            out.extend(parsed);
        }
    }
    out
}

#[cfg(not(test))]
#[derive(Clone, Copy)]
enum HistoryFormat {
    Zsh,
    Bash,
    Fish,
    #[cfg(windows)]
    Plain,
}

#[cfg(not(test))]
fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// 读取文件末尾至多 `limit` 字节；若从中间截断则跳过不完整的首行。
#[cfg(not(test))]
#[allow(
    clippy::disallowed_methods,
    reason = "本机 shell 历史文件位于用户主目录，不经远端后端访问"
)]
fn read_tail(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let truncated = len > limit;
    if truncated {
        file.seek(SeekFrom::End(-(limit as i64))).ok()?;
    }
    let mut buf = Vec::with_capacity(len.min(limit) as usize);
    file.read_to_end(&mut buf).ok()?;
    if truncated && let Some(pos) = buf.iter().position(|&b| b == b'\n') {
        buf.drain(..=pos);
    }
    Some(buf)
}

/// 还原 zsh 历史文件里的 metafied 字节（`0x83` 后跟与 `0x20` 异或的字节）。
fn unmetafy_zsh(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0x83 && i + 1 < bytes.len() {
            out.push(bytes[i + 1] ^ 0x20);
            i += 2;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

/// 解析 `~/.zsh_history`（支持 `: timestamp:elapsed;cmd` 与多行 `\` 续行），按最新在前返回。
pub(super) fn parse_zsh_history(bytes: &[u8]) -> Vec<String> {
    let decoded = unmetafy_zsh(bytes);
    let text = String::from_utf8_lossy(&decoded);
    let mut entries: Vec<String> = Vec::new();
    let mut current: Option<String> = None;

    for raw_line in text.lines() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if let Some(buf) = &mut current {
            if let Some(prefix) = line.strip_suffix('\\') {
                buf.push('\n');
                buf.push_str(prefix);
            } else {
                buf.push('\n');
                buf.push_str(line);
                let finished = current.take().unwrap_or_default();
                let trimmed = finished.trim();
                if !trimmed.is_empty() {
                    entries.push(trimmed.to_owned());
                }
            }
            continue;
        }
        let cmd = strip_zsh_prefix(line);
        if let Some(prefix) = cmd.strip_suffix('\\') {
            current = Some(prefix.to_owned());
        } else {
            let trimmed = cmd.trim();
            if !trimmed.is_empty() {
                entries.push(trimmed.to_owned());
            }
        }
    }
    if let Some(finished) = current {
        let trimmed = finished.trim();
        if !trimmed.is_empty() {
            entries.push(trimmed.to_owned());
        }
    }
    entries.reverse();
    entries
}

/// 去掉 zsh 扩展历史行首的 `: 1700000000:0;` 前缀。
fn strip_zsh_prefix(line: &str) -> &str {
    let Some(rest) = line.strip_prefix(": ") else {
        return line;
    };
    let Some((meta, cmd)) = rest.split_once(';') else {
        return line;
    };
    let Some((ts, elapsed)) = meta.split_once(':') else {
        return line;
    };
    if !ts.is_empty()
        && ts.bytes().all(|b| b.is_ascii_digit())
        && !elapsed.is_empty()
        && elapsed.bytes().all(|b| b.is_ascii_digit())
    {
        cmd
    } else {
        line
    }
}

/// 解析 `~/.bash_history`（跳过 `#1700000000` 时间戳行），按最新在前返回。
pub(super) fn parse_bash_history(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut entries = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(ts) = line.strip_prefix('#')
            && !ts.is_empty()
            && ts.bytes().all(|b| b.is_ascii_digit())
        {
            continue;
        }
        entries.push(line.to_owned());
    }
    entries.reverse();
    entries
}

/// 解析 `~/.local/share/fish/fish_history` 中的 `- cmd:` 条目，按最新在前返回。
pub(super) fn parse_fish_history(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut entries = Vec::new();
    for raw_line in text.lines() {
        let Some(rest) = raw_line.strip_prefix("- cmd: ") else {
            continue;
        };
        let unescaped = unescape_fish(rest);
        let trimmed = unescaped.trim();
        if !trimmed.is_empty() {
            entries.push(trimmed.to_owned());
        }
    }
    entries.reverse();
    entries
}

fn unescape_fish(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// 解析纯文本按行历史（如 PowerShell PSReadLine），按最新在前返回。
#[cfg(any(windows, test))]
pub(super) fn parse_plain_history(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut entries: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    entries.reverse();
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_zsh_extended_multiline_and_metafied_entries() {
        // 包含扩展时间前缀、多行续行和中文 UTF-8（metafied 编码）。
        let mut raw = b": 1700000001:0;cargo build --release\n".to_vec();
        raw.extend_from_slice(b": 1700000002:3;echo hello \\\nworld\n");
        // "echo 中文": UTF-8 bytes of '中' = E4 B8 AD -> B8 gets metafied as 83 98 in zsh
        raw.extend_from_slice(b": 1700000003:0;echo \xe4\x83\x98\xad\n");
        let parsed = parse_zsh_history(&raw);
        assert_eq!(
            parsed,
            vec!["echo 中", "echo hello \nworld", "cargo build --release"]
        );
    }

    #[test]
    fn parses_bash_and_fish_histories_newest_first() {
        let bash = b"#1700000001\ngit status\n#1700000002\ncargo test\n";
        assert_eq!(parse_bash_history(bash), vec!["cargo test", "git status"]);

        let fish = b"- cmd: git diff\n  when: 1700000001\n- cmd: echo a\\nb\n  when: 1700000002\n";
        assert_eq!(parse_fish_history(fish), vec!["echo a\nb", "git diff"]);

        assert_eq!(
            parse_plain_history(b"dir\r\ncargo build\r\n"),
            vec!["cargo build", "dir"]
        );
    }
}
