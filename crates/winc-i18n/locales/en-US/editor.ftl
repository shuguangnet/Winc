## Editor placeholders and welcome page.

editor-preview-failed = Couldn’t show the preview: { $reason }
editor-show-source = Show Source
editor-no-comment = { $language } has no comment syntax
editor-reading = Reading “{ $name }”…
editor-reading-failed = Couldn’t load “{ $name }”
editor-open-in-browser = View in Browser
editor-open-anyway = Open Anyway
editor-open-with-default-app = Open with Default App
editor-retry = Retry
editor-welcome-open = Open File or Folder
editor-welcome-open-file = Open File
editor-welcome-open-folder = Open Folder
editor-welcome-new-file = New File
editor-welcome-go-to-file = Go to File
editor-welcome-find-in-files = Find in Files
editor-welcome-toggle-sidebar = Show or Hide Sidebar
editor-welcome-settings = Settings
editor-line-truncated = … Line too long; showing the first { $count } characters
editor-line-show-whole = Show Whole Line
editor-blame-uncommitted = Uncommitted

## Find, replace, and multiple cursors.

editor-no-other-match = No other matches
editor-no-match = No matches
editor-too-many-matches = Too many matches; selected only the first { $count }
editor-too-many-cursors = Too many cursors; kept only { $count }
editor-find-large-filter = The file is too large to show only matching lines
editor-replace-none = No matches to replace
editor-replaced = Replaced { $count ->
        [one] { $count } occurrence
       *[other] { $count } occurrences
    }
editor-find-large-multiline = Multiline search isn’t supported in large files
editor-replace-all-pending = Search isn’t finished yet; try Replace All again shortly
editor-replace-all-too-many = More than 10,000 matches; can’t replace all
editor-replace-all-gave-up = The regular expression backtracked too much on some lines, so the results are incomplete; can’t replace all
editor-replace-too-long = The matched text is too long to replace
editor-large-no-multi-cursor = The file is too large for multi-cursor search

## Word wrap and folding.

editor-word-wrap-on-large = File too large to wrap
editor-word-wrap-on-pending = Word wrap on (large file mode)
editor-word-wrap-on-table = Column-aligned tables can’t be wrapped
editor-word-wrap-on = Word wrap on
editor-word-wrap-off = Word wrap off
editor-fold-large = The file is too large to fold
editor-large-whole-file = The file is too large for this operation on the whole file

## Bookmarks, symbols, definitions, and usages.

editor-bookmark-added = Bookmark added
editor-bookmark-removed = Bookmark removed
editor-bookmark-none = No bookmarks in this file
editor-bookmark-cleared = Cleared { $count ->
        [one] { $count } bookmark
       *[other] { $count } bookmarks
    }
editor-no-open-file = No open file
editor-symbol-function = Function
editor-symbol-method = Method
editor-symbol-type = Type
editor-symbol-module = Module
editor-symbol-variable = Variable
editor-symbol-heading = Heading
editor-symbol-section = Section
editor-definition-no-name = No name to look up at the cursor
editor-usages-not-found = No other usages of “{ $name }” found
editor-definition-at-caret = The cursor is already at the definition of “{ $name }”
editor-definition-not-found = No definition of “{ $name }” found
editor-open-folder-first = Open a folder first
editor-places-definitions-count = { $count ->
        [one] { $count } definition
       *[other] { $count } definitions
    }
editor-places-usages-count = { $count ->
        [one] { $count } usage
       *[other] { $count } usages
    }
editor-places-bookmarks-count = { $count ->
        [one] { $count } bookmark
       *[other] { $count } bookmarks
    }
editor-places-no-match = No matching locations
editor-places-usages-suffix = { " " }usages
editor-places-definitions-suffix = { " " }definitions
editor-places-bookmarks = Bookmarks
editor-places-history = Local History
editor-rename-title = Rename Symbol
editor-rename-label = Rename “{ $name }” to:
editor-rename-new-label = New name
editor-rename-button = Rename
editor-rename-invalid = “{ $name }” is not a valid identifier in this language
editor-rename-done = Renamed “{ $old }” to “{ $new }”: { $count } occurrences in { $files } files
editor-rename-failed = { $count } files failed to update
editor-places-folderdiff = Folder Comparison
editor-places-folderdiff-count = { $count ->
        [one] { $count } difference
       *[other] { $count } differences
    }
editor-places-diagnostics = Problems
editor-places-diagnostics-count = { $count ->
        [one] { $count } problem
       *[other] { $count } problems
    }
editor-places-todos = Tasks (TODO / FIXME)
editor-places-todos-count = { $count ->
        [one] { $count } task
       *[other] { $count } tasks
    }
editor-todos-running = Scanning for TODO / FIXME comments…
editor-todos-failed = TODO scan incomplete. Could not read “{ $path }”: { $error }
editor-todos-limited = TODO scan limit reached. Results may be incomplete.
editor-todos-too-large = Cannot scan for TODO comments in a document larger than 512 KiB
editor-todos-empty = No TODO / FIXME comments found
editor-log-tail-on = Log Tail enabled (auto-follow bottom & highlight ERROR/WARN)
editor-log-tail-off = Log Tail disabled
editor-check-running = Checking, hang on…
editor-check-clean = No problems found
editor-check-invalid-command = No check command is configured
editor-check-failed = Check command “{ $command }” failed: { $error }
editor-check-run-failed = The check command “{ $command }” failed to run: { $error }
tool-program-missing = Program “{ $program }” not found in PATH
editor-places-history-count = { $count ->
        [one] { $count } save point
       *[other] { $count } save points
    }
editor-history-none = No local history for this file yet
editor-history-side = Snapshot of { $time }
editor-history-tab-title = Local History “{ $name }”
editor-history-read-failed = Failed to read the history entry: { $error }
transform-invalid-json = Invalid JSON text
transform-invalid-base64 = Invalid Base64 string
transform-invalid-utf8 = Decoded bytes are not valid UTF-8
transform-invalid-url = Invalid URL encoding
transform-invalid-timestamp = Unrecognized timestamp or date (use Unix s/ms or YYYY-MM-DD HH:MM:SS)
http-running = An HTTP request is already running…
http-no-request = No HTTP request found at cursor (e.g. GET https://...)
http-sending = Sending { $method } { $url }…
http-run-failed = HTTP request failed: { $error }
editor-copied-markdown = Copied as Markdown code block
editor-copied-ai-context = Copied AI context
editor-sent-ai-context = Sent code and diagnostics context to terminal
clipboard-history-empty = Clipboard history is empty
clipboard-history-placeholder = Filter clipboard history and press Enter to paste…
zen-mode-on = Entered Zen Mode (press ⌘K Z to exit)
zen-mode-off = Exited Zen Mode
http-env-switched = Switched HTTP environment to “{ $env }”
http-copied-curl = Copied request as cURL command
http-imported-curl = Imported cURL as HTTP request
http-invalid-curl = No valid cURL command found
http-env-none = No http-client.env.json environments found
http-env-placeholder = Select HTTP environment (from http-client.env.json)
http-env-vars-count = { $count } variables
devtools-invalid-jwt = No valid JWT token found (expected header.payload.signature)
devtools-invalid-yaml = Content is not valid YAML
devtools-invalid-properties = No valid Properties key-value pairs found
devtools-copied-value = Copied to clipboard: { $value }
devtools-hash-copied = Copied { $algo }: { $hash }
sql-running = A SQL query is already running…
sql-no-query = No executable SQL statement found at cursor
sql-no-dsn = No SQL connection found (add -- @dsn sqlite://... or configure .winc/sql.json)
sql-invalid-dsn = Invalid SQL DSN: { $dsn }
sql-executing = Running SQL query…
sql-run-failed = SQL query failed: { $error }
sql-done = SQL query finished: { $rows } rows ({ $ms } ms)
lsp-unsupported = No built-in LSP server configured for this language
lsp-not-installed = Language server “{ $server }” not found in PATH
lsp-started = Started language server “{ $server }”
lsp-restarted-idle = Stopped running LSP servers
lsp-ready = LSP server “{ $server }” is ready
lsp-hover-empty = No hover documentation at cursor
lsp-definition-empty = LSP found no definition at cursor
lsp-code-action-empty = No code actions available here
lsp-code-action-placeholder = Select LSP Quick Fix (Code Action)
lsp-code-action-applied = Applied code action: { $title }
lsp-code-action-failed = Couldn’t apply code action: { $error }
lsp-request-failed = Language server request failed
lsp-server-exited = Language server “{ $server }” exited unexpectedly: { $detail }
lsp-edit-stale = The file or document version changed; request the fix again
lsp-edit-invalid = Invalid or unsupported workspace edit
lsp-edit-limit = Too many files or too much data to open for this fix
lsp-edit-unchanged = The code action made no changes
script-none-found = No user scripts found (run “Scripts: Open Scripts Folder & Guide” to set up)
script-picker-placeholder = Select a user script plugin to run
script-reloaded = Reloaded user scripts: { $count } found
script-folder-opened = Opened scripts folder: { $path }
script-running = A user script is already running…
script-starting = Running script “{ $name }”…
script-done = Script “{ $name }” finished
script-output-kept = Could not safely update the original document. Opened the output of “{ $name }” in a read-only tab.
script-local-only = Local scripts cannot run in a remote workspace
script-run-failed = Script “{ $name }” failed: { $error }
script-mode-replace = replace
script-mode-output = output
script-mode-notify = notify

## Diff view.

editor-diff-identical = No Differences
editor-diff-unchanged-lines = { $count ->
        [one] { $count } unchanged line
       *[other] { $count } unchanged lines
    }
editor-diff-empty-file = Empty File

## Encodings.

editor-encoding-gb18030 = Simplified Chinese (GB18030)
editor-encoding-gbk = Simplified Chinese (GBK)
editor-encoding-big5 = Traditional Chinese (Big5)
editor-encoding-shift-jis = Japanese (Shift JIS)
editor-encoding-euc-jp = Japanese (EUC-JP)
editor-encoding-euc-kr = Korean (EUC-KR)
editor-encoding-windows-1252 = Western (Windows 1252)
editor-encoding-mac-roman = Western (Mac Roman)
editor-encoding-windows-1250 = Central European (Windows 1250)
editor-encoding-windows-1251 = Cyrillic (Windows 1251)
editor-encoding-koi8-r = Cyrillic (KOI8-R)
editor-encoding-windows-1253 = Greek (Windows 1253)
editor-encoding-windows-1254 = Turkish (Windows 1254)
editor-encoding-windows-1255 = Hebrew (Windows 1255)
editor-encoding-windows-1256 = Arabic (Windows 1256)
editor-encoding-windows-1257 = Baltic (Windows 1257)
editor-encoding-windows-1258 = Vietnamese (Windows 1258)
editor-encoding-windows-874 = Thai (Windows 874)
editor-encoding-lossy = Non-UTF-8
editor-encoding-binary = Binary
editor-encoding-unencodable = “{ $char }” can’t be saved in { $encoding }; use “Save with Encoding” to save as UTF-8

## Reading and writing files.

editor-file-no-path = The file has no path yet
editor-original-changed = The file on disk was changed by another program after it was opened
editor-large-identity = The file has multiple hard links or belongs to another user, and saving a large file replaces it, which would break the links or change the owner
editor-large-handed-save = Large files can’t be saved as administrator
editor-moved-while-saving = The file was moved while it was being saved
editor-large-cannot-compare = The file is too large to compare
editor-large-utf8-only = The file is too large; it can only be opened as UTF-8
editor-file-is-binary = This is a binary file
editor-file-read-only = The file is read-only
editor-temp-file-failed = Couldn’t create a temporary file
editor-large-original-truncated = Reading the original file failed or it was truncated; the content is incomplete
editor-paste-cannot-copy = Can’t copy this item
editor-paste-into-itself = Can’t copy an item into itself
editor-open-binary = This file is binary and can’t be opened
editor-open-too-large = The file is too large ({ $size } MB); the limit is { $limit } GB
editor-unreadable-not-found = The file doesn’t exist
editor-unreadable-permission = No permission to read the file
editor-unreadable-failed = Reading failed ({ $error })
editor-unsupported-image = Image
editor-unsupported-workbook = Workbook
editor-unsupported-docx = Word document
editor-unsupported-epub = EPUB book
editor-unsupported-pdf = PDF document
editor-unsupported-binary = Binary file or unsupported text encoding ({ $size }); can’t show a preview
editor-unsupported-too-large = The file is too large ({ $size } GB, limit { $limit } GB) to show a preview
editor-unsupported-unreadable = { $reason }; can’t show a preview
editor-size-bytes = { $count ->
        [one] { $count } byte
       *[other] { $count } bytes
    }

## External programs.

editor-process-timeout = Timed out
editor-process-too-large = Too much output
editor-process-cancelled = Cancelled
editor-process-no-stdout = Couldn’t get standard output

## Why a document is read-only or can’t be edited.

editor-readonly-pending = The file hasn’t been read yet
editor-readonly-unsupported = The file can’t be previewed or edited
editor-readonly-previewing = Previewing; switch to the source to edit
editor-readonly-tab = This tab is read-only
editor-readonly-all = All files are set to read-only
editor-readonly-locked = The file is set to read-only
editor-readonly-binary = Binary file; opened as read-only
editor-readonly-long-lines = The file has lines longer than 16 MB; opened as read-only
editor-readonly-not-utf8 = The file isn’t UTF-8 encoded; opened as read-only
editor-selection-too-large-to-edit = The selection is larger than 16 MB and can’t be edited
editor-vim-unsupported = This command isn’t supported in Vim mode yet
editor-vim-too-large = Too much text involved; nothing was done
editor-vim-register-empty = Register { $name } is empty
editor-vim-register-read-only = Register { $name } can’t be written
editor-vim-not-found = Pattern not found
editor-vim-bad-pattern = Unsupported item at character { $column } of the pattern
editor-vim-no-search = No previous search
editor-vim-no-mark = Mark { $name } is not set
editor-vim-bad-command = Not an editor command
editor-vim-bad-argument = Invalid argument
editor-vim-bad-range = Invalid range
editor-vim-no-substitute = No previous substitute
editor-vim-no-command = No previous command line
editor-vim-interrupted = Stopped: too many steps or too much time
editor-vim-unknown-option = Unknown option { $name }
editor-vim-substituted = { $count } substitutions
editor-vim-substituted-lines = { $count } substitutions on { $lines } lines
editor-vim-matched = { $count } matches on { $lines } lines
editor-vim-more-lines = { $count } more lines
editor-vim-fewer-lines = { $count } fewer lines
editor-vim-no-buffer = No such document
editor-vim-no-file = No file at that path under the cursor
editor-vim-file-exists = File exists; add ! to overwrite
editor-vim-file-unknown = Can’t tell whether the remote file exists; add ! to write
editor-vim-written = Wrote { $name }
editor-vim-diff-read-only = This side of the diff is read-only
editor-vim-help-title = Vim Mode: Commands
editor-vim-help-modes = Modes: N normal, V visual, O operator-pending, I insert
editor-vim-help-keys = Keys
editor-vim-help-mode = Modes
editor-vim-help-kind = Kind
editor-vim-help-status = Status
editor-vim-help-motion = motion
editor-vim-help-operator = operator
editor-vim-help-object = text object
editor-vim-help-command = command
editor-vim-help-prefix = prefix
editor-vim-help-supported = supported
editor-vim-help-unsupported = unsupported
editor-vim-help-ex = Command-line commands (the bracketed part is optional)
editor-vim-help-options = Options for :set (abbreviation in parentheses)

## Copy and paste.

editor-selection-copied = Copied selection
editor-selection-too-large-to-copy = The selection is larger than { $size } MB and can’t be copied
editor-paste-copied-item = Copied “{ $name }”
editor-paste-copied-items = { $count ->
        [one] Copied { $count } item
       *[other] Copied { $count } items
    }
editor-paste-cut-copied-across-hosts = Items can’t be moved between hosts, so they were copied
editor-paste-cut-item = Cut “{ $name }”
editor-paste-cut-items = { $count ->
        [one] Cut { $count } item
       *[other] Cut { $count } items
    }
editor-paste-copy-failed = Couldn’t copy “{ $name }”: { $error }
editor-paste-failed = Couldn’t paste “{ $name }”: { $error }
editor-paste-image-save-first = Save this file first; the image will be saved in its folder
editor-paste-image-markdown-only = Images can only be pasted into Markdown files or the file tree
editor-paste-image-save-failed = Couldn’t save the image: { $error }
editor-paste-clipboard-empty = The clipboard is empty
editor-paste-clipboard-unavailable = Couldn’t write to the system clipboard
editor-paste-copy-name = { $stem } copy{ $ext }
editor-paste-copy-name-numbered = { $stem } copy { $number }{ $ext }
