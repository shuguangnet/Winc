//! 快速修复：以请求时的缓冲区为基准，在修改任何文档前校验整个 `WorkspaceEdit`。

use std::collections::BTreeMap;
use std::time::SystemTime;

use winc_backend::fs::{self, Stamp};
use winc_core::Change;
use winc_editor::{EDIT_LIMIT, canonical_path};

use super::*;

// 只能就地短读普通本地文件；同时限制文件数，防止大量空文件拖住 UI。
const MAX_FILES: usize = 64;
const MAX_FILE_BYTES: u64 = 1 << 20;
const MAX_READ_BYTES: u64 = 4 << 20;

pub(super) struct ActionRequest {
    pub(super) family: &'static str,
    id: u64,
    source: PathBuf,
    started: Stamp,
    /// 包括非活动窗格、未加载及只读标签。协议版本仅对已同步的文档有意义。
    buffers: HashMap<PathBuf, (BufferVersion, Option<i32>)>,
    actions: Vec<LspCodeAction>,
}

impl ActionRequest {
    fn current(&self, editor: &Editor) -> bool {
        editor.active().is_some_and(|doc| {
            doc.path.as_ref() == Some(&self.source)
                && self
                    .buffers
                    .get(&self.source)
                    .is_some_and(|(v, _)| *v == doc.into())
        })
    }
}

impl App {
    pub(in crate::app) fn lsp_quick_fix(&mut self) {
        self.lsp.action_request = None;
        let Some(doc) = self.editor.active() else {
            self.flash(t!("editor-no-open-file"));
            return;
        };
        let Some(spec) = server_spec_for(doc.highlighter.language().id) else {
            self.flash(t!("lsp-unsupported"));
            return;
        };
        let (start_line, start_col) = lsp_position(doc.text(), doc.selection.from());
        let (end_line, end_col) = lsp_position(doc.text(), doc.selection.to());
        let Some((family, source, _, _)) = self.ensure_lsp_for_active(true) else {
            self.flash(t!("lsp-not-installed", server = spec.program));
            return;
        };
        let Some(session) = self.lsp.sessions.get_mut(family) else {
            return;
        };
        let mut buffers = HashMap::new();
        for doc in &self.editor.documents {
            let Some(path) = doc.path.as_deref() else {
                continue;
            };
            if winc_backend::is_remote(path) {
                continue;
            }
            // 不能拿服务器所见的磁盘坐标去修改带未保存改动的非活动文档。
            if doc.shows_text()
                && !doc.is_pending()
                && !doc.is_large()
                && path.to_str().is_some()
                && (doc.is_dirty() || session.opened.contains_key(path))
                && let Some(lang) = server_spec_for(doc.highlighter.language().id)
                && lang.family == family
            {
                session.sync_document(path, lang.lsp_lang, doc);
            }
            let version = session
                .opened
                .get(path)
                .filter(|(_, v)| *v == doc.into())
                .map(|(v, _)| *v);
            buffers.insert(path.to_path_buf(), (doc.into(), version));
        }
        // 已关闭的标签不应继续用服务器里的旧缓冲区计算编辑。
        let closed: Vec<_> = session
            .opened
            .keys()
            .filter(|path| !buffers.contains_key(*path))
            .cloned()
            .collect();
        for path in closed {
            session.opened.remove(&path);
            session.send(build_notification(
                "textDocument/didClose",
                json_obj(vec![(
                    "textDocument",
                    json_obj(vec![("uri", Json::String(protocol::path_to_uri(&path)))]),
                )]),
            ));
        }
        let params = build_code_action_params(&source, start_line, start_col, end_line, end_col);
        let started = SystemTime::now().into();
        let id = session.send_request(
            "textDocument/codeAction",
            PendingKind::CodeAction,
            Some(params),
            None,
        );
        self.lsp.action_request = Some(ActionRequest {
            family,
            id,
            source,
            started,
            buffers,
            actions: Vec::new(),
        });
    }

    pub(super) fn receive_code_actions(&mut self, family: &str, id: u64, result: Option<&Json>) {
        let Some(request) = self.lsp.action_request.as_mut() else {
            return;
        };
        if (request.family, request.id) != (family, id) {
            return;
        }
        let actions = if !request.current(&self.editor) {
            Err(t!("lsp-edit-stale"))
        } else {
            result
                .ok_or_else(|| t!("lsp-request-failed"))
                .and_then(|json| parse_code_actions(json).map_err(|()| t!("lsp-edit-invalid")))
        };
        match actions {
            Ok(actions) if !actions.is_empty() => {
                let items = actions
                    .iter()
                    .enumerate()
                    .map(|(i, act)| CustomPickerItem {
                        title: act.title.clone(),
                        detail: act.kind.clone(),
                        payload: i.to_string(),
                    })
                    .collect();
                request.actions = actions;
                self.open_custom_picker(
                    CustomPickerKind::CodeAction,
                    t!("lsp-code-action-placeholder").to_owned(),
                    items,
                );
            }
            other => {
                self.lsp.action_request = None;
                match other {
                    Err(error) => self.flash(t!("lsp-code-action-failed", error = error)),
                    Ok(_) => self.flash(t!("lsp-code-action-empty")),
                }
            }
        }
    }

    pub(in crate::app) fn apply_lsp_code_action(&mut self, payload: &str) {
        let Some(mut request) = self.lsp.action_request.take() else {
            self.flash(t!("lsp-code-action-failed", error = t!("lsp-edit-stale")));
            return;
        };
        let Some(index) = payload
            .parse::<usize>()
            .ok()
            .filter(|i| *i < request.actions.len())
        else {
            self.flash(t!("lsp-code-action-failed", error = t!("lsp-edit-invalid")));
            return;
        };
        let action = request.actions.swap_remove(index);
        match request.apply(&mut self.editor, action.edits) {
            Ok(true) => {
                self.dismiss_completion();
                self.relayout();
                self.clamp_scroll();
                self.reset_blink();
                self.flash(t!("lsp-code-action-applied", title = action.title));
            }
            Ok(false) => self.flash(t!("lsp-edit-unchanged")),
            Err(error) => self.flash(t!("lsp-code-action-failed", error = error)),
        }
    }
}

impl ActionRequest {
    fn apply(&self, editor: &mut Editor, edits: Vec<LspTextEdit>) -> Result<bool, String> {
        if !self.current(editor) {
            return Err(t!("lsp-edit-stale").into());
        }
        let mut files = BTreeMap::<_, Vec<_>>::new();
        for edit in edits {
            if !edit.path.is_absolute() || winc_backend::is_remote(&edit.path) {
                return Err(t!("lsp-edit-invalid").into());
            }
            files.entry(edit.path.clone()).or_default().push(edit);
            if files.len() > MAX_FILES {
                return Err(t!("lsp-edit-limit").into());
            }
        }
        // 按规范路径合并别名；只在应用时、每条路径查一次，不能在补全热路径做 I/O。
        let mut targets = BTreeMap::<_, Vec<_>>::new();
        for (path, edits) in files {
            let canonical = canonical_path(&path);
            if canonical != path
                && (self.buffers.contains_key(&path)
                    || editor
                        .documents
                        .iter()
                        .any(|d| d.path.as_ref() == Some(&path)))
            {
                return Err(t!("lsp-edit-stale").into());
            }
            targets.entry(canonical).or_default().extend(edits);
        }
        let mut opened = Vec::new();
        let mut plans = Vec::new();
        let mut budget = MAX_READ_BYTES;
        for (path, edits) in targets {
            match self.prepare(editor, &path, edits, &mut opened, &mut budget) {
                Ok((id, changes)) if !changes.is_empty() => plans.push((id, changes)),
                Ok((id, _)) => {
                    if opened.last() == Some(&id) {
                        opened.pop();
                        editor.close_everywhere(id);
                    }
                }
                Err(error) => {
                    for id in opened {
                        editor.close_everywhere(id);
                    }
                    return Err(t!(
                        "workspace-replace-failed-file",
                        name = path.display().to_string(),
                        error = error
                    ));
                }
            }
        }
        // 不让出主线程。所有目标均已按 ID、只读状态和事务大小预检，按文件各记一次撤销。
        let changed = !plans.is_empty();
        for (id, changes) in plans {
            let doc = editor
                .document_mut(id)
                .ok_or_else(|| t!("lsp-edit-stale"))?;
            let before = doc.selection.head;
            let after = winc_core::diff::map_positions(&changes, &[before])[0];
            if !doc.apply_changes(changes, before, after) {
                return Err(doc
                    .readonly_reason()
                    .unwrap_or_else(|| t!("editor-selection-too-large-to-edit"))
                    .into());
            }
        }
        Ok(changed)
    }

    fn prepare(
        &self,
        editor: &mut Editor,
        path: &Path,
        edits: Vec<LspTextEdit>,
        opened: &mut Vec<DocumentId>,
        budget: &mut u64,
    ) -> Result<(DocumentId, Vec<Change>), String> {
        let mut matches = editor
            .documents
            .iter()
            .filter(|doc| doc.path.as_deref() == Some(path));
        let existing = matches.next();
        if matches.next().is_some() {
            return Err(t!("lsp-edit-stale").into());
        }
        let doc = match (self.buffers.get(path), existing) {
            (Some((buffer, version)), Some(doc)) if *buffer == doc.into() => {
                if edits
                    .iter()
                    .any(|e| e.version.is_some() && e.version != *version)
                    || (version.is_none() && doc.is_dirty())
                    || doc.in_conflict()
                {
                    return Err(t!("lsp-edit-stale").into());
                }
                // 从未同步的干净标签必须仍与服务器读取的磁盘版本一致。
                if let Some(reason) = doc.readonly_reason() {
                    return Err(reason.into());
                }
                if fs::metadata(path).is_ok_and(|meta| meta.readonly) {
                    return Err(t!("editor-file-read-only").into());
                }
                if version.is_none() && !doc.can_save_quietly() {
                    return Err(t!("lsp-edit-stale").into());
                }
                doc
            }
            (None, None) => {
                // 没有版本的磁盘目标也只打开为后台标签，绝不在这里写文件。
                let root = editor.root().or_else(|| self.source.parent());
                if !root.is_some_and(|root| path.starts_with(root)) {
                    return Err(t!("lsp-edit-invalid").into());
                }
                let meta = fs::metadata(path).map_err(|e| e.to_string())?;
                if !meta.is_file() {
                    return Err(t!("lsp-edit-invalid").into());
                }
                if meta.readonly {
                    return Err(t!("editor-file-read-only").into());
                }
                if edits.iter().any(|e| e.version.is_some())
                    || meta.modified.is_none_or(|m| m > self.started)
                {
                    return Err(t!("lsp-edit-stale").into());
                }
                if meta.len > MAX_FILE_BYTES || meta.len > *budget {
                    return Err(t!("lsp-edit-limit").into());
                }
                *budget -= meta.len;
                // open_pending 仅对新路径在前台窗格末尾追加标签，不改变前台文档。
                // 即使规范路径在两次查询之间发生变化，也不能把原有标签加入回滚列表。
                let count = editor.documents.len();
                let shown = editor.tab_count();
                let index = editor.open_pending(path);
                if editor.documents.len() == count {
                    // 极端情况下路径重定向到另一个窗格的已有标签，仅撤销 bring 新增的前台视图。
                    if index >= shown {
                        editor.close(index);
                    }
                    return Err(t!("lsp-edit-stale").into());
                }
                opened.push(editor.documents[index].id);
                if editor.documents[index].path.as_deref() != Some(path) {
                    return Err(t!("lsp-edit-stale").into());
                }
                if !editor.load(index) || fs::metadata(path).ok() != Some(meta) {
                    return Err(t!("lsp-edit-stale").into());
                }
                &editor.documents[index]
            }
            _ => return Err(t!("lsp-edit-stale").into()),
        };
        if let Some(reason) = doc.readonly_reason() {
            return Err(reason.into());
        }
        if !doc.edits_text() || doc.is_pending() || doc.is_large() {
            return Err(t!("editor-readonly-unsupported").into());
        }
        Ok((doc.id, text_changes(doc, edits)?))
    }
}

fn text_changes(doc: &Document, edits: Vec<LspTextEdit>) -> Result<Vec<Change>, &'static str> {
    let text = doc.text();
    let invalid = || t!("lsp-edit-invalid");
    let position = |line, col| {
        if line >= text.line_count() {
            return Err(invalid());
        }
        let content = text.line_content(line);
        let slice = content.slice();
        let offset = slice.try_utf16_cu_to_char(col).map_err(|_| invalid())?;
        // ropey 会把代理对中间的位置向前取整，不能用它覆盖相邻字符。
        if slice.char_to_utf16_cu(offset) != col {
            return Err(invalid());
        }
        Ok(text.line_start(line) + offset)
    };
    let mut ranges = Vec::with_capacity(edits.len());
    for edit in edits {
        let start = position(edit.start_line, edit.start_col)?;
        let end = position(edit.end_line, edit.end_col)?;
        if start > end {
            return Err(invalid());
        }
        ranges.push((start, end, edit.new_text));
    }
    // 稳定排序后反向应用，同一位置的多个插入最终仍按服务器给出的顺序排列。
    ranges.sort_by_key(|(start, _, _)| *start);
    if ranges.windows(2).any(|pair| pair[0].1 > pair[1].0) {
        return Err(invalid());
    }
    let mut remaining = EDIT_LIMIT;
    let mut changes = Vec::new();
    for (start, end, inserted) in ranges.into_iter().rev() {
        remaining = remaining
            .checked_sub(text.byte_len(start, end))
            .ok_or_else(|| t!("editor-selection-too-large-to-edit"))?;
        let removed = text.substring(start, end);
        if removed != inserted {
            changes.push(Change {
                start,
                removed,
                inserted,
            });
        }
    }
    Ok(changes)
}
