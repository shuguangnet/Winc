//! Java 源码上下文提取、Maven/Gradle 工程探测、增量编译与 `.class` 产物采集。
#![allow(
    clippy::disallowed_methods,
    reason = "Arthas 本地编译与 .class 采集仅处理本机工作区，远端 SSH 路径已在入口拦截"
)]

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::SystemTime;

/// 从当前 Java 源码和光标行中提取出的目标类与方法信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct JavaTarget {
    /// `package` 声明（无包名时为 `None`）。
    pub package: Option<String>,
    /// 顶层外部类的简单类名（对应 `.java` 文件名或首个顶层类型声明）。
    pub outer_class: String,
    /// 光标所在类的简单名（在嵌套类中时为 `Outer$Inner`）。
    pub class_name: String,
    /// 光标所在类的全限定类名（如 `com.example.FooService` 或 `com.example.FooService$Inner`）。
    pub fqcn: String,
    /// 顶层外部类的全限定类名（用于匹配同目录的 `Outer.class` 与 `Outer$*.class`）。
    pub outer_fqcn: String,
    /// 光标所在的方法名（位于方法体或方法签名行上时非空）。
    pub method: Option<String>,
}

/// 构建工具种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BuildTool {
    /// Maven 工程（含 `pom.xml`）。
    Maven,
    /// Gradle 工程（含 `build.gradle` 或 `build.gradle.kts`）。
    Gradle,
}

/// 定位到的 Java 子模块构建上下文。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct JavaBuildContext {
    /// 构建工具。
    pub tool: BuildTool,
    /// 包含 `pom.xml` 或 `build.gradle(.kts)` 的当前模块根目录。
    pub module_root: PathBuf,
    /// 包含 wrapper（`mvnw`/`gradlew`）的仓库根，找不到时等于 `module_root`。
    pub wrapper_root: PathBuf,
    /// 编译输出的 classes 根目录（如 `target/classes` 或 `build/classes/java/main`）。
    pub classes_dir: PathBuf,
}

/// 分析 Java 源码 `source` 在 0-based 行号 `cursor_line` 处的目标类与方法。
///
/// `fallback_stem` 是当前文件不含扩展名的文件名，在源码没有显式顶层类声明时兜底。
pub(crate) fn analyze_java(
    source: &str,
    cursor_line: usize,
    fallback_stem: Option<&str>,
) -> Option<JavaTarget> {
    let package = extract_package(source);
    let mut class_stack: Vec<(String, usize)> = Vec::new();
    let mut method_stack: Vec<(String, usize)> = Vec::new();
    let mut first_top_class: Option<String> = None;
    let mut active_classes: Vec<String> = Vec::new();
    let mut active_method: Option<String> = None;

    let mut brace_depth = 0usize;
    let mut in_block_comment = false;

    for (line_idx, raw_line) in source.lines().enumerate() {
        let cleaned = strip_comments_and_strings(raw_line, &mut in_block_comment);
        let trimmed = cleaned.trim();

        let opens = cleaned.bytes().filter(|&b| b == b'{').count();
        let closes = cleaned.bytes().filter(|&b| b == b'}').count();

        // 在处理本行右括号前记录声明候选：若本行含 `{`，该声明归属的块深度为本行开始深度 + 1。
        let mut pending_class = extract_type_name(trimmed);
        let mut pending_method = if pending_class.is_none() && !class_stack.is_empty() {
            extract_method_name(trimmed)
        } else {
            None
        };

        if let Some(ref name) = pending_class
            && brace_depth == 0
            && first_top_class.is_none()
        {
            first_top_class = Some(name.clone());
        }

        if line_idx == cursor_line {
            active_classes = class_stack.iter().map(|(n, _)| n.clone()).collect();
            if let Some(ref name) = pending_class {
                active_classes.push(name.clone());
            }
            active_method = pending_method
                .clone()
                .or_else(|| method_stack.last().map(|(n, _)| n.clone()));
        }

        // 先按字符顺序推进花括号深度，及时弹出已闭合的嵌套类/方法。
        for byte in cleaned.bytes() {
            if byte == b'{' {
                brace_depth += 1;
                if let Some(name) = pending_class.take() {
                    class_stack.push((name, brace_depth));
                } else if let Some(name) = pending_method.take() {
                    method_stack.push((name, brace_depth));
                }
            } else if byte == b'}' {
                while class_stack
                    .last()
                    .is_some_and(|&(_, depth)| depth >= brace_depth)
                {
                    class_stack.pop();
                }
                while method_stack
                    .last()
                    .is_some_and(|&(_, depth)| depth >= brace_depth)
                {
                    method_stack.pop();
                }
                brace_depth = brace_depth.saturating_sub(1);
            }
        }

        // 方法签名或类型声明可能把 `{` 写在下一行：若本行没有 `{` 也没有 `;`，直接不入栈，
        // 仅在光标正好位于该签名行时已被上面捕获。
        let _ = (opens, closes);
    }

    let outer_class = first_top_class
        .or_else(|| active_classes.first().cloned())
        .or_else(|| {
            fallback_stem
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
        })?;

    let class_name = if active_classes.is_empty() {
        outer_class.clone()
    } else {
        active_classes.join("$")
    };

    let fqcn = qualify(package.as_deref(), &class_name);
    let outer_fqcn = qualify(package.as_deref(), &outer_class);

    Some(JavaTarget {
        package,
        outer_class,
        class_name,
        fqcn,
        outer_fqcn,
        method: active_method,
    })
}

/// 拼接包名与类名。
fn qualify(package: Option<&str>, class_name: &str) -> String {
    match package {
        Some(pkg) if !pkg.is_empty() => format!("{pkg}.{class_name}"),
        _ => class_name.to_owned(),
    }
}

/// 提取首个有效的 `package ...;` 声明。
fn extract_package(source: &str) -> Option<String> {
    let mut in_block_comment = false;
    for line in source.lines() {
        let cleaned = strip_comments_and_strings(line, &mut in_block_comment);
        let trimmed = cleaned.trim();
        let Some(rest) = trimmed.strip_prefix("package") else {
            continue;
        };
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let body = rest.trim().split(';').next()?.trim();
        if !body.is_empty()
            && body
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '$'))
        {
            return Some(body.to_owned());
        }
    }
    None
}

/// 去掉单行注释、块注释与字符串/字符字面量内容，保留结构性标点与关键字。
fn strip_comments_and_strings(line: &str, in_block_comment: &mut bool) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        if *in_block_comment {
            if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                *in_block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if let Some(q) = quote {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == q {
                quote = None;
            }
            out.push(' ');
            i += 1;
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            break;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            *in_block_comment = true;
            i += 2;
            continue;
        }
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            quote = Some(bytes[i]);
            out.push(' ');
            i += 1;
            continue;
        }
        // 原样保留 UTF-8 字符（只按字节判断 ASCII 符号）。
        let ch = line[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// 从一行清理后的 Java 代码中提取 `class` / `interface` / `enum` / `record` 的类型名。
fn extract_type_name(trimmed: &str) -> Option<String> {
    if trimmed.is_empty() || trimmed.starts_with('@') || trimmed.starts_with("import ") {
        return None;
    }
    let mut iter = trimmed
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '$')
        .filter(|tok| !tok.is_empty());
    while let Some(tok) = iter.next() {
        if matches!(tok, "class" | "interface" | "enum" | "record") {
            let name = iter.next()?;
            if is_java_ident(name) {
                return Some(name.to_owned());
            }
        }
    }
    None
}

/// 从一行清理后的 Java 代码中提取方法名（忽略控制流语句、字段赋值与注解）。
fn extract_method_name(trimmed: &str) -> Option<String> {
    if trimmed.is_empty()
        || trimmed.starts_with('@')
        || trimmed.starts_with("return ")
        || trimmed.ends_with(';')
    {
        return None;
    }
    let paren_pos = trimmed.find('(')?;
    let before = trimmed[..paren_pos].trim();
    if before.is_empty() || before.contains('=') || before.contains('.') || before.contains("->") {
        return None;
    }
    let name = before
        .rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '$')
        .next()?;
    if !is_java_ident(name) || is_control_keyword(name) {
        return None;
    }
    // 至少要有修饰符或返回类型前缀（或者后面有 `{` / `throws` 表示方法/构造器声明）。
    let prefix = before[..before.len() - name.len()].trim();
    let after = trimmed[paren_pos..].trim();
    if prefix.is_empty() && !after.contains('{') && !after.contains("throws") {
        return None;
    }
    Some(name.to_owned())
}

fn is_java_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || matches!(first, '_' | '$'))
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$'))
}

fn is_control_keyword(s: &str) -> bool {
    matches!(
        s,
        "if" | "for"
            | "while"
            | "switch"
            | "catch"
            | "synchronized"
            | "return"
            | "new"
            | "throw"
            | "assert"
            | "super"
            | "this"
            | "else"
            | "try"
            | "do"
    )
}

/// 从 Java 源文件路径向上查找所属的 Maven 或 Gradle 模块及输出 classes 目录。
pub(crate) fn locate_java_build(java_file: &Path) -> Option<JavaBuildContext> {
    let is_test_source = java_file
        .to_string_lossy()
        .replace('\\', "/")
        .contains("/src/test/");
    let mut dir = java_file.parent()?;
    let mut module: Option<(BuildTool, PathBuf)> = None;

    loop {
        if dir.join("pom.xml").is_file() {
            module = Some((BuildTool::Maven, dir.to_path_buf()));
            break;
        }
        if dir.join("build.gradle").is_file() || dir.join("build.gradle.kts").is_file() {
            module = Some((BuildTool::Gradle, dir.to_path_buf()));
            break;
        }
        let Some(parent) = dir.parent() else {
            break;
        };
        dir = parent;
    }

    let (tool, module_root) = module?;
    let wrapper_name = match tool {
        BuildTool::Maven => {
            if cfg!(windows) {
                "mvnw.cmd"
            } else {
                "mvnw"
            }
        }
        BuildTool::Gradle => {
            if cfg!(windows) {
                "gradlew.bat"
            } else {
                "gradlew"
            }
        }
    };
    let mut wrapper_root = module_root.clone();
    let mut cursor = module_root.as_path();
    loop {
        if cursor.join(wrapper_name).is_file() {
            wrapper_root = cursor.to_path_buf();
            break;
        }
        let Some(parent) = cursor.parent() else {
            break;
        };
        cursor = parent;
    }

    let classes_dir = match tool {
        BuildTool::Maven => {
            if is_test_source {
                module_root.join("target").join("test-classes")
            } else {
                module_root.join("target").join("classes")
            }
        }
        BuildTool::Gradle => {
            if is_test_source {
                module_root
                    .join("build")
                    .join("classes")
                    .join("java")
                    .join("test")
            } else {
                module_root
                    .join("build")
                    .join("classes")
                    .join("java")
                    .join("main")
            }
        }
    };

    Some(JavaBuildContext {
        tool,
        module_root,
        wrapper_root,
        classes_dir,
    })
}

/// 在 `classes_dir` 下收集目标外部类 `.class` 以及所有同源内部类/Lambda 产物（`Outer$*.class`）。
///
/// 返回列表按确定顺序排列：主类排在第一位，其余内部类按文件名升序排列。
pub(crate) fn collect_class_files(classes_dir: &Path, outer_fqcn: &str) -> Vec<PathBuf> {
    let mut rel = PathBuf::new();
    let mut parts = outer_fqcn.split('.').peekable();
    let mut simple = "";
    while let Some(part) = parts.next() {
        if parts.peek().is_some() {
            rel.push(part);
        } else {
            simple = part;
        }
    }
    if simple.is_empty() {
        return Vec::new();
    }
    let dir = classes_dir.join(rel);
    let main_name = format!("{simple}.class");
    let inner_prefix = format!("{simple}$");

    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut main_file = None;
    let mut inner_files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name == main_name {
            main_file = Some(path);
        } else if name.starts_with(&inner_prefix) && name.ends_with(".class") {
            inner_files.push(path);
        }
    }
    inner_files.sort();
    let mut out = Vec::new();
    if let Some(main) = main_file {
        out.push(main);
    }
    out.extend(inner_files);
    out
}

/// 判断是否需要先编译：目标 `.class` 缺失，或 `.java` 源码的修改时间晚于主 `.class` 文件。
pub(crate) fn needs_compile(java_file: &Path, class_files: &[PathBuf]) -> bool {
    let Some(main_class) = class_files.first() else {
        return true;
    };
    let (Ok(src_meta), Ok(cls_meta)) =
        (std::fs::metadata(java_file), std::fs::metadata(main_class))
    else {
        return true;
    };
    let (Ok(src_time), Ok(cls_time)) = (src_meta.modified(), cls_meta.modified()) else {
        return false;
    };
    src_time > cls_time && src_time != SystemTime::UNIX_EPOCH
}

/// 对当前 Java 所在模块执行一次增量编译（跳过测试），失败时返回简短错误摘要。
pub(crate) fn compile_java_module(ctx: &JavaBuildContext) -> Result<(), String> {
    let mut command = match ctx.tool {
        BuildTool::Maven => {
            let wrapper = ctx
                .wrapper_root
                .join(if cfg!(windows) { "mvnw.cmd" } else { "mvnw" });
            let program = if wrapper.is_file() {
                wrapper.to_string_lossy().into_owned()
            } else {
                "mvn".to_owned()
            };
            let mut cmd = crate::web::command(&program);
            cmd.current_dir(&ctx.module_root)
                .args(["compile", "-DskipTests", "-q"]);
            cmd
        }
        BuildTool::Gradle => {
            let wrapper = ctx.wrapper_root.join(if cfg!(windows) {
                "gradlew.bat"
            } else {
                "gradlew"
            });
            let program = if wrapper.is_file() {
                wrapper.to_string_lossy().into_owned()
            } else {
                "gradle".to_owned()
            };
            let mut cmd = crate::web::command(&program);
            cmd.current_dir(&ctx.module_root)
                .args(["compileJava", "-q"]);
            cmd
        }
    };

    let output = command
        .stdin(Stdio::null())
        .output()
        .map_err(|err| format!("无法启动编译工具：{err}"))?;

    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let detail = stderr
        .lines()
        .chain(stdout.lines())
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .rev()
        .take(3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join(" | ");
    if detail.is_empty() {
        Err(format!("编译退出码：{:?}", output.status.code()))
    } else {
        Err(detail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
/* package fake.comment; */
package com.example.order.service;

import java.util.List;

@Service
public class OrderService {
    private final String name = "hello";

    public void createOrder(Long userId) {
        if (userId == null) {
            throw new IllegalArgumentException("null");
        }
        doSave(userId);
    }

    public static class Helper {
        private String formatCode(int code) {
            return "ORD-" + code;
        }
    }
}
"#;

    #[test]
    fn analyzes_outer_class_and_method_at_cursor() {
        // 光标在 `doSave(userId);` 一行（1-based 第 15 行 -> 0-based 第 14 行）。
        let target = analyze_java(SAMPLE, 14, Some("OrderService")).unwrap();
        assert_eq!(target.package.as_deref(), Some("com.example.order.service"));
        assert_eq!(target.outer_class, "OrderService");
        assert_eq!(target.class_name, "OrderService");
        assert_eq!(target.fqcn, "com.example.order.service.OrderService");
        assert_eq!(target.method.as_deref(), Some("createOrder"));
    }

    #[test]
    fn analyzes_nested_class_and_inner_method() {
        // 光标在 `return "ORD-" + code;` 一行（0-based 第 19 行）。
        let target = analyze_java(SAMPLE, 19, Some("OrderService")).unwrap();
        assert_eq!(target.outer_class, "OrderService");
        assert_eq!(target.class_name, "OrderService$Helper");
        assert_eq!(target.fqcn, "com.example.order.service.OrderService$Helper");
        assert_eq!(target.outer_fqcn, "com.example.order.service.OrderService");
        assert_eq!(target.method.as_deref(), Some("formatCode"));
    }

    #[test]
    fn ignores_control_keywords_as_methods() {
        // 光标在 `if (userId == null)` 一行（0-based 第 11 行）。
        let target = analyze_java(SAMPLE, 11, Some("OrderService")).unwrap();
        assert_eq!(target.method.as_deref(), Some("createOrder"));
    }

    #[test]
    fn collects_main_and_inner_class_files_sorted() {
        let dir =
            std::env::temp_dir().join(format!("winc-arthas-java-test-{}", std::process::id()));
        let pkg_dir = dir.join("target/classes/com/example");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&pkg_dir).unwrap();
        std::fs::write(dir.join("pom.xml"), "<project/>").unwrap();
        std::fs::write(pkg_dir.join("OrderService.class"), b"main").unwrap();
        std::fs::write(pkg_dir.join("OrderService$1.class"), b"lambda").unwrap();
        std::fs::write(pkg_dir.join("OrderService$Helper.class"), b"inner").unwrap();
        std::fs::write(pkg_dir.join("OrderServiceTest.class"), b"other").unwrap();

        let java_path = dir.join("src/main/java/com/example/OrderService.java");
        std::fs::create_dir_all(java_path.parent().unwrap()).unwrap();
        std::fs::write(&java_path, SAMPLE).unwrap();

        let ctx = locate_java_build(&java_path).unwrap();
        assert_eq!(ctx.tool, BuildTool::Maven);
        assert_eq!(ctx.classes_dir, dir.join("target/classes"));

        let files = collect_class_files(&ctx.classes_dir, "com.example.OrderService");
        let names: Vec<_> = files
            .iter()
            .map(|p| p.file_name().unwrap().to_str().unwrap())
            .collect();
        assert_eq!(
            names,
            vec![
                "OrderService.class",
                "OrderService$1.class",
                "OrderService$Helper.class",
            ]
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
