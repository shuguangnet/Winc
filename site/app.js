(() => {
  const REPO = "shuguangnet/Winc";
  const RELEASES_PAGE = `https://github.com/${REPO}/releases`;

  const i18n = {
    "zh-CN": {
      "nav.overview": "概览",
      "nav.performance": "性能",
      "nav.features": "特性",
      "nav.architecture": "架构",
      "nav.download": "下载",
      "nav.get": "获取 Winc",
      "hero.eyebrow": "Winc · Rust 原生桌面编辑器",
      "hero.title": "轻若无物。<br />快如闪电。",
      "hero.sub": "以 Rust 与自研渲染引擎打造。0.1 秒直达首帧，十万行代码仅占 52 MB 内存，每一次敲击、滚动与差异审阅都即时响应。",
      "hero.download": "下载 Winc",
      "hero.downloadMac": "下载 macOS 版",
      "hero.downloadLinux": "下载 Linux 版",
      "hero.downloadWin": "下载 Windows 版",
      "hero.github": "在 GitHub 查看",
      "hero.meta": "支持 macOS（Apple 芯片 / Intel）、Linux 与 Windows · Apache-2.0 开源",
      "mock.tabEditor": "编辑器",
      "mock.tabDiff": "Git 差异",
      "mock.tabTerminal": "终端 · ⌘R",
      "mock.tabRemote": "SSH 远程",
      "mock.explorer": "项目文件",
      "mock.stageHunk": "暂存此更改块",
      "mock.workingTree": "工作区 · sticky.rs",
      "mock.toastMsg": "「cargo build --release」已完成（14.2 s）",
      "mock.toastBtn": "查看终端",
      "mock.hpHint": "↩ 填入 · ⌘↩ 运行",
      "mock.thisDir": "当前目录",
      "mock.sshTitle": "连接到远程主机",
      "mock.sshPaste": "已智能解析粘贴命令：ssh shuguang@macmini.local -p 2222",
      "mock.sshUser": "用户名",
      "mock.sshHost": "主机",
      "mock.sshPort": "端口",
      "mock.dark": "深色外观",
      "mock.light": "浅色外观",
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
      "feat.eyebrow": "为专注而生",
      "feat.title": "顺手的工具，全都恰到好处。",
      "feat.gitTag": "Git 工作流",
      "feat.gitTitle": "审阅、按块暂存、一键提交并推送。",
      "feat.gitDesc": "词级高亮并排差异、差异视图右键按块暂存与取消暂存、Commit & Push 快捷提交、按仓库保存草稿与历史说明，以及提交图谱、储藏管理和逐行 Blame。",
      "feat.termTag": "内置终端",
      "feat.termTitle": "长命令提醒，⌘R 历史秒搜。",
      "feat.termDesc": "支持水平/垂直分屏与独立 PTY 辅助进程。构建超过 10 秒结束时给出绿/红标签徽章与桌面系统通知；按下 ⌘R 按当前目录优先模糊检索命令历史，并自动加载项目 Python 虚拟环境。",
      "feat.sshTag": "原生 SSH 远程",
      "feat.sshTitle": "直连 macOS 与 Linux 主机。",
      "feat.sshDesc": "智能粘贴解析完整 ssh 命令、独立用户名与密钥栏位、一键保存至 ~/.ssh/config、记忆上次目录与常用目录置顶；完整支持远端编辑、搜索、Git 与终端，Windows 亦支持 WSL。",
      "feat.previewTag": "全能预览",
      "feat.previewTitle": "源码与文档，一屏兼得。",
      "feat.previewDesc": "内置 Markdown（含数学公式与 Mermaid 图表）、SVG、图片无极缩放、PDF、Word（.docx）与表格（.xlsx / .csv）原生预览，随时一键切回源码。",
      "feat.editTag": "高效编辑",
      "feat.editTitle": "多光标、Vim 模式与零配置格式化。",
      "feat.editDesc": "流畅多光标、全项目正则查找替换、原生输入法、实验性 Vim 模式、无需重型 LSP 的轻量定义与引用跳转，并无缝调用 rustfmt、Prettier、Ruff、gofmt。",
      "feat.uiTag": "外观与细节",
      "feat.uiTitle": "16 套精心调校的主题，完整中英双语。",
      "feat.uiDesc": "浅色与深色一应俱全，支持跟随系统外观自动切换、岛屿式圆角卡片布局、触控板与触摸屏精细手势。Git、终端与 SSH 模块均默认开箱即用，也可按需单独开关。",
      "arch.eyebrow": "精工架构",
      "arch.title": "纯 Rust 模块化内核，<br />与命令行天生默契。",
      "arch.desc": "整个工程按职责拆分为独立的 Rust Crate：文本与差异核心（winc-core）、词法高亮（winc-syntax）、自研渲染器（winc-render）、伪终端进程（winc-pty）与远端守护进程（winc-server）。",
      "arch.cliTitle": "命令行工具 · CLI",
      "arch.copy": "复制",
      "arch.copied": "已复制",
      "dl.eyebrow": "立即体验",
      "dl.title": "选择你的平台，即刻启程。",
      "dl.latest": "最新版本",
      "dl.allReleases": "查看全部历史版本与 SHA256 校验 ›",
      "dl.recommended": "推荐用于你的设备",
      "dl.macReq": "macOS 11 及以上 · Apple 芯片与 Intel 原生支持",
      "dl.macArm": "下载 Apple 芯片版 (.dmg)",
      "dl.macX64": "下载 Intel 版 (.dmg)",
      "dl.linuxReq": "x86_64 · X11 与 Wayland · AppImage / deb / rpm / Arch",
      "dl.winReq": "Windows 10 1809 及以上 · x86_64 · 支持 WSL",
      "dl.winExe": "下载安装程序 (.exe)",
      "dl.winZip": "便携 ZIP",
      "footer.note": "Winc 以 Apache-2.0 协议开源，采用 Rust 2024 构建。下载包与构建产物均托管于 GitHub Releases。",
    },
    "en-US": {
      "nav.overview": "Overview",
      "nav.performance": "Performance",
      "nav.features": "Features",
      "nav.architecture": "Architecture",
      "nav.download": "Download",
      "nav.get": "Get Winc",
      "hero.eyebrow": "Winc · Native Rust Code Editor",
      "hero.title": "Lighter than air.<br />Faster than thought.",
      "hero.sub": "Built with Rust and its own rendering engine. Cold start in 0.1 seconds, 52 MB of memory with 100,000 lines open — every keystroke, scroll, and diff feels instantaneous.",
      "hero.download": "Download Winc",
      "hero.downloadMac": "Download for macOS",
      "hero.downloadLinux": "Download for Linux",
      "hero.downloadWin": "Download for Windows",
      "hero.github": "View on GitHub",
      "hero.meta": "For macOS (Apple Silicon & Intel), Linux, and Windows · Open-source Apache-2.0",
      "mock.tabEditor": "Editor",
      "mock.tabDiff": "Git Diff",
      "mock.tabTerminal": "Terminal · ⌘R",
      "mock.tabRemote": "SSH Remote",
      "mock.explorer": "Explorer",
      "mock.stageHunk": "Stage Hunk",
      "mock.workingTree": "Working Tree · sticky.rs",
      "mock.toastMsg": "“cargo build --release” finished (14.2 s)",
      "mock.toastBtn": "View Terminal",
      "mock.hpHint": "↩ Insert · ⌘↩ Run",
      "mock.thisDir": "This folder",
      "mock.sshTitle": "Connect to Remote Host",
      "mock.sshPaste": "Parsed pasted command: ssh shuguang@macmini.local -p 2222",
      "mock.sshUser": "Username",
      "mock.sshHost": "Host",
      "mock.sshPort": "Port",
      "mock.dark": "Dark",
      "mock.light": "Light",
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
      "feat.eyebrow": "Designed for Focus",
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
      "feat.editDesc": "Fast multi-cursor editing, project-wide regex search & replace, native IME, experimental Vim mode, lightweight go-to-definition without a heavy LSP, and rustfmt/Prettier/Ruff/gofmt.",
      "feat.uiTag": "Craft & Polish",
      "feat.uiTitle": "Sixteen curated themes. Full English & Chinese UI.",
      "feat.uiDesc": "Light and dark themes with island-card geometry, crisp typography, and fluid trackpad & touch gestures. Git, Terminal, and SSH work out of the box and can each be toggled off.",
      "arch.eyebrow": "Architecture",
      "arch.title": "Modular Rust core.<br />Native to your CLI.",
      "arch.desc": "Cleanly split into focused Rust crates: winc-core for text and diffing, winc-syntax for lexers, winc-render for rasterization, winc-pty for terminals, and winc-server for remote SSH hosts.",
      "arch.cliTitle": "Command Line · CLI",
      "arch.copy": "Copy",
      "arch.copied": "Copied",
      "dl.eyebrow": "Get Started",
      "dl.title": "Choose your platform.",
      "dl.latest": "Latest release",
      "dl.allReleases": "All releases & SHA256SUMS ›",
      "dl.recommended": "Recommended for your device",
      "dl.macReq": "macOS 11 or later · Native Apple Silicon & Intel",
      "dl.macArm": "Download for Apple Silicon (.dmg)",
      "dl.macX64": "Download for Intel (.dmg)",
      "dl.linuxReq": "x86_64 · X11 & Wayland · AppImage / deb / rpm / Arch",
      "dl.winReq": "Windows 10 1809 or later · x86_64 · WSL ready",
      "dl.winExe": "Download Installer (.exe)",
      "dl.winZip": "Portable ZIP",
      "footer.note": "Winc is open-source under the Apache-2.0 License, built with Rust 2024. Releases are hosted on GitHub.",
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

  // Highlight recommended platform card
  document.querySelectorAll(".dl-card").forEach((card) => {
    if (card.getAttribute("data-platform") === detectedOS) {
      card.classList.add("is-recommended");
    }
  });

  // Language switcher
  document.getElementById("lang-toggle")?.addEventListener("click", () => {
    lang = lang === "zh-CN" ? "en-US" : "zh-CN";
    localStorage.setItem("winc-site-lang", lang);
    applyLang();
  });

  // Interactive mockup mode tabs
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

  // Mockup Light / Dark switcher
  const mockup = document.getElementById("winc-mockup");
  const themeBtns = document.querySelectorAll("[data-set-theme]");
  themeBtns.forEach((btn) => {
    btn.addEventListener("click", () => {
      const theme = btn.getAttribute("data-set-theme");
      if (mockup && theme) mockup.setAttribute("data-theme", theme);
      themeBtns.forEach((b) => b.classList.toggle("is-active", b === btn));
    });
  });

  // Copy CLI snippet
  const copyBtn = document.getElementById("copy-cli");
  copyBtn?.addEventListener("click", async () => {
    const raw = [
      "winc .",
      "winc src/main.rs:44:12",
      "winc --wait COMMIT_EDITMSG",
      "cargo build 2>&1 | winc -",
    ].join("\n");
    try {
      await navigator.clipboard.writeText(raw);
      copyBtn.textContent = i18n[lang]["arch.copied"];
      setTimeout(() => {
        copyBtn.textContent = i18n[lang]["arch.copy"];
      }, 1600);
    } catch {
      // Clipboard unavailable in insecure context
    }
  });

  // Scroll reveal
  const observer = new IntersectionObserver(
    (entries) => {
      entries.forEach((entry) => {
        if (entry.isIntersecting) {
          entry.target.classList.add("is-in");
          observer.unobserve(entry.target);
        }
      });
    },
    { threshold: 0.12 }
  );
  document.querySelectorAll(".reveal").forEach((el) => observer.observe(el));

  // Hydrate latest GitHub Release assets dynamically
  async function loadLatestRelease() {
    try {
      const res = await fetch(`https://api.github.com/repos/${REPO}/releases?per_page=5`, {
        headers: { Accept: "application/vnd.github+json" },
      });
      if (!res.ok) return;
      const releases = await res.json();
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
      setHref("dl-linux-appimage", appImage || release.html_url || RELEASES_PAGE);
      setHref("dl-linux-deb", deb || release.html_url || RELEASES_PAGE);
      setHref("dl-linux-rpm", rpm || release.html_url || RELEASES_PAGE);
      setHref("dl-win-exe", exe || release.html_url || RELEASES_PAGE);
      setHref("dl-win-msi", msi || release.html_url || RELEASES_PAGE);
      setHref("dl-win-zip", zip || release.html_url || RELEASES_PAGE);
    } catch {
      // Keep static GitHub Releases links as fallback
    }
  }

  applyLang();
  loadLatestRelease();
})();
