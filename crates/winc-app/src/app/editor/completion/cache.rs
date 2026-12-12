//! 每个窗口至多一批后台提取。连续输入期间只保留最新的请求，不为每次 revision 排队。

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use ropey::Rope;
use winc_editor::completion::{
    UserSnippet, best_symbol_matches, load_user_snippets, user_snippets_dir,
};
use winc_editor::{Document, DocumentId, Editor, background, symbols};
use winc_syntax::Language;
use winit::window::Window;

/// 活动文件优先，最多再考虑前 12 个标签中的同语言文件。
const MAX_DOCS: usize = 12;
/// 所有缓存未命中的小文件共享一个同步预算，避免首次触发时扫描多篇源码。
const SYNC_BYTES: usize = 8 * 1024;
const SYNC_LINES: usize = 256;
/// 自动输入仅为 512 KiB 以内的文档建立索引；手动请求可搜索完整的普通 Rope。
/// 限制极密的生成文件，避免提取过程中构造数百万个 Symbol；超过上限仍有近邻词和语言候选。
const AUTO_BYTES: usize = 512 * 1024;
const MANUAL_BYTES: usize = winc_editor::LARGE_FILE as usize; // 16 MiB
const MAX_INDEX_LINES: usize = 300_000;
/// 小索引可直接借给前台；大索引只把当前前缀下的最佳匹配交给前台。
const INLINE_SYMBOLS: usize = 512;

/// 全文同步的语言服务也遵守字节预算；磁盘按需读取的文件绝不为一次按键展开全文。
pub(super) fn within_budget(doc: &Document, manual: bool) -> bool {
    let limit = if manual { MANUAL_BYTES } else { AUTO_BYTES };
    doc.text()
        .rope()
        .is_some_and(|r| r.len_bytes() <= limit && r.len_lines() <= MAX_INDEX_LINES)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Source {
    id: DocumentId,
    revision: u64,
    language: &'static str,
}

impl Source {
    fn of(doc: &Document) -> Self {
        Self {
            id: doc.id,
            revision: doc.revision,
            language: doc.highlighter.language().id,
        }
    }
}

struct Index {
    source: Source,
    entries: Vec<(String, String)>,
    /// None 表示完整小索引，任意前缀都可复用。
    prefix: Option<String>,
    /// 普通文件只需后台重新匹配，无需为其他标签每次重扫。大文件仅保留匹配结果。
    symbols: Option<Vec<symbols::Symbol>>,
}

impl Index {
    fn build(
        source: Source,
        rope: &Rope,
        language: &Language,
        prefix: &str,
        cached: Option<Vec<symbols::Symbol>>,
    ) -> Self {
        let symbols = cached.unwrap_or_else(|| symbols::symbols(rope, language));
        if symbols.len() <= INLINE_SYMBOLS {
            let entries = symbols
                .into_iter()
                .map(|s| (s.name, format!("{:?}", s.kind)))
                .collect();
            Self {
                source,
                entries,
                prefix: None,
                symbols: None,
            }
        } else {
            let entries = best_symbol_matches(&symbols, prefix);
            Self {
                source,
                entries,
                prefix: Some(prefix.to_owned()),
                symbols: (rope.len_bytes() <= AUTO_BYTES).then_some(symbols),
            }
        }
    }
}

pub(super) struct Request {
    source: Source,
    caret: usize,
    pub manual: bool,
    pub local_len: usize,
}

impl Request {
    pub fn matches(&self, doc: &Document) -> bool {
        self.source == Source::of(doc)
            && self.caret == doc.selection.head
            && doc.selection.is_empty()
            && !doc.has_cursors()
    }
}

#[derive(Default)]
pub(in crate::app) struct CompletionCache {
    snippets: Option<(&'static str, Vec<UserSnippet>)>,
    indices: Vec<Index>,
    pending: Option<Receiver<Vec<Index>>>,
    waiting: Option<Request>,
    #[cfg(test)]
    pub(super) lsp_requests: usize,
}

impl CompletionCache {
    pub(super) fn cancel(&mut self) {
        self.waiting = None;
    }

    pub(super) fn waiting_mode(&self, doc: &Document) -> Option<bool> {
        self.waiting
            .as_ref()
            .filter(|r| r.matches(doc))
            .map(|r| r.manual)
    }

    pub(super) fn poll(&mut self) -> Option<Request> {
        match self.pending.as_ref()?.try_recv() {
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => {
                self.pending = None;
                self.waiting = None;
                return None;
            }
            Ok(indices) => self.indices.extend(indices),
        }
        self.pending = None;
        self.waiting.take()
    }

    /// 每次使用缓存前按当前打开的文档版本筛选，过期的后台结果也在这里淘汰。
    pub(super) fn prepare(
        &mut self,
        editor: &Editor,
        active: &Document,
        window: Option<&Arc<Window>>,
        prefix: &str,
        manual: bool,
    ) {
        let language = active.highlighter.language();
        if self
            .snippets
            .as_ref()
            .is_none_or(|(id, _)| *id != language.id)
        {
            let snippets = user_snippets_dir()
                .map(|dir| load_user_snippets(&dir, language.id))
                .unwrap_or_default();
            self.snippets = Some((language.id, snippets));
        }
        let mut previous = std::mem::take(&mut self.indices);
        let mut jobs = Vec::new();
        let (mut bytes, mut lines) = (SYNC_BYTES, SYNC_LINES);
        let others = editor
            .documents
            .iter()
            .take(MAX_DOCS)
            .filter(|d| d.id != active.id && d.highlighter.language().id == language.id);
        for doc in std::iter::once(active).chain(others).take(MAX_DOCS) {
            let Some(rope) = doc.text().rope().filter(|_| within_budget(doc, manual)) else {
                continue;
            };
            let source = Source::of(doc);
            let mut cached = None;
            if let Some(i) = previous.iter().position(|index| index.source == source) {
                let index = previous.swap_remove(i);
                if index.prefix.as_deref().is_none_or(|p| p == prefix) {
                    self.indices.push(index);
                    continue;
                }
                cached = index.symbols;
            }
            if rope.len_bytes() <= bytes && rope.len_lines() <= lines {
                bytes -= rope.len_bytes();
                lines -= rope.len_lines();
                self.indices
                    .push(Index::build(source, rope, language, prefix, None));
            } else if self.pending.is_none() {
                jobs.push((source, rope.clone(), cached));
            }
        }
        if !jobs.is_empty() {
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            let window = window.map(Arc::downgrade);
            let prefix = prefix.to_owned();
            background::spawn(move || {
                let indices = jobs
                    .into_iter()
                    .map(|(source, rope, cached)| {
                        Index::build(source, &rope, language, &prefix, cached)
                    })
                    .collect();
                if tx.send(indices).is_ok()
                    && let Some(window) = window.and_then(|w| w.upgrade())
                {
                    window.request_redraw();
                }
            });
        }
    }

    pub(super) fn sources(&self) -> (impl Iterator<Item = &(String, String)>, &[UserSnippet]) {
        let symbols = self.indices.iter().flat_map(|index| &index.entries);
        let snippets = self
            .snippets
            .as_ref()
            .map_or(&[][..], |(_, list)| list.as_slice());
        (symbols, snippets)
    }

    pub(super) fn wait_for_symbols(&mut self, doc: &Document, manual: bool, local_len: usize) {
        self.waiting = self.pending.as_ref().map(|_| Request {
            source: Source::of(doc),
            caret: doc.selection.head,
            manual,
            local_len,
        });
    }
}

#[cfg(test)]
mod tests;
