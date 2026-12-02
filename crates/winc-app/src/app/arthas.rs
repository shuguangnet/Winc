//! Java Arthas 热部署与反编译助手（阿里云 OSS + Erda 容器场景）。
//!
//! 从当前打开的 `.java` 源码提取全限定类名与光标所在方法，支持：
//! - 弹窗配置 OSS 上传地址、AccessKey（Secret 存系统钥匙串）、Erda 内网下载域名与热部署模式；
//! - 后台自动增量编译 Maven/Gradle 模块，收集主类与 `$*.class` 内部类上传至 OSS 并生成签名链接；
//! - 一键复制面向 Erda Pod 终端的单行热部署脚本、Arthas 会话命令以及 `jad`/`sc`/`watch`/`trace` 诊断命令。

pub(crate) mod commands;
pub(crate) mod java;
pub(crate) mod oss;

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{SystemTime, UNIX_EPOCH};

use winc_config::Config;
use winc_core::Lines;
use winc_i18n::t;

use self::commands::HotSwapCommandKind;
use self::java::JavaTarget;
use self::oss::OssConfig;
use super::git::form::{FormDialog, FormKind, FormPlan};
use super::git::question::{QuestionInput, QuestionView};
use super::{App, NoticeAction, TextField, UserEvent};
use crate::layout::DialogPart;

/// 不需要上传 OSS、直接按当前 Java 光标上下文复制到剪贴板的 Arthas 命令种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArthasCopyKind {
    /// 反编译当前类：`jad --source-only <FQCN>`。
    JadClass,
    /// 反编译当前方法：`jad --source-only <FQCN> <method>`。
    JadMethod,
    /// 查看类加载器哈希：`sc -d <FQCN>`。
    ClassLoader,
    /// 观测方法入参、返回值与异常：`watch`。
    Watch,
    /// 追踪方法调用耗时：`trace`。
    Trace,
}

/// 后台编译上传任务的完成结果。
pub(crate) struct ArthasSuccess {
    /// 已复制到剪贴板的主命令文本。
    pub command: String,
    /// 点击提示条「查看输出」后展示的完整命令说明（含热部署脚本、反编译验证与排查命令）。
    pub preview: String,
    /// 目标类名（用于成功提示）。
    pub class_name: String,
    /// 上传的 `.class` 文件个数（含内部类/Lambda）。
    pub file_count: usize,
    /// 命令形态。
    pub kind: HotSwapCommandKind,
}

/// `App` 上持有的 Arthas 热部署运行状态。
#[derive(Default)]
pub struct ArthasState {
    /// 正在后台执行的编译与 OSS 上传任务通道。
    pub(crate) in_flight: Option<mpsc::Receiver<Result<ArthasSuccess, String>>>,
    /// 触发热部署时若尚未配置 OSS，先弹出配置框，保存后自动继续此任务。
    pub(crate) pending_hot_swap: Option<HotSwapCommandKind>,
}

/// 返回 Arthas OSS 配置对话框的展示文案与输入框定义。
pub(crate) fn oss_dialog_view() -> QuestionView {
    let input = |label, placeholder| QuestionInput { label, placeholder };
    QuestionView {
        title: t!("arthas-oss-dialog-title").to_owned(),
        message: Some(t!("arthas-oss-dialog-hint").to_owned()),
        message_lines: 1,
        values: Vec::new(),
        inputs: vec![
            input(
                t!("arthas-oss-dialog-url"),
                t!("arthas-oss-dialog-url-placeholder"),
            ),
            input(
                t!("arthas-oss-dialog-ak"),
                t!("arthas-oss-dialog-ak-placeholder"),
            ),
            input(
                t!("arthas-oss-dialog-sk"),
                t!("arthas-oss-dialog-sk-placeholder"),
            ),
            input(
                t!("arthas-oss-dialog-download"),
                t!("arthas-oss-dialog-download-placeholder"),
            ),
        ],
        confirm: t!("common-save"),
    }
}

impl App {
    /// 当前活动标签是否为 Java 源码文件。
    pub(in crate::app) fn active_is_java(&self) -> bool {
        self.editor.active().is_some_and(is_java_doc)
    }

    /// 提取当前活动 Java 文档在光标位置处的类名与方法信息。
    pub(in crate::app) fn active_java_target(&self) -> Option<JavaTarget> {
        let doc = self.editor.active()?;
        if !is_java_doc(doc) {
            return None;
        }
        let cursor_line = doc.text().line_of(doc.selection.head);
        let stem = doc
            .path
            .as_deref()
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str());
        let source = doc.text().rope()?.to_string();
        java::analyze_java(&source, cursor_line, stem)
    }

    /// 打开 Arthas OSS 配置对话框，预填已有配置与系统钥匙串中的 `AccessKeySecret`。
    pub(in crate::app) fn open_arthas_oss_dialog(&mut self) {
        let address = oss::format_oss_address(
            self.config.arthas_oss_endpoint.as_deref().unwrap_or(""),
            self.config.arthas_oss_bucket.as_deref().unwrap_or(""),
            self.config.arthas_oss_prefix.as_deref().unwrap_or(""),
        );
        let mut first = TextField::default();
        first.insert(&address);
        self.show_form_dialog(FormKind::ArthasOss, first, DialogPart::Branch);

        let ak = self
            .config
            .arthas_oss_access_key_id
            .as_deref()
            .unwrap_or("")
            .to_owned();
        let saved_secret = match (
            self.config.arthas_oss_endpoint.as_deref(),
            self.config.arthas_oss_bucket.as_deref(),
            self.config.arthas_oss_access_key_id.as_deref(),
        ) {
            (Some(ep), Some(bucket), Some(ak_id)) => {
                crate::credentials::oss_secret(ep, bucket, ak_id).unwrap_or_default()
            }
            _ => String::new(),
        };
        let download = self
            .config
            .arthas_oss_download_endpoint
            .as_deref()
            .unwrap_or("")
            .to_owned();
        let use_redefine = self.config.arthas_use_redefine.unwrap_or(false);

        if let Some(dialog) = &mut self.overlays.form_dialog {
            dialog.second = TextField::default();
            dialog.second.insert(&ak);
            dialog.third = TextField::masked();
            dialog.third.insert(&saved_secret);
            dialog.fourth = TextField::default();
            dialog.fourth.insert(&download);
            dialog.checkout = use_redefine;
        }
    }

    /// 校验 Arthas OSS 对话框输入是否完整，决定主按钮是否可点。
    pub(in crate::app) fn arthas_oss_plan(&self, dialog: &FormDialog) -> FormPlan {
        let raw_url = dialog.name.text().trim();
        let ak = dialog.second.text().trim();
        let sk = dialog.third.text().trim();
        let fallback_ep = self.config.arthas_oss_endpoint.as_deref();

        let problem =
            if !raw_url.is_empty() && oss::parse_oss_address(raw_url, fallback_ep).is_none() {
                Some(t!("arthas-oss-dialog-invalid-url"))
            } else if !raw_url.is_empty() && ak.is_empty() {
                Some(t!("arthas-oss-dialog-missing-ak"))
            } else if !raw_url.is_empty() && !ak.is_empty() && sk.is_empty() {
                Some(t!("arthas-oss-dialog-missing-sk"))
            } else {
                None
            };

        let enabled = !raw_url.is_empty() && !ak.is_empty() && !sk.is_empty() && problem.is_none();
        FormPlan {
            enabled,
            problem: problem.map(str::to_owned),
            confirm: t!("common-save"),
            base: String::new(),
            base_enabled: false,
            dir: None,
        }
    }

    /// 保存 Arthas OSS 配置（非密钥字段写入 `config.json`，Secret 写入系统钥匙串）。
    pub(in crate::app) fn submit_arthas_oss(&mut self) {
        let Some(dialog) = &self.overlays.form_dialog else {
            return;
        };
        let raw_url = dialog.name.text().trim().to_owned();
        let ak = dialog.second.text().trim().to_owned();
        let sk = dialog.third.text().trim().to_owned();
        let download = dialog.fourth.text().trim().to_owned();
        let use_redefine = dialog.checkout;

        let Some(parsed) =
            oss::parse_oss_address(&raw_url, self.config.arthas_oss_endpoint.as_deref())
        else {
            if let Some(dialog) = &mut self.overlays.form_dialog {
                dialog.error = Some(t!("arthas-oss-dialog-invalid-url").to_owned());
            }
            return;
        };

        if !crate::credentials::save_oss_secret(&parsed.endpoint, &parsed.bucket, &ak, &sk) {
            if let Some(dialog) = &mut self.overlays.form_dialog {
                dialog.error = Some(t!("arthas-oss-secret-save-failed").to_owned());
            }
            return;
        }

        self.config.arthas_oss_endpoint = Some(parsed.endpoint);
        self.config.arthas_oss_bucket = Some(parsed.bucket);
        self.config.arthas_oss_prefix = (!parsed.prefix.is_empty()).then_some(parsed.prefix);
        self.config.arthas_oss_download_endpoint = (!download.is_empty()).then_some(download);
        self.config.arthas_oss_access_key_id = Some(ak);
        self.config.arthas_use_redefine = Some(use_redefine);
        self.save_config();
        let pending = self.arthas.pending_hot_swap.take();
        self.close_form_dialog();

        if let Some(pending) = pending {
            self.run_arthas_hot_swap(pending);
        } else {
            self.notify(t!("arthas-oss-saved"));
        }
    }

    /// 构造已就绪的 OSS 配置；未配置完整时返回 `None`。
    fn resolved_oss_config(&self) -> Option<OssConfig> {
        let endpoint = self
            .config
            .arthas_oss_endpoint
            .as_deref()
            .map(oss::strip_scheme_and_path)
            .filter(|s| !s.is_empty())?;
        let bucket = self
            .config
            .arthas_oss_bucket
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())?
            .to_owned();
        let ak = self
            .config
            .arthas_oss_access_key_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())?
            .to_owned();
        let sk = crate::credentials::oss_secret(&endpoint, &bucket, &ak)?;
        let prefix = self
            .config
            .arthas_oss_prefix
            .as_deref()
            .map(|p| p.trim_matches('/').to_owned())
            .unwrap_or_default();
        let download_endpoint = self
            .config
            .arthas_oss_download_endpoint
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let url_expire_secs = self
            .config
            .arthas_oss_url_expire_secs
            .unwrap_or(Config::ARTHAS_URL_EXPIRE_DEFAULT);
        Some(OssConfig {
            upload_endpoint: endpoint,
            download_endpoint,
            bucket,
            prefix,
            access_key_id: ak,
            access_key_secret: sk,
            url_expire_secs,
        })
    }

    /// 触发 Arthas 热部署命令生成：编译（如需要）、上传 `.class` 到 OSS 并复制 Erda/Arthas 命令。
    pub(in crate::app) fn run_arthas_hot_swap(&mut self, kind: HotSwapCommandKind) {
        if self.arthas.in_flight.is_some() {
            self.notify(t!("arthas-busy"));
            return;
        }
        let Some(doc) = self.editor.active() else {
            self.notify(t!("arthas-not-java"));
            return;
        };
        if !is_java_doc(doc) {
            self.notify(t!("arthas-not-java"));
            return;
        }
        let Some(path) = doc.path.clone() else {
            self.notify(t!("arthas-unsaved-file"));
            return;
        };
        if winc_backend::is_remote(&path) {
            self.notify(t!("arthas-remote-unsupported"));
            return;
        }
        let Some(target) = self.active_java_target() else {
            self.notify(t!("arthas-no-class"));
            return;
        };
        let Some(oss_cfg) = self.resolved_oss_config() else {
            self.arthas.pending_hot_swap = Some(kind);
            self.open_arthas_oss_dialog();
            self.notify(t!("arthas-oss-configure-first"));
            return;
        };

        // 若源码已修改但尚未落盘，先保存当前文件，避免编译旧代码。
        if doc.is_dirty() {
            self.save_active();
        }

        let auto_compile = self.config.arthas_auto_compile.unwrap_or(true);
        let use_redefine = self.config.arthas_use_redefine.unwrap_or(false);
        let boot_url = self.config.arthas_boot_url.clone();

        self.notify(t!("arthas-uploading", class = target.outer_class.as_str()));

        let (tx, rx) = mpsc::channel();
        self.arthas.in_flight = Some(rx);
        self.spawn_blocking_then(UserEvent::ArthasDone, move || {
            let result = execute_hot_swap(
                path,
                target,
                oss_cfg,
                auto_compile,
                use_redefine,
                boot_url,
                kind,
            );
            let _ = tx.send(result);
        });
    }

    /// 接收后台编译与 OSS 上传结果：成功时写入剪贴板并弹出带「查看输出」按钮的提示条。
    pub(in crate::app) fn poll_arthas(&mut self) {
        let Some(rx) = self.arthas.in_flight.take() else {
            return;
        };
        let Ok(result) = rx.try_recv() else {
            self.arthas.in_flight = Some(rx);
            return;
        };
        match result {
            Ok(done) => {
                self.set_clipboard(done.command, false);
                let msg = match done.kind {
                    HotSwapCommandKind::ErdaOneLiner => t!(
                        "arthas-copied-erda",
                        class = done.class_name.as_str(),
                        count = done.file_count
                    ),
                    HotSwapCommandKind::ArthasSession => t!(
                        "arthas-copied-session",
                        class = done.class_name.as_str(),
                        count = done.file_count
                    ),
                };
                self.notify_with(msg, NoticeAction::ShowOutput(done.preview));
            }
            Err(error) => {
                self.notify(t!("arthas-failed", error = error));
            }
        }
    }

    /// 生成并直接复制无需上传 OSS 的 Arthas 诊断/反编译命令（`jad`/`sc`/`watch`/`trace`）。
    pub(in crate::app) fn run_arthas_copy_command(&mut self, kind: ArthasCopyKind) {
        let Some(target) = self.active_java_target() else {
            self.notify(t!("arthas-not-java"));
            return;
        };
        let command = match kind {
            ArthasCopyKind::JadClass => commands::build_jad_class(&target.fqcn),
            ArthasCopyKind::JadMethod => {
                let Some(method) = target.method.as_deref() else {
                    self.notify(t!("arthas-no-method"));
                    return;
                };
                commands::build_jad_method(&target.fqcn, method)
            }
            ArthasCopyKind::ClassLoader => commands::build_sc_command(&target.fqcn),
            ArthasCopyKind::Watch => {
                let Some(method) = target.method.as_deref() else {
                    self.notify(t!("arthas-no-method"));
                    return;
                };
                commands::build_watch_command(&target.fqcn, method)
            }
            ArthasCopyKind::Trace => {
                let Some(method) = target.method.as_deref() else {
                    self.notify(t!("arthas-no-method"));
                    return;
                };
                commands::build_trace_command(&target.fqcn, method)
            }
        };
        self.set_clipboard(command.clone(), false);
        self.notify(t!("arthas-command-copied", command = command));
    }
}

/// 后台执行：定位构建上下文 -> 按需增量编译 -> 采集 `.class` -> 上传 OSS -> 生成 Erda 命令。
fn execute_hot_swap(
    java_path: PathBuf,
    target: JavaTarget,
    oss_cfg: OssConfig,
    auto_compile: bool,
    use_redefine: bool,
    boot_url: Option<String>,
    kind: HotSwapCommandKind,
) -> Result<ArthasSuccess, String> {
    let build_ctx =
        java::locate_java_build(&java_path).ok_or_else(|| t!("arthas-no-build-root").to_owned())?;

    let mut class_files = java::collect_class_files(&build_ctx.classes_dir, &target.outer_fqcn);
    if auto_compile && java::needs_compile(&java_path, &class_files) {
        java::compile_java_module(&build_ctx)?;
        class_files = java::collect_class_files(&build_ctx.classes_dir, &target.outer_fqcn);
    }
    if class_files.is_empty() {
        return Err(t!(
            "arthas-class-not-found",
            class = target.outer_fqcn.as_str(),
            dir = build_ctx.classes_dir.display().to_string()
        ));
    }

    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let batch_id = format!("{now_ms}");

    let mut uploaded = Vec::with_capacity(class_files.len());
    for file in &class_files {
        let name = file
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| "无效的 .class 文件名".to_owned())?
            .to_owned();
        let key = oss::build_object_key(&oss_cfg.prefix, &batch_id, &name);
        let download_url = oss::upload_class_file(&oss_cfg, file, &key)?;
        uploaded.push((name, download_url));
    }

    let command = match kind {
        HotSwapCommandKind::ErdaOneLiner => commands::build_erda_hot_swap_command(
            &uploaded,
            &batch_id,
            use_redefine,
            boot_url.as_deref(),
        ),
        HotSwapCommandKind::ArthasSession => commands::build_session_hot_swap_command(
            &uploaded,
            &batch_id,
            &target.fqcn,
            use_redefine,
        ),
    };

    let jad = match target.method.as_deref() {
        Some(method) => commands::build_jad_method(&target.fqcn, method),
        None => commands::build_jad_class(&target.fqcn),
    };
    let sc = commands::build_sc_command(&target.fqcn);
    let file_list = uploaded
        .iter()
        .map(|(name, url)| format!("- {name}\n  {url}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mode_label = if use_redefine {
        "redefine"
    } else {
        "retransform"
    };
    let preview = format!(
        "# Winc Arthas Hot Swap ({mode_label})\n\
         # Class: {fqcn}\n\
         # Uploaded ({count}):\n\
         {file_list}\n\n\
         ## 1. 已复制到剪贴板的命令（直接粘贴到 Erda 容器终端）\n\
         {command}\n\n\
         ## 2. 热部署后反编译校验（Arthas 会话内执行）\n\
         {jad}\n\n\
         ## 3. 若遇多 ClassLoader（如 Spring Boot LaunchedURLClassLoader）先查 hash\n\
         {sc}\n\
         # 注意：JVM 仅允许修改方法体；新增/删减字段或修改方法签名会被 JVM 拒绝。\n",
        fqcn = target.fqcn,
        count = uploaded.len(),
    );

    Ok(ArthasSuccess {
        command,
        preview,
        class_name: target.outer_class,
        file_count: uploaded.len(),
        kind,
    })
}

/// 判断一个文档是否是 Java 源码文件。
pub(in crate::app) fn is_java_doc(doc: &winc_editor::Document) -> bool {
    doc.highlighter.language().id == "java"
        || doc
            .path
            .as_deref()
            .and_then(|p| p.extension())
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("java"))
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "测试在临时目录创建本机样例 Java 文件"
)]
mod tests {
    use super::*;
    use crate::keymap::Action;

    fn test_app() -> App {
        App::new(
            winc_editor::Editor::default(),
            None,
            crate::bench::Bench::from_env(),
            Config::default(),
        )
    }

    #[test]
    fn oss_dialog_saves_config_and_keychain_secret_separately() {
        let mut app = test_app();
        app.open_arthas_oss_dialog();
        {
            let dialog = app.overlays.form_dialog.as_mut().expect("dialog open");
            assert_eq!(dialog.kind, FormKind::ArthasOss);
            dialog
                .name
                .set_text("https://erda-demo.oss-cn-hangzhou.aliyuncs.com/arthas-hotfix");
            dialog.second.set_text("LTAI5tTestId");
            dialog.third.set_text("super-secret-value");
            dialog
                .fourth
                .set_text("oss-cn-hangzhou-internal.aliyuncs.com");
            dialog.checkout = true;
        }
        let plan = app.form_plan(app.overlays.form_dialog.as_ref().unwrap());
        assert!(plan.enabled, "plan should be valid: {:?}", plan.problem);

        app.submit_form_dialog();
        assert!(app.overlays.form_dialog.is_none());
        assert_eq!(
            app.config.arthas_oss_endpoint.as_deref(),
            Some("oss-cn-hangzhou.aliyuncs.com")
        );
        assert_eq!(app.config.arthas_oss_bucket.as_deref(), Some("erda-demo"));
        assert_eq!(
            app.config.arthas_oss_prefix.as_deref(),
            Some("arthas-hotfix")
        );
        assert_eq!(
            app.config.arthas_oss_download_endpoint.as_deref(),
            Some("oss-cn-hangzhou-internal.aliyuncs.com")
        );
        assert_eq!(app.config.arthas_use_redefine, Some(true));
        // Secret 不写入配置文件 JSON，只保存在系统凭据存储中。
        assert!(!app.config.to_json().contains("super-secret-value"));
        assert_eq!(
            crate::credentials::oss_secret(
                "oss-cn-hangzhou.aliyuncs.com",
                "erda-demo",
                "LTAI5tTestId"
            )
            .as_deref(),
            Some("super-secret-value")
        );
    }

    #[test]
    fn java_actions_generate_jad_and_diagnostic_commands() {
        let mut app = test_app();
        assert!(app.action_available(Action::ConfigureArthasOss));
        assert!(!app.action_available(Action::ArthasDecompile));

        let dir = std::env::temp_dir().join(format!("winc-arthas-app-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("DemoService.java");
        let src = "package com.demo.app;\n\npublic class DemoService {\n    public String greet(String name) {\n        return \"hi \" + name;\n    }\n}\n";
        std::fs::write(&file, src).unwrap();
        app.open_path(&file);

        assert!(app.action_available(Action::ArthasDecompile));
        assert!(app.action_available(Action::ArthasHotSwapErda));

        // 把光标移动到 `return "hi " + name;` 所在第 5 行（0-based 第 4 行）。
        if let Some(doc) = app.editor.active_mut() {
            let line_start = doc.text().rope().expect("rope").line_to_char(4);
            doc.selection = winc_core::Selection::point(line_start + 8);
        }

        let target = app.active_java_target().expect("java target");
        assert_eq!(target.fqcn, "com.demo.app.DemoService");
        assert_eq!(target.method.as_deref(), Some("greet"));

        app.run_action(Action::ArthasDecompile);
        assert!(
            app.notice
                .text
                .as_deref()
                .is_some_and(|m| m.contains("jad --source-only com.demo.app.DemoService"))
        );

        app.run_action(Action::ArthasDecompileMethod);
        assert!(
            app.notice
                .text
                .as_deref()
                .is_some_and(|m| m.contains("jad --source-only com.demo.app.DemoService greet"))
        );

        app.run_action(Action::ArthasWatch);
        assert!(app.notice.text.as_deref().is_some_and(|m| {
            m.contains(
                "watch com.demo.app.DemoService greet '{params,returnObj,throwExp}' -n 5 -x 3",
            )
        }));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
