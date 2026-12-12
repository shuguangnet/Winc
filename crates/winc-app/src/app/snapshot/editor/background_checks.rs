//! 经后台消息通道验收诊断命令和 TODO 扫描。无事件循环时，后台任务原地执行。

use super::*;
use crate::app::editor::definition::PlacesKind;
use crate::app::git::log::Loaded;
use winc_editor::shell::Cancel;
use winc_i18n::t;

#[test]
fn check_failures_are_not_clean_or_destructive() {
    let dir = search_folder("check-failures");
    let mut app = app_with(&dir, false);
    app.open_path(&dir.join("src/main.rs"));
    app.config.check_command = Some(" ".into());
    app.run_checks();
    assert_eq!(
        app.notice.text.as_deref(),
        Some(t!("editor-check-invalid-command"))
    );
    assert!(!app.diagnostics.running);
    assert!(app.status.message.is_none());
    app.dismiss_notice();
    app.step_problem(true);
    assert_eq!(
        app.notice.text.as_deref(),
        Some(t!("editor-check-invalid-command"))
    );

    let root = app.editor.root().unwrap();
    let old = crate::app::editor::diagnostics::parse_diagnostics("src/main.rs:1: error: old", root);
    app.diagnostics.set(old.clone());
    app.config.check_command = Some("winc-nonexistent-checker-1234".into());
    app.run_checks();
    assert!(!app.diagnostics.running);
    assert_eq!(app.diagnostics.items, old);
    assert!(
        app.notice
            .text
            .as_deref()
            .unwrap()
            .contains("winc-nonexistent-checker-1234")
    );
    assert!(app.status.message.is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn check_nonzero_with_diagnostics_and_successful_empty_are_distinct() {
    let dir = search_folder("check-exit");
    let mut app = app_with(&dir, false);
    app.open_path(&dir.join("src/main.rs"));
    app.config.check_command = Some("sh check.sh".into());
    let script = dir.join("check.sh");
    std::fs::write(
        &script,
        "echo 'src/main.rs:2:3: error: compile' >&2\nexit 1\n",
    )
    .unwrap();
    app.run_checks();
    assert_eq!(app.diagnostics.errors, 1);
    assert_eq!(app.diagnostics.items[0].message, "compile");
    assert_eq!(
        app.overlays.picker.places.as_ref().unwrap().kind,
        PlacesKind::Diagnostics
    );
    assert!(!app.diagnostics.running);
    assert!(app.status.message.is_none());
    app.close_picker();

    std::fs::write(&script, "echo progress\necho 'bad config' >&2\nexit 17\n").unwrap();
    app.run_checks();
    let error = app.notice.text.as_deref().unwrap();
    assert!(
        error.contains("17") && error.contains("bad config"),
        "{error}"
    );
    assert!(!app.diagnostics.running);
    assert_eq!(app.diagnostics.errors, 1);
    assert!(!app.overlays.picker.open);
    std::fs::write(&script, "exit 0\n").unwrap();
    app.run_checks();
    assert!(app.notice.text.is_none());
    assert_eq!(
        app.status.message.as_deref(),
        Some(t!("editor-check-clean"))
    );
    assert!(app.diagnostics.items.is_empty() && !app.diagnostics.running);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn todos_scan_the_current_unsaved_revision_and_reject_stale_results() {
    let mut app = blank_app(false);
    app.new_file();
    let doc = app.editor.active().unwrap();
    let old = (doc.id, doc.revision);
    app.run(Command::Insert("// TODO: unsaved\n".into()));
    app.list_todos();
    let places = app.overlays.picker.places.as_ref().unwrap();
    assert_eq!(places.kind, PlacesKind::Todos);
    assert_eq!(places.items[0].preview, "TODO: unsaved");
    app.close_picker();
    app.flash("keep");
    app.git
        .log
        .results
        .0
        .send(Loaded::Todos {
            root: None,
            doc: Some(old),
            cancel: Cancel::default(),
            result: Default::default(),
        })
        .unwrap();
    app.poll_log();
    assert_eq!(app.status.message.as_deref(), Some("keep"));
}

#[test]
fn todos_distinguish_an_empty_scan_from_an_unreadable_workspace() {
    let dir = search_folder("todos-unreadable");
    let mut app = app_with(&dir, false);
    app.open_path(&dir.join("src/main.rs"));
    app.overlays.picker.index = FileIndex::default();
    app.list_todos();
    assert_eq!(
        app.status.message.as_deref(),
        Some(t!("editor-todos-empty"))
    );
    std::fs::remove_dir_all(&dir).unwrap();
    app.list_todos();
    assert!(app.status.message.is_none());
    assert!(
        app.notice
            .text
            .as_deref()
            .unwrap()
            .contains("todos-unreadable")
    );
    assert!(!app.overlays.picker.open);
}

/// 共享远端测试的连接生命周期，避免与断开全部主机的测试并发。
#[cfg(unix)]
pub(in crate::app::snapshot) fn remote_checks_and_todos(target: winc_backend::Target) {
    use std::os::unix::ffi::OsStrExt;
    use winc_backend::remote;
    assert!(!remote::may_block());
    let dir = search_folder("remote-checks-todos").canonicalize().unwrap();
    let root = winc_backend::virtual_path(&target, dir.as_os_str().as_bytes());
    std::fs::write(dir.join("src/main.rs"), "// TODO: later\n// FIXME: first\n").unwrap();
    std::fs::write(
        dir.join("check.sh"),
        "echo \"$PWD/src/main.rs:1: error: remote\"\nexit 1\n",
    )
    .unwrap();
    let mut app = blank_app(false);
    app.config.remote_enabled = Some(true);
    app.open_folder(&root);
    let path = root.join("src/main.rs");
    app.open_path(&path);
    app.config.check_command = Some("sh check.sh".into());
    app.run_checks();
    assert_eq!(app.diagnostics_for(&path).len(), 1, "{:?}", app.notice.text);
    app.close_picker();
    // 无索引走 read_dir 回退，有索引走批量元数据和有界读取。
    let ready = remote::allow_blocking(|| FileIndex::collect_now(&root));
    assert!(!ready.is_empty());
    for index in [FileIndex::default(), ready] {
        app.overlays.picker.index = index;
        app.list_todos();
        assert!(!remote::may_block());
        let places = app.overlays.picker.places.as_ref().unwrap();
        assert_eq!(places.kind, PlacesKind::Todos);
        assert_eq!(places.items.len(), 2);
        assert_eq!(places.items[0].path, path);
        assert_eq!(places.items[0].relative, "src/main.rs");
        assert_eq!(places.items[0].line, 1);
        app.close_picker();
    }
    remote::disconnect(&target);
    app.list_todos();
    assert!(app.notice.text.as_deref().unwrap().contains("TODO"));
    assert!(app.status.message.is_none());
    assert!(!app.overlays.picker.open);
    let _ = std::fs::remove_dir_all(dir);
}
