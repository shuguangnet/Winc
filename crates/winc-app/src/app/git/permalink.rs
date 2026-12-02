//! 复制当前文件/选中行范围的 Git 永久链接（支持 GitHub、GitLab、Gitee、Bitbucket，兼容 SSH 与 HTTPS 远端地址）。

use std::path::Path;
use std::process::Command;

use winc_core::Lines;
use winc_i18n::t;

use super::*;

/// 根据远端地址 `remote_url`、提交号 `rev`、仓库内相对路径 `rel_path` 和 1-based 行范围 `(start_line, end_line)` 构造永久链接。
pub(crate) fn build_permalink(
    remote_url: &str,
    rev: &str,
    rel_path: &str,
    start_line: usize,
    end_line: usize,
) -> Option<String> {
    let (host, repo_path) = parse_remote_url(remote_url)?;
    let host_lower = host.to_ascii_lowercase();
    let rel = rel_path.trim_start_matches('/').replace('\\', "/");
    let (s, e) = (
        start_line.min(end_line).max(1),
        start_line.max(end_line).max(1),
    );

    let url = if host_lower.contains("bitbucket") {
        let anchor = if s == e {
            format!("#lines-{s}")
        } else {
            format!("#lines-{s}:{e}")
        };
        format!("https://{host}/{repo_path}/src/{rev}/{rel}{anchor}")
    } else if host_lower.contains("gitlab") {
        let anchor = if s == e {
            format!("#L{s}")
        } else {
            format!("#L{s}-{e}")
        };
        format!("https://{host}/{repo_path}/-/blob/{rev}/{rel}{anchor}")
    } else if host_lower.contains("gitee") {
        let anchor = if s == e {
            format!("#L{s}")
        } else {
            format!("#L{s}-{e}")
        };
        format!("https://{host}/{repo_path}/blob/{rev}/{rel}{anchor}")
    } else {
        // GitHub 与通用 Git 托管平台（含 GitHub Enterprise）
        let anchor = if s == e {
            format!("#L{s}")
        } else {
            format!("#L{s}-L{e}")
        };
        format!("https://{host}/{repo_path}/blob/{rev}/{rel}{anchor}")
    };
    Some(url)
}

/// 解析 SSH / HTTPS 远端地址为 `(host, owner/repo)`（自动去除 `.git` 后缀与端口/用户名）。
fn parse_remote_url(raw: &str) -> Option<(String, String)> {
    let s = raw.trim().trim_end_matches('/');
    if s.is_empty() {
        return None;
    }

    // 1. `https://[user@]host[:port]/owner/repo[.git]` 或 `http://...` 或 `ssh://git@host[:port]/owner/repo[.git]`
    if let Some(after_scheme) = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .or_else(|| s.strip_prefix("ssh://"))
        .or_else(|| s.strip_prefix("git://"))
    {
        let (authority, path) = after_scheme.split_once('/')?;
        let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        // 仅保留标准主机名（去掉 ssh 非标准端口如 `:2222`）
        let host = host_port.split_once(':').map_or(host_port, |(h, _)| h);
        let repo = path.trim_end_matches(".git").trim_matches('/');
        if host.is_empty() || repo.is_empty() {
            return None;
        }
        return Some((host.to_owned(), repo.to_owned()));
    }

    // 2. SCP 风格 SSH：`git@github.com:owner/repo.git`
    let after_at = s.split_once('@').map_or(s, |(_, r)| r);
    let (host, path) = after_at.split_once(':')?;
    let repo = path.trim_end_matches(".git").trim_matches('/');
    if host.is_empty() || repo.is_empty() {
        return None;
    }
    Some((host.to_owned(), repo.to_owned()))
}

fn git_stdout(root: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

impl App {
    /// 复制当前打开文件与选中行范围的 Git 永久链接到剪贴板。
    pub(in crate::app) fn copy_git_permalink(&mut self) {
        let Some(doc) = self.editor.active() else {
            self.flash(t!("editor-no-open-file"));
            return;
        };
        let Some(file_path) = doc.path.clone() else {
            self.flash(t!("git-permalink-not-in-repo"));
            return;
        };
        let Some(repo_root) = self.git.root.clone().or_else(|| {
            file_path
                .parent()
                .and_then(|dir| git_stdout(dir, &["rev-parse", "--show-toplevel"]))
                .map(PathBuf::from)
        }) else {
            self.flash(t!("git-permalink-not-in-repo"));
            return;
        };

        let Some(remote_url) = git_stdout(&repo_root, &["remote", "get-url", "origin"]) else {
            self.flash(t!("git-permalink-no-remote"));
            return;
        };
        let Some(rev) = git_stdout(&repo_root, &["rev-parse", "HEAD"]) else {
            self.flash(t!("git-permalink-not-in-repo"));
            return;
        };

        let rel_path = file_path
            .strip_prefix(&repo_root)
            .ok()
            .map(|p| p.to_string_lossy().into_owned())
            .or_else(|| {
                // 处理 macOS `/var` vs `/private/var` 符号链接不一致
                git_stdout(
                    &repo_root,
                    &["ls-files", "--full-name", &file_path.to_string_lossy()],
                )
            });
        let Some(rel_path) = rel_path else {
            self.flash(t!("git-permalink-not-in-repo"));
            return;
        };

        let text = doc.text();
        let start_line = text.line_of(doc.selection.from()) + 1;
        let end_pos = if !doc.selection.is_empty() && doc.selection.to() > doc.selection.from() {
            // 若选区正好落在下一行行首，不包含空白末行
            let to = doc.selection.to();
            if text.pos_to_line_col(to).1 == 0 {
                to - 1
            } else {
                to
            }
        } else {
            doc.selection.to()
        };
        let end_line = text.line_of(end_pos) + 1;

        let Some(url) = build_permalink(&remote_url, &rev, &rel_path, start_line, end_line) else {
            self.flash(t!("git-permalink-no-remote"));
            return;
        };
        self.clipboard.set_text(url, false);
        self.flash(t!("git-permalink-copied"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_permalinks_for_github_gitlab_gitee_and_bitbucket() {
        assert_eq!(
            build_permalink(
                "git@github.com:org/winc.git",
                "abc1234",
                "src/main.rs",
                10,
                20
            )
            .as_deref(),
            Some("https://github.com/org/winc/blob/abc1234/src/main.rs#L10-L20")
        );
        assert_eq!(
            build_permalink(
                "https://github.com/org/winc.git",
                "abc1234",
                "src/main.rs",
                42,
                42
            )
            .as_deref(),
            Some("https://github.com/org/winc/blob/abc1234/src/main.rs#L42")
        );
        assert_eq!(
            build_permalink(
                "ssh://git@gitlab.example.com:2222/team/sub/service.git",
                "deadbeef",
                "src/App.java",
                5,
                12
            )
            .as_deref(),
            Some("https://gitlab.example.com/team/sub/service/-/blob/deadbeef/src/App.java#L5-12")
        );
        assert_eq!(
            build_permalink("git@gitee.com:team/proj.git", "123456", "README.md", 1, 3).as_deref(),
            Some("https://gitee.com/team/proj/blob/123456/README.md#L1-3")
        );
        assert_eq!(
            build_permalink("git@bitbucket.org:team/proj.git", "abcdef", "lib.rs", 8, 15)
                .as_deref(),
            Some("https://bitbucket.org/team/proj/src/abcdef/lib.rs#lines-8:15")
        );
    }
}
