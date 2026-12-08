//! 剪贴板对比、文件树基准对比与文本转换工具箱的快照测试。

use super::*;
use crate::keymap::Action;

#[test]
fn compare_with_clipboard_opens_side_by_side_diff_tab() {
    let dir = search_folder("compare-clipboard");
    let file = dir.join("config.json");
    std::fs::write(&file, "{\"a\": 1}\n").unwrap();

    let mut app = app_with(&dir, false);
    app.open_path(&file);
    app.clipboard.copied = Some("{\"a\": 2}\n".to_owned());
    paint(&mut app);

    assert!(app.run_action(Action::CompareWithClipboard));
    paint(&mut app);

    let active = app.editor.active().unwrap();
    assert!(active.diff.is_some(), "应打开并排差异标签");
    assert!(active.name().contains("↔"));

    // 文件树「选择以进行比较」与「与已选项目进行比较」
    let other = dir.join("other.json");
    std::fs::write(&other, "{\"a\": 3}\n").unwrap();
    app.select_for_compare(file.clone());
    assert_eq!(
        app.panels.tree.compare_base.as_deref(),
        Some(file.as_path())
    );
    app.compare_with_selected(&other);
    paint(&mut app);
    let active = app.editor.active().unwrap();
    assert!(active.diff.is_some());
    assert!(active.name().contains("other.json"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn text_transforms_apply_to_selection_and_support_undo() {
    let dir = search_folder("text-transforms");
    let file = dir.join("data.json");
    std::fs::write(&file, r#"{"b":2,"a":1}"#).unwrap();

    let mut app = app_with(&dir, false);
    app.open_path(&file);
    paint(&mut app);

    // 格式化 JSON（无选区时作用于整篇文档）
    assert!(app.run_action(Action::FormatJson));
    let text = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    assert!(text.contains('\n') && text.contains("\"a\": 1"));

    // 压缩 JSON
    assert!(app.run_action(Action::MinifyJson));
    let min = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    assert_eq!(min, r#"{"a":1,"b":2}"#);

    // 撤销恢复为格式化后的内容
    assert!(app.run_action(Action::Undo));
    let undone = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    assert!(undone.contains('\n'));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn git_copy_permalink_copies_line_range_url_and_http_doc_detected() {
    use std::process::Command as SysCommand;

    let dir = search_folder("git-permalink-http");
    let _ = SysCommand::new("git")
        .args(["init", "-q"])
        .current_dir(&dir)
        .status();
    let _ = SysCommand::new("git")
        .args(["config", "user.email", "test@example.com"])
        .current_dir(&dir)
        .status();
    let _ = SysCommand::new("git")
        .args(["config", "user.name", "Test"])
        .current_dir(&dir)
        .status();
    let _ = SysCommand::new("git")
        .args(["remote", "add", "origin", "git@github.com:acme/demo.git"])
        .current_dir(&dir)
        .status();

    let src = dir.join("api.http");
    std::fs::write(
        &src,
        "GET https://example.com/health\nAccept: application/json\n\nline4\n",
    )
    .unwrap();
    let _ = SysCommand::new("git")
        .args(["add", "api.http"])
        .current_dir(&dir)
        .status();
    let _ = SysCommand::new("git")
        .args(["commit", "-q", "-m", "init"])
        .current_dir(&dir)
        .status();

    let mut app = app_with(&dir, false);
    app.open_path(&src);
    paint(&mut app);

    let active = app.editor.active().unwrap();
    assert!(crate::app::http_client::is_http_doc(active));

    // 选中第 1-2 行并复制 Git 永久链接
    let second_line_end = active.text().line_end(1);
    app.select(0, second_line_end);
    assert!(app.run_action(Action::GitCopyPermalink));
    let copied = app.clipboard.copied.as_deref().unwrap_or("");
    assert!(
        copied.starts_with("https://github.com/acme/demo/blob/")
            && copied.ends_with("/api.http#L1-L2"),
        "实际复制链接: {copied}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clipboard_history_and_zen_mode_round_trip() {
    let dir = search_folder("clip-history-zen");
    let file = dir.join("note.txt");
    std::fs::write(&file, "start\n").unwrap();

    let mut app = app_with(&dir, false);
    app.open_path(&file);
    paint(&mut app);

    // 写入两条剪贴板历史并打开选择器筛选第一条粘贴
    app.clipboard.set_text("alpha_token".into(), false);
    app.clipboard.set_text("beta_token".into(), false);
    assert!(app.run_action(Action::ClipboardHistory));
    assert!(app.overlays.picker.open && app.overlays.picker.custom.is_some());
    paint(&mut app);
    app.overlays.picker.input.set_text("alpha");
    app.picker_refresh();
    assert_eq!(app.overlays.picker.hits.len(), 1);
    app.picker_accept();
    let content = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    assert!(content.contains("alpha_token"), "内容: {content}");

    // 禅模式隐藏侧栏与状态栏，再切一次精确恢复
    let prev_sidebar = app.panels.sidebar.visible;
    let prev_status = app.config.status_bar;
    assert!(app.run_action(Action::ToggleZenMode));
    assert!(!app.panels.sidebar.visible);
    assert_eq!(app.config.status_bar, Some(false));
    paint(&mut app);

    assert!(app.run_action(Action::ToggleZenMode));
    assert_eq!(app.panels.sidebar.visible, prev_sidebar);
    assert_eq!(app.config.status_bar, prev_status);

    let _ = std::fs::remove_dir_all(&dir);
}
