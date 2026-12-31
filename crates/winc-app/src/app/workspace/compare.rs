//! 比较两个文件：文件树中选中的两个文件、标签与当前标签，或命令行上 `--diff` 给出的文件。
//!
//! 在并排差异标签中打开：左栏是先选中的文件（显示顺序靠前者）、当前标签或命令行上的第一个
//! 文件，右栏是另一个文件。已打开的文本使用文档内容，其余文件在后台读取，结果由
//! [`App::poll_file_compares`] 打开。

use std::path::{Path, PathBuf};
use std::sync::mpsc;

use crate::app::editor::definition::{Place, PlacesKind};
use ropey::Rope;
use winc_editor::diff_view::{DiffSide, DiffView, FilePair};
use winc_editor::encoding::decode_unknown;
use winc_editor::{Document, DocumentId, LARGE_FILE, display_name, looks_binary};
use winc_i18n::t;

use super::*;
use crate::app::NoticeKind;
use crate::app::editor::compare::comparable;
use crate::app::input::context_menu::{MenuCommand, MenuEntry, MenuTarget, menu_below};
use crate::cli::Diff;

/// 比较的来源，决定如何处理结果（见 [`App::poll_file_compares`]）。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    /// 文件树中选中的两个文件：内容相同或读取失败时只显示提示。
    Tree,
    /// 命令行上的 `--diff`：明确要求比较，内容相同时同样打开标签；结果计入 `--wait` 的等待。
    CommandLine,
}

/// 后台比较完成的结果。
struct Compared {
    origin: Origin,
    /// 两侧的名字：文件名，或未命名文档的名字。
    names: [String; 2],
    /// 两个文件的差异，或无法比较的原因。
    view: Result<DiffView, String>,
}

/// 两个文件的比较的后台结果通道：发送端交给工作线程，接收端由界面线程轮询。
pub(crate) struct FileCompares {
    results: (mpsc::Sender<Compared>, mpsc::Receiver<Compared>),
    /// 关闭源文档后重新读取的文本。
    pub(in crate::app) closed: (
        mpsc::Sender<crate::app::diff::ClosedCompareSide>,
        mpsc::Receiver<crate::app::diff::ClosedCompareSide>,
    ),
    /// 比较标签中复制改动的状态。
    pub(in crate::app) transfers: crate::app::diff::Transfers,
}

impl Default for FileCompares {
    fn default() -> Self {
        Self {
            results: mpsc::channel(),
            closed: mpsc::channel(),
            transfers: Default::default(),
        }
    }
}

/// 返回 `path` 的文本内容用于比较；文件过大、是二进制文件或读取失败时返回提示文字。
///
/// 耗时与文件大小成正比；`path` 是虚拟路径时等待远端的应答，应在后台线程调用。
pub(in crate::app) fn read_for_compare(
    path: &Path,
    access: Option<&winc_backend::fs::FileAccess<'_>>,
) -> Result<String, String> {
    let name = display_name(path);
    let bytes = match access {
        Some(access) => access.transfer(path, None),
        None => {
            if winc_backend::fs::metadata(path).is_ok_and(|m| m.len > LARGE_FILE) {
                return Err(t!("workspace-compare-too-large", name = name));
            }
            winc_backend::fs::read(path)
        }
    }
    .map_err(|e| {
        if e.kind() == std::io::ErrorKind::FileTooLarge {
            return t!("workspace-compare-too-large", name = &*name);
        }
        t!(
            "workspace-compare-read-failed",
            name = &*name,
            error = e.to_string()
        )
    })?;
    if bytes.len() as u64 > LARGE_FILE {
        return Err(t!("workspace-compare-too-large", name = name));
    }
    if looks_binary(&bytes) {
        return Err(t!("workspace-compare-binary", name = name));
    }
    Ok(decode_unknown(&bytes).0)
}

/// 已打开的文档：（标识，版本号），以及它的内容。
pub(in crate::app) type OpenedText = ((DocumentId, u64), Rope);

/// 比较两侧文件，在读取之间及计算差异前检查请求是否已取消。
///
/// # Errors
///
/// 读取失败时返回说明，请求已取消时返回空串。
pub(in crate::app) fn compare_view_cancellable(
    paths: [PathBuf; 2],
    titles: [String; 2],
    opened: [Option<OpenedText>; 2],
    access: Option<&winc_backend::fs::FileAccess<'_>>,
    indent_heuristic: bool,
) -> Result<DiffView, String> {
    let cancelled = || access.is_some_and(|access| (access.cancelled)());
    let versions = opened
        .each_ref()
        .map(|o| o.as_ref().map(|(version, _)| *version));
    let read = |opened: Option<OpenedText>, path: &Path| match opened {
        Some((_, text)) => Ok(text),
        None => read_for_compare(path, access).map(Rope::from),
    };
    let [old, new] = opened;
    let old = read(old, &paths[0])?;
    if cancelled() {
        return Err(String::new());
    }
    let new = read(new, &paths[1])?;
    if cancelled() {
        return Err(String::new());
    }
    let language = winc_editor::file_language(&paths[1]);
    let mut view = compare_texts(titles, [old, new], language, indent_heuristic);
    if paths[0] != paths[1] {
        view.file_pair = Some(FilePair { paths, versions });
    } else {
        let [_, right] = paths;
        view.snapshot_path = Some(right);
    }
    Ok(view)
}

/// 已打开的文档直接使用文本快照，保留未保存的修改。
fn compare_texts(
    [left, right]: [String; 2],
    [old, new]: [Rope; 2],
    language: &'static winc_syntax::Language,
    indent_heuristic: bool,
) -> DiffView {
    DiffView::new_with(
        DiffSide::from_rope(left, old, None, language),
        DiffSide::from_rope(right, new, None, language),
        indent_heuristic,
    )
}

/// 返回两侧名字为 `names` 的比较标签的标题，形式为「左 ↔ 右」。
pub(in crate::app) fn title_of([left, right]: &[String; 2]) -> String {
    format!("{left} ↔ {right}")
}

/// 标签比较只使用已读入的全文。按需读取的大文件没有可供比较的快照。
fn comparable_tab(doc: &Document) -> bool {
    comparable(doc) && doc.text().rope().is_some()
}

/// 只有一个候选时直接用它，否则只认唯一同名的文件。未命名标签的显示名称不参与匹配。
fn comparison_base(doc: &Document, others: &[&Document]) -> Option<DocumentId> {
    if let [base] = others {
        return Some(base.id);
    }
    let name = doc.path.as_deref()?.file_name()?;
    let mut matches = others
        .iter()
        .filter(|other| other.path.as_deref().and_then(Path::file_name) == Some(name));
    let first = matches.next()?;
    matches.next().is_none().then_some(first.id)
}

impl App {
    /// 在后台比较文件 `left` 与 `right`，结果由 [`App::poll_file_compares`] 打开。
    ///
    /// 两个文件可以在远端主机上：读取经连接进行，界面线程不等待。
    pub(in crate::app) fn compare_files(
        &mut self,
        left: impl Into<PathBuf>,
        right: impl Into<PathBuf>,
    ) {
        let pair = (left.into(), right.into());
        self.compare_in_background(Origin::Tree, vec![pair]);
    }

    /// 右键菜单优先比较选中的两个标签；否则列出与当前标签、与其他标签比较的选项。
    pub(in crate::app) fn compare_tab_entries(
        &self,
        doc: &Document,
        targets: &[usize],
    ) -> Vec<MenuEntry> {
        let docs = self.editor.tabs();
        if docs.len() < 2 || !comparable_tab(doc) {
            return Vec::new();
        }
        if let &[left, right] = targets
            && targets.iter().all(|&i| comparable_tab(&docs[i]))
        {
            let pair = [docs[left].id, docs[right].id];
            let command = MenuCommand::CompareSelectedTabs(pair);
            return vec![MenuEntry::Separator, MenuEntry::Item(command, true)];
        }
        let active = self.editor.active().filter(|d| comparable_tab(d));
        let others = Self::other_tab_entries(self.other_comparable_tabs(doc.id).map(|d| d.id));
        if active.is_none() && others.is_empty() {
            return Vec::new();
        }
        let mut entries = vec![MenuEntry::Separator];
        if let Some(active) = active {
            entries.push(MenuEntry::Item(
                MenuCommand::CompareWithActive(active.id),
                active.id != doc.id,
            ));
        }
        if !others.is_empty() {
            entries.push(MenuEntry::Submenu(
                t!("menu-compare-with-other-tab").to_owned(),
                others,
            ));
        }
        entries
    }

    /// 前台窗格中除菜单所在的标签和当前标签外，能参与比较的标签。
    fn other_comparable_tabs(&self, id: DocumentId) -> impl Iterator<Item = &Document> {
        let active = self.editor.active().map(|doc| doc.id);
        self.editor
            .tabs()
            .iter()
            .filter(move |doc| doc.id != id && Some(doc.id) != active && comparable_tab(doc))
    }

    /// 标签菜单和「比较已打开的标签」命令共用的候选项。
    pub(in crate::app) fn other_tab_entries(
        ids: impl Iterator<Item = DocumentId>,
    ) -> Vec<MenuEntry> {
        ids.map(|id| MenuEntry::Item(MenuCommand::CompareWithTab(id), true))
            .collect()
    }

    /// 选中两个标签时按显示顺序比较，选中更多时从选区内选择左栏。单选时才自动查找同名文件。
    pub(in crate::app) fn compare_open_tabs(&mut self) {
        if !self.active_comparable() {
            return;
        }
        let selection = self.tab_selection();
        if let &[left, right] = selection.as_slice() {
            return self.compare_tabs([left, right]);
        }
        let Some(doc) = self.editor.active() else {
            return;
        };
        let id = doc.id;
        let single = selection.len() == 1;
        let others: Vec<_> = self
            .other_comparable_tabs(id)
            .filter(|other| single || selection.contains(&other.id))
            .collect();
        if others.is_empty() {
            return self.flash(t!("editor-compare-no-other-tab"));
        }
        if single && let Some(base) = comparison_base(doc, &others) {
            return self.compare_tabs([base, id]);
        }
        let tab = self
            .hits
            .tabs
            .iter()
            .find(|hit| Some(hit.index) == self.editor.active);
        let anchor = tab.map_or(self.layout.tabs, |hit| hit.tab);
        let candidates = others.into_iter().map(|doc| doc.id).collect();
        self.open_context_menu(MenuTarget::CompareTabs(id, candidates), menu_below(anchor));
    }

    /// 按文档标识找回两侧标签，菜单打开后已关闭或移出前台窗格的标签不再参与比较。
    ///
    /// 都有路径时同 [`App::compare_files`]：已打开的文档用其内容，随编辑重新比较。有一侧未命名
    /// 时比较发起时的两份快照，与同剪贴板比较未命名的文档相同。
    pub(in crate::app) fn compare_tabs(&mut self, pair: [DocumentId; 2]) {
        let [Some(left), Some(right)] =
            pair.map(|id| self.editor.tabs().iter().find(|d| d.id == id))
        else {
            return;
        };
        if left.id == right.id || ![left, right].into_iter().all(comparable) {
            return self.flash(t!("editor-compare-invalid-tabs"));
        }
        let [Some(old), Some(new)] = [left, right].map(|doc| doc.text().rope()) else {
            return self.flash(t!("editor-large-cannot-compare"));
        };
        let names = [left, right].map(|doc| doc.name().into_owned());
        // 重新解析路径可能跟随外部替换的符号链接，比较到另一份文档。
        let (titles, pair) = match (&left.path, &right.path) {
            (Some(a), Some(b)) => {
                let pair = FilePair {
                    paths: [a.clone(), b.clone()],
                    versions: [left, right].map(|doc| Some((doc.id, doc.revision))),
                };
                (self.compare_titles(a, b), Some(pair))
            }
            _ => (names.clone(), None),
        };
        let texts = [old.clone(), new.clone()];
        let language = right.highlighter.language();
        let sender = self.disk.compares.results.0.clone();
        let indent_heuristic = self.editor.diff_indent_heuristic;
        self.spawn_then(UserEvent::FilesCompared, move || {
            let mut view = compare_texts(titles, texts, language, indent_heuristic);
            view.file_pair = pair;
            let origin = Origin::Tree;
            let _ = sender.send(Compared {
                origin,
                names,
                view: Ok(view),
            });
        });
    }

    /// 在后台比较命令行上要比较的各对文件 `diffs`，每对一个并排差异标签（见
    /// [`App::poll_file_compares`]）。
    ///
    /// 命令行上明确要求比较：内容相同时同样打开标签，另作提示；读取失败时说明原因，不打开该对的
    /// 标签。`--wait` 等待各对的结果（见 [`App::start_one_off`]）。
    pub(crate) fn open_diffs(&mut self, diffs: &[Diff]) {
        let pairs = diffs.iter().map(|d| (d.left.clone(), d.right.clone()));
        self.compare_in_background(Origin::CommandLine, pairs.collect());
    }

    /// 在一个后台任务中依次比较 `pairs` 中的各对文件，结果按 `pairs` 的顺序送回。
    fn compare_in_background(&mut self, origin: Origin, pairs: Vec<(PathBuf, PathBuf)>) {
        if pairs.is_empty() {
            return;
        }
        let titled: Vec<_> = (pairs.into_iter())
            .map(|(left, right)| {
                let titles = self.compare_titles(&left, &right);
                let paths = [&left, &right].map(|path| self.editor.document_path(path));
                let opened = paths.each_ref().map(|path| {
                    let doc = self.file_compare_document(path)?;
                    Some(((doc.id, doc.revision), doc.text().rope()?.clone()))
                });
                (left, right, titles, paths, opened)
            })
            .collect();
        let sender = self.disk.compares.results.0.clone();
        let indent_heuristic = self.editor.diff_indent_heuristic;
        self.spawn_then(UserEvent::FilesCompared, move || {
            for (left, right, titles, paths, opened) in titled {
                let view = compare_view_cancellable(paths, titles, opened, None, indent_heuristic);
                let names = [&left, &right].map(|path| display_name(path).into_owned());
                let compared = Compared {
                    origin,
                    names,
                    view,
                };
                if sender.send(compared).is_err() {
                    return;
                }
            }
        });
    }

    /// 收下后台比较好的两个文件，在并排差异标签中打开。
    ///
    /// 文件树中的两个文件内容相同或读取失败时只显示提示，不打开标签；命令行上的 `--diff` 内容
    /// 相同时同样打开标签，另作提示，读取失败时说明原因。
    pub(in crate::app) fn poll_file_compares(&mut self) {
        self.poll_closed_compare_sides();
        while let Ok(compared) = self.disk.compares.results.1.try_recv() {
            let Compared {
                origin,
                names,
                view,
            } = compared;
            let tree = origin == Origin::Tree;
            let opened = match view {
                Ok(view) if tree && view.is_identical() => {
                    self.flash(identical(&names));
                    None
                }
                Ok(view) => {
                    let same = view.is_identical();
                    let index = self.show_compare(&title_of(&names), view);
                    if same {
                        self.flash(identical(&names));
                    }
                    Some(self.editor.documents[index].id)
                }
                Err(e) if tree => {
                    self.flash(e);
                    None
                }
                Err(e) => {
                    self.notify(NoticeKind::Warning, e);
                    None
                }
            };
            if !tree {
                self.diff_resolved(opened);
            }
        }
    }

    /// 返回比较 `left` 与 `right` 时两栏的标题：相对于打开的目录的路径，目录外的文件为完整路径。
    fn compare_titles(&self, left: &Path, right: &Path) -> [String; 2] {
        [left, right].map(|path| {
            self.relative_path(path)
                .unwrap_or_else(|| path.to_string_lossy().into_owned())
        })
    }
}

/// 返回两侧名字为 `names` 的内容相同的提示。
fn identical([left, right]: &[String; 2]) -> String {
    t!("workspace-compare-identical", left = left, right = right).to_owned()
}

/// 目录对比跳过的目录名：版本管理、依赖与构建产物不会有人想比较。
const SKIPPED_DIRS: [&str; 6] = [
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    "__pycache__",
];

/// 目录对比的差异项：打开用的路径（只有一侧存在时另一侧是 `None`）、相对路径和状态的显示
/// 文字。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FolderDiffEntry {
    pub left: Option<PathBuf>,
    pub right: Option<PathBuf>,
    pub relative: String,
    pub state: String,
}

/// 递归收集 `dir` 下（相对 `base`）全部文件的路径，跳过 [`SKIPPED_DIRS`] 中的目录；文件数
/// 超出 `budget` 时提前停止（`truncated` 置真）。
fn collect_files(
    dir: &Path,
    base: &Path,
    out: &mut Vec<PathBuf>,
    budget: usize,
    truncated: &mut bool,
) {
    let Ok(items) = winc_backend::fs::read_dir(dir) else {
        return;
    };
    for item in items.filter_map(|item| item.ok()).map(|item| item.path()) {
        if out.len() >= budget {
            *truncated = true;
            return;
        }
        let name = item
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();
        if winc_backend::fs::is_dir(&item) {
            if SKIPPED_DIRS.contains(&name.as_str()) {
                continue;
            }
            collect_files(&item, base, out, budget, truncated);
            if *truncated {
                return;
            }
        } else if winc_backend::fs::is_file(&item) {
            out.push(item.strip_prefix(base).map(PathBuf::from).unwrap_or(item));
        }
    }
}

/// 两个文件的内容是否一致：大小不同直接算不同；大小相同再逐字节比较。
fn contents_equal(a: &Path, b: &Path) -> bool {
    let (Ok(meta_a), Ok(meta_b)) = (winc_backend::fs::metadata(a), winc_backend::fs::metadata(b))
    else {
        return false;
    };
    if meta_a.len != meta_b.len {
        return false;
    }
    let (Ok(a), Ok(b)) = (winc_backend::fs::read(a), winc_backend::fs::read(b)) else {
        return false;
    };
    a == b
}

/// 比较目录 `left` 与 `right`，返回两边合并的差异项（内容相同的不列），相对路径按各自的根
/// 目录计算；文件数超过 [`FOLDER_DIFF_BUDGET`] 时只比较靠前的一部分并在状态栏说明。
fn relative_name(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub(crate) fn diff_folders(left: &Path, right: &Path) -> Vec<FolderDiffEntry> {
    const BUDGET: usize = 3000;
    let (mut left_files, mut right_files) = (Vec::new(), Vec::new());
    let (mut left_cut, mut right_cut) = (false, false);
    collect_files(left, left, &mut left_files, BUDGET, &mut left_cut);
    collect_files(right, right, &mut right_files, BUDGET, &mut right_cut);
    left_files.sort();
    right_files.sort();

    let state_only_left = t!("workspace-folderdiff-left").to_owned();
    let state_only_right = t!("workspace-folderdiff-right").to_owned();
    let state_changed = t!("workspace-folderdiff-changed").to_owned();
    let mut diffs = Vec::new();
    let (mut a, mut b) = (0, 0);
    while a < left_files.len() || b < right_files.len() {
        let order = match (left_files.get(a), right_files.get(b)) {
            (Some(l), Some(r)) => l.cmp(r),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => break,
        };
        match order {
            std::cmp::Ordering::Less => {
                let relative = relative_name(&left_files[a]);
                diffs.push(FolderDiffEntry {
                    left: Some(left.join(&left_files[a])),
                    right: None,
                    relative: relative.clone(),
                    state: state_only_left.clone(),
                });
                a += 1;
            }
            std::cmp::Ordering::Greater => {
                let relative = relative_name(&right_files[b]);
                diffs.push(FolderDiffEntry {
                    left: None,
                    right: Some(right.join(&right_files[b])),
                    relative: relative.clone(),
                    state: state_only_right.clone(),
                });
                b += 1;
            }
            std::cmp::Ordering::Equal => {
                let relative = relative_name(&left_files[a]);
                if !contents_equal(&left.join(&left_files[a]), &right.join(&right_files[b])) {
                    diffs.push(FolderDiffEntry {
                        left: Some(left.join(&left_files[a])),
                        right: Some(right.join(&right_files[b])),
                        relative: relative.clone(),
                        state: state_changed.clone(),
                    });
                }
                a += 1;
                b += 1;
            }
        }
    }
    let _ = (left_cut, right_cut);
    diffs
}

impl App {
    /// 比较目录树中选中的两个目录：浮窗列出两边合并的差异文件，选中一项打开对应的文件对比
    /// （两边都有的）或该文件本身（只有一边有的）。
    pub(in crate::app) fn compare_folders(&mut self, left: PathBuf, right: PathBuf) {
        // 相互嵌套的两个目录没有可解释的差异。
        if left.starts_with(&right) || right.starts_with(&left) {
            self.flash(t!("workspace-folderdiff-nested"));
            return;
        }
        let diffs = diff_folders(&left, &right);
        if diffs.is_empty() {
            self.flash(t!("workspace-folders-identical"));
            return;
        }
        let pairs: Vec<(Option<PathBuf>, Option<PathBuf>)> = diffs
            .iter()
            .map(|entry| (entry.left.clone(), entry.right.clone()))
            .collect();
        let items: Vec<Place> = diffs
            .iter()
            .map(|entry| Place {
                path: entry
                    .left
                    .clone()
                    .or(entry.right.clone())
                    .unwrap_or_default(),
                relative: entry.relative.clone(),
                line: 0,
                col: None,
                preview: entry.state.clone(),
                protocol_range: None,
                marks: Vec::new(),
            })
            .collect();
        self.overlays.picker.compare_pairs = Some(pairs);
        self.show_places(PlacesKind::FolderDiff, String::new(), items);
        self.request_redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 建一棵两边有来有往的目录树：a.txt 相同，b.txt 不同，c.rs 只在左，d.rs 只在右。
    fn sample(left: &Path, right: &Path) {
        for (base, seed) in [(left, "l"), (right, "r")] {
            std::fs::create_dir_all(base.join("nested")).unwrap();
            std::fs::write(base.join("a.txt"), "相同\n").unwrap();
            std::fs::write(base.join("b.txt"), format!("内容 {seed}\n")).unwrap();
            std::fs::write(base.join("nested/e.txt"), format!("{seed}\n")).unwrap();
            if base == left {
                std::fs::write(base.join("c.rs"), "// c\n").unwrap();
            } else {
                std::fs::write(base.join("d.rs"), "// d\n").unwrap();
            }
        }
    }

    #[test]
    fn diff_folders_lists_only_the_differences() {
        let base = std::env::temp_dir().join("winc-folderdiff-test");
        let _ = std::fs::remove_dir_all(&base);
        let (left, right) = (base.join("a"), base.join("b"));
        sample(&left, &right);
        let diffs = diff_folders(&left, &right);
        // a.txt 相同不列；b.txt、nested/e.txt 不同；c.rs 仅左；d.rs 仅右。
        assert_eq!(diffs.len(), 4, "{diffs:?}");
        let find = |relative: &str| diffs.iter().find(|d| d.relative == relative).unwrap();
        assert!(find("b.txt").left.is_some() && find("b.txt").right.is_some());
        assert!(find("nested/e.txt").left.is_some() && find("nested/e.txt").right.is_some());
        assert!(find("c.rs").right.is_none(), "仅左侧的没有右路径");
        assert!(find("d.rs").left.is_none(), "仅右侧的没有左路径");
        let _ = std::fs::remove_dir_all(&base);
    }
}
