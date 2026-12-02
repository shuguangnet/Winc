//! 代码补全浮窗与代码片段展开的测试。

use winit::keyboard::{Key, NamedKey};

use super::*;
use crate::keymap::Action;

#[test]
fn typing_and_accepting_completion_replaces_prefix_and_renders_card() {
    let dir = search_folder("completion-basic");
    let file = dir.join("Demo.java");
    std::fs::write(
        &file,
        "public class Demo {\n    void computeScore() {}\n    void run() {\n        comp\n    }\n}\n",
    )
    .unwrap();
    let mut app = app_with(&dir, false);
    app.open_path(&file);
    paint(&mut app);

    let text = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    let caret = text.find("comp\n").unwrap() + 4;
    app.select(caret, caret);
    app.focus = Focus::Editor;

    app.refresh_completion(false);
    assert!(app.overlays.completion.is_some());
    paint(&mut app);
    assert!(app.hits.completion_card.is_some());
    assert!(!app.hits.completion_rows.is_empty());

    // 按 Tab 接受第一项（`computeScore`）。
    assert!(app.completion_key(&Key::Named(NamedKey::Tab)));
    assert!(app.overlays.completion.is_none());
    let updated = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    assert!(
        updated.contains("        computeScore\n"),
        "实际文本: {updated}"
    );

    // 支持一步撤销。
    assert!(app.run_action(Action::Undo));
    let reverted = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    assert!(reverted.contains("        comp\n"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn snippet_expands_with_indent_and_places_caret_at_placeholder() {
    let dir = search_folder("completion-snippet");
    let file = dir.join("Main.java");
    std::fs::write(
        &file,
        "class Main {\n    void run() {\n        sout\n    }\n}\n",
    )
    .unwrap();
    let mut app = app_with(&dir, false);
    app.open_path(&file);
    paint(&mut app);

    let text = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    let caret = text.find("sout").unwrap() + 4;
    app.select(caret, caret);
    app.focus = Focus::Editor;
    assert!(app.run_action(Action::TriggerSuggest));
    assert!(app.overlays.completion.is_some());

    assert!(app.completion_key(&Key::Named(NamedKey::Enter)));
    let doc = app.editor.active().unwrap();
    let updated = doc.text().rope().unwrap().to_string();
    assert!(updated.contains("        System.out.println();"));
    let expected_caret = updated.find("println(").unwrap() + "println(".len();
    assert_eq!(doc.selection.head, expected_caret);

    let _ = std::fs::remove_dir_all(&dir);
}
