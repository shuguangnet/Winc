//! 外部工具的共用运行环境：LSP、诊断检查、SQL 和本地脚本在本机运行外部程序时使用。
//!
//! 与格式化工具（`winc_editor::format::Formatter`）使用同一份用户 shell 环境，从图形界面
//! 启动的窗口也能找到用户自己安装的工具。测试中直接使用测试进程的环境，不运行登录 shell。

use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

use winc_editor::shell::Shell;
use winc_i18n::t;

/// 返回运行本机外部程序所用的环境，各功能共用同一个实例。
pub(crate) fn shell() -> &'static Shell {
    static SHELL: OnceLock<Shell> = OnceLock::new();
    SHELL.get_or_init(|| {
        if cfg!(test) {
            Shell::with_vars(std::env::vars_os().collect())
        } else {
            Shell::shared().clone()
        }
    })
}

/// 返回运行程序 `name` 的命令：在用户 shell 的 `PATH` 中查找，并沿用同一份环境。
///
/// `name` 含路径分隔符（如 `./tool` 或绝对路径）时按原路径执行，不再在 `PATH` 中查找。
///
/// # Errors
///
/// `name` 是不带路径的程序名且在用户的 `PATH` 中找不到时返回错误说明。
pub(crate) fn command(shell: &Shell, name: &str) -> Result<Command, String> {
    let program = if name.contains(['/', '\\']) {
        PathBuf::from(name)
    } else {
        shell
            .find(name)
            .ok_or_else(|| t!("tool-program-missing", program = name))?
    };
    Ok(shell.command(&program))
}
