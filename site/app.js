(() => {
  const REPO = "shuguangnet/Winc";
  const RELEASES_PAGE = `https://github.com/${REPO}/releases`;
  const ACTIONS_RELEASE_PAGE = `https://github.com/${REPO}/actions/workflows/release.yml`;

  const i18n = {
    "zh-CN": {
      "nav.overview": "概览",
      "nav.enhancements": "深度优化",
      "nav.performance": "性能",
      "nav.features": "软件特点",
      "nav.repos": "仓库溯源",
      "nav.download": "下载",
      "nav.get": "获取 Winc",
      "hero.originPre": "原仓库",
      "hero.originNow": "当前增强版",
      "hero.title": "轻若无物。<br />快如闪电。",
      "hero.sub": "以 Rust 与自研渲染引擎从零打造。0.1 秒直达首帧，十万行代码仅占 52 MB 内存——并围绕 macOS SSH 远程、Git 按块暂存提交与终端工作效率进行了深度优化。",
      "hero.download": "下载 Winc",
      "hero.downloadMac": "下载 macOS 版",
      "hero.downloadLinux": "下载 Linux 版",
      "hero.downloadWin": "下载 Windows 版",
      "hero.seeEnhancements": "查看优化亮点",
      "hero.github": "当前仓库",
      "hero.meta": "支持 macOS（Apple 芯片 / Intel）、Linux 与 Windows · Apache-2.0 开源 · GitHub Pages 官网",
      "mock.tabEditor": "编辑器",
      "mock.tabDiff": "Git 按块暂存",
      "mock.tabTerminal": "终端 · ⌘R",
      "mock.tabRemote": "SSH 远程",
      "mock.explorer": "项目文件",
      "mock.stageHunk": "暂存此更改块",
      "mock.workingTree": "工作区 · sticky.rs",
      "mock.toastMsg": "「cargo build --release」已完成（14.2 s）",
      "mock.toastBtn": "查看终端",
      "mock.hpHint": "↩ 填入 · ⌘↩ 运行",
      "mock.thisDir": "当前目录",
      "mock.sshTitle": "连接到远程主机（支持 macOS / Linux）",
      "mock.sshPaste": "已智能解析粘贴命令：ssh shuguang@macmini.local -p 2222 -i ~/.ssh/id_ed25519",
      "mock.sshUser": "用户名",
      "mock.sshHost": "主机",
      "mock.sshPort": "端口",
      "mock.dark": "深色外观",
      "mock.light": "浅色外观",
      "enh.eyebrow": "shuguangnet/Winc 专属增强",
      "enh.title": "在原版之上，消除日常高频卡点。",
      "enh.sub": "我们基于上游原仓库 DEEIX-AI/Winc 持续演进，重点补齐 macOS 远程开发、SSH 连接流、Git 精细提交、终端历史交互以及稳定性修复。",
      "enh.e1Title": "原生支持 SSH 连接 macOS 主机",
      "enh.e1Desc": "补齐 winc-server-Darwin-arm64 与 x86_64 远端服务二进制的构建、打包与签名流程，可直接远程打开 Mac mini / MacBook 项目目录并运行终端，彻底告别「不支持该主机系统」。",
      "enh.e2Title": "SSH 连接弹窗全面重构",
      "enh.e2Desc": "新增独立用户名输入框；支持直接粘贴完整 ssh 命令（如 ssh user@host -p 2222 -i key）自动拆分填入；支持一键保存到 ~/.ssh/config、记忆上次目录与常用远端目录置顶。",
      "enh.e3Title": "Git 差异视图按块暂存 & 暂存区默认开启",
      "enh.e3Desc": "默认启用 Git 暂存区视图并修复多项暂存渲染细节；并排差异右键菜单支持「暂存此更改块 / 取消暂存此更改块（Stage / Unstage Hunk）」，精细拆分 commit 一气呵成。",
      "enh.e4Title": "Commit & Push 与草稿/历史持久化",
      "enh.e4Desc": "支持 ⌘⇧↩ / Ctrl+Shift+Enter 提交并立即推送；提交卡片增加历史提交按钮与 ⌥↑/↓ 快捷回填；按仓库自动持久化未提交草稿，切换分支或仓库不丢字。",
      "enh.e5Title": "工作台工具集 & VS Code Git 图谱",
      "enh.e5Desc": "补齐 Git 提交图谱（分支线着色与对比）、本地文件保存历史、全项目符号重命名、彩虹嵌套括号高亮、文件树双目录对比、跨文件书签列表、自定义主题与问题检查卡片。",
      "enh.e6Title": "终端长命令提醒 & ⌘R 历史检索 + 稳定性加固",
      "enh.e6Desc": "后台构建 ≥ 10 秒结束时显示绿/红徽章、直达提示条与桌面系统通知；新增 ⌘R 目录优先模糊历史面板；Git/终端/SSH 默认开箱即用，并修复全屏终端叠加粘滞 Diff 的 SIGABRT 崩溃。",
      "perf.eyebrow": "原生性能",
      "perf.title": "告别 Electron。<br />速度，本该如此。",
      "perf.sub": "没有浏览器内核，没有垃圾回收卡顿。Winc 用 Rust 与自研 CPU 光栅化引擎从零构建，在 macOS 上直写 IOSurface，让每一帧都贴合屏幕刷新率。",
      "perf.m1Title": "冷启动直达首帧",
      "perf.m1Desc": "20 次冷启动实测中位数，按下回车瞬间即可开始编码。",
      "perf.m2Title": "十万行常驻内存",
      "perf.m2Desc": "完整加载 100,000 行源码依然轻盈，多开项目毫无压力。",
      "perf.m3Title": "1 GB 超大文件",
      "perf.m3Desc": "秒级打开 GB 级日志与数据文件，保持平滑滚动与语法高亮。",
      "perf.typical": "常见基于 WebView / Electron 编辑器（参考量级）",
      "perf.note": "* Winc 性能数据测于 macOS 平台；实际表现因硬件配置与系统负载略有差异。",
      "feat.eyebrow": "完整软件特点",
      "feat.title": "顺手的工具，全都恰到好处。",
      "feat.gitTag": "Git 工作流",
      "feat.gitTitle": "审阅、按块暂存、一键提交并推送。",
      "feat.gitDesc": "词级高亮并排差异、差异视图右键按块暂存与取消暂存、Commit & Push 快捷提交、按仓库保存草稿与历史说明，以及提交图谱、储藏管理（含单文件恢复）和逐行 Blame。",
      "feat.termTag": "内置终端",
      "feat.termTitle": "长命令提醒，⌘R 历史秒搜。",
      "feat.termDesc": "支持水平/垂直分屏与独立 PTY 辅助进程。构建超过 10 秒结束时给出绿/红标签徽章与桌面系统通知；按下 ⌘R 按当前目录优先模糊检索命令历史，并自动识别加载项目 Python 虚拟环境。",
      "feat.sshTag": "原生 SSH 远程",
      "feat.sshTitle": "直连 macOS 与 Linux 主机。",
      "feat.sshDesc": "智能粘贴解析完整 ssh 命令、独立用户名与密钥栏位、一键保存至 ~/.ssh/config、记忆上次目录与常用目录置顶；完整支持远端编辑、搜索、Git 与终端，Windows 亦支持 WSL。",
      "feat.previewTag": "全能预览",
      "feat.previewTitle": "源码与文档，一屏兼得。",
      "feat.previewDesc": "内置 Markdown（含数学公式与 Mermaid 图表）、SVG、图片无极缩放（保持指针处不动）、PDF、Word（.docx）与表格（.xlsx / .csv）原生预览，随时一键切回源码。",
      "feat.editTag": "高效编辑",
      "feat.editTitle": "多光标、Vim 模式与零配置格式化。",
      "feat.editDesc": "流畅多光标、遵循 .gitignore 的全项目正则查找替换、原生输入法、实验性 Vim 模式、无需重型 LSP 的轻量定义跳转与符号重命名，并无缝调用 rustfmt、Prettier、Ruff、gofmt。",
      "feat.uiTag": "外观与细节",
      "feat.uiTitle": "16 套精心调校的主题，支持自定义主题与手势。",
      "feat.uiDesc": "浅色与深色一应俱全并支持数据目录加载自定义主题，岛屿式圆角卡片布局、完整中英双语、触控板与触摸屏手势（500 ms 长按菜单）。Git、终端与 SSH 均默认开箱即用，也可按需单独开关。",
      "spec.title": "技术规格与能力清单",
      "spec.k1": "核心引擎",
      "spec.v1": "Rust 2024、自研 CPU 光栅化渲染器、macOS 直写 IOSurface、无 Electron / WebView 依赖",
      "spec.k2": "编辑与导航",
      "spec.v2": "多光标、GB 级文件滚动、彩虹括号着色、本地文件历史、跨文件符号重命名、项目目录对比、跨文件书签、实验性 Vim 模式",
      "spec.k3": "文件预览",
      "spec.v3": "Markdown（数学公式 + Mermaid 图）、图片、SVG 分栏缩放、PDF（macOS / Windows）、Word（.docx）、表格（.xlsx / .csv）",
      "spec.k4": "格式化与检查",
      "spec.v4": "内置识别并支持保存时格式化：rustfmt、Prettier、Black、Ruff、gofmt；内置问题检查卡片",
      "spec.k5": "交互与快捷键",
      "spec.v5": "原生中文输入法、触控板像素缩放与触摸屏手势、完整简体中文与英文界面、内置 VS Code 与 IDEA 快捷键方案",
      "spec.k6": "开源协议",
      "spec.v6": "Apache License 2.0 · 跨平台签名应用内更新与更新日志",
      "repo.eyebrow": "开源溯源与仓库说明",
      "repo.title": "致敬上游原仓库，持续维护增强版。",
      "repo.sub": "页面清晰标注原仓库与当前增强仓库的完整链接，方便对照特性与获取最新构建包。",
      "repo.upBadge": "原仓库 · Upstream",
      "repo.upDesc": "Winc 原创项目上游仓库，奠定了纯 Rust 自研渲染引擎、岛屿式界面美学、多光标核心、多格式预览以及跨平台发布体系。",
      "repo.visitUp": "访问原仓库 ›",
      "repo.upSite": "原版官网 winc.si ›",
      "repo.upRel": "原版 Releases ›",
      "repo.curBadge": "当前仓库 · shuguangnet 增强版",
      "repo.curDesc": "在原仓库基础上持续优化：新增 macOS SSH 远程服务打包、SSH 弹窗重构、Git Diff 按块暂存与 Commit & Push、终端长命令提醒与 ⌘R 历史面板，以及关键稳定性修复。",
      "repo.visitCur": "访问当前仓库 ›",
      "repo.curRel": "当前仓库 Releases ›",
      "repo.commits": "查看优化提交 ›",
      "arch.eyebrow": "精工架构",
      "arch.title": "纯 Rust 模块化内核，<br />与命令行天生默契。",
      "arch.desc": "整个工程按职责拆分为独立的 Rust Crate：文本与差异核心（winc-core）、词法高亮（winc-syntax）、自研渲染器（winc-render）、伪终端进程（winc-pty）与远端守护进程（winc-server）。",
      "arch.cliTitle": "命令行工具 · CLI",
      "arch.copy": "复制",
      "arch.copied": "已复制",
      "dl.eyebrow": "下载中心",
      "dl.title": "选择你的平台，即刻启程。",
      "dl.latest": "当前仓库最新发布",
      "dl.allReleases": "当前仓库 Releases ›",
      "dl.actions": "CI 最新全平台构建产物 ›",
      "dl.upReleases": "原仓库 Releases ›",
      "dl.availabilityNote": "提示：如当前公开 Release 暂仅附带部分平台安装包，对应按钮将自动引导至当前仓库 Releases 或最新 GitHub Actions 构建页面。",
      "dl.recommended": "推荐用于你的设备",
      "dl.macReq": "macOS 11 及以上 · Apple 芯片与 Intel 原生支持（内置 macOS / Linux 远端服务）",
      "dl.macArm": "下载 Apple 芯片版 (.dmg)",
      "dl.macX64": "下载 Intel 版 (.dmg)",
      "dl.linuxReq": "x86_64 · X11 与 Wayland · AppImage / deb / rpm / Arch",
      "dl.winReq": "Windows 10 1809 及以上 · x86_64 · 支持 WSL",
      "dl.winExe": "下载安装程序 (.exe)",
      "dl.winZip": "便携 ZIP",
      "dl.srcTitle": "从源码一键构建最新增强版",
      "dl.srcDesc": "直接拉取 shuguangnet/Winc 的最新 dev 分支体验全部前沿优化，或在 macOS 一键打包本地 .dmg：",
      "footer.note": "Winc 以 Apache-2.0 协议开源，采用 Rust 2024 构建。上游原仓库为 DEEIX-AI/Winc（winc.si），当前增强仓库为 shuguangnet/Winc。",
      "footer.curRepo": "当前仓库",
      "footer.upRepo": "原仓库",
    },
    "en-US": {
      "nav.overview": "Overview",
      "nav.enhancements": "Enhancements",
      "nav.performance": "Performance",
      "nav.features": "Features",
      "nav.repos": "Repositories",
      "nav.download": "Download",
      "nav.get": "Get Winc",
      "hero.originPre": "Upstream",
      "hero.originNow": "Enhanced Fork",
      "hero.title": "Lighter than air.<br />Faster than thought.",
      "hero.sub": "Built with Rust and a custom rendering engine. Cold start in 0.1 seconds, 52 MB RAM with 100,000 lines open — enhanced with macOS SSH remote support, Git hunk staging, and a richer terminal workflow.",
      "hero.download": "Download Winc",
      "hero.downloadMac": "Download for macOS",
      "hero.downloadLinux": "Download for Linux",
      "hero.downloadWin": "Download for Windows",
      "hero.seeEnhancements": "Explore Enhancements",
      "hero.github": "Current Repo",
      "hero.meta": "For macOS (Apple Silicon & Intel), Linux, and Windows · Apache-2.0 · Hosted on GitHub Pages",
      "mock.tabEditor": "Editor",
      "mock.tabDiff": "Stage Hunk",
      "mock.tabTerminal": "Terminal · ⌘R",
      "mock.tabRemote": "SSH Remote",
      "mock.explorer": "Explorer",
      "mock.stageHunk": "Stage Hunk",
      "mock.workingTree": "Working Tree · sticky.rs",
      "mock.toastMsg": "“cargo build --release” finished (14.2 s)",
      "mock.toastBtn": "View Terminal",
      "mock.hpHint": "↩ Insert · ⌘↩ Run",
      "mock.thisDir": "This folder",
      "mock.sshTitle": "Connect to Remote Host (macOS & Linux)",
      "mock.sshPaste": "Parsed pasted command: ssh shuguang@macmini.local -p 2222 -i ~/.ssh/id_ed25519",
      "mock.sshUser": "Username",
      "mock.sshHost": "Host",
      "mock.sshPort": "Port",
      "mock.dark": "Dark",
      "mock.light": "Light",
      "enh.eyebrow": "shuguangnet/Winc Enhancements",
      "enh.title": "Built on upstream. Refined for daily flow.",
      "enh.sub": "Extending the upstream DEEIX-AI/Winc repository by eliminating daily bottlenecks across macOS SSH remote development, Git staging/commits, and terminal workflows.",
      "enh.e1Title": "Native macOS SSH Remote Host Support",
      "enh.e1Desc": "Compiles, bundles, and signs winc-server-Darwin-arm64 and x86_64 binaries so you can SSH directly into Mac mini or MacBook hosts seamlessly.",
      "enh.e2Title": "Upgraded SSH Connect Dialog",
      "enh.e2Desc": "Dedicated username input, smart paste for full ssh commands, one-click save to ~/.ssh/config, remembered last directory, and pinned remote folders.",
      "enh.e3Title": "Stage / Unstage Hunk & Staging Area ON",
      "enh.e3Desc": "Git staging area enabled by default with right-click Stage Hunk and Unstage Hunk right inside side-by-side diffs for surgical commits.",
      "enh.e4Title": "Commit & Push + History & Draft Persistence",
      "enh.e4Desc": "One-step ⌘⇧↩ / Ctrl+Shift+Enter Commit & Push, commit history recall (⌥↑/↓ and card button), and per-repository draft persistence across branch switches.",
      "enh.e5Title": "Workspace Productivity Suite & Git Graph",
      "enh.e5Desc": "Includes VS Code-style colored Commit Graph, Local File History, project-wide Symbol Rename, Rainbow Brackets, Folder Comparison, Bookmarks list, Custom Themes, and Diagnostics.",
      "enh.e6Title": "Long-Command Alerts, ⌘R History & Stability",
      "enh.e6Desc": "Green/red tab badges, View Terminal toast, and OS notifications for ≥10s commands; fuzzy directory-first ⌘R history picker; default-on modules; and SIGABRT fullscreen diff fix.",
      "perf.eyebrow": "Native Performance",
      "perf.title": "No Electron.<br />Just pure native speed.",
      "perf.sub": "No embedded browser, no GC pauses. Crafted from scratch in Rust with a custom CPU rasterizer writing directly to IOSurface on macOS.",
      "perf.m1Title": "Cold start to first frame",
      "perf.m1Desc": "Median of 20 runs on macOS. Ready to type the instant you open it.",
      "perf.m2Title": "100,000 lines resident RAM",
      "perf.m2Desc": "Effortlessly light even across large repositories and multiple windows.",
      "perf.m3Title": "1 GB file, editable",
      "perf.m3Desc": "Open gigabyte-scale logs and datasets with smooth scrolling and syntax colors.",
      "perf.typical": "Typical WebView / Electron editor (reference scale)",
      "perf.note": "* Winc benchmarks measured on macOS; actual results vary by hardware and system load.",
      "feat.eyebrow": "Complete Feature Set",
      "feat.title": "Everything you reach for. Nothing in your way.",
      "feat.gitTag": "Git Integration",
      "feat.gitTitle": "Review, stage by hunk, commit & push in one flow.",
      "feat.gitDesc": "Word-level side-by-side diffs, right-click hunk staging, Commit & Push shortcut, per-repository draft persistence, commit history recall, commit graph, stashes, and blame.",
      "feat.termTag": "Integrated Terminal",
      "feat.termTitle": "Long-command alerts and instant ⌘R history.",
      "feat.termDesc": "Split panes powered by an isolated PTY helper. Get green/red tab badges and desktop notifications when long builds finish, plus a fuzzy directory-first ⌘R command history picker.",
      "feat.sshTag": "Native SSH Remote",
      "feat.sshTitle": "Connect natively to macOS and Linux hosts.",
      "feat.sshDesc": "Smart paste for full ssh commands, dedicated username & identity fields, one-click save to ~/.ssh/config, remembered & pinned remote folders, plus WSL support on Windows.",
      "feat.previewTag": "Built-in Previews",
      "feat.previewTitle": "Code and rich documents side by side.",
      "feat.previewDesc": "Native previews for Markdown (math & Mermaid), SVG, zoomable images, PDF, Word (.docx), and spreadsheets (.xlsx, .csv) with the source always one click away.",
      "feat.editTag": "Precision Editing",
      "feat.editTitle": "Multiple cursors, Vim mode, external formatters.",
      "feat.editDesc": "Fast multi-cursor editing, .gitignore-aware project regex search & replace, native IME, experimental Vim mode, lightweight go-to-definition without a heavy LSP, and external formatters.",
      "feat.uiTag": "Craft & Polish",
      "feat.uiTitle": "Sixteen themes, custom themes & fluid gestures.",
      "feat.uiDesc": "Light and dark themes plus user-supplied themes, island-card geometry, full English & Simplified Chinese UI, and trackpad/touch gestures. Git, Terminal, and SSH work out of the box.",
      "spec.title": "Technical Specifications & Capabilities",
      "spec.k1": "Core Engine",
      "spec.v1": "Rust 2024, custom CPU rasterizer, direct macOS IOSurface presentation, zero Electron/WebView overhead",
      "spec.k2": "Editing & Navigation",
      "spec.v2": "Multiple cursors, smooth GB scrolling, rainbow brackets, local history, symbol rename, folder diff, bookmarks list, Vim mode",
      "spec.k3": "Document Previews",
      "spec.v3": "Markdown (Math + Mermaid), Images, split-zoom SVG, PDF (macOS / Windows), Word (.docx), Spreadsheets (.xlsx / .csv)",
      "spec.k4": "Formatters & Checks",
      "spec.v4": "Auto-detected format-on-save: rustfmt, Prettier, Black, Ruff, gofmt; built-in problem checks card",
      "spec.k5": "Input & Keymaps",
      "spec.v5": "Native IME, pixel trackpad zoom & touch gestures, full English & Simplified Chinese UI, VS Code & IDEA keymaps",
      "spec.k6": "License & Updates",
      "spec.v6": "Apache License 2.0 · Signed cross-platform in-app updates with built-in release notes",
      "repo.eyebrow": "Open-Source Provenance",
      "repo.title": "Built on upstream. Enhanced in the open.",
      "repo.sub": "Clear attribution and direct links to both the original upstream repository and our actively enhanced fork.",
      "repo.upBadge": "Upstream Repository",
      "repo.upDesc": "The original Winc project that pioneered the pure Rust rasterizer, island-card desktop aesthetic, multi-cursor core, and rich built-in previews.",
      "repo.visitUp": "Visit Upstream ›",
      "repo.upSite": "Original winc.si ›",
      "repo.upRel": "Upstream Releases ›",
      "repo.curBadge": "Current Repo · shuguangnet Fork",
      "repo.curDesc": "Continuously refined fork featuring macOS SSH remote server support, upgraded SSH connect dialog, diff hunk staging, Commit & Push with drafts, terminal alerts & ⌘R history picker, and stability fixes.",
      "repo.visitCur": "Visit Current Repo ›",
      "repo.curRel": "Fork Releases ›",
      "repo.commits": "View Commits ›",
      "arch.eyebrow": "Architecture",
      "arch.title": "Modular Rust core.<br />Native to your CLI.",
      "arch.desc": "Cleanly split into focused Rust crates: winc-core for text and diffing, winc-syntax for lexers, winc-render for rasterization, winc-pty for terminals, and winc-server for remote SSH hosts.",
      "arch.cliTitle": "Command Line · CLI",
      "arch.copy": "Copy",
      "arch.copied": "Copied",
      "dl.eyebrow": "Download Center",
      "dl.title": "Choose your platform.",
      "dl.latest": "Latest fork release",
      "dl.allReleases": "Fork Releases ›",
      "dl.actions": "Latest CI Multi-Platform Builds ›",
      "dl.upReleases": "Upstream Releases ›",
      "dl.availabilityNote": "Note: When a public release tag only includes installers for specific platforms, other platform buttons link to the Releases page or GitHub Actions artifacts.",
      "dl.recommended": "Recommended for your device",
      "dl.macReq": "macOS 11 or later · Native Apple Silicon & Intel (with macOS & Linux remote servers)",
      "dl.macArm": "Download for Apple Silicon (.dmg)",
      "dl.macX64": "Download for Intel (.dmg)",
      "dl.linuxReq": "x86_64 · X11 & Wayland · AppImage / deb / rpm / Arch",
      "dl.winReq": "Windows 10 1809 or later · x86_64 · WSL ready",
      "dl.winExe": "Download Installer (.exe)",
      "dl.winZip": "Portable ZIP",
      "dl.srcTitle": "Build the latest enhanced edition from source",
      "dl.srcDesc": "Clone shuguangnet/Winc to try the latest dev improvements right away, or package a local macOS .dmg:",
      "footer.note": "Winc is open-source under the Apache-2.0 License, built with Rust 2024. Upstream: DEEIX-AI/Winc (winc.si) · Enhanced fork: shuguangnet/Winc.",
      "footer.curRepo": "Current Repo",
      "footer.upRepo": "Upstream Repo",
    },
  };

  function detectOS() {
    const ua = `${navigator.userAgent} ${navigator.platform || ""}`.toLowerCase();
    if (ua.includes("mac")) return "macos";
    if (ua.includes("win")) return "windows";
    if (ua.includes("linux")) return "linux";
    return "macos";
  }

  const detectedOS = detectOS();
  let lang = localStorage.getItem("winc-site-lang") || (navigator.language.toLowerCase().startsWith("zh") ? "zh-CN" : "en-US");
  if (!i18n[lang]) lang = "zh-CN";

  function applyLang() {
    const dict = i18n[lang];
    document.documentElement.lang = lang;
    document.title = lang === "zh-CN"
      ? "Winc — 更轻、更快、更顺手的原生代码编辑器"
      : "Winc — A lighter, faster, native code editor";

    document.querySelectorAll("[data-i18n]").forEach((el) => {
      const key = el.getAttribute("data-i18n");
      if (dict[key]) el.textContent = dict[key];
    });
    document.querySelectorAll("[data-i18n-html]").forEach((el) => {
      const key = el.getAttribute("data-i18n-html");
      if (dict[key]) el.innerHTML = dict[key];
    });

    const heroLabel = document.getElementById("hero-download-label");
    if (heroLabel) {
      const key = detectedOS === "macos"
        ? "hero.downloadMac"
        : detectedOS === "windows"
          ? "hero.downloadWin"
          : "hero.downloadLinux";
      heroLabel.textContent = dict[key] || dict["hero.download"];
    }

    const langBtn = document.getElementById("lang-toggle");
    if (langBtn) langBtn.textContent = lang === "zh-CN" ? "EN" : "中";
  }

  document.querySelectorAll(".dl-card").forEach((card) => {
    if (card.getAttribute("data-platform") === detectedOS) {
      card.classList.add("is-recommended");
    }
  });

  document.getElementById("lang-toggle")?.addEventListener("click", () => {
    lang = lang === "zh-CN" ? "en-US" : "zh-CN";
    localStorage.setItem("winc-site-lang", lang);
    applyLang();
  });

  const tabs = document.querySelectorAll(".win-tab");
  const panes = document.querySelectorAll(".mock-pane");
  tabs.forEach((tab) => {
    tab.addEventListener("click", () => {
      const mode = tab.getAttribute("data-mode");
      tabs.forEach((t) => {
        const on = t === tab;
        t.classList.toggle("is-active", on);
        t.setAttribute("aria-selected", String(on));
      });
      panes.forEach((p) => {
        p.classList.toggle("is-visible", p.getAttribute("data-pane") === mode);
      });
    });
  });

  const mockup = document.getElementById("winc-mockup");
  const themeBtns = document.querySelectorAll("[data-set-theme]");
  themeBtns.forEach((btn) => {
    btn.addEventListener("click", () => {
      const theme = btn.getAttribute("data-set-theme");
      if (mockup && theme) mockup.setAttribute("data-theme", theme);
      themeBtns.forEach((b) => b.classList.toggle("is-active", b === btn));
    });
  });

  function wireCopy(btnId, text) {
    const btn = document.getElementById(btnId);
    btn?.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(text);
        btn.textContent = i18n[lang]["arch.copied"];
        setTimeout(() => {
          btn.textContent = i18n[lang]["arch.copy"];
        }, 1600);
      } catch {
        // Clipboard unavailable
      }
    });
  }

  wireCopy("copy-cli", [
    "winc .",
    "winc src/main.rs:44:12",
    "winc --wait COMMIT_EDITMSG",
    "cargo build 2>&1 | winc -",
  ].join("\n"));

  wireCopy("copy-build", [
    "git clone https://github.com/shuguangnet/Winc.git && cd Winc",
    "cargo run --release",
    "cargo xtask server && cargo xtask dmg",
  ].join("\n"));

  const observer = new IntersectionObserver(
    (entries) => {
      entries.forEach((entry) => {
        if (entry.isIntersecting) {
          entry.target.classList.add("is-in");
          observer.unobserve(entry.target);
        }
      });
    },
    { threshold: 0.1 }
  );
  document.querySelectorAll(".reveal").forEach((el) => observer.observe(el));

  async function loadLatestRelease() {
    try {
      const res = await fetch(`https://api.github.com/repos/${REPO}/releases?per_page=10`, {
        headers: { Accept: "application/vnd.github+json" },
      });
      if (!res.ok) return;
      const releases = await res.json();
      if (!Array.isArray(releases) || releases.length === 0) return;

      const release = releases.find((r) => !r.draft && Array.isArray(r.assets) && r.assets.length > 0) || releases[0];
      if (!release) return;

      const versionPill = document.getElementById("release-version");
      if (versionPill && release.tag_name) {
        versionPill.textContent = release.tag_name;
      }

      const assets = release.assets || [];
      const pick = (pred) => assets.find((a) => pred(a.name.toLowerCase()))?.browser_download_url;
      const setHref = (id, url) => {
        const el = document.getElementById(id);
        if (el && url) el.setAttribute("href", url);
      };

      const macArm = pick((n) => n.endsWith(".dmg") && (n.includes("arm64") || n.includes("aarch64")));
      const macX64 = pick((n) => n.endsWith(".dmg") && (n.includes("x64") || n.includes("x86_64")));
      const appImage = pick((n) => n.endsWith(".appimage"));
      const deb = pick((n) => n.endsWith(".deb"));
      const rpm = pick((n) => n.endsWith(".rpm"));
      const exe = pick((n) => n.endsWith(".exe"));
      const msi = pick((n) => n.endsWith(".msi"));
      const zip = pick((n) => n.endsWith(".zip") && n.includes("win"));

      setHref("dl-mac-arm64", macArm || release.html_url || RELEASES_PAGE);
      setHref("dl-mac-x64", macX64 || release.html_url || RELEASES_PAGE);
      // Only point Linux / Windows direct buttons to release assets if that release actually includes them;
      // otherwise direct to the Release workflow artifacts page where recent multi-platform builds live.
      setHref("dl-linux-appimage", appImage || ACTIONS_RELEASE_PAGE);
      setHref("dl-linux-deb", deb || ACTIONS_RELEASE_PAGE);
      setHref("dl-linux-rpm", rpm || ACTIONS_RELEASE_PAGE);
      setHref("dl-win-exe", exe || ACTIONS_RELEASE_PAGE);
      setHref("dl-win-msi", msi || ACTIONS_RELEASE_PAGE);
      setHref("dl-win-zip", zip || ACTIONS_RELEASE_PAGE);
    } catch {
      // Keep static fallback URLs
    }
  }

  applyLang();
  loadLatestRelease();
})();
