//! 工作区全局符号（`⌘T` / `#`）与标签固定/批量关闭的快照测试。

use super::*;
use crate::keymap::Action;

#[test]
fn workspace_symbols_finds_and_jumps_across_files() {
    let dir = search_folder("workspace-symbols");
    let a = dir.join("src/alpha.rs");
    let b = dir.join("src/beta.rs");
    std::fs::write(&a, "pub fn alpha_entry() {}\n").unwrap();
    std::fs::write(&b, "pub struct BetaWorker {}\npub fn beta_dispatch() {}\n").unwrap();

    let mut app = app_with(&dir, false);
    app.open_path(&a);
    paint(&mut app);

    assert!(app.run_action(Action::GoToWorkspaceSymbol));
    assert!(app.overlays.picker.open && app.picker_lists_workspace_symbols());
    paint(&mut app);

    // 过滤 `beta_dispatch` 并回车跳转至 `src/beta.rs`
    app.overlays.picker.input.set_text("#beta_dispatch");
    app.picker_refresh();
    paint(&mut app);
    assert!(!app.overlays.picker.hits.is_empty());

    app.picker_accept();
    paint(&mut app);
    assert!(!app.overlays.picker.open);
    let active_path = app.editor.active().and_then(|d| d.path.as_deref()).unwrap();
    assert!(active_path.ends_with("src/beta.rs"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pinned_tab_moves_to_front_and_survives_batch_close() {
    let dir = search_folder("pinned-tabs");
    let f1 = dir.join("one.rs");
    let f2 = dir.join("two.rs");
    let f3 = dir.join("three.rs");
    std::fs::write(&f1, "fn one() {}\n").unwrap();
    std::fs::write(&f2, "fn two() {}\n").unwrap();
    std::fs::write(&f3, "fn three() {}\n").unwrap();

    let mut app = app_with(&dir, false);
    app.open_path(&f1);
    app.open_path(&f2);
    app.open_path(&f3);
    paint(&mut app);
    assert_eq!(app.editor.tabs().len(), 3);

    // 固定第 3 个标签（`three.rs`）：自动移动到标签栏最左侧（下标 0）。
    assert!(app.run_action(Action::TogglePinTab));
    paint(&mut app);
    assert!(app.editor.documents[0].pinned);
    assert!(
        app.editor.documents[0]
            .path
            .as_deref()
            .unwrap()
            .ends_with("three.rs")
    );

    // 「关闭所有标签页」跳过已固定标签，`three.rs` 仍然保留。
    assert!(app.run_action(Action::CloseAllTabs));
    paint(&mut app);
    assert_eq!(app.editor.tabs().len(), 1);
    assert!(app.editor.documents[0].pinned);

    // 取消固定后再「关闭所有标签页」，全部关闭。
    assert!(app.run_action(Action::TogglePinTab));
    assert!(!app.editor.documents[0].pinned);
    assert!(app.run_action(Action::CloseAllTabs));
    assert_eq!(app.editor.tabs().len(), 0);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn global_search_persists_history_and_opens_results_in_editor() {
    use crate::app::workspace::global_extra::{
        SearchHistory, parse_search_history, serialize_search_history,
    };

    let dir = search_folder("search-history-editor");
    let f1 = dir.join("src/hello.rs");
    std::fs::write(&f1, "fn greet_user() {\n    let greet_msg = 1;\n}\n").unwrap();

    let mut app = app_with(&dir, false);
    app.open_global_search(false);
    app.panels.global.query.set_text("greet_");
    app.panels.global.include.set_text("src/");
    app.run_global_search();

    // 等待后台搜索完成
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.panels.global.engine.is_running() && std::time::Instant::now() < deadline {
        app.poll_global();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    app.poll_global();
    paint(&mut app);
    assert!(!app.panels.global.engine.results.is_empty());

    // 历史序列化与恢复
    let snap = app.snapshot_search_history();
    assert!(snap.query.contains(&"greet_".to_owned()));
    assert!(snap.include.contains(&"src/".to_owned()));
    let restored = parse_search_history(&serialize_search_history(&snap));
    assert_eq!(restored, snap);
    app.apply_search_history(SearchHistory {
        query: vec!["prev_query".into()],
        replace: vec![],
        include: vec!["crates/".into()],
        exclude: vec![],
    });
    assert!(app.panels.global.include.recall(true));
    assert_eq!(app.panels.global.include.text(), "crates/");

    // 在编辑器中打开搜索结果
    assert!(app.run_action(Action::OpenSearchInEditor));
    paint(&mut app);
    let doc = app.editor.active().unwrap();
    let content = doc.text().rope().unwrap().to_string();
    assert!(content.contains("greet_user"));
    assert!(content.contains("greet_msg"));

    let _ = std::fs::remove_dir_all(&dir);
}
