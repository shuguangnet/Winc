//! 面向 Erda 容器终端与 Arthas 会话的热部署、反编译与诊断命令生成器。

/// 默认的 `arthas-boot.jar` 下载地址（用户可在 `arthas.bootUrl` 覆盖为内网 OSS 地址）。
pub(crate) const DEFAULT_ARTHAS_BOOT_URL: &str = "https://arthas.aliyun.com/arthas-boot.jar";

/// 热部署命令生成形式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HotSwapCommandKind {
    /// 粘贴到 Erda Pod Web 终端即可自动下载、定位 PID 并热更新的单行 Shell 命令。
    ErdaOneLiner,
    /// 适用于已在 `arthas>` 会话中的两段命令（宿主机下载 + Arthas 会话内执行）。
    ArthasSession,
}

/// 生成可在 Erda Pod Web 终端直接粘贴执行的一键热部署单行 Shell 脚本。
///
/// - 使用单引号包裹 OSS 签名链接，避免 `&Expires=...&Signature=...` 被 Shell 解析成后台符；
/// - 优先复用容器内已有的 `/opt/arthas/arthas-boot.jar` 等位置，缺失时再从 `boot_url` 拉取；
/// - 自动定位容器内目标 Java PID，执行 `retransform`（或 `redefine`）并在结束后清理临时目录。
pub(crate) fn build_erda_hot_swap_command(
    uploaded: &[(String, String)],
    batch_id: &str,
    use_redefine: bool,
    boot_url: Option<&str>,
) -> String {
    let dir = format!("/tmp/winc-hotfix-{batch_id}");
    let verb = if use_redefine {
        "redefine"
    } else {
        "retransform"
    };
    let boot = boot_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_ARTHAS_BOOT_URL);

    let mut downloads = Vec::with_capacity(uploaded.len());
    let mut remote_paths = Vec::with_capacity(uploaded.len());
    for (name, url) in uploaded {
        let dest = format!("{dir}/{name}");
        downloads.push(format!(
            "curl -fsSL {} -o {}",
            shell_single_quote(url),
            shell_single_quote(&dest)
        ));
        remote_paths.push(arthas_path_arg(&dest));
    }

    let arthas_cmd = format!("{verb} {}", remote_paths.join(" "));
    let download_chain = downloads.join(" && ");

    format!(
        "mkdir -p {dir_q} && {download_chain} && \
JAR=$(ls /opt/arthas/arthas-boot.jar /arthas/arthas-boot.jar /tmp/arthas-boot.jar 2>/dev/null | head -n1); \
if [ -z \"$JAR\" ]; then JAR=/tmp/arthas-boot.jar; curl -fsSL {boot_q} -o \"$JAR\"; fi && \
PID=$(jps -l 2>/dev/null | awk '!/Jps|arthas/ {{print $1; exit}}'); \
if [ -z \"$PID\" ]; then PID=$(pgrep -f java 2>/dev/null | head -n1); fi && \
echo \"[Winc] {verb} on PID=$PID\" && \
java -jar \"$JAR\" \"$PID\" -c {cmd_q}; \
rm -rf {dir_q}",
        dir_q = shell_single_quote(&dir),
        boot_q = shell_single_quote(boot),
        cmd_q = shell_single_quote(&arthas_cmd),
    )
}

/// 生成供已有 `arthas>` 会话使用的下载脚本 + 热部署与回滚提示。
pub(crate) fn build_session_hot_swap_command(
    uploaded: &[(String, String)],
    batch_id: &str,
    fqcn: &str,
    use_redefine: bool,
) -> String {
    let dir = format!("/tmp/winc-hotfix-{batch_id}");
    let verb = if use_redefine {
        "redefine"
    } else {
        "retransform"
    };
    let mut downloads = Vec::with_capacity(uploaded.len());
    let mut remote_paths = Vec::with_capacity(uploaded.len());
    for (name, url) in uploaded {
        let dest = format!("{dir}/{name}");
        downloads.push(format!(
            "curl -fsSL {} -o {}",
            shell_single_quote(url),
            shell_single_quote(&dest)
        ));
        remote_paths.push(arthas_path_arg(&dest));
    }

    let mut lines = vec![
        "# 1. Erda Pod Shell 下载 .class".to_owned(),
        format!(
            "mkdir -p {} && {}",
            shell_single_quote(&dir),
            downloads.join(" && ")
        ),
        format!(
            "# 2. Arthas 会话内执行热部署（多类加载器时先运行 sc -d {fqcn} 取 hash 并加 -c <hash>）"
        ),
        format!("{verb} {}", remote_paths.join(" ")),
    ];
    if !use_redefine {
        lines.push(
            "# 查看/回滚：retransform -l  |  retransform -d <id> && retransform --deleteAll"
                .to_owned(),
        );
    }
    lines.join("\n")
}

/// 生成反编译整个类的 `jad` 命令。
pub(crate) fn build_jad_class(fqcn: &str) -> String {
    format!("jad --source-only {fqcn}")
}

/// 生成反编译指定方法的 `jad` 命令。
pub(crate) fn build_jad_method(fqcn: &str, method: &str) -> String {
    format!("jad --source-only {fqcn} {method}")
}

/// 生成查看类加载器哈希（排查 Spring Boot 多 `ClassLoader`）的 `sc -d` 命令。
pub(crate) fn build_sc_command(fqcn: &str) -> String {
    format!("sc -d {fqcn}")
}

/// 生成入参、返回值与异常观测的 `watch` 命令。
pub(crate) fn build_watch_command(fqcn: &str, method: &str) -> String {
    format!("watch {fqcn} {method} '{{params,returnObj,throwExp}}' -n 5 -x 3")
}

/// 生成方法调用链路耗时追踪的 `trace` 命令。
pub(crate) fn build_trace_command(fqcn: &str, method: &str) -> String {
    format!("trace {fqcn} {method} -n 5")
}

/// POSIX 单引号安全转义。
fn shell_single_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

/// 对 Arthas 命令行中的路径参数做最小转义（包含 `$` 时用双引号/转义避免被误解析）。
fn arthas_path_arg(path: &str) -> String {
    if path.contains(' ') || path.contains('$') {
        format!("\"{}\"", path.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        path.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_erda_one_liner_with_quoted_signed_urls_and_inner_classes() {
        let uploaded = vec![
            (
                "OrderService.class".to_owned(),
                "https://b.oss-cn-hangzhou-internal.aliyuncs.com/k/OrderService.class?OSSAccessKeyId=AK&Expires=1&Signature=a%2Bb".to_owned(),
            ),
            (
                "OrderService$1.class".to_owned(),
                "https://b.oss-cn-hangzhou-internal.aliyuncs.com/k/OrderService%241.class?OSSAccessKeyId=AK&Expires=1&Signature=c".to_owned(),
            ),
        ];
        let cmd = build_erda_hot_swap_command(&uploaded, "20261202", false, None);
        assert!(cmd.contains("curl -fsSL 'https://b.oss-cn-hangzhou-internal.aliyuncs.com/k/OrderService.class?OSSAccessKeyId=AK&Expires=1&Signature=a%2Bb'"));
        assert!(cmd.contains("retransform /tmp/winc-hotfix-20261202/OrderService.class \"/tmp/winc-hotfix-20261202/OrderService$1.class\""));
        assert!(cmd.contains(DEFAULT_ARTHAS_BOOT_URL));
        assert!(cmd.contains("rm -rf '/tmp/winc-hotfix-20261202'"));
    }

    #[test]
    fn respects_redefine_and_custom_boot_url() {
        let uploaded = vec![("A.class".to_owned(), "https://oss.local/A.class".to_owned())];
        let cmd = build_erda_hot_swap_command(
            &uploaded,
            "1",
            true,
            Some("https://internal.oss/arthas-boot.jar"),
        );
        assert!(cmd.contains("redefine /tmp/winc-hotfix-1/A.class"));
        assert!(cmd.contains("'https://internal.oss/arthas-boot.jar'"));
    }

    #[test]
    fn builds_decompile_and_diagnostic_commands() {
        assert_eq!(
            build_jad_class("com.example.OrderService"),
            "jad --source-only com.example.OrderService"
        );
        assert_eq!(
            build_jad_method("com.example.OrderService", "createOrder"),
            "jad --source-only com.example.OrderService createOrder"
        );
        assert_eq!(
            build_sc_command("com.example.OrderService"),
            "sc -d com.example.OrderService"
        );
        assert_eq!(
            build_watch_command("com.example.OrderService", "createOrder"),
            "watch com.example.OrderService createOrder '{params,returnObj,throwExp}' -n 5 -x 3"
        );
        assert_eq!(
            build_trace_command("com.example.OrderService", "createOrder"),
            "trace com.example.OrderService createOrder -n 5"
        );
    }
}
