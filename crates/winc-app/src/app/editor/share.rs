//! 代码分享与 AI 上下文协同：复制为 Markdown 代码块、复制 AI 调试上下文、发送到内置 AI CLI 终端，
//! 以及快捷切换行内 Git Blame 幽灵提示。

use std::fmt::Write as _;

use winc_core::Lines;
use winc_i18n::t;
use winc_pty::input;
use winc_pty::protocol::Modes;

use super::*;

/// 提取当前文档的展示路径、语言标识、1-based 起止行号与代码片段。
fn active_snippet(app: &App) -> Option<(String, &'static str, usize, usize, String)> {
    let doc = app.editor.active()?;
    if !doc.shows_text() {
        return None;
    }
    let text = doc.text();
    let lang = doc.highlighter.language().id;
    let display_path = doc
        .path
        .as_deref()
        .and_then(|p| app.relative_path(p))
        .unwrap_or_else(|| doc.name().into_owned());

    let (start_line, end_line, code) = if doc.selection.is_empty() {
        let line = text.line_of(doc.selection.head);
        let span = text.line_span(line);
        let snippet = text.substring(span.start, span.end);
        (line + 1, line + 1, snippet)
    } else {
        let from = doc.selection.from();
        let to = doc.selection.to();
        let start = text.line_of(from);
        let end_pos = if to > from && text.pos_to_line_col(to).1 == 0 {
            to - 1
        } else {
            to
        };
        let end = text.line_of(end_pos);
        let snippet = text.substring(from, to);
        (start + 1, end + 1, snippet)
    };

    Some((
        display_path,
        lang,
        start_line,
        end_line,
        code.trim_end_matches(['\r', '\n']).to_owned(),
    ))
}

/// 生成带文件路径与行号的 Markdown 围栏代码块。
pub(crate) fn format_markdown_block(
    path: &str,
    lang: &str,
    start_line: usize,
    end_line: usize,
    code: &str,
) -> String {
    let loc = if start_line == end_line {
        format!("{path}:L{start_line}")
    } else {
        format!("{path}:L{start_line}-L{end_line}")
    };
    let fence_lang = if lang == "plain" { "" } else { lang };
    // 若代码本身包含三反引号，改用四反引号包裹避免截断。
    let fence = if code.contains("```") { "````" } else { "```" };
    format!("`{loc}`\n{fence}{fence_lang}\n{code}\n{fence}\n")
}

/// 生成供 AI 编程助手（Claude / Codex / Gemini / AGY）使用的结构化上下文（含所在行诊断）。
pub(crate) fn format_ai_context(
    path: &str,
    lang: &str,
    start_line: usize,
    end_line: usize,
    code: &str,
    diagnostics: &[String],
) -> String {
    let mut out = format_markdown_block(path, lang, start_line, end_line, code);
    if !diagnostics.is_empty() {
        let _ = writeln!(out, "\nDiagnostics:");
        for d in diagnostics {
            let _ = writeln!(out, "- {d}");
        }
    }
    out
}

impl App {
    /// 切换光标所在行末尾的 Git Blame 幽灵提示（`git.inlineBlame`）。
    pub(in crate::app) fn toggle_inline_blame(&mut self) {
        let next = self.config.git_inline_blame == Some(false);
        self.config.git_inline_blame = Some(next);
        self.flash(if next {
            t!("git-inline-blame-on")
        } else {
            t!("git-inline-blame-off")
        });
        self.request_redraw();
    }

    /// 将当前选区（无选区时为当前行）复制为带路径、行号和语言标识的 Markdown 代码块。
    pub(in crate::app) fn copy_as_markdown(&mut self) {
        let Some((path, lang, start, end, code)) = active_snippet(self) else {
            self.flash(t!("editor-no-open-file"));
            return;
        };
        let md = format_markdown_block(&path, lang, start, end, &code);
        self.clipboard.set_text(md, false);
        self.flash(t!("editor-copied-markdown"));
    }

    /// 收集当前选区或当前行的代码与关联诊断，生成 AI 上下文字符串。
    fn build_active_ai_context(&self) -> Option<String> {
        let (path, lang, start, end, code) = active_snippet(self)?;
        let diags: Vec<String> = self
            .editor
            .active()
            .and_then(|d| d.path.as_deref())
            .map(|p| {
                self.diagnostics_for(p)
                    .iter()
                    .filter(|d| (start..=end).contains(&(d.line + 1)))
                    .map(|d| format!("L{}: [{}] {}", d.line + 1, d.level.tag(), d.message))
                    .collect()
            })
            .unwrap_or_default();
        Some(format_ai_context(&path, lang, start, end, &code, &diags))
    }

    /// 复制包含文件路径、行号、选区代码和当前诊断信息的 AI 上下文到剪贴板。
    pub(in crate::app) fn copy_ai_context(&mut self) {
        let Some(ctx) = self.build_active_ai_context() else {
            self.flash(t!("editor-no-open-file"));
            return;
        };
        self.clipboard.set_text(ctx, false);
        self.flash(t!("editor-copied-ai-context"));
    }

    /// 将当前代码与诊断上下文直接粘贴到内置终端中（方便喂给 `claude` / `codex` / `gemini` / `agy`）。
    pub(in crate::app) fn send_context_to_terminal(&mut self) {
        if !self.terminal_enabled() {
            self.flash(t!("terminal-module-disabled"));
            return;
        }
        let Some(ctx) = self.build_active_ai_context() else {
            self.flash(t!("editor-no-open-file"));
            return;
        };
        let modes = self.terminal.tab().map_or_else(Modes::default, |t| t.modes);
        let mut bytes = Vec::new();
        input::paste(&ctx, modes, &mut bytes);
        if self.terminal.tabs.is_empty() {
            self.terminal.pending_input = Some(bytes);
            self.new_terminal_tab();
        } else {
            self.set_terminal_open(true);
            self.relayout();
            self.terminal_input(bytes);
        }
        self.focus = Focus::Terminal;
        self.flash(t!("editor-sent-ai-context"));
        self.request_redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_markdown_and_ai_context_with_diagnostics() {
        let md = format_markdown_block("src/main.rs", "rust", 10, 12, "fn main() {}");
        assert_eq!(md, "`src/main.rs:L10-L12`\n```rust\nfn main() {}\n```\n");

        let ai = format_ai_context(
            "src/App.java",
            "java",
            42,
            42,
            "int x = missing;",
            &["L42: [error] cannot find symbol".into()],
        );
        assert!(ai.contains("`src/App.java:L42`"));
        assert!(ai.contains("Diagnostics:\n- L42: [error] cannot find symbol"));
    }
}
