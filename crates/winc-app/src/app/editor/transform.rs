//! 文本转换工具箱：JSON 格式化/压缩/转义/反转义、Base64 编解码、URL 编解码、时间戳互转与行去重。
//!
//! 有选区时作用于当前选区，无选区时作用于整篇文档，所有变更均通过 [`Command::Paste`] 执行以支持一步撤销。

use std::collections::HashSet;

use winc_config::Json;
use winc_core::{Lines, Selection};
use winc_editor::Command;
use winc_i18n::t;

use super::*;

/// 文本转换的种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextTransform {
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
}

impl App {
    /// 对当前选区（或无选区时对整篇文档）执行文本转换 `kind`。
    pub(in crate::app) fn apply_text_transform(&mut self, kind: TextTransform) {
        let Some(doc) = self.editor.active() else {
            self.flash(t!("editor-no-open-file"));
            return;
        };
        if !doc.edits_text() {
            return;
        }
        let whole = doc.selection.is_empty();
        let (from, to) = if whole {
            (0, doc.text().end_pos())
        } else {
            (doc.selection.from(), doc.selection.to())
        };
        let input = doc.text().substring(from, to);
        match transform_text(&input, kind) {
            Ok(output) => {
                if output == input {
                    return;
                }
                if let Some(doc) = self.editor.active_mut() {
                    doc.selection = Selection::new(from, to);
                }
                self.run(Command::Paste(output));
            }
            Err(err) => self.flash(err),
        }
    }
}

/// 纯函数执行文本转换，出错时返回人类可读提示。
pub(crate) fn transform_text(input: &str, kind: TextTransform) -> Result<String, String> {
    match kind {
        TextTransform::FormatJson => {
            let (json, _) =
                Json::parse_jsonc(input).ok_or_else(|| t!("transform-invalid-json").to_owned())?;
            Ok(json.pretty())
        }
        TextTransform::MinifyJson => {
            let (json, _) =
                Json::parse_jsonc(input).ok_or_else(|| t!("transform-invalid-json").to_owned())?;
            Ok(json.compact())
        }
        TextTransform::EscapeJson => {
            // 利用 `Json::String` 的标准序列化，再去掉首尾双引号方便直接贴入字符串字面量。
            let quoted = Json::String(input.to_owned()).compact();
            Ok(quoted[1..quoted.len() - 1].to_owned())
        }
        TextTransform::UnescapeJson => {
            let trimmed = input.trim();
            let candidate = if trimmed.starts_with('"') && trimmed.ends_with('"') {
                trimmed.to_owned()
            } else {
                format!("\"{input}\"")
            };
            let Json::String(s) =
                Json::parse(&candidate).ok_or_else(|| t!("transform-invalid-json").to_owned())?
            else {
                return Err(t!("transform-invalid-json").to_owned());
            };
            Ok(s)
        }
        TextTransform::Base64Encode => Ok(base64_encode(input.as_bytes())),
        TextTransform::Base64Decode => {
            let bytes =
                base64_decode(input).ok_or_else(|| t!("transform-invalid-base64").to_owned())?;
            String::from_utf8(bytes).map_err(|_| t!("transform-invalid-utf8").to_owned())
        }
        TextTransform::UrlEncode => Ok(url_encode(input)),
        TextTransform::UrlDecode => {
            url_decode(input).ok_or_else(|| t!("transform-invalid-url").to_owned())
        }
        TextTransform::ConvertTimestamp => convert_timestamp(input.trim())
            .ok_or_else(|| t!("transform-invalid-timestamp").to_owned()),
        TextTransform::DeduplicateLines => Ok(deduplicate_lines(input)),
    }
}

/// 标准 RFC 4648 Base64 编码。
fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Base64 解码（同时兼容标准字符集 `+/` 与 URL 安全字符集 `-_`，忽略空白并容忍省略末尾 `=`）。
fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let mut vals: Vec<u8> = Vec::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_whitespace() || b == b'=' {
            continue;
        }
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        vals.push(v);
    }
    if vals.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity((vals.len() * 3) / 4);
    for chunk in vals.chunks(4) {
        out.push((chunk[0] << 2) | (chunk[1] >> 4));
        if chunk.len() > 2 {
            out.push((chunk[1] << 4) | (chunk[2] >> 2));
        }
        if chunk.len() > 3 {
            out.push((chunk[2] << 6) | chunk[3]);
        }
    }
    Some(out)
}

/// RFC 3986 URL 百分号编码（保留未保留字符 `A-Za-z0-9-_.~`）。
fn url_encode(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len());
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

/// URL 百分号解码（兼容 `+` 解码为空格）。
fn url_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' => {
                if i + 2 >= bytes.len() {
                    return None;
                }
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
                let val = u8::from_str_radix(hex, 16).ok()?;
                out.push(val);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// Unix 秒/毫秒时间戳与 `YYYY-MM-DD HH:MM:SS`（UTC）双向互转。
fn convert_timestamp(raw: &str) -> Option<String> {
    if raw.is_empty() {
        return None;
    }
    // 纯数字（可带负号）：按 13 位毫秒或 10 位秒转为日期时间（UTC）。
    if raw.bytes().all(|b| b.is_ascii_digit() || b == b'-')
        && let Ok(n) = raw.parse::<i64>()
    {
        let (secs, ms) = if n.abs() >= 100_000_000_000 {
            (n.div_euclid(1000), Some(n.rem_euclid(1000)))
        } else {
            (n, None)
        };
        let (y, m, d, hh, mm, ss) = unix_to_utc(secs);
        return Some(match ms {
            Some(ms) => format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}.{ms:03} UTC"),
            None => format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02} UTC"),
        });
    }

    // 日期时间 `YYYY-MM-DD[T ]HH:MM:SS[.mmm][Z| UTC]` -> Unix 秒时间戳。
    let cleaned = raw.trim_end_matches("UTC").trim_end_matches('Z').trim();
    let (date_part, time_part) = cleaned
        .split_once('T')
        .or_else(|| cleaned.split_once(' '))
        .unwrap_or((cleaned, "00:00:00"));
    let mut d_it = date_part.split('-');
    let y: i64 = d_it.next()?.parse().ok()?;
    let m: u32 = d_it.next()?.parse().ok()?;
    let d: u32 = d_it.next()?.parse().ok()?;
    if d_it.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let time_core = time_part.split('.').next().unwrap_or(time_part);
    let mut t_it = time_core.split(':');
    let hh: i64 = t_it.next()?.parse().ok()?;
    let mm: i64 = t_it.next().unwrap_or("0").parse().ok()?;
    let ss: i64 = t_it.next().unwrap_or("0").parse().ok()?;
    if !(0..24).contains(&hh) || !(0..60).contains(&mm) || !(0..60).contains(&ss) {
        return None;
    }
    let secs = utc_to_unix(y, m, d, hh, mm, ss);
    Some(secs.to_string())
}

/// Howard Hinnant 算法：Unix 秒 -> `(year, month, day, hour, minute, second)`（UTC）。
fn unix_to_utc(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400) as u32;
    let hh = rem / 3_600;
    let mm = (rem % 3_600) / 60;
    let ss = rem % 60;

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32, hh, mm, ss)
}

/// Howard Hinnant 算法：UTC 日期时间 -> Unix 秒。
fn utc_to_unix(year: i64, month: u32, day: u32, hh: i64, mm: i64, ss: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe as i64 - 719_468;
    days * 86_400 + hh * 3_600 + mm * 60 + ss
}

/// 去除重复行，保持各行首次出现的顺序与原始换行符风格。
fn deduplicate_lines(input: &str) -> String {
    let trailing_newline = input.ends_with('\n');
    let sep = if input.contains("\r\n") { "\r\n" } else { "\n" };
    let mut seen: HashSet<&str> = HashSet::new();
    let mut kept: Vec<&str> = Vec::new();
    for line in input.lines() {
        if seen.insert(line) {
            kept.push(line);
        }
    }
    let mut out = kept.join(sep);
    if trailing_newline {
        out.push_str(sep);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_format_minify_escape_unescape_round_trip() {
        let raw = r#"{"b":2,"a":[1,true]}"#;
        let pretty = transform_text(raw, TextTransform::FormatJson).unwrap();
        assert!(pretty.contains('\n'));
        let min = transform_text(&pretty, TextTransform::MinifyJson).unwrap();
        assert_eq!(min, r#"{"a":[1,true],"b":2}"#);

        let escaped = transform_text("hello \"world\"\nline2", TextTransform::EscapeJson).unwrap();
        assert_eq!(escaped, r#"hello \"world\"\nline2"#);
        let unescaped = transform_text(&escaped, TextTransform::UnescapeJson).unwrap();
        assert_eq!(unescaped, "hello \"world\"\nline2");
    }

    #[test]
    fn base64_and_url_round_trip() {
        let b64 = transform_text("你好 Winc!", TextTransform::Base64Encode).unwrap();
        assert_eq!(
            transform_text(&b64, TextTransform::Base64Decode).unwrap(),
            "你好 Winc!"
        );

        let enc = transform_text("a=1&b=你好 world", TextTransform::UrlEncode).unwrap();
        assert_eq!(
            transform_text(&enc, TextTransform::UrlDecode).unwrap(),
            "a=1&b=你好 world"
        );
    }

    #[test]
    fn timestamp_round_trip_and_deduplicate_lines() {
        assert_eq!(
            transform_text("1700000000", TextTransform::ConvertTimestamp).unwrap(),
            "2023-11-14 22:13:20 UTC"
        );
        assert_eq!(
            transform_text("2023-11-14 22:13:20 UTC", TextTransform::ConvertTimestamp).unwrap(),
            "1700000000"
        );
        assert_eq!(
            transform_text("1700000000123", TextTransform::ConvertTimestamp).unwrap(),
            "2023-11-14 22:13:20.123 UTC"
        );

        assert_eq!(
            transform_text("b\na\nb\nc\na\n", TextTransform::DeduplicateLines).unwrap(),
            "b\na\nc\n"
        );
    }
}
