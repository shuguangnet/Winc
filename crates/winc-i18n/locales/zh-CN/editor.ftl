## 编辑区的占位页和欢迎页。

editor-preview-failed = 无法显示预览：{ $reason }
editor-show-source = 显示源代码
editor-no-comment = { $language } 没有注释写法
editor-reading = 正在读取「{ $name }」…
editor-reading-failed = 无法读取「{ $name }」
editor-open-in-browser = 在浏览器中查看
editor-open-anyway = 仍然打开
editor-open-with-default-app = 用默认应用打开
editor-retry = 重试
editor-welcome-open = 打开文件或目录
editor-welcome-open-file = 打开文件
editor-welcome-open-folder = 打开目录
editor-welcome-new-file = 新建文件
editor-welcome-go-to-file = 转到文件
editor-welcome-find-in-files = 在文件中查找
editor-welcome-toggle-sidebar = 显示或隐藏侧栏
editor-welcome-settings = 设置
editor-line-truncated = … 此行过长，仅显示前 { $count } 个字符
editor-line-show-whole = 显示整行
editor-blame-uncommitted = 未提交

## 查找、替换和多光标。

editor-no-other-match = 无其他匹配项
editor-no-match = 无匹配项
editor-too-many-matches = 匹配项过多，仅选中前 { $count } 处
editor-too-many-cursors = 光标过多，仅保留 { $count } 个
editor-find-large-filter = 文件过大，无法只显示匹配的行
editor-replace-none = 无可替换的匹配项
editor-replaced = 已替换 { $count } 处
editor-find-large-multiline = 大文件不支持跨行查找
editor-replace-all-pending = 查找尚未完成，请稍后再全部替换
editor-replace-all-too-many = 匹配超过 10000 处，无法全部替换
editor-replace-all-gave-up = 正则表达式在部分行上回溯过多，查找结果不完整，无法全部替换
editor-replace-too-long = 匹配的文本过长，无法替换
editor-large-no-multi-cursor = 文件过大，不支持多光标查找

## 换行与折叠。

editor-word-wrap-on-large = 文件过大，无法自动换行
editor-word-wrap-on-pending = 已开启自动换行（大文件模式）
editor-word-wrap-on-table = 按列对齐的表格不支持自动换行
editor-word-wrap-on = 已开启自动换行
editor-word-wrap-off = 已关闭自动换行
editor-fold-large = 文件过大，无法折叠
editor-large-whole-file = 文件过大，无法对整个文件执行此操作

## 书签、符号、定义和用法。

editor-bookmark-added = 已添加书签
editor-bookmark-removed = 已移除书签
editor-bookmark-none = 此文件中暂无书签
editor-bookmark-cleared = 已清除 { $count } 个书签
editor-no-open-file = 未打开文件
editor-symbol-function = 函数
editor-symbol-method = 方法
editor-symbol-type = 类型
editor-symbol-module = 模块
editor-symbol-variable = 变量
editor-symbol-heading = 标题
editor-symbol-section = 小节
editor-definition-no-name = 光标处无可查找的名称
editor-usages-not-found = 未找到「{ $name }」的其他用法
editor-definition-at-caret = 光标处即为「{ $name }」的定义
editor-definition-not-found = 未找到「{ $name }」的定义
editor-open-folder-first = 请先打开一个目录
editor-places-definitions-count = { $count } 处定义
editor-places-usages-count = { $count } 个用法
editor-places-bookmarks-count = { $count } 个书签
editor-places-no-match = 无匹配的位置
editor-places-usages-suffix = { " " }的用法
editor-places-definitions-suffix = { " " }的定义
editor-places-bookmarks = 书签
editor-places-history = 本地历史
editor-rename-title = 重命名符号
editor-rename-label = 把「{ $name }」重命名为：
editor-rename-new-label = 新名字
editor-rename-button = 重命名
editor-rename-invalid = 「{ $name }」不是这门语言的合法标识符
editor-rename-done = 已把「{ $old }」重命名为「{ $new }」：{ $count } 处、{ $files } 个文件
editor-rename-failed = { $count } 个文件替换失败
editor-places-history-count = { $count } 个保存点
editor-places-folderdiff = 目录对比
editor-places-folderdiff-count = { $count } 个差异
editor-places-diagnostics = 问题
editor-places-diagnostics-count = { $count } 个问题
editor-places-todos = 任务（TODO / FIXME）
editor-places-todos-count = { $count } 个任务
editor-todos-empty = 未找到 TODO / FIXME 任务注释
editor-log-tail-on = 已开启日志追踪（自动滚动到底部并高亮 ERROR/WARN）
editor-log-tail-off = 已关闭日志追踪模式
editor-check-running = 正在检查，请稍候…
editor-check-clean = 没有发现问题
editor-check-invalid-command = 未配置检查命令
editor-check-run-failed = 检查命令「{ $command }」无法运行：{ $error }
editor-history-none = 此文件还没有本地历史
editor-history-side = 「{ $time }」的快照
editor-history-tab-title = 本地历史「{ $name }」
editor-history-read-failed = 读取历史快照失败：{ $error }
transform-invalid-json = 无效的 JSON 文本
transform-invalid-base64 = 无效的 Base64 字符串
transform-invalid-utf8 = 解码结果不是有效的 UTF-8 文本
transform-invalid-url = 无效的 URL 编码
transform-invalid-timestamp = 无法识别的时间戳或日期格式（支持 Unix 秒/毫秒或 YYYY-MM-DD HH:MM:SS）
http-running = 正在发送 HTTP 请求，请稍候…
http-no-request = 光标处未找到可执行的 HTTP 请求（如 GET https://...）
http-sending = 正在发送 { $method } { $url }…
http-run-failed = HTTP 请求失败：{ $error }
editor-copied-markdown = 已复制为 Markdown 代码块
editor-copied-ai-context = 已复制 AI 调试上下文
editor-sent-ai-context = 已将代码与诊断上下文发送到终端
clipboard-history-empty = 剪贴板历史为空
clipboard-history-placeholder = 搜索剪贴板历史，回车粘贴…
zen-mode-on = 已进入禅模式（再按 ⌘K Z 退出）
zen-mode-off = 已退出禅模式
http-env-switched = HTTP 环境已切换为「{ $env }」
http-copied-curl = 已复制为 cURL 命令
http-imported-curl = 已从 cURL 导入 HTTP 请求
http-invalid-curl = 未检测到有效的 cURL 命令
http-env-none = 未找到 http-client.env.json 环境配置
http-env-placeholder = 选择 HTTP 环境（来自 http-client.env.json）
http-env-vars-count = { $count } 个变量
devtools-invalid-jwt = 未检测到有效的 JWT 令牌（格式应为 header.payload.signature）
devtools-invalid-yaml = 内容不是有效的 YAML 结构
devtools-invalid-properties = 未找到有效的 Properties 键值对
devtools-copied-value = 已复制到剪贴板：{ $value }
devtools-hash-copied = 已复制 { $algo }：{ $hash }
sql-running = 正在执行 SQL 查询，请稍候…
sql-no-query = 光标处未找到可执行的 SQL 语句
sql-no-dsn = 未找到数据库连接配置（请在首行添加 -- @dsn sqlite://... 或配置 .winc/sql.json）
sql-invalid-dsn = 无效的数据库连接串：{ $dsn }
sql-executing = 正在执行 SQL 查询…
sql-run-failed = SQL 执行失败：{ $error }
sql-done = SQL 查询完成：{ $rows } 行（{ $ms } ms）
lsp-unsupported = 当前语言暂未配置内置 LSP 服务器
lsp-not-installed = 未检测到语言服务器「{ $server }」，请先安装并加入 PATH
lsp-started = 已启动语言服务器「{ $server }」
lsp-restarted-idle = 已停止旧的 LSP 会话（打开支持的源码文件可重新拉起）
lsp-ready = LSP 语言服务器「{ $server }」已就绪
lsp-hover-empty = 当前光标处没有悬停文档
lsp-definition-empty = LSP 未找到光标处符号的定义
lsp-code-action-empty = 当前位置没有可用的快速修复
lsp-code-action-placeholder = 选择 LSP 快速修复（Code Action）
lsp-code-action-applied = 已应用快速修复：{ $title }
script-none-found = 未找到本地脚本插件（可运行「脚本插件：打开脚本目录与说明」初始化）
script-picker-placeholder = 选择要运行的本地脚本插件
script-reloaded = 已重新加载脚本目录：共发现 { $count } 个脚本
script-folder-opened = 已打开脚本插件目录：{ $path }
script-running = 正在执行本地脚本，请稍候…
script-starting = 正在运行脚本「{ $name }」…
script-done = 脚本「{ $name }」执行完成
script-run-failed = 脚本「{ $name }」执行失败：{ $error }

## 差异视图。

editor-diff-identical = 无差异
editor-diff-unchanged-lines = { $count } 行未更改
editor-diff-empty-file = 空文件

## 编码。

editor-encoding-gb18030 = 简体中文 (GB18030)
editor-encoding-gbk = 简体中文 (GBK)
editor-encoding-big5 = 繁体中文 (Big5)
editor-encoding-shift-jis = 日文 (Shift JIS)
editor-encoding-euc-jp = 日文 (EUC-JP)
editor-encoding-euc-kr = 韩文 (EUC-KR)
editor-encoding-windows-1252 = 西欧 (Windows 1252)
editor-encoding-mac-roman = 西欧 (Mac Roman)
editor-encoding-windows-1250 = 中欧 (Windows 1250)
editor-encoding-windows-1251 = 西里尔文 (Windows 1251)
editor-encoding-koi8-r = 西里尔文 (KOI8-R)
editor-encoding-windows-1253 = 希腊文 (Windows 1253)
editor-encoding-windows-1254 = 土耳其文 (Windows 1254)
editor-encoding-windows-1255 = 希伯来文 (Windows 1255)
editor-encoding-windows-1256 = 阿拉伯文 (Windows 1256)
editor-encoding-windows-1257 = 波罗的海文 (Windows 1257)
editor-encoding-windows-1258 = 越南文 (Windows 1258)
editor-encoding-windows-874 = 泰文 (Windows 874)
editor-encoding-lossy = 非 UTF-8
editor-encoding-binary = 二进制
editor-encoding-unencodable = 「{ $char }」无法以 { $encoding } 编码保存，请使用「通过编码保存」另存为 UTF-8

## 读写文件。

editor-file-no-path = 文件尚无路径
editor-original-changed = 磁盘上的文件在打开后已被其他程序修改
editor-large-identity = 文件有多个硬链接或属于其他用户，保存大文件需替换原文件，会断开链接或改变属主
editor-large-handed-save = 大文件不能以管理员身份保存
editor-moved-while-saving = 文件在保存期间被移走
editor-large-cannot-compare = 文件过大，无法比较
editor-large-utf8-only = 文件过大，只能按 UTF-8 打开
editor-file-is-binary = 此文件为二进制文件
editor-file-read-only = 文件为只读
editor-temp-file-failed = 无法创建临时文件
editor-large-original-truncated = 原文件读取失败或已被截短，内容不完整
editor-paste-cannot-copy = 无法复制此项
editor-paste-into-itself = 无法复制到其自身内部
editor-open-binary = 此文件为二进制文件，无法打开
editor-open-too-large = 文件过大（{ $size } MB），超过 { $limit } GB 的上限
editor-unreadable-not-found = 文件不存在
editor-unreadable-permission = 无读取权限
editor-unreadable-failed = 读取失败（{ $error }）
editor-unsupported-image = 图片
editor-unsupported-workbook = 工作簿
editor-unsupported-docx = Word 文档
editor-unsupported-epub = EPUB 电子书
editor-unsupported-pdf = PDF 文档
editor-unsupported-binary = 二进制文件或不支持的文本编码（{ $size }），无法显示预览
editor-unsupported-too-large = 文件过大（{ $size } GB，上限 { $limit } GB），无法显示预览
editor-unsupported-unreadable = { $reason }，无法显示预览
editor-size-bytes = { $count } 字节

## 外部程序。

editor-process-timeout = 超时
editor-process-too-large = 输出过多
editor-process-cancelled = 已取消
editor-process-no-stdout = 无法获取标准输出

## 只读和不能编辑的原因。

editor-readonly-pending = 文件尚未读取
editor-readonly-unsupported = 文件无法预览，无法编辑
editor-readonly-previewing = 正在预览，切换到源代码后才能编辑
editor-readonly-tab = 此标签页为只读
editor-readonly-all = 所有文件已设为只读
editor-readonly-locked = 文件已设为只读
editor-readonly-binary = 二进制文件，已以只读方式打开
editor-readonly-long-lines = 文件中有超过 16 MB 的行，已以只读方式打开
editor-readonly-not-utf8 = 文件不是 UTF-8 编码，已以只读方式打开
editor-selection-too-large-to-edit = 选区超过 16 MB，无法编辑
editor-vim-unsupported = Vim 模式尚不支持此命令
editor-vim-too-large = 涉及的文本过多，未执行
editor-vim-register-empty = 寄存器 { $name } 为空
editor-vim-register-read-only = 寄存器 { $name } 为只读
editor-vim-not-found = 未找到模式
editor-vim-bad-pattern = 模式的第 { $column } 个字符处有无法识别的写法
editor-vim-no-search = 尚未查找
editor-vim-no-mark = 未设置标记 { $name }
editor-vim-bad-command = 无法识别的命令
editor-vim-bad-argument = 命令的参数有误
editor-vim-bad-range = 范围有误
editor-vim-no-substitute = 尚未替换
editor-vim-no-command = 尚未执行命令行
editor-vim-interrupted = 执行的步数或时间超过上限，已中止
editor-vim-unknown-option = 无法识别的选项 { $name }
editor-vim-substituted = 已替换 { $count } 处
editor-vim-substituted-lines = 已在 { $lines } 行中替换 { $count } 处
editor-vim-matched = { $lines } 行中有 { $count } 处匹配
editor-vim-more-lines = 增加 { $count } 行
editor-vim-fewer-lines = 减少 { $count } 行
editor-vim-no-buffer = 未找到该文档
editor-vim-no-file = 光标处不是已有文件的路径
editor-vim-file-exists = 文件已存在，加 ! 可覆盖
editor-vim-file-unknown = 无法确认远端是否已有该文件，加 ! 写入
editor-vim-written = 已写出 { $name }
editor-vim-diff-read-only = 差异的此侧为只读
editor-vim-help-title = Vim 模式：命令一览
editor-vim-help-modes = 模式：N 普通，V 可视，O 等待动作，I 插入
editor-vim-help-keys = 按键
editor-vim-help-mode = 模式
editor-vim-help-kind = 种类
editor-vim-help-status = 状态
editor-vim-help-motion = 动作
editor-vim-help-operator = 操作符
editor-vim-help-object = 文本对象
editor-vim-help-command = 命令
editor-vim-help-prefix = 前缀
editor-vim-help-supported = 支持
editor-vim-help-unsupported = 不支持
editor-vim-help-ex = 命令行的命令（方括号中的部分可省略）
editor-vim-help-options = :set 的选项（括号中是缩写）

## 复制和粘贴。

editor-selection-copied = 已复制所选内容
editor-selection-too-large-to-copy = 选区超过 { $size } MB，无法复制
editor-paste-copied-item = 已复制「{ $name }」
editor-paste-copied-items = 已复制 { $count } 项
editor-paste-cut-copied-across-hosts = 不同主机之间不能移动，已改为复制
editor-paste-cut-item = 已剪切「{ $name }」
editor-paste-cut-items = 已剪切 { $count } 项
editor-paste-copy-failed = 无法复制「{ $name }」：{ $error }
editor-paste-failed = 无法粘贴「{ $name }」：{ $error }
editor-paste-image-save-first = 请先保存此文件，图片将保存到其所在的目录中
editor-paste-image-markdown-only = 图片只能粘贴到 Markdown 文件或文件树中
editor-paste-image-save-failed = 无法保存图片：{ $error }
editor-paste-clipboard-empty = 剪贴板为空
editor-paste-clipboard-unavailable = 无法写入系统剪贴板
editor-paste-copy-name = { $stem } 副本{ $ext }
editor-paste-copy-name-numbered = { $stem } 副本 { $number }{ $ext }
