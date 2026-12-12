//! 命令：显示名、英文名、分组、所属模块、能否在差异和终端里执行，以及是否在命令面板中列出。

use super::*;

/// 可以用快捷键或命令面板执行的命令。
///
/// 变体按所属分组（[`Group`]）依次排列；各命令的显示名见 [`Action::title`] 和 [`Action::english`]。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    ShowCommands,
    QuickOpen,
    GoToSymbol,
    GoToWorkspaceSymbol,
    GoToLine,
    GoToDefinition,
    FindReferences,
    RenameSymbol,
    TriggerSuggest,
    CheckProblems,
    NextProblem,
    PreviousProblem,
    ListTodos,
    CancelExternalTasks,
    GoBack,
    GoForward,
    Settings,
    ReleaseNotes,
    KeyboardShortcuts,
    RecordKeys,

    NewFile,
    NewWindow,
    OpenFile,
    OpenFolder,
    /// 把一个目录加为窗口的附加目录。
    AddFolder,
    RemoteConnect,
    RemoteDisconnect,
    OpenRecent,
    Save,
    SaveAs,
    CloseTab,
    CloseOtherTabs,
    CloseTabsToRight,
    CloseTabsToLeft,
    CloseSavedTabs,
    CloseAllTabs,
    TogglePinTab,
    ReopenClosed,
    NextTab,
    PreviousTab,
    SplitRight,
    SplitDown,
    MoveToSplitRight,
    MoveToSplitDown,
    Unsplit,
    NextPane,
    PreviousPane,
    CloseFolder,
    CloseWindow,
    CopyPath,
    CopyRelativePath,
    CopyReference,
    CopyAbsoluteReference,
    RevealInFinder,
    CopyActivePath,
    CopyKeyPath,
    RevealActiveFile,
    OpenInTerminal,
    ConfigureArthasOss,
    ArthasHotSwapErda,
    ArthasHotSwapSession,
    ArthasDecompile,
    ArthasDecompileMethod,
    ArthasClassLoader,
    ArthasWatch,
    ArthasTrace,
    Quit,

    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    ToggleComment,
    /// 可编辑的 Markdown 预览中切换粗体（`**`）。
    MarkdownBold,
    /// 可编辑的 Markdown 预览中切换斜体（`*`）。
    MarkdownItalic,
    /// 可编辑的 Markdown 预览中切换行内代码（`` ` ``）。
    MarkdownCode,
    /// 可编辑的 Markdown 预览中切换删除线（`~~`）。
    MarkdownStrikethrough,
    /// 可编辑的 Markdown 预览中切换高亮（`==`）。
    MarkdownHighlight,
    DeleteLine,
    DeleteAllLeft,
    IndentLines,
    OutdentLines,
    MoveLinesUp,
    MoveLinesDown,
    CopyLinesUp,
    CopyLinesDown,
    JoinLines,
    ExpandSelection,
    ShrinkSelection,
    AddCursorAbove,
    AddCursorBelow,
    AddNextOccurrence,
    SkipToNextOccurrence,
    SelectAllOccurrences,
    RemoveSecondaryCursors,
    AddCursorsToLineEnds,
    CursorUndo,
    CursorRedo,
    ColumnSelectUp,
    ColumnSelectDown,
    ColumnSelectLeft,
    ColumnSelectRight,
    JumpToBracket,
    TransformToUppercase,
    TransformToLowercase,
    TransformToTitlecase,
    FormatJson,
    MinifyJson,
    EscapeJson,
    UnescapeJson,
    Base64Encode,
    Base64Decode,
    UrlEncode,
    UrlDecode,
    ConvertTimestamp,
    DeduplicateLines,
    DecodeJwt,
    YamlToJson,
    JsonToYaml,
    PropertiesToYaml,
    YamlToProperties,
    InsertUuid,
    InsertTimestamp,
    HashMd5,
    HashSha256,
    ToCamelCase,
    ToSnakeCase,
    ToPascalCase,
    ToKebabCase,
    CompareWithClipboard,
    ClipboardHistory,
    CopyAsMarkdown,
    CopyAiContext,
    RunHttpRequest,
    CopyHttpAsCurl,
    ImportCurlToHttp,
    SelectHttpEnvironment,
    RunSqlQuery,
    LspHover,
    LspQuickFix,
    LspRestart,
    RunUserScript,
    ReloadUserScripts,
    OpenScriptsFolder,
    SortLinesAscending,
    SortLinesDescending,
    TrimTrailingWhitespace,
    IndentUsingSpaces,
    IndentUsingTabs,
    ConvertIndentationToSpaces,
    ConvertIndentationToTabs,
    DetectIndentation,
    ChangeEndOfLine,
    ChangeLanguageMode,
    Fold,
    Unfold,
    ToggleFold,
    FoldRecursively,
    UnfoldRecursively,
    FoldAll,
    UnfoldAll,
    FoldLevel1,
    FoldLevel2,
    FoldLevel3,
    FoldLevel4,
    FoldLevel5,
    FoldLevel6,
    FoldLevel7,
    ToggleBookmark,
    NextBookmark,
    PreviousBookmark,
    ListBookmarks,
    ClearBookmarks,
    Format,
    FormatSelection,
    Fix,

    Find,
    Replace,
    FindNext,
    FindPrevious,
    HighlightWord,
    ClearWordHighlights,
    ReplaceOne,
    ReplaceAll,
    SelectAllMatches,
    ToggleCase,
    ToggleWord,
    ToggleRegex,
    FilterLines,
    FindInFiles,
    OpenSearchInEditor,
    ReplaceInFiles,
    ReplaceAllInFiles,
    NextResult,
    PreviousResult,

    RenameFile,
    DeleteFile,
    DeleteFilePermanently,
    OpenSelected,
    PreviewSelected,
    FindInFolder,

    ToggleSidebar,
    FocusSidebar,
    ShowFiles,
    ShowOutline,
    IncreaseFontSize,
    DecreaseFontSize,
    ResetFontSize,
    ZoomIn,
    ZoomOut,
    ResetZoom,
    ThemeAuto,
    ThemeLight,
    ThemeDark,
    ToggleStickyScroll,
    /// 开启或关闭 Vim 模式。
    ToggleVimMode,
    ToggleWordWrap,
    /// 显示或隐藏编辑区右侧的缩略图。
    ToggleMinimap,
    /// 显示或隐藏行号。
    ToggleLineNumbers,
    /// 显示或隐藏状态栏。
    ToggleStatusBar,
    ToggleZenMode,
    ToggleLogTail,
    /// 全部显示或不显示空白符。
    ToggleWhitespace,
    TogglePreview,
    /// 把当前标签设为只读或恢复为可以编辑。
    ToggleReadOnly,
    /// 把窗口里的全部标签设为只读或恢复。
    ToggleReadOnlyAll,
    NextDifference,
    PreviousDifference,
    /// 差异里的下一个文件。
    NextDiffFile,
    /// 差异里的上一个文件。
    PreviousDiffFile,
    /// 切换差异的单栏显示和并排显示。
    ToggleDiffLayout,
    GitShowChanges,
    /// 更改列表：显示选中文件的差异，焦点移到差异上。
    ChangesShowDiff,
    /// 更改列表：在编辑区打开选中的文件。
    ChangesOpenSource,
    /// 更改列表：回滚选中的文件（先确认）。
    ChangesRollback,
    GitShowLog,
    GitGoToRevision,
    /// 在只读标签中打开 Git 操作的输出。
    GitShowOutput,
    /// 克隆仓库。
    GitClone,
    /// 在当前目录中初始化仓库。
    GitInit,
    /// 打开提交视图并展开位置选择器。
    GitSwitchRepository,
    GitSwitchWorktree,
    GitNewWorktree,
    /// 展开分支选择器（提交视图里从分支行，否则从状态栏）。
    GitSwitchBranch,
    /// 打开新建分支的对话框（从当前分支）。
    GitNewBranch,
    /// 获取远程仓库的更新。
    GitFetch,
    /// 拉取当前分支的上游。
    GitPull,
    /// 拉取当前分支的上游并变基。
    GitPullRebase,
    /// 推送当前分支（没有上游时推上去并设为上游）。
    GitPush,
    /// 和上游同步：先拉取再推送。
    GitSync,
    /// 储藏工作区里的更改（输入说明）。
    GitStash,
    /// 把全部更改加入暂存区，未跟踪的文件除外。
    GitStageAll,
    /// 把暂存区中的全部内容移出暂存区。
    GitUnstageAll,
    /// 把当前文件的更改加入暂存区。
    GitStageFile,
    /// 暂存差异视图中光标处的更改块。
    GitStageHunk,
    /// 取消暂存差异视图中光标处的更改块。
    GitUnstageHunk,
    GitFileHistory,
    /// 当前文件中选中的几行的历史。
    GitSelectionHistory,
    GitCopyPermalink,
    GitBlame,
    ToggleInlineBlame,
    ShowCommit,
    GitRevertChange,
    ToggleTerminal,
    /// 显示或隐藏终端面板，与焦点位置无关。
    ToggleTerminalPanel,
    /// 启用终端模块；模块关闭时列出，使内置终端可以从命令面板找到。
    EnableTerminal,
    /// 运行当前选中的配置；运行中时重新运行。
    RunConfiguration,
    /// 停止当前选中的配置。
    StopConfiguration,
    /// 打开运行配置文件。
    EditRunConfigurations,
    ClearTerminal,
    NewTerminal,
    CloseTerminal,
    NextTerminal,
    PreviousTerminal,
    SplitTerminal,
    NextTerminalPane,
    PreviousTerminalPane,
    FocusTerminal1,
    FocusTerminal2,
    FocusTerminal3,
    FocusTerminal4,
    FocusTerminal5,
    FocusTerminal6,
    FocusTerminal7,
    FocusTerminal8,
    FocusTerminal9,
    FindInTerminal,
    MaximizeTerminal,
    /// 把终端翻到回滚缓冲的最上面。
    ScrollTerminalTop,
    /// 把终端翻回最新的输出。
    ScrollTerminalBottom,
    ToggleTerminalPosition,
    InstallShellCommand,
    UninstallShellCommand,
    RenameTerminal,
    PreviousCommand,
    NextCommand,
    TerminalCommandHistory,
    FoldOutput,
    UnfoldOutput,
    NextError,
    PreviousError,
    SendToTerminal,
    SendContextToTerminal,
}

/// 可选模块。
///
/// 属于模块的命令只在模块开着时出现在命令面板里、响应快捷键。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Module {
    /// Git 模块。
    Git,
    /// 终端模块。
    Terminal,
    /// 远程模块。
    Remote,
}

impl Action {
    /// 按显示顺序聚焦第 1 至第 9 个终端的命令，供数字键绑定和编号查询共用。
    pub const TERMINAL_FOCUS: [Self; 9] = [
        Self::FocusTerminal1,
        Self::FocusTerminal2,
        Self::FocusTerminal3,
        Self::FocusTerminal4,
        Self::FocusTerminal5,
        Self::FocusTerminal6,
        Self::FocusTerminal7,
        Self::FocusTerminal8,
        Self::FocusTerminal9,
    ];

    /// 返回终端聚焦命令的标签下标（从 0 起），其他命令返回 `None`。
    pub fn terminal_index(self) -> Option<usize> {
        Self::TERMINAL_FOCUS
            .iter()
            .position(|action| *action == self)
    }

    /// 返回命令所属的分组。
    pub fn group(self) -> Group {
        use Action::*;
        match self {
            ShowCommands
            | QuickOpen
            | GoToSymbol
            | GoToWorkspaceSymbol
            | GoToLine
            | GoToDefinition
            | FindReferences
            | RenameSymbol
            | TriggerSuggest
            | CheckProblems
            | NextProblem
            | PreviousProblem
            | ListTodos
            | CancelExternalTasks
            | GoBack
            | GoForward
            | Settings
            | ReleaseNotes
            | KeyboardShortcuts
            | RecordKeys
            | InstallShellCommand
            | UninstallShellCommand
            | ConfigureArthasOss
            | ArthasHotSwapErda
            | ArthasHotSwapSession
            | ArthasDecompile
            | ArthasDecompileMethod
            | ArthasClassLoader
            | ArthasWatch
            | ArthasTrace => Group::General,
            NewFile | OpenFile | OpenFolder | AddFolder | RemoteConnect | RemoteDisconnect
            | Save | SaveAs | CloseTab | CloseOtherTabs | CloseTabsToRight | CloseTabsToLeft
            | CloseSavedTabs | CloseAllTabs | TogglePinTab | ReopenClosed | NextTab
            | PreviousTab | CloseFolder | CloseWindow | CopyPath | CopyRelativePath
            | RevealInFinder | CopyActivePath | CopyKeyPath | RevealActiveFile | OpenInTerminal
            | Quit => Group::File,
            NewWindow | OpenRecent | CopyReference | CopyAbsoluteReference => Group::File,
            Undo
            | Redo
            | Cut
            | Copy
            | Paste
            | SelectAll
            | ToggleComment
            | MarkdownBold
            | MarkdownItalic
            | MarkdownCode
            | MarkdownStrikethrough
            | MarkdownHighlight
            | DeleteLine
            | DeleteAllLeft
            | IndentLines
            | OutdentLines
            | MoveLinesUp
            | MoveLinesDown
            | CopyLinesUp
            | CopyLinesDown
            | JoinLines
            | ExpandSelection
            | ShrinkSelection
            | AddCursorAbove
            | AddCursorBelow
            | AddNextOccurrence
            | SkipToNextOccurrence
            | SelectAllOccurrences
            | RemoveSecondaryCursors
            | AddCursorsToLineEnds
            | CursorUndo
            | CursorRedo
            | ColumnSelectUp
            | ColumnSelectDown
            | ColumnSelectLeft
            | ColumnSelectRight
            | JumpToBracket
            | TransformToUppercase
            | TransformToLowercase
            | TransformToTitlecase
            | FormatJson
            | MinifyJson
            | EscapeJson
            | UnescapeJson
            | Base64Encode
            | Base64Decode
            | UrlEncode
            | UrlDecode
            | ConvertTimestamp
            | DeduplicateLines
            | DecodeJwt
            | YamlToJson
            | JsonToYaml
            | PropertiesToYaml
            | YamlToProperties
            | InsertUuid
            | InsertTimestamp
            | HashMd5
            | HashSha256
            | ToCamelCase
            | ToSnakeCase
            | ToPascalCase
            | ToKebabCase
            | CompareWithClipboard
            | ClipboardHistory
            | CopyAsMarkdown
            | CopyAiContext
            | RunHttpRequest
            | CopyHttpAsCurl
            | ImportCurlToHttp
            | SelectHttpEnvironment
            | RunSqlQuery
            | LspHover
            | LspQuickFix
            | LspRestart
            | RunUserScript
            | ReloadUserScripts
            | OpenScriptsFolder
            | SortLinesAscending
            | SortLinesDescending
            | TrimTrailingWhitespace
            | IndentUsingSpaces
            | IndentUsingTabs
            | ConvertIndentationToSpaces
            | ConvertIndentationToTabs
            | DetectIndentation
            | ChangeEndOfLine
            | ChangeLanguageMode
            | Fold
            | Unfold
            | ToggleFold
            | FoldRecursively
            | UnfoldRecursively
            | FoldAll
            | UnfoldAll
            | FoldLevel1
            | FoldLevel2
            | FoldLevel3
            | FoldLevel4
            | FoldLevel5
            | FoldLevel6
            | FoldLevel7
            | ToggleBookmark
            | NextBookmark
            | PreviousBookmark
            | ListBookmarks
            | ClearBookmarks
            | Format
            | FormatSelection
            | Fix => Group::Edit,
            Find | Replace | FindNext | FindPrevious | HighlightWord | ClearWordHighlights
            | ReplaceOne | ReplaceAll | SelectAllMatches | ToggleCase | ToggleWord
            | ToggleRegex | FilterLines | FindInFiles | OpenSearchInEditor | ReplaceInFiles
            | ReplaceAllInFiles | NextResult | PreviousResult => Group::Find,
            RenameFile
            | DeleteFile
            | DeleteFilePermanently
            | OpenSelected
            | PreviewSelected
            | FindInFolder => Group::Tree,
            ToggleSidebar
            | FocusSidebar
            | ShowFiles
            | ShowOutline
            | IncreaseFontSize
            | DecreaseFontSize
            | ResetFontSize
            | ZoomIn
            | ZoomOut
            | ResetZoom
            | ThemeAuto
            | ThemeLight
            | ThemeDark
            | ToggleStickyScroll
            | ToggleVimMode
            | ToggleWordWrap
            | ToggleMinimap
            | ToggleLineNumbers
            | ToggleStatusBar
            | ToggleZenMode
            | ToggleLogTail
            | ToggleWhitespace
            | TogglePreview
            | ToggleReadOnly
            | ToggleReadOnlyAll
            | NextDifference
            | PreviousDifference
            | NextDiffFile
            | PreviousDiffFile
            | ToggleDiffLayout
            | GitShowChanges
            | ChangesShowDiff
            | ChangesOpenSource
            | ChangesRollback
            | GitShowLog
            | GitGoToRevision
            | GitShowOutput
            | GitClone
            | GitInit
            | GitSwitchRepository
            | GitSwitchWorktree
            | GitNewWorktree
            | GitSwitchBranch
            | GitNewBranch
            | GitFetch
            | GitPull
            | GitPullRebase
            | GitPush
            | GitSync
            | GitStash
            | GitStageAll
            | GitUnstageAll
            | GitStageFile
            | GitStageHunk
            | GitUnstageHunk
            | GitFileHistory
            | GitSelectionHistory
            | GitCopyPermalink
            | GitBlame
            | ToggleInlineBlame
            | ShowCommit
            | GitRevertChange
            | ToggleTerminal
            | ToggleTerminalPanel
            | EnableTerminal
            | RunConfiguration
            | StopConfiguration
            | EditRunConfigurations
            | ClearTerminal
            | NewTerminal
            | CloseTerminal
            | NextTerminal
            | PreviousTerminal
            | SplitTerminal
            | NextTerminalPane
            | PreviousTerminalPane
            | FocusTerminal1
            | FocusTerminal2
            | FocusTerminal3
            | FocusTerminal4
            | FocusTerminal5
            | FocusTerminal6
            | FocusTerminal7
            | FocusTerminal8
            | FocusTerminal9
            | FindInTerminal
            | MaximizeTerminal
            | ScrollTerminalTop
            | ScrollTerminalBottom
            | ToggleTerminalPosition
            | RenameTerminal
            | PreviousCommand
            | NextCommand
            | TerminalCommandHistory
            | FoldOutput
            | UnfoldOutput
            | NextError
            | PreviousError
            | SendToTerminal
            | SendContextToTerminal
            | SplitRight
            | SplitDown
            | MoveToSplitRight
            | MoveToSplitDown
            | Unsplit
            | NextPane
            | PreviousPane => Group::View,
        }
    }

    /// 是否是在差异里导航的命令：跳到改动、切换文件。
    pub fn navigates_diff(self) -> bool {
        use Action::*;
        matches!(
            self,
            NextDifference | PreviousDifference | NextDiffFile | PreviousDiffFile
        )
    }

    /// 光标在差异标签右侧时，是否把命令交给右侧对应的源文档执行。
    ///
    /// 「编辑」分组的命令默认都交给右侧，新加的编辑命令在差异里也能直接用；另外加上保存和
    /// 「选中全部匹配」。排除的是不改动文字、只作用于编辑器视图或文件设置的命令：折叠与书签
    /// 只对普通编辑器的视图有意义；缩进方式、缩进转换、检测缩进、换行符和语言模式改的是整份
    /// 文件的设置，不在差异里执行。
    pub fn edits_in_diff(self) -> bool {
        use Action::*;
        match self {
            Save | SelectAllMatches => true,
            Fold
            | Unfold
            | ToggleFold
            | FoldRecursively
            | UnfoldRecursively
            | FoldAll
            | UnfoldAll
            | FoldLevel1
            | FoldLevel2
            | FoldLevel3
            | FoldLevel4
            | FoldLevel5
            | FoldLevel6
            | FoldLevel7
            | ToggleBookmark
            | NextBookmark
            | PreviousBookmark
            | ListBookmarks
            | ClearBookmarks
            | IndentUsingSpaces
            | IndentUsingTabs
            | ConvertIndentationToSpaces
            | ConvertIndentationToTabs
            | DetectIndentation
            | ChangeEndOfLine
            | ChangeLanguageMode
            | MarkdownBold
            | MarkdownItalic
            | MarkdownCode
            | MarkdownStrikethrough
            | MarkdownHighlight
            | FormatJson
            | MinifyJson
            | EscapeJson
            | UnescapeJson
            | Base64Encode
            | Base64Decode
            | UrlEncode
            | UrlDecode
            | ConvertTimestamp
            | DeduplicateLines
            | DecodeJwt
            | YamlToJson
            | JsonToYaml
            | PropertiesToYaml
            | YamlToProperties
            | InsertUuid
            | InsertTimestamp
            | HashMd5
            | HashSha256
            | ToCamelCase
            | ToSnakeCase
            | ToPascalCase
            | ToKebabCase
            | CompareWithClipboard
            | ClipboardHistory
            | CopyAsMarkdown
            | CopyAiContext
            | RunHttpRequest
            | CopyHttpAsCurl
            | ImportCurlToHttp
            | SelectHttpEnvironment
            | RunSqlQuery
            | LspHover
            | LspQuickFix
            | LspRestart
            | RunUserScript
            | ReloadUserScripts
            | OpenScriptsFolder => false,
            _ => self.group() == Group::Edit,
        }
    }

    /// 焦点在终端里时，带 ⌘ 的全局快捷键是否还作用于这个命令。
    ///
    /// 编辑和查找的命令针对编辑区里的文档，在终端里按下不能改到看不见的文档，交给终端
    /// （粘贴由终端自己处理；复制、全选在终端里另有绑定）。
    pub fn reaches_terminal(self) -> bool {
        self == Action::Paste || !matches!(self.group(), Group::Edit | Group::Find)
    }

    /// 命令属于哪个可选模块；不属于任何模块的命令总是可用。
    pub fn module(self) -> Option<Module> {
        match self {
            Action::GitShowChanges
            | Action::ChangesShowDiff
            | Action::ChangesOpenSource
            | Action::ChangesRollback
            | Action::GitShowLog
            | Action::GitGoToRevision
            | Action::GitShowOutput
            | Action::GitClone
            | Action::GitInit
            | Action::GitSwitchRepository
            | Action::GitSwitchWorktree
            | Action::GitNewWorktree
            | Action::GitSwitchBranch
            | Action::GitNewBranch
            | Action::GitFetch
            | Action::GitPull
            | Action::GitPullRebase
            | Action::GitPush
            | Action::GitSync
            | Action::GitStash
            | Action::GitStageAll
            | Action::GitUnstageAll
            | Action::GitStageFile
            | Action::GitStageHunk
            | Action::GitUnstageHunk
            | Action::GitFileHistory
            | Action::GitSelectionHistory
            | Action::GitCopyPermalink
            | Action::GitBlame
            | Action::ToggleInlineBlame
            | Action::ShowCommit
            | Action::GitRevertChange => Some(Module::Git),
            Action::ToggleTerminal
            | Action::ToggleTerminalPanel
            | Action::RunConfiguration
            | Action::StopConfiguration
            | Action::EditRunConfigurations
            | Action::ClearTerminal
            | Action::NewTerminal
            | Action::CloseTerminal
            | Action::NextTerminal
            | Action::PreviousTerminal
            | Action::SplitTerminal
            | Action::NextTerminalPane
            | Action::PreviousTerminalPane
            | Action::FocusTerminal1
            | Action::FocusTerminal2
            | Action::FocusTerminal3
            | Action::FocusTerminal4
            | Action::FocusTerminal5
            | Action::FocusTerminal6
            | Action::FocusTerminal7
            | Action::FocusTerminal8
            | Action::FocusTerminal9
            | Action::FindInTerminal
            | Action::MaximizeTerminal
            | Action::ScrollTerminalTop
            | Action::ScrollTerminalBottom
            | Action::ToggleTerminalPosition
            | Action::RenameTerminal
            | Action::PreviousCommand
            | Action::NextCommand
            | Action::TerminalCommandHistory
            | Action::FoldOutput
            | Action::UnfoldOutput
            | Action::NextError
            | Action::PreviousError
            | Action::SendToTerminal
            | Action::SendContextToTerminal => Some(Module::Terminal),
            Action::RemoteConnect | Action::RemoteDisconnect => Some(Module::Remote),
            _ => None,
        }
    }

    /// 是否在命令面板中列出。
    ///
    /// 不列出的命令：命令面板自身（`ShowCommands`）、`RecordKeys`、剪贴板命令、`Quit`，以及
    /// 只在特定位置有意义、离开该位置就无法执行的命令（文件树中选中的项、查找条和搜索面板的
    /// 开关与翻页）。
    pub fn in_palette(self) -> bool {
        use Action::*;
        !matches!(
            self,
            ShowCommands
                | RecordKeys
                | Cut
                | Copy
                | Paste
                | FindNext
                | FindPrevious
                | ReplaceOne
                | ReplaceAll
                | SelectAllMatches
                | ColumnSelectUp
                | ColumnSelectDown
                | ColumnSelectLeft
                | ColumnSelectRight
                | ToggleCase
                | ToggleWord
                | ToggleRegex
                | ReplaceAllInFiles
                | NextResult
                | PreviousResult
                | RenameFile
                | DeleteFile
                | DeleteFilePermanently
                | OpenSelected
                | PreviewSelected
                | FindInFolder
                | Quit
        )
    }
}

mod labels;
mod list;

pub use list::ACTIONS;
