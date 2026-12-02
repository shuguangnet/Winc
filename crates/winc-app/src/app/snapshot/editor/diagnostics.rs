//! 多语言诊断、波浪线渲染、状态栏计数与 `F8` / `⇧F8` 问题导航的快照测试。

use super::*;
use crate::app::StatusItem;
use crate::app::editor::definition::Place;
use crate::keymap::Action;

#[test]
fn diagnostics_show_in_status_bar_render_squiggles_and_step_with_f8() {
    let dir = search_folder("diagnostics-ui");
    let file = dir.join("App.java");
    std::fs::write(
        &file,
        "public class App {\n    int bad = missingVar;\n    void warn() {\n        int unused = 1;\n    }\n}\n",
    )
    .unwrap();

    let mut app = app_with(&dir, false);
    app.open_path(&file);
    paint(&mut app);

    // 注入一条 error 和一条 warning
    app.diagnostics_arrived(vec![
        Place {
            path: file.clone(),
            relative: "App.java".into(),
            line: 1,
            col: Some(14),
            preview: "[error] cannot find symbol: missingVar".into(),
            marks: Vec::new(),
        },
        Place {
            path: file.clone(),
            relative: "App.java".into(),
            line: 3,
            col: Some(12),
            preview: "[warning] unused local variable".into(),
            marks: Vec::new(),
        },
    ]);
    // 关掉自动弹出的问题卡片，测试编辑区波浪线与状态栏徽章
    app.close_picker();
    paint(&mut app);

    assert_eq!(app.diagnostics.errors, 1);
    assert_eq!(app.diagnostics.warnings, 1);
    assert!(
        app.hits
            .status
            .iter()
            .any(|(_, item)| *item == StatusItem::Problems),
        "状态栏应显示诊断计数徽章"
    );

    // 光标在第 0 行按 F8（NextProblem）跳到第 1 行的 error
    app.select(0, 0);
    assert!(app.run_action(Action::NextProblem));
    paint(&mut app);
    let (line, _) = app
        .editor
        .active()
        .unwrap()
        .text()
        .pos_to_line_col(app.editor.active().unwrap().selection.head);
    assert_eq!(line, 1);
    assert!(app.jumps.name_hint.is_some());

    // 再按 F8 跳到第 3 行的 warning
    assert!(app.run_action(Action::NextProblem));
    paint(&mut app);
    let (line, _) = app
        .editor
        .active()
        .unwrap()
        .text()
        .pos_to_line_col(app.editor.active().unwrap().selection.head);
    assert_eq!(line, 3);

    // 按 Shift+F8 回到第 1 行
    assert!(app.run_action(Action::PreviousProblem));
    paint(&mut app);
    let (line, _) = app
        .editor
        .active()
        .unwrap()
        .text()
        .pos_to_line_col(app.editor.active().unwrap().selection.head);
    assert_eq!(line, 1);

    let _ = std::fs::remove_dir_all(&dir);
}
