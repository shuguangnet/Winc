use crate::app::editor::completion::CompletionState;
use protocol::path_to_uri;
use std::fs;
use winc_editor::{Command as Edit, panes::Axis};

use super::*;

#[test]
fn maps_languages_to_builtin_lsp_specs() {
    assert_eq!(server_spec_for("rust").unwrap().program, "rust-analyzer");
    assert_eq!(server_spec_for("go").unwrap().program, "gopls");
    assert_eq!(
        server_spec_for("typescript").unwrap().program,
        "typescript-language-server"
    );
    assert_eq!(
        server_spec_for("python").unwrap().program,
        "pyright-langserver"
    );
    assert_eq!(server_spec_for("java").unwrap().program, "jdtls");
    assert!(server_spec_for("plaintext").is_none());
}

/// 用通道模拟 stdio，真实走请求、响应分派、选择器与编辑器，不依赖 PATH 里的服务器。
fn fixture(name: &str) -> (App, PathBuf, mpsc::Receiver<Json>) {
    let dir = std::env::temp_dir().join(format!("winc-lsp-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let dir = winc_editor::canonical_path(&dir);
    let source = dir.join("main.rs");
    fs::write(&source, "😀x\r\nlet x = 1;\r\n").unwrap();
    let mut editor = Editor::default();
    editor.open(&source);
    let mut app = App::new(editor, None, Bench::from_env(), Config::default());
    app.focus = Focus::Editor;
    let (tx, rx) = mpsc::channel();
    app.lsp.sessions.insert(
        "rust",
        LspSession {
            spec: server_spec_for("rust").unwrap(),
            child: None,
            tx,
            initialized: true,
            save_includes_text: false,
            next_id: 1,
            pending: HashMap::new(),
            opened: HashMap::new(),
            incremental: false,
            sent_text: HashMap::new(),
            deferred: Vec::new(),
        },
    );
    (app, dir, rx)
}

fn respond(app: &mut App, id: u64, json: &str) {
    app.lsp
        .incoming_tx
        .send(Incoming::Response {
            family: "rust",
            id,
            result: Some(Json::parse(json).unwrap()),
        })
        .unwrap();
    app.poll_lsp();
}

fn edit(start: usize, end: usize, new_text: &str) -> String {
    format!(
        r#"{{"range":{{"start":{{"line":0,"character":{start}}},"end":{{"line":0,"character":{end}}}}},"newText":"{new_text}"}}"#
    )
}

fn action(files: &[(&Path, String)]) -> String {
    let changes = files
        .iter()
        .map(|(path, edits)| format!(r#""{}":[{edits}]"#, path_to_uri(path)))
        .collect::<Vec<_>>()
        .join(",");
    format!(r#"[{{"title":"fix","edit":{{"changes":{{{changes}}}}}}}]"#)
}

fn choose(app: &mut App, json: &str) {
    app.lsp_quick_fix();
    let id = app.lsp.sessions["rust"].next_id - 1;
    respond(app, id, json);
    assert!(app.overlays.picker.open);
    app.custom_picker_accept();
}

fn content(doc: &Document) -> String {
    doc.text().substring(0, doc.text().end_pos())
}

#[test]
fn edits_dirty_other_pane_active_and_unopened_as_undoable_buffers() {
    let (mut app, dir, rx) = fixture("buffers");
    let source = dir.join("main.rs");
    let other = dir.join("other.rs");
    let closed = dir.join("closed.rs");
    fs::write(&other, "disk").unwrap();
    fs::write(&closed, "123").unwrap();
    let left = app.editor.panes.focused;
    let index = app.editor.open(&other);
    let doc = &mut app.editor.documents[index];
    let other_id = doc.id;
    doc.execute(Edit::Paste("unsaved ".into()), 10, 4);
    app.editor.open(&source);
    let right = app.editor.split(Axis::Row).unwrap();
    let active = app.editor.active().unwrap().id;
    let original = app.editor.pane_tabs(left);
    let edits = action(&[
        (
            &source,
            format!("{},{}", edit(2, 3, "y"), edit(0, 0, "use std::io;\\r\\n")),
        ),
        (&other, edit(8, 12, "memory")),
        (&closed, edit(1, 2, "X")),
    ]);
    choose(&mut app, &edits);
    assert!(rx.try_iter().any(|m| m.compact().contains("unsaved disk")));
    assert_eq!(app.editor.panes.focused, right);
    assert_eq!(app.editor.active().unwrap().id, active);
    assert_eq!(app.editor.pane_tabs(left), original);
    assert!(!app.editor.tabs().iter().any(|doc| doc.id == other_id));
    assert_eq!(
        content(app.editor.active().unwrap()),
        "use std::io;\r\n😀y\r\nlet x = 1;\r\n"
    );
    assert_eq!(
        content(app.editor.document(other_id).unwrap()),
        "unsaved memory"
    );
    assert!(
        app.editor
            .documents
            .iter()
            .any(|d| d.path.as_ref() == Some(&closed) && content(d) == "1X3")
    );
    for doc in &mut app.editor.documents {
        assert!(doc.is_dirty());
        doc.execute(Edit::Undo, 10, 4);
        if doc.id == other_id {
            assert_eq!(content(doc), "unsaved disk");
        } else {
            assert_eq!(
                content(doc),
                fs::read_to_string(doc.path.as_ref().unwrap()).unwrap()
            );
        }
    }
    assert_eq!(fs::read_to_string(&other).unwrap(), "disk");
    assert_eq!(fs::read_to_string(&closed).unwrap(), "123");
    assert_eq!(
        fs::read_to_string(&source).unwrap(),
        "😀x\r\nlet x = 1;\r\n"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn readonly_target_rolls_back_only_new_tabs_and_preserves_panes() {
    let (mut app, dir, _rx) = fixture("locked");
    let source = dir.join("main.rs");
    let closed = dir.join("a.rs");
    let locked = dir.join("z.rs");
    fs::write(&closed, "a").unwrap();
    fs::write(&locked, "z").unwrap();
    let left = app.editor.panes.focused;
    let index = app.editor.open(&locked);
    app.editor.documents[index].set_locked(true);
    app.editor.open(&source);
    let right = app.editor.split(Axis::Row).unwrap();
    let original = [left, right].map(|pane| app.editor.pane_tabs(pane));
    choose(
        &mut app,
        &action(&[
            (&source, edit(0, 0, "bad")),
            (&closed, edit(0, 1, "bad")),
            (&locked, edit(0, 1, "bad")),
        ]),
    );
    assert_eq!(app.editor.panes.focused, right);
    assert_eq!(
        [left, right].map(|pane| app.editor.pane_tabs(pane)),
        original
    );
    assert_eq!(app.editor.documents.len(), 2);
    assert!(app.editor.documents.iter().all(|d| !d.is_dirty()));
    assert!(
        app.status
            .message
            .as_ref()
            .unwrap()
            .contains(t!("editor-readonly-locked"))
    );
    assert_eq!(fs::read_to_string(&locked).unwrap(), "z");
    assert_eq!(fs::read_to_string(&closed).unwrap(), "a");
    app.editor.active_mut().unwrap().readonly = true;
    choose(&mut app, &action(&[(&source, edit(0, 0, "bad"))]));
    assert_eq!(
        fs::read_to_string(&source).unwrap(),
        content(app.editor.active().unwrap())
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rejects_reopened_and_modified_targets_before_or_after_response() {
    let (mut app, dir, _rx) = fixture("reopen");
    let source = dir.join("main.rs");
    let other = dir.join("other.rs");
    fs::write(&other, "abc").unwrap();
    let index = app.editor.open(&other);
    let old = BufferVersion::from(&app.editor.documents[index]);
    app.editor.open(&source);
    let edits = action(&[(&source, edit(0, 0, "bad")), (&other, edit(0, 1, "bad"))]);
    app.lsp_quick_fix();
    app.editor.close_everywhere(old.id);
    let index = app.editor.open(&other);
    let new = BufferVersion::from(&app.editor.documents[index]);
    assert_ne!(old.id, new.id);
    assert_eq!(old.revision, new.revision);
    app.editor.open(&source);
    respond(&mut app, 1, &edits);
    app.custom_picker_accept();
    assert!(
        app.status
            .message
            .as_ref()
            .unwrap()
            .contains(t!("lsp-edit-stale"))
    );
    app.lsp_quick_fix();
    respond(&mut app, 2, &edits);
    app.editor
        .document_mut(new.id)
        .unwrap()
        .execute(Edit::Paste("new ".into()), 10, 4);
    app.custom_picker_accept();
    assert!(
        app.status
            .message
            .as_ref()
            .unwrap()
            .contains(t!("lsp-edit-stale"))
    );
    assert_eq!(content(app.editor.document(new.id).unwrap()), "new abc");
    assert!(!app.editor.active().unwrap().is_dirty());
    assert_eq!(fs::read_to_string(&other).unwrap(), "abc");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn invalid_ranges_versions_and_overlap_are_not_clamped_or_partially_applied() {
    let (mut app, dir, _rx) = fixture("ranges");
    let source = dir.join("main.rs");
    for bad in [
        edit(1, 2, "bad"),
        edit(3, 2, "bad"),
        edit(3, 4, "bad"),
        edit(0, 0, "bad").replace("\"line\":0", "\"line\":3"),
        format!("{},{}", edit(0, 3, ""), edit(2, 3, "bad")),
    ] {
        choose(&mut app, &action(&[(&source, bad)]));
        assert!(
            app.status
                .message
                .as_ref()
                .unwrap()
                .contains(t!("lsp-edit-invalid"))
        );
    }
    let json = format!(
        r#"[{{"title":"fix","edit":{{"documentChanges":[{{"textDocument":{{"uri":"{}","version":9}},"edits":[{}]}}]}}}}]"#,
        path_to_uri(&source),
        edit(2, 3, "good")
    );
    choose(&mut app, &json);
    assert!(
        app.status
            .message
            .as_ref()
            .unwrap()
            .contains(t!("lsp-edit-stale"))
    );
    assert!(!app.editor.active().unwrap().is_dirty());
    choose(&mut app, &json.replace("\"version\":9", "\"version\":1"));
    assert!(content(app.editor.active().unwrap()).starts_with("😀good\r\n"));
    choose(
        &mut app,
        &action(&[(&source, format!("{},{}", edit(0, 0, "A"), edit(0, 0, "B")))]),
    );
    assert!(content(app.editor.active().unwrap()).starts_with("AB😀good"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn malformed_edit_rejects_whole_action() {
    let valid = edit(0, 1, "ok");
    for bad in [
        "{}".into(),
        valid.replace("\"character\":0", "\"character\":-1"),
        valid.replace("\"line\":0", "\"line\":0.5"),
        valid.replace("\"character\"", "\"bad\""),
    ] {
        let json = action(&[(Path::new("/tmp/main.rs"), format!("{valid},{bad}"))]);
        assert!(parse_code_actions(&Json::parse(&json).unwrap()).is_err());
    }
    for uri in [
        "file://other/tmp/main.rs",
        "file:///tmp/x%xx",
        "file:///tmp/x%00",
        "file:///tmp/x#fragment",
    ] {
        assert!(protocol::uri_to_path(uri).is_none());
    }
}

#[test]
fn oversized_unopened_file_is_not_loaded() {
    let (mut app, dir, _rx) = fixture("budget");
    let path = dir.join("big.rs");
    fs::File::create(&path)
        .unwrap()
        .set_len((1 << 20) + 1)
        .unwrap();
    choose(&mut app, &action(&[(&path, edit(0, 0, "bad"))]));
    assert_eq!(app.editor.documents.len(), 1);
    assert!(
        app.status
            .message
            .as_ref()
            .unwrap()
            .contains(t!("lsp-edit-limit"))
    );
    fs::remove_dir_all(dir).unwrap();
}

fn popup(app: &mut App) {
    let doc = app.editor.active_mut().unwrap();
    doc.selection = Selection::point(2);
    app.overlays.completion = Some(CompletionState {
        doc: doc.id,
        anchor: 1,
        items: Vec::new(),
        selected: 0,
        scroll: 0,
        manual: true,
    });
}

#[test]
fn completion_requires_latest_sequence_buffer_caret_and_popup() {
    let (mut app, dir, rx) = fixture("completion");
    popup(&mut app);
    app.lsp_request_completion();
    app.lsp_request_completion();
    let messages: Vec<_> = rx.try_iter().map(|m| m.compact()).collect();
    assert_eq!(messages.len(), 3); // 一次 didOpen、两次请求，没有重复 didChange。
    assert!(messages[1].contains(r#""character":3"#));
    respond(&mut app, 2, r#"[{"label":"fresh"}]"#);
    respond(&mut app, 1, r#"[{"label":"obsolete"}]"#);
    let items = &app.overlays.completion.as_ref().unwrap().items;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].label, "fresh");
    for change in 0..5 {
        popup(&mut app);
        app.lsp_request_completion();
        let (_, id) = app.lsp.latest_completion.unwrap();
        match change {
            0 => app.editor.active_mut().unwrap().selection = Selection::point(1),
            1 => app.overlays.completion.as_mut().unwrap().anchor = 0,
            2 => {
                let doc = app.editor.active_mut().unwrap();
                doc.execute(Edit::Paste("z".into()), 10, 4);
                doc.selection = Selection::point(2);
            }
            3 => app.dismiss_completion(),
            _ => {
                app.editor.new_untitled();
            }
        }
        respond(&mut app, id, r#"[{"label":"obsolete"}]"#);
        assert!(
            app.overlays
                .completion
                .as_ref()
                .is_none_or(|popup| popup.items.is_empty())
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn same_path_same_revision_new_document_is_resynced_and_old_completion_discarded() {
    let (mut app, dir, rx) = fixture("resync");
    popup(&mut app);
    app.lsp_request_completion();
    let old = app.editor.close(0).unwrap();
    let path = dir.join("main.rs");
    fs::write(&path, "new contents").unwrap();
    app.editor.open(&path);
    popup(&mut app);
    assert_eq!(old.revision, app.editor.active().unwrap().revision);
    respond(&mut app, 1, r#"[{"label":"obsolete"}]"#);
    assert!(app.overlays.completion.as_ref().unwrap().items.is_empty());
    app.lsp_request_completion();
    assert!(rx.try_iter().any(|msg| {
        let json = msg.compact();
        json.contains("didChange")
            && json.contains("new contents")
            && json.contains(r#""version":2"#)
    }));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn passive_sync_skips_unready_sessions_and_save_respects_include_text() {
    let (mut app, dir, rx) = fixture("did-save");
    let path = dir.join("main.rs");
    let session = app.lsp.sessions.get_mut("rust").unwrap();
    session.initialized = false;
    session.pending.insert(0, PendingKind::Initialize);
    popup(&mut app);
    app.lsp_request_completion();
    app.lsp_notify_save(&path);
    assert!(!app.lsp_try_definition());
    assert!(app.lsp.sessions["rust"].opened.is_empty());
    assert!(rx.try_recv().is_err());
    respond(
        &mut app,
        0,
        r#"{"capabilities":{"textDocumentSync":{"save":{"includeText":true}}}}"#,
    );
    app.lsp_notify_save(&path);
    app.lsp_notify_save(&path);
    let messages: Vec<_> = rx.try_iter().map(|m| m.compact()).collect();
    assert_eq!(messages.len(), 4); // initialized、didOpen、两次 didSave。
    assert!(
        messages[2..]
            .iter()
            .all(|m| m.contains("didSave") && m.contains("let x = 1;"))
    );
    app.lsp.sessions.get_mut("rust").unwrap().save_includes_text = false;
    app.lsp_notify_save(&path);
    let msg = rx.try_recv().unwrap().compact();
    assert!(msg.contains("didSave") && !msg.contains(r#""text":"#));
    assert!(rx.try_recv().is_err());
    app.lsp.stop_all();
    app.lsp_request_completion();
    app.lsp_notify_save(&path);
    assert!(app.lsp.sessions.is_empty());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn incremental_sync_sends_a_range_change_after_did_open() {
    let (mut app, dir, rx) = fixture("incremental");
    app.lsp.sessions.get_mut("rust").unwrap().incremental = true;
    let lf = dir.join("calc.rs");
    fs::write(&lf, "fn main() {\n    let x = 1;\n}\n").unwrap();
    app.editor.open(&lf);
    app.lsp_hover();
    let first: Vec<String> = rx.try_iter().map(|m| m.compact()).collect();
    assert!(
        first
            .iter()
            .any(|m| m.contains("textDocument/didOpen") && m.contains("calc.rs"))
    );

    let text = content(app.editor.active().unwrap());
    let pos = text.find('1').unwrap();
    app.editor.active_mut().unwrap().selection = Selection::point(pos);
    app.run(Edit::Paste("2".into()));
    app.lsp_hover();
    let second: Vec<String> = rx.try_iter().map(|m| m.compact()).collect();
    let change = second
        .iter()
        .find(|m| m.contains("textDocument/didChange"))
        .expect("expected an incremental didChange");
    assert!(change.contains("\"range\""));
    assert!(change.contains("\"text\":\"2\""));
    assert!(change.contains("\"version\":2"));
    assert!(
        !change.contains("let x = 2;"),
        "增量同步不应发送全文：{change}"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn closed_documents_receive_did_close_before_the_next_lsp_action() {
    let (mut app, dir, rx) = fixture("did-close");
    let other = dir.join("other.rs");
    fs::write(&other, "fn other() {}\n").unwrap();
    app.lsp_hover();
    let _: Vec<String> = rx.try_iter().map(|m| m.compact()).collect();
    app.editor.close(0).unwrap();
    app.editor.open(&other);
    app.lsp_hover();
    let messages: Vec<String> = rx.try_iter().map(|m| m.compact()).collect();
    assert!(
        messages
            .iter()
            .any(|m| { m.contains("textDocument/didClose") && m.contains("main.rs") })
    );
    assert!(
        messages
            .iter()
            .any(|m| m.contains("textDocument/didOpen") && m.contains("other.rs"))
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn stderr_tail_keeps_the_end_of_the_stream() {
    let mut data = vec![b'a'; 6000];
    data.extend_from_slice("last error line\n".as_bytes());
    let tail = Mutex::new(String::new());
    read_stderr_tail(data.as_slice(), &tail);
    let text = tail.lock().unwrap();
    assert!(text.len() <= 4 * 1024, "{}", text.len());
    assert!(text.ends_with("last error line\n"));
}
