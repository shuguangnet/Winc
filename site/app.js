/* Winc Official Showcase — Interactive logic, EN/ZH i18n, OS detection & Release hydration */

(function () {
  "use strict";

  const REPO_API = "https://api.github.com/repos/shuguangnet/Winc/releases?per_page=10";
  const RELEASE_FALLBACK_URL = "https://github.com/shuguangnet/Winc/releases";
  const ACTIONS_RELEASE_URL = "https://github.com/shuguangnet/Winc/actions/workflows/release.yml";

  const TRANSLATIONS = {
    "zh-CN": {
      "nav.tag": "Enhanced",
      "nav.lineage": "双仓溯源",
      "nav.enhancements": "核心优化",
      "nav.performance": "原生性能",
      "nav.features": "功能与主题",
      "nav.specs": "规格与架构",
      "nav.download": "下载",
      "nav.cta": "获取 Winc",

      "hero.upstreamLabel": "原仓库",
      "hero.forkLabel": "当前增强版",
      "hero.title": '轻若无物。<br /><span class="hero-title-sheen">快如闪电。</span>',
      "hero.subtitle":
        "以 Rust 2024 与自研渲染引擎从零打造，119 ms 冷启动、十万行代码仅占 52 MB 内存 —— 并在 shuguangnet/Winc 中深度增强 macOS 远程 SSH、Git 按块暂存、Commit & Push 与终端效率体验。",
      "hero.primaryCta": "下载 macOS 版",
      "hero.secondaryCta": "探索重点优化",
      "hero.repoCta": "查看源码仓库",
      "hero.metaNative": "纯 Rust 原生 · 无 Electron",

      "mock.tabEditor": "编辑器",
      "mock.tabDiff": "并排差异",
      "mock.tabTerminal": "终端 · ⌘R",
      "mock.tabRemote": "SSH 远程",
      "mock.explorer": "工作区",
      "mock.commitDraft": "feat(remote): macOS host & SSH dialog",
      "mock.commitPushBtn": "Commit & Push ⌘⇧↩",
      "mock.diffTabTitle": "Hunk #1 · ssh/connect.rs",
      "mock.stageHunk": "Stage Hunk",
      "mock.unstageHunk": "Unstage",
      "mock.toastAlert": "构建完成 18s · 查看终端",
      "mock.dirScope": "当前目录优先 · 11 条",
      "mock.dirBadge": "当前目录",
      "mock.globalBadge": "全局历史",
      "mock.darwinConnected": "macOS 远程已就绪",
      "mock.smartPaste": "智能粘贴",
      "mock.saveSshConfig": "保存到 ~/.ssh/config",
      "mock.themeDark": "Winc 夜航",
      "mock.themeLight": "Winc 晴昼",

      "lineage.eyebrow": "双仓协同与技术溯源",
      "lineage.title": "尊重原版设计基因，聚焦每日高频痛点持续演进。",
      "lineage.subtitle":
        "每一份体验跃迁，都建立在干净纯粹的底层基础之上。点击直达原仓库或当前增强仓库。",
      "lineage.upBadge": "上游原仓库 · Upstream",
      "lineage.upDesc":
        "由 DEEIX-AI 发起并持续演进的纯 Rust 桌面工作台。以自研文本引擎、CPU 光栅渲染、IOSurface 零拷贝显示以及 S 曲线差异渲染确立了轻量化技术基座。",
      "lineage.up1": "零依赖 Electron / Chromium，极速启动与极低内存占用",
      "lineage.up2": "模块化 12 Crate 架构，支持多语言高亮、文件预览与基础 SSH",
      "lineage.up3": "官方主页：winc.si",
      "lineage.upBtn1": "GitHub 原仓库",
      "lineage.upBtn2": "访问 winc.si",
      "lineage.forkBadge": "当前增强仓库 · Active Fork",
      "lineage.forkDesc":
        "面向重度 macOS 开发与多主机远程日常工作流深度定制：全面打通 macOS 远程宿主、SSH 智能连接流、Git 精细化 Hunk 提交、Commit Graph 及终端反馈机制。",
      "lineage.fork1": "补齐 Darwin arm64 / x86_64 远端二进制、签名与 SSH 连接弹窗重构",
      "lineage.fork2": "默认启用 Git Staging Area、Stage/Unstage Hunk、Commit & Push",
      "lineage.fork3": "VS Code 式 Commit Graph、长命令完成通知、⌘R 模糊历史与崩溃修复",
      "lineage.forkBtn1": "shuguangnet/Winc",
      "lineage.forkBtn2": "发行版与发布说明",

      "enh.eyebrow": "shuguangnet/Winc 专属增强",
      "enh.title": "每一处打磨，都来自真实编码卡点。",
      "enh.subtitle":
        "从远程连接一台 Mac mini，到一次漂亮的 Git 按块提交 —— 所见即所得，无需多余配置。",
      "enh.c1Kicker": "01 & 02 · macOS 远程开发全链路",
      "enh.c1Title": "原生连接 macOS 主机，<br />整条 SSH 命令一贴即连。",
      "enh.c1Desc":
        "补齐 <code>winc-server-Darwin-arm64 / x86_64</code> 构建、打包与签名；全面重构 SSH 连接弹窗 —— 支持独立用户名输入、直接粘贴整条 <code>ssh user@host -p ... -i ...</code> 自动拆分填入、一键写入 <code>~/.ssh/config</code>，并记忆上次目录与置顶常用远程路径。",
      "enh.c1ChipPin": "常用目录置顶",
      "enh.artPasteLabel": "粘贴命令",
      "enh.artSaveBtn": "写入 ~/.ssh/config",
      "enh.c2Kicker": "03 & 04 · 精细化 Git 提交引擎",
      "enh.c2Title": "按块精准暂存，<br />提交推送一气呵成。",
      "enh.c2Desc":
        "默认开启 Git 暂存区并修复多项已暂存 Diff 渲染细节；并排差异与右键菜单均支持「暂存/取消暂存更改块（Stage / Unstage Hunk）」。提交卡片加入 <code>Commit &amp; Push</code>（<code>⌘⇧↩</code>）、历史回填（<code>⌥↑/↓</code>）与按仓库自动草稿持久化。",
      "enh.c2ChipDraft": "按仓库草稿保留",
      "enh.artDraftBadge": "草稿自动保存",
      "enh.c3Kicker": "05 · 工作台工具集",
      "enh.c3Title": "VS Code 式 Git 图谱与全套工程效率",
      "enh.c3Desc":
        "彩色分支连线 Commit Graph 与节点差异直览、本地文件历史、全项目符号重命名、彩虹嵌套括号高亮、文件夹双目录对比、跨文件书签清单、自定义主题与问题检查卡片。",
      "enh.c4Kicker": "06 · 终端告警、⌘R 与稳定性加固",
      "enh.c4Title": "长时间命令主动通知，核心能力默认就绪",
      "enh.c4Desc":
        "后台命令 ≥ 10 秒自动在标签展示绿/红结果徽章、浮窗「查看终端」直达与系统通知；新增 <code>⌘R</code> 目录优先模糊历史检索；核心模块默认全开，并修复终端叠加粘滞 Diff 全屏 SIGABRT 崩溃与 Linux CI 构建韧性。",
      "enh.artToastMsg": "命令完成 · cargo release · 24.2s",
      "enh.artToastBtn": "查看终端",
      "enh.artSearch": "目录优先模糊搜索历史命令...",

      "perf.eyebrow": "零框架负担的原生速度",
      "perf.title": "每一毫秒，皆可度量。",
      "perf.subtitle":
        "不依赖 Chromium 与 Node.js。文本布局、语法着色与像素光栅化全部以纯 Rust 直接送达系统显卡合成。",
      "perf.m1Title": "冷启动首帧",
      "perf.m1Note": "20 次冷启动实测中位数，秒开即写。",
      "perf.m2Title": "十万行代码内存",
      "perf.m2Note": "同时打开 100,000 行工程文件的常驻内存。",
      "perf.m3Title": "1 GB 大文件秒开",
      "perf.m3Note": "macOS 实测直接打开 1 GB 日志或数据文件。",
      "perf.e1T": "CPU 自研软件光栅器",
      "perf.e1D": "亚像素抗锯齿与高分屏 DPI 无级锐利呈现",
      "perf.e2T": "macOS IOSurface 直通",
      "perf.e2D": "帧缓冲零拷贝直交 WindowServer GPU 合成",
      "perf.e3T": "120Hz 惯性触控物理",
      "perf.e3D": "双指缩放、横向丝滑滚动与原生光标动效",

      "feat.eyebrow": "完备生产力套件",
      "feat.title": "小巧机身，内置工程全能。",
      "feat.subtitle": "编码、差异对比、文档预览、多终端会话与视觉主题体系开箱即得。",
      "feat.f1T": "16 套科学对比度主题 + 自定义",
      "feat.f1D":
        "OKLCH 感知等亮语法配色，标配夜航、远山、晴昼、宣纸四套护眼主题及 Veil / VS Code 系列，并支持用户自定义主题包。",
      "feat.f2T": "开箱即用的丰富预览与格式化",
      "feat.f2D":
        "内置 Markdown 数学公式与 Mermaid 流程图、SVG 缩放、PDF、Word 与电子表格预览；一键联动 rustfmt、Prettier、Black、Ruff、gofmt。",
      "feat.f3T": "命令行直达与 12 Crate 模块化架构",
      "feat.f3D":
        "支持行列定位、两文件并排差异比较与标准输入等待；底层严格解耦为 12 个独立 Rust Crate，工程结构清晰可维护。",

      "specs.title": "技术规格概览",
      "specs.sub": "纯 Rust 工作区 · 开源协议 Apache-2.0",
      "specs.r1k": "核心语言与构建工具链",
      "specs.r2k": "渲染与平台图形后端",
      "specs.r2v": "自研 CPU 亚像素光栅器 · macOS IOSurface 零拷贝合成 · Cocoa / X11 / Win32",
      "specs.r3k": "支持操作系统",
      "specs.r4k": "内置预览与语言支持",
      "specs.r5k": "shuguangnet/Winc 重点新增模块",
      "specs.r5v":
        "Darwin 远程服务端 · SSH 智能弹窗 · Hunk 级暂存与 Commit & Push · Commit Graph · ⌘R 目录历史与长命令告警",
      "specs.r6k": "模块划分（Crates）",

      "dl.loading": "正在同步 shuguangnet/Winc 最新版本...",
      "dl.title": "立即安装体验 Winc。",
      "dl.subtitle":
        "自动识别您的设备架构；macOS 公开发行版直接下载 DMG，Linux / Windows 可通过 GitHub Actions 获取构建产物或使用原生工具链源码编译。",
      "dl.recommended": "当前系统推荐",
      "dl.macDesc": "通用原生体验 · 支持 Apple Silicon 与 Intel 双架构及 Darwin SSH 被控端",
      "dl.macArm": "下载 Apple Silicon (.dmg)",
      "dl.macIntel": "Intel x86_64 (.dmg)",
      "dl.allReleases": "shuguangnet 发布页",
      "dl.linuxDesc": "支持 x86_64 桌面发行版与轻量静态服务端 SSH 部署",
      "dl.linuxAppImage": "获取 AppImage / CI 产物",
      "dl.winDesc": "原生 Win32 + DirectWrite 渲染 · x64 安装包与免安装绿色版",
      "dl.winExe": "获取 Setup .exe / CI 产物",
      "dl.upstreamRel": "原仓库 Releases",
      "dl.buildTitle": "从源码极速构建或打包本地 macOS DMG",
      "dl.buildMeta": "Rust 1.93+ · cargo build / release/macos/package.sh",
      "dl.copyCli": "复制 CLI 用法",
      "dl.copyBuild": "复制构建命令",
      "dl.copied": "已复制 ✓",
      "dl.ctaMac": "下载 macOS 版",
      "dl.ctaLinux": "获取 Linux 版",
      "dl.ctaWin": "获取 Windows 版",
      "dl.latestTagPrefix": "最新公开发行版：",
      "dl.latestTagFallback": "公开发行版与 GitHub Actions 构建可用",

      "footer.note":
        "1. 119 ms 冷启动、52 MB 内存占用（10 万行文件）与 220 ms 打开 1 GB 大文件均为 macOS 实测参考值，实际表现因硬件规格与工程规模而异。2. 本站展示 shuguangnet/Winc 在上游 DEEIX-AI/Winc（Apache-2.0）基础上的持续工程增强。",
      "footer.tag": "原生 Rust 代码工作台 · GitHub Pages 官网",
      "footer.colRepo": "仓库与溯源",
      "footer.upSite": "原仓库官方网站 winc.si",
      "footer.colDist": "发行版与构建",
      "footer.forkRel": "当前仓库 Releases",
      "footer.actions": "GitHub Actions 发布构建",
      "footer.upRel": "上游仓库 Releases",
      "footer.colNav": "页面导航",
      "footer.top": "返回顶部 ↑",
    },

    "en-US": {
      "nav.tag": "Enhanced",
      "nav.lineage": "Repositories",
      "nav.enhancements": "Enhancements",
      "nav.performance": "Performance",
      "nav.features": "Features",
      "nav.specs": "Specs",
      "nav.download": "Download",
      "nav.cta": "Get Winc",

      "hero.upstreamLabel": "Upstream",
      "hero.forkLabel": "Enhanced Fork",
      "hero.title": 'Featherlight.<br /><span class="hero-title-sheen">Blazing Fast.</span>',
      "hero.subtitle":
        "Engineered from scratch in Rust 2024 with a custom rasterizer: 119 ms cold start and 52 MB RAM at 100k lines — supercharged in shuguangnet/Winc with native macOS SSH, Hunk-level Git staging, Commit & Push, and terminal workflows.",
      "hero.primaryCta": "Download for macOS",
      "hero.secondaryCta": "Explore enhancements",
      "hero.repoCta": "View repository",
      "hero.metaNative": "Pure Rust Native · Zero Electron",

      "mock.tabEditor": "Editor",
      "mock.tabDiff": "Side Diff",
      "mock.tabTerminal": "Terminal · ⌘R",
      "mock.tabRemote": "Remote SSH",
      "mock.explorer": "Workspace",
      "mock.commitDraft": "feat(remote): macOS host & SSH dialog",
      "mock.commitPushBtn": "Commit & Push ⌘⇧↩",
      "mock.diffTabTitle": "Hunk #1 · ssh/connect.rs",
      "mock.stageHunk": "Stage Hunk",
      "mock.unstageHunk": "Unstage",
      "mock.toastAlert": "Build done in 18s · View Terminal",
      "mock.dirScope": "Current dir first · 11 items",
      "mock.dirBadge": "THIS DIR",
      "mock.globalBadge": "GLOBAL",
      "mock.darwinConnected": "macOS Remote Ready",
      "mock.smartPaste": "Smart Paste",
      "mock.saveSshConfig": "Save to ~/.ssh/config",
      "mock.themeDark": "Winc Night",
      "mock.themeLight": "Winc Day",

      "lineage.eyebrow": "Dual-Repository Lineage",
      "lineage.title": "Rooted in upstream craft. Tailored for daily velocity.",
      "lineage.subtitle":
        "Built transparently on top of DEEIX-AI/Winc so you always know the foundation and every focused enhancement added here.",
      "lineage.upBadge": "Upstream Origin",
      "lineage.upDesc":
        "A pure-Rust code workbench initiated by DEEIX-AI — establishing the zero-Electron text core, CPU software rasterizer, IOSurface compositor, and signature S-curve diff ribbon.",
      "lineage.up1": "Zero Electron or Chromium dependency; instant startup and minimal footprint",
      "lineage.up2": "12-crate workspace architecture with previews, syntax highlighting, and remote foundation",
      "lineage.up3": "Official homepage: winc.si",
      "lineage.upBtn1": "Upstream GitHub",
      "lineage.upBtn2": "Visit winc.si",
      "lineage.forkBadge": "Enhanced Fork · Active",
      "lineage.forkDesc":
        "Evolved in shuguangnet/Winc for heavy macOS remote work and rapid Git cycles — shipping native Darwin SSH hosting, smart connect dialogs, hunk staging, Commit Graph, and terminal polish.",
      "lineage.fork1": "Darwin arm64/x86_64 winc-server packaging, signing, and SSH dialog overhaul",
      "lineage.fork2": "Git Staging Area ON by default, Stage/Unstage Hunk, Commit & Push, per-repo drafts",
      "lineage.fork3": "VS Code-style Commit Graph, >=10s command alerts, ⌘R fuzzy history & crash fixes",
      "lineage.forkBtn1": "shuguangnet/Winc",
      "lineage.forkBtn2": "Releases & Notes",

      "enh.eyebrow": "shuguangnet/Winc Enhancements",
      "enh.title": "Every refinement removes a daily friction point.",
      "enh.subtitle":
        "From connecting to a remote Mac mini in one paste, to staging an exact diff hunk without touching the CLI.",
      "enh.c1Kicker": "01 & 02 · Native macOS SSH Workflow",
      "enh.c1Title": "Native macOS remote hosts,<br />connected in a single paste.",
      "enh.c1Desc":
        "Adds full <code>winc-server-Darwin-arm64 / x86_64</code> build, bundle, and signing support. Overhauls the SSH dialog with separate Username fields, smart parsing of full <code>ssh user@host -p ... -i ...</code> commands, one-click Save to <code>~/.ssh/config</code>, last-dir memory, and pinned remote folders.",
      "enh.c1ChipPin": "Pinned Folders",
      "enh.artPasteLabel": "Smart Paste",
      "enh.artSaveBtn": "Save ~/.ssh/config",
      "enh.c2Kicker": "03 & 04 · Precision Git Engine",
      "enh.c2Title": "Stage exact hunks.<br />Commit and push in one chord.",
      "enh.c2Desc":
        "Staging Area is enabled out of the box with fixed staged diff rendering. Side-by-side diffs and context menus support Stage / Unstage Hunk, while the Commit card adds <code>Commit &amp; Push</code> (<code>⌘⇧↩</code>), history recall (<code>⌥↑/↓</code>), and per-repo persistent drafts.",
      "enh.c2ChipDraft": "Per-Repo Drafts",
      "enh.artDraftBadge": "Draft preserved",
      "enh.c3Kicker": "05 · Workbench & Commit Graph",
      "enh.c3Title": "VS Code-grade Git Graph & power-user suite",
      "enh.c3Desc":
        "Multi-branch colored Commit Graph with inline node diffs, Local File History, Cross-file Symbol Rename, Rainbow Brackets, Dual-folder Comparison, Bookmarks drawer, Custom Themes, and Problem Checks.",
      "enh.c4Kicker": "06 · Terminal Alerts, ⌘R & Hardening",
      "enh.c4Title": "Proactive command alerts & rock-solid defaults",
      "enh.c4Desc":
        "Commands running >=10s trigger green/red tab badges, View Terminal toast actions, and desktop notifications. Adds <code>⌘R</code> directory-first fuzzy history, enables core modules by default, fixes sticky-diff maximize SIGABRT, and hardens Linux release CI.",
      "enh.artToastMsg": "Command finished · cargo release · 24.2s",
      "enh.artToastBtn": "View Terminal",
      "enh.artSearch": "Fuzzy search dir-first command history...",

      "perf.eyebrow": "Unburdened Native Speed",
      "perf.title": "Measured in milliseconds. Not seconds.",
      "perf.subtitle":
        "No Chromium runtime or JS bridge. Layout, highlighting, and subpixel rasterization flow straight from Rust to system compositors.",
      "perf.m1Title": "Cold Start",
      "perf.m1Note": "Median of 20 cold launches on macOS — ready before your hands settle.",
      "perf.m2Title": "RAM at 100k Lines",
      "perf.m2Note": "Resident memory footprint with 100,000 source lines open simultaneously.",
      "perf.m3Title": "1 GB File Open",
      "perf.m3Note": "Open multi-hundred-megabyte logs and artifacts natively on macOS.",
      "perf.e1T": "Custom CPU Rasterizer",
      "perf.e1D": "Crisp subpixel text rendering with razor-sharp HiDPI scaling",
      "perf.e2T": "Zero-Copy IOSurface",
      "perf.e2D": "Direct framebuffer composition with macOS WindowServer",
      "perf.e3T": "120Hz Trackpad Physics",
      "perf.e3D": "Pinch-to-zoom, horizontal inertia scrolling, and fluid cursor motion",

      "feat.eyebrow": "Complete Workbench",
      "feat.title": "Everything built in. Zero bloat.",
      "feat.subtitle": "Editing, diffs, document previews, terminal sessions, and calibrated palettes ready out of the box.",
      "feat.f1T": "16 Scientific Palettes + Custom Themes",
      "feat.f1D":
        "Perceptually balanced OKLCH syntax colors across Winc Night, Slate, Day, Paper, Veil, and VS Code series — plus custom theme loading.",
      "feat.f2T": "Rich Previews & External Formatters",
      "feat.f2D":
        "Built-in Markdown (KaTeX math + Mermaid), zoomable SVG, PDF, .docx, and .xlsx/.csv viewers with rustfmt, Prettier, Black, Ruff, and gofmt integration.",
      "feat.f3T": "CLI Precision & 12 Modular Crates",
      "feat.f3D":
        "Jump directly to file:line:col, compare diffs with winc -d, wait on pipes, all engineered cleanly across 12 decoupled Rust crates.",

      "specs.title": "Technical Specifications",
      "specs.sub": "Pure Rust Workspace · Apache-2.0 Open Source",
      "specs.r1k": "Core Language & Toolchain",
      "specs.r2k": "Rendering & Platform Backends",
      "specs.r2v": "Custom CPU subpixel rasterizer · macOS IOSurface zero-copy compositor · Cocoa / X11 / Win32",
      "specs.r3k": "Supported Operating Systems",
      "specs.r4k": "Built-in Languages & Previews",
      "specs.r5k": "Key Additions in shuguangnet/Winc",
      "specs.r5v":
        "Darwin SSH server · Smart connect dialog · Hunk staging & Commit & Push · Commit Graph · ⌘R dir history & >=10s alerts",
      "specs.r6k": "Workspace Crates",

      "dl.loading": "Checking latest shuguangnet/Winc release...",
      "dl.title": "Download Winc today.",
      "dl.subtitle":
        "Detects your OS automatically: direct DMGs for macOS public releases, plus GitHub Actions release builds for Linux and Windows or native source builds.",
      "dl.recommended": "Recommended for You",
      "dl.macDesc": "Universal native feel · Apple Silicon & Intel DMGs with Darwin SSH remote server",
      "dl.macArm": "Download Apple Silicon (.dmg)",
      "dl.macIntel": "Intel x86_64 (.dmg)",
      "dl.allReleases": "shuguangnet Releases",
      "dl.linuxDesc": "x86_64 desktop packages and lightweight static remote SSH server",
      "dl.linuxAppImage": "Get AppImage / CI Artifacts",
      "dl.winDesc": "Native Win32 + DirectWrite rendering · x64 installer & portable archive",
      "dl.winExe": "Get Setup .exe / CI Artifacts",
      "dl.upstreamRel": "Upstream Releases",
      "dl.buildTitle": "Build from source or package a local macOS DMG",
      "dl.buildMeta": "Rust 1.93+ · cargo build / release/macos/package.sh",
      "dl.copyCli": "Copy CLI usage",
      "dl.copyBuild": "Copy build commands",
      "dl.copied": "Copied ✓",
      "dl.ctaMac": "Download for macOS",
      "dl.ctaLinux": "Get Linux Build",
      "dl.ctaWin": "Get Windows Build",
      "dl.latestTagPrefix": "Latest public release: ",
      "dl.latestTagFallback": "Public releases & GitHub Actions artifacts available",

      "footer.note":
        "1. Benchmark figures (119 ms cold start, 52 MB RAM at 100k lines, 220 ms for 1 GB file) reflect macOS reference measurements and vary with hardware and project structure. 2. This site showcases ongoing engineering enhancements in shuguangnet/Winc layered over DEEIX-AI/Winc (Apache-2.0).",
      "footer.tag": "Native Rust Code Workbench · GitHub Pages",
      "footer.colRepo": "Repositories",
      "footer.upSite": "Upstream Site winc.si",
      "footer.colDist": "Distributions",
      "footer.forkRel": "Current Releases",
      "footer.actions": "GitHub Actions Release CI",
      "footer.upRel": "Upstream Releases",
      "footer.colNav": "Navigation",
      "footer.top": "Back to top ↑",
    },
  };

  let currentLang = detectInitialLang();
  let releaseMeta = null; // null = loading, false = fallback, { tagName, dateStr } = loaded

  function renderReleaseBadge() {
    const versionBadge = document.getElementById("release-version");
    if (!versionBadge) return;
    const dict = TRANSLATIONS[currentLang] || TRANSLATIONS["zh-CN"];
    if (releaseMeta && releaseMeta.tagName) {
      versionBadge.textContent = `${dict["dl.latestTagPrefix"]}${releaseMeta.tagName}${releaseMeta.dateStr}`;
    } else if (releaseMeta === false) {
      versionBadge.textContent = dict["dl.latestTagFallback"];
    } else {
      versionBadge.textContent = dict["dl.loading"];
    }
  }

  function detectInitialLang() {
    try {
      const saved = localStorage.getItem("winc_site_lang");
      if (saved === "zh-CN" || saved === "en-US") return saved;
    } catch (_) {}
    const nav = (navigator.language || "zh-CN").toLowerCase();
    return nav.startsWith("zh") ? "zh-CN" : "en-US";
  }

  function detectOS() {
    const ua = (navigator.userAgent || "").toLowerCase();
    const pf = (navigator.platform || "").toLowerCase();
    if (pf.includes("mac") || ua.includes("mac os")) return "macos";
    if (pf.includes("win") || ua.includes("windows")) return "windows";
    if (pf.includes("linux") || ua.includes("linux")) return "linux";
    return "macos";
  }

  function applyLanguage(lang) {
    currentLang = lang;
    const dict = TRANSLATIONS[lang] || TRANSLATIONS["zh-CN"];
    document.documentElement.lang = lang;

    document.querySelectorAll("[data-i18n]").forEach((el) => {
      const key = el.getAttribute("data-i18n");
      if (key && Object.prototype.hasOwnProperty.call(dict, key)) {
        el.textContent = dict[key];
      }
    });

    document.querySelectorAll("[data-i18n-html]").forEach((el) => {
      const key = el.getAttribute("data-i18n-html");
      if (key && Object.prototype.hasOwnProperty.call(dict, key)) {
        el.innerHTML = dict[key];
      }
    });

    const toggle = document.getElementById("lang-toggle");
    if (toggle) toggle.textContent = lang === "zh-CN" ? "EN" : "中文";

    updatePrimaryCTAForOS(dict);
    renderReleaseBadge();

    try {
      localStorage.setItem("winc_site_lang", lang);
    } catch (_) {}
  }

  function updatePrimaryCTAForOS(dict) {
    const os = detectOS();
    const heroLabel = document.getElementById("hero-download-label");
    if (heroLabel) {
      heroLabel.textContent =
        os === "windows" ? dict["dl.ctaWin"] : os === "linux" ? dict["dl.ctaLinux"] : dict["dl.ctaMac"];
    }
    document.querySelectorAll(".dl-tile[data-platform]").forEach((card) => {
      const isMatch = card.getAttribute("data-platform") === os;
      card.classList.toggle("is-recommended", isMatch);
    });
  }

  function wireMockupTabs() {
    const tabs = document.querySelectorAll(".winc-seg-btn[data-mode]");
    const panes = document.querySelectorAll(".winc-pane[data-pane]");
    tabs.forEach((btn) => {
      btn.addEventListener("click", () => {
        const mode = btn.getAttribute("data-mode");
        tabs.forEach((t) => {
          const active = t === btn;
          t.classList.toggle("is-active", active);
          t.setAttribute("aria-selected", active ? "true" : "false");
        });
        panes.forEach((p) => p.classList.toggle("is-active", p.getAttribute("data-pane") === mode));
      });
    });

    const mockup = document.getElementById("winc-mockup");
    const themeBtns = document.querySelectorAll("[data-set-theme]");
    const accentChip = document.querySelector(".sb-accent-chip");
    themeBtns.forEach((btn) => {
      btn.addEventListener("click", () => {
        const theme = btn.getAttribute("data-set-theme") === "light" ? "light" : "dark";
        if (mockup) mockup.setAttribute("data-theme", theme);
        themeBtns.forEach((b) => b.classList.toggle("is-active", b === btn));
        if (accentChip) accentChip.textContent = theme === "light" ? "WINC DAY" : "WINC NIGHT";
      });
    });
  }

  function wireClipboardButtons() {
    const installCopy = (btn, text) => {
      if (!btn) return;
      btn.addEventListener("click", async () => {
        const dict = TRANSLATIONS[currentLang];
        const prev = btn.textContent;
        try {
          if (navigator.clipboard && navigator.clipboard.writeText) {
            await navigator.clipboard.writeText(text);
          }
          btn.textContent = dict["dl.copied"];
          setTimeout(() => {
            const key = btn.getAttribute("data-i18n");
            btn.textContent = (key && TRANSLATIONS[currentLang][key]) || prev;
          }, 1600);
        } catch (_) {}
      });
    };

    installCopy(
      document.getElementById("copy-build"),
      "git clone https://github.com/shuguangnet/Winc.git && cd Winc && cargo build --release -p winc-app\n./release/macos/package.sh --arch arm64"
    );
    installCopy(
      document.getElementById("copy-cli"),
      "winc .\nwinc crates/winc-app/src/main.rs:42\nwinc -d before.rs after.rs\nwinc -n . && winc --wait"
    );
  }

  async function loadLatestRelease() {
    const versionBadge = document.getElementById("release-version");
    const setLink = (id, url) => {
      const el = document.getElementById(id);
      if (el && url) el.href = url;
    };

    try {
      const res = await fetch(REPO_API, { headers: { Accept: "application/vnd.github+json" } });
      if (!res.ok) throw new Error("HTTP " + res.status);
      const releases = await res.json();
      const pub = Array.isArray(releases) ? releases.find((r) => !r.draft) : null;
      if (!pub || !Array.isArray(pub.assets)) throw new Error("No public release");

      const findAsset = (re) => pub.assets.find((a) => re.test(a.name))?.browser_download_url;
      setLink("dl-mac-arm64", findAsset(/arm64.*\.dmg$/i) || pub.html_url || RELEASE_FALLBACK_URL);
      setLink("dl-mac-x64", findAsset(/(x86_64|x64|intel).*\.dmg$/i) || pub.html_url || RELEASE_FALLBACK_URL);
      setLink("dl-linux-appimage", findAsset(/\.AppImage$/i) || ACTIONS_RELEASE_URL);
      setLink("dl-linux-deb", findAsset(/\.deb$/i) || ACTIONS_RELEASE_URL);
      setLink("dl-linux-rpm", findAsset(/\.rpm$/i) || ACTIONS_RELEASE_URL);
      setLink("dl-win-exe", findAsset(/\.exe$/i) || ACTIONS_RELEASE_URL);
      setLink("dl-win-msi", findAsset(/\.msi$/i) || ACTIONS_RELEASE_URL);
      setLink("dl-win-zip", findAsset(/win.*\.zip$/i) || ACTIONS_RELEASE_URL);

      releaseMeta = {
        tagName: pub.tag_name,
        dateStr: pub.published_at ? ` · ${pub.published_at.slice(0, 10)}` : "",
      };
      renderReleaseBadge();
    } catch (_) {
      releaseMeta = false;
      renderReleaseBadge();
    }
  }

  function init() {
    const toggle = document.getElementById("lang-toggle");
    if (toggle) {
      toggle.addEventListener("click", () => {
        applyLanguage(currentLang === "zh-CN" ? "en-US" : "zh-CN");
      });
    }

    applyLanguage(currentLang);
    wireMockupTabs();
    wireClipboardButtons();
    loadLatestRelease();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
