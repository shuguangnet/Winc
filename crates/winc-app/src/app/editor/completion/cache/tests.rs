//! 走普通字符输入、手动触发和后台结果交付，不依赖窗口或语言服务器。

use std::time::{Duration, Instant};

use winc_config::Config;
use winc_core::Selection;
use winc_editor::completion::CompletionKind;
use winc_editor::{Command, Editor};
use winit::keyboard::{Key, NamedKey};

use crate::app::{App, Focus};
use crate::bench::Bench;

fn app_with_sources(sources: &[&str]) -> App {
    let mut editor = Editor::default();
    for text in sources {
        editor.new_untitled();
        let doc = editor.active_mut().unwrap();
        doc.set_language("test.rs");
        doc.execute(Command::Paste((*text).to_owned()), 20, 4);
        doc.selection = Selection::point(0);
    }
    let mut app = App::new(editor, None, Bench::from_env(), Config::default());
    app.focus = Focus::Editor;
    app
}

fn finish(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while app.caches.completion.pending.is_some() {
        assert!(Instant::now() < deadline, "后台索引未结束");
        std::thread::sleep(Duration::from_millis(2));
        app.poll_completion();
    }
}

fn has_symbol(app: &App, name: &str) -> bool {
    app.overlays.completion.as_ref().is_some_and(|c| {
        c.items
            .iter()
            .any(|item| item.kind == CompletionKind::Symbol && item.label == name)
    })
}

#[test]
fn first_character_does_not_load_sources_and_unchanged_tabs_reuse_symbols() {
    let mut app = app_with_sources(&["fn zebraOther() {}", "\nfn zebraHere() {}"]);
    app.type_editor_text("z");
    let cache = &app.caches.completion;
    assert!(cache.snippets.is_none() && cache.indices.is_empty() && cache.pending.is_none());
    app.type_editor_text("e");
    assert!(has_symbol(&app, "zebraOther") && has_symbol(&app, "zebraHere"));
    let other = app.caches.completion.indices[1].entries.as_ptr();
    app.type_editor_text("b");
    assert_eq!(other, app.caches.completion.indices[1].entries.as_ptr());
    app.editor.documents[0].set_language("other.txt");
    app.type_editor_text("r");
    assert!(!has_symbol(&app, "zebraOther"));
    app.type_editor_text(" ");
    assert!(app.overlays.completion.is_none());
    app.trigger_completion();
    assert!(app.overlays.completion.as_ref().unwrap().manual);
}

#[test]
fn manual_search_finds_end_of_hundred_thousand_line_file_after_many_symbols() {
    let mut source = String::from("qzxRemote\n");
    for n in 0..2048 {
        source.push_str(&format!("fn unrelated_{n}() {{}}\n"));
    }
    source.push_str(&"// padding\n".repeat(97_950));
    source.push_str("fn qzxRemoteTarget() {}");
    assert!(source.len() > super::AUTO_BYTES);
    let mut app = app_with_sources(&[&source]);
    app.select(9, 9);
    app.refresh_completion(false);
    assert!(app.caches.completion.pending.is_none());
    assert!(!has_symbol(&app, "qzxRemoteTarget"));
    app.trigger_completion();
    assert!(app.caches.completion.pending.is_some());
    finish(&mut app);
    assert!(has_symbol(&app, "qzxRemoteTarget"));
    assert!(app.overlays.completion.as_ref().unwrap().manual);
}

#[test]
fn pending_result_respects_escape_and_changes_of_revision_or_caret() {
    let source = format!("\n{}fn structHelper() {{}}", "// padding\n".repeat(1000));
    for action in ["escape", "edit", "move"] {
        let mut app = app_with_sources(&[&source]);
        app.type_editor_text("stru");
        assert!(app.caches.completion.pending.is_some());
        match action {
            "escape" => assert!(app.completion_key(&Key::Named(NamedKey::Escape))),
            "edit" => {
                app.run(Command::Insert("z".to_owned()));
                app.select(4, 4);
            }
            _ => app.select(0, 0),
        }
        finish(&mut app);
        assert!(!has_symbol(&app, "structHelper"));
        if action == "escape" {
            assert!(app.overlays.completion.is_none());
        }
    }
}

#[test]
fn late_symbols_keep_semantic_items_and_latest_prefix_only() {
    let source = format!("{}fn structHelper() {{}}", "// padding\n".repeat(1000));
    let mut app = app_with_sources(&[&source, ""]);
    app.type_editor_text("st");
    app.type_editor_text("ru");
    let state = app.overlays.completion.as_mut().unwrap();
    let mut semantic = state.items[0].clone();
    semantic.label = "semanticOnly".to_owned();
    state.items.insert(0, semantic);
    let sent = app.caches.completion.lsp_requests;
    assert_eq!(sent, 2);
    finish(&mut app);
    assert_eq!(app.caches.completion.lsp_requests, sent);
    assert!(has_symbol(&app, "structHelper"));
    let state = app.overlays.completion.as_ref().unwrap();
    assert_eq!(state.items[state.selected].label, "semanticOnly");
    assert_eq!(
        state
            .items
            .iter()
            .filter(|i| i.label == "semanticOnly")
            .count(),
        1
    );
}

#[test]
fn manual_search_without_an_initial_popup_can_be_cancelled_or_refined() {
    let source = format!("{}fn qzxRemoteTarget() {{}}", "// padding\n".repeat(55_000));
    let mut app = app_with_sources(&[&source, "qzxRemote"]);
    app.select(9, 9);
    app.trigger_completion();
    assert!(app.overlays.completion.is_none());
    app.dismiss_completion();
    finish(&mut app);
    assert!(app.overlays.completion.is_none());
    assert_eq!(app.caches.completion.lsp_requests, 0);

    app.caches.completion.indices.clear();
    app.trigger_completion();
    app.type_editor_text("T");
    finish(&mut app);
    assert!(has_symbol(&app, "qzxRemoteTarget"));
    assert_eq!(app.caches.completion.lsp_requests, 1);
}

#[test]
fn active_tab_after_the_first_twelve_shares_a_fixed_sync_budget() {
    let other = format!("fn zebraOther() {{}}\n{}", "// filler\n".repeat(120));
    let mut sources = vec![other.as_str(); super::MAX_DOCS];
    sources.push("\nfn zebraActive() {}");
    let mut app = app_with_sources(&sources);
    app.type_editor_text("z");
    app.type_editor_text("e");
    assert!(has_symbol(&app, "zebraActive"));
    assert!(app.caches.completion.pending.is_some());
    assert!(app.caches.completion.indices.len() < super::MAX_DOCS);
    finish(&mut app);
    assert_eq!(app.caches.completion.indices.len(), super::MAX_DOCS);
    assert!(has_symbol(&app, "zebraOther"));
    app.type_editor_text("b");
    assert!(app.caches.completion.pending.is_none());
}

#[test]
fn refreshed_prefix_rechecks_late_matches_in_a_cached_dense_index() {
    let mut source = String::new();
    for n in 0..1200 {
        source.push_str(&format!("fn zebra_{n}() {{}}\n"));
    }
    source.push_str("fn zebraTailOnly() {}");
    let mut app = app_with_sources(&[&source, ""]);
    app.type_editor_text("ze");
    finish(&mut app);
    assert!(!has_symbol(&app, "zebraTailOnly"));
    app.type_editor_text("braT");
    finish(&mut app);
    assert!(has_symbol(&app, "zebraTailOnly"));
}
