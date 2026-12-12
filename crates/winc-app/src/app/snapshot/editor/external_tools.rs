//! 外部任务完成时文档可能已经切换、被修改或锁定。把任务和完成事件拆开，避免依赖时序。

use super::*;
use crate::app::scripts::{ScriptMode, ScriptResult, ScriptTarget, ToolJob};
use winc_core::Selection;

fn with_text() -> App {
    let mut app = blank_app(false);
    app.new_file();
    app.run(Command::Paste("甲乙丙".into()));
    app
}

fn text(app: &App, id: DocumentId) -> String {
    app.editor
        .document(id)
        .unwrap()
        .text_range(0, usize::MAX)
        .unwrap()
}

fn queue_script(app: &mut App) -> DocumentId {
    let doc = app.editor.active().unwrap();
    let id = doc.id;
    let (target, _) = ScriptTarget::capture(doc, COPY_LIMIT).unwrap();
    let (job, run) = ToolJob::new(move |_| {
        Ok(ScriptResult {
            name: "test".into(),
            mode: ScriptMode::ReplaceSelection,
            stdout: "结果".into(),
            error: None,
            target: Some(target),
        })
    });
    app.scripts.pending = Some(job);
    run();
    id
}

fn assert_saved_output(app: &App) {
    let doc = app.editor.active().unwrap();
    assert!(doc.readonly_reason().is_some());
    assert_eq!(text(app, doc.id), "结果");
}

#[test]
fn writes_only_the_original_range_in_one_undo_step() {
    let mut app = with_text();
    app.select(2, 1);
    let id = queue_script(&mut app);
    app.editor
        .active_mut()
        .unwrap()
        .set_selections(vec![Selection::point(0), Selection::point(3)], 0);
    app.poll_scripts();
    assert_eq!(text(&app, id), "甲结果丙");
    app.run(Command::Undo);
    assert_eq!(text(&app, id), "甲乙丙");
    app.select(1, 1);
    queue_script(&mut app);
    app.poll_scripts();
    assert_eq!(text(&app, id), "结果");
    app.run(Command::Undo);
    assert_eq!(text(&app, id), "甲乙丙");
}

#[test]
fn switching_documents_preserves_both_even_at_the_same_revision() {
    let mut app = with_text();
    let original = queue_script(&mut app);
    app.new_file();
    app.run(Command::Paste("abc".into()));
    let other = app.editor.active().unwrap();
    assert_eq!(
        other.revision,
        app.editor.document(original).unwrap().revision
    );
    let other = other.id;
    app.poll_scripts();
    assert_eq!(text(&app, original), "甲乙丙");
    assert_eq!(text(&app, other), "abc");
    assert_saved_output(&app);
}

#[test]
fn later_edits_or_readonly_mode_redirect_stdout_to_an_output_tab() {
    for locked in [false, true] {
        let mut app = with_text();
        let id = queue_script(&mut app);
        if locked {
            app.editor.active_mut().unwrap().set_locked(true);
        } else {
            app.select(1, 2);
            app.run(Command::Paste("新".into()));
        }
        app.poll_scripts();
        assert_eq!(text(&app, id), if locked { "甲乙丙" } else { "甲新丙" });
        assert_saved_output(&app);
    }
}

#[cfg(unix)]
#[test]
fn nonzero_exit_preserves_stdout_without_writing_back() {
    let mut app = with_text();
    let id = app.editor.active().unwrap().id;
    app.scripts.cached.push(crate::app::scripts::UserScript {
        name: "failed".into(),
        description: String::new(),
        command: "/bin/sh".into(),
        args: vec!["-c".into(), "printf 结果; echo error >&2; exit 3".into()],
        mode: ScriptMode::ReplaceSelection,
        languages: Vec::new(),
        source_dir: PathBuf::new(),
    });
    app.run_cached_user_script("0");
    assert_eq!(text(&app, id), "甲乙丙");
    assert_saved_output(&app);
}

#[test]
fn cancellation_discards_queued_results_and_late_events_do_not_clear_new_jobs() {
    let mut app = with_text();
    app.cancel_external_tools();
    assert!(!app.external_tools_running());
    let id = queue_script(&mut app);
    let (http, run_http) = ToolJob::new(|cancel| {
        assert!(cancel.is_cancelled());
        Err("cancelled".into())
    });
    let (sql, run_sql) = ToolJob::new(|cancel| {
        assert!(cancel.is_cancelled());
        Err("cancelled".into())
    });
    app.http.pending = Some(http);
    app.sql.pending = Some(sql);
    assert!(app.external_tools_running());
    app.cancel_external_tools();
    assert!(!app.external_tools_running());
    run_http();
    run_sql();
    app.poll_http();
    app.poll_sql();
    app.poll_scripts();
    assert_eq!(text(&app, id), "甲乙丙");
    let (job, run) = ToolJob::new(|_| Err("next".into()));
    app.scripts.pending = Some(job);
    app.poll_scripts();
    assert!(app.external_tools_running());
    run();
    app.poll_scripts();
    assert!(!app.external_tools_running());
}
