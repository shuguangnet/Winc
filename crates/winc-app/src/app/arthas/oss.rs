//! 阿里云 OSS 地址解析、纯 Rust HMAC-SHA1/Base64 签名、预签名下载链接生成与 `curl` 上传。
//!
//! 遵循 Winc 不额外链接重型网络/TLS 库的约定：签名和日期格式化全部由标准库完成，实际上传经
//! [`crate::web::curl`] 调用系统 `curl`，自动继承系统代理设置。

use std::path::Path;
use std::process::Stdio;
use std::time::{SystemTime, UNIX_EPOCH};

/// 解析用户输入的 OSS 地址后得到的字段。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedOssAddress {
    /// OSS Bucket 名称。
    pub bucket: String,
    /// 上传 Endpoint 主机名（不含协议与路径，如 `oss-cn-hangzhou.aliyuncs.com`）。
    pub endpoint: String,
    /// 可选对象目录前缀（去掉首尾斜杠，如 `arthas-hotfix`）。
    pub prefix: String,
}

/// 已就绪、可直接用于上传和签名的 OSS 配置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OssConfig {
    /// 上传 Endpoint（如 `oss-cn-hangzhou.aliyuncs.com`）。
    pub upload_endpoint: String,
    /// Erda 容器下载使用的地址或内网 Endpoint（为空时与 `upload_endpoint` 相同）。
    pub download_endpoint: Option<String>,
    /// Bucket 名称。
    pub bucket: String,
    /// 对象目录前缀（可为空，不含首尾斜杠）。
    pub prefix: String,
    /// `AccessKey` ID。
    pub access_key_id: String,
    /// `AccessKey` Secret。
    pub access_key_secret: String,
    /// 签名下载链接有效期（秒）；`0` 表示不签名，直接生成公开 URL。
    pub url_expire_secs: u32,
}

/// 解析用户填写的 OSS 地址。
///
/// 支持的写法：
/// - `https://my-bucket.oss-cn-hangzhou.aliyuncs.com/arthas/hotfix`
/// - `http://my-bucket.oss-cn-hangzhou.aliyuncs.com`
/// - `my-bucket.oss-cn-hangzhou.aliyuncs.com/arthas`
/// - `oss://my-bucket/arthas`（需要 `fallback_endpoint` 非空）
pub(crate) fn parse_oss_address(
    raw: &str,
    fallback_endpoint: Option<&str>,
) -> Option<ParsedOssAddress> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(rest) = trimmed.strip_prefix("oss://") {
        let (bucket, prefix) = match rest.split_once('/') {
            Some((b, p)) => (b.trim(), p.trim_matches('/')),
            None => (rest.trim(), ""),
        };
        let endpoint = fallback_endpoint
            .map(strip_scheme_and_path)
            .filter(|e| !e.is_empty())?;
        if !valid_bucket_or_host(bucket) {
            return None;
        }
        return Some(ParsedOssAddress {
            bucket: bucket.to_owned(),
            endpoint,
            prefix: prefix.to_owned(),
        });
    }

    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed);
    let (host, path) = match without_scheme.split_once('/') {
        Some((h, p)) => (h.trim(), p.trim_matches('/')),
        None => (without_scheme.trim(), ""),
    };
    let (bucket, endpoint) = host.split_once('.')?;
    if !valid_bucket_or_host(bucket) || !valid_bucket_or_host(endpoint) || !endpoint.contains('.') {
        return None;
    }
    Some(ParsedOssAddress {
        bucket: bucket.to_owned(),
        endpoint: endpoint.to_owned(),
        prefix: path.to_owned(),
    })
}

/// 把 `endpoint`、`bucket`、`prefix` 拼回展示在输入框中的完整 HTTPS 地址。
pub(crate) fn format_oss_address(endpoint: &str, bucket: &str, prefix: &str) -> String {
    let endpoint = strip_scheme_and_path(endpoint);
    let bucket = bucket.trim();
    let prefix = prefix.trim_matches('/');
    if endpoint.is_empty() || bucket.is_empty() {
        return String::new();
    }
    if prefix.is_empty() {
        format!("https://{bucket}.{endpoint}")
    } else {
        format!("https://{bucket}.{endpoint}/{prefix}")
    }
}

/// 去掉地址开头的 `http://` / `https://` 与尾部路径，只保留主机名（含可选端口）。
pub(crate) fn strip_scheme_and_path(raw: &str) -> String {
    let without_scheme = raw
        .trim()
        .strip_prefix("https://")
        .or_else(|| raw.trim().strip_prefix("http://"))
        .unwrap_or(raw.trim());
    without_scheme
        .split('/')
        .next()
        .unwrap_or("")
        .trim()
        .to_owned()
}

fn valid_bucket_or_host(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b':'))
}

/// 构造对象在 Bucket 中的完整 Key（不含前导 `/`）。
pub(crate) fn build_object_key(prefix: &str, batch_id: &str, file_name: &str) -> String {
    let prefix = prefix.trim_matches('/');
    if prefix.is_empty() {
        format!("{batch_id}/{file_name}")
    } else {
        format!("{prefix}/{batch_id}/{file_name}")
    }
}

/// 生成阿里云 OSS V1 `PUT` 请求的 `Authorization` 头值：`OSS <AK>:<Signature>`。
pub(crate) fn sign_put_authorization(
    access_key_id: &str,
    access_key_secret: &str,
    content_type: &str,
    date_gmt: &str,
    bucket: &str,
    object_key: &str,
) -> String {
    let canonical = format!("PUT\n\n{content_type}\n{date_gmt}\n/{bucket}/{object_key}");
    let digest = hmac_sha1(access_key_secret.as_bytes(), canonical.as_bytes());
    format!("OSS {access_key_id}:{}", base64_encode(&digest))
}

/// 生成供 Erda 容器下载的 URL：支持独立内网/自定义下载域名，以及带有效期的 V1 预签名链接。
pub(crate) fn build_download_url(cfg: &OssConfig, object_key: &str, now_unix: u64) -> String {
    let base = resolve_download_base(cfg);
    let encoded_key = encode_object_key_path(object_key);
    let raw_url = format!("{base}/{encoded_key}");
    if cfg.url_expire_secs == 0 {
        return raw_url;
    }
    let expires = now_unix.saturating_add(u64::from(cfg.url_expire_secs));
    let canonical = format!("GET\n\n\n{expires}\n/{}/{object_key}", cfg.bucket);
    let sig = base64_encode(&hmac_sha1(
        cfg.access_key_secret.as_bytes(),
        canonical.as_bytes(),
    ));
    format!(
        "{raw_url}?OSSAccessKeyId={}&Expires={expires}&Signature={}",
        percent_encode(&cfg.access_key_id),
        percent_encode(&sig),
    )
}

/// 计算下载链接的协议与主机前缀：
/// - `download_endpoint` 为空时使用 `https://{bucket}.{upload_endpoint}`；
/// - `download_endpoint` 已含 `http://` 或 `https://` 时保留其协议（未带 bucket 前缀且看起来像纯
///   `oss-*.aliyuncs.com` endpoint 时自动补 `{bucket}.`）；
/// - 否则默认 `https://`，同样在纯 `oss-*.aliyuncs.com` 写法前自动补 `{bucket}.`。
fn resolve_download_base(cfg: &OssConfig) -> String {
    let Some(custom) = cfg
        .download_endpoint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return format!("https://{}.{}", cfg.bucket, cfg.upload_endpoint);
    };

    let (scheme, rest) = if let Some(r) = custom.strip_prefix("http://") {
        ("http", r)
    } else if let Some(r) = custom.strip_prefix("https://") {
        ("https", r)
    } else {
        ("https", custom)
    };
    let host_and_path = rest.trim_end_matches('/');
    if host_and_path.starts_with("oss-") && !host_and_path.starts_with(&format!("{}.", cfg.bucket))
    {
        format!("{scheme}://{}.{host_and_path}", cfg.bucket)
    } else {
        format!("{scheme}://{host_and_path}")
    }
}

/// 通过系统 `curl` 将本地 `.class` 文件以 `PUT` 方式上传到阿里云 OSS，成功时返回对应的下载 URL。
pub(crate) fn upload_class_file(
    cfg: &OssConfig,
    local_path: &Path,
    object_key: &str,
) -> Result<String, String> {
    let now_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let date_gmt = http_date_gmt(now_unix);
    let content_type = "application/octet-stream";
    let auth = sign_put_authorization(
        &cfg.access_key_id,
        &cfg.access_key_secret,
        content_type,
        &date_gmt,
        &cfg.bucket,
        object_key,
    );
    let upload_url = format!(
        "https://{}.{}/{}",
        cfg.bucket,
        cfg.upload_endpoint,
        encode_object_key_path(object_key)
    );

    let output = crate::web::curl()
        .args([
            "-sS",
            "--fail-with-body",
            "--connect-timeout",
            "15",
            "--max-time",
            "60",
            "-X",
            "PUT",
            "-T",
        ])
        .arg(local_path)
        .args([
            "-H",
            &format!("Date: {date_gmt}"),
            "-H",
            &format!("Content-Type: {content_type}"),
            "-H",
            &format!("Authorization: {auth}"),
            &upload_url,
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|err| format!("无法执行 curl 上传 OSS：{err}"))?;

    if !output.status.success() {
        let body = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = extract_oss_error(&body)
            .or_else(|| {
                let s = stderr.trim();
                (!s.is_empty()).then(|| s.to_owned())
            })
            .unwrap_or_else(|| format!("curl 退出码 {:?}", output.status.code()));
        return Err(msg);
    }

    Ok(build_download_url(cfg, object_key, now_unix))
}

/// 从阿里云 OSS 返回的 XML 错误体里提取 `<Code>` 和 `<Message>`。
fn extract_oss_error(body: &str) -> Option<String> {
    let tag = |name: &str| {
        let open = format!("<{name}>");
        let close = format!("</{name}>");
        let start = body.find(&open)? + open.len();
        let end = body[start..].find(&close)? + start;
        Some(body[start..end].trim())
    };
    match (tag("Code"), tag("Message")) {
        (Some(code), Some(msg)) => Some(format!("{code}: {msg}")),
        (Some(code), None) => Some(code.to_owned()),
        (None, Some(msg)) => Some(msg.to_owned()),
        (None, None) => None,
    }
}

/// 将 Unix 秒时间戳格式化为 RFC 1123 GMT 字符串（如 `Wed, 02 Dec 2026 02:30:00 GMT`）。
pub(crate) fn http_date_gmt(unix_secs: u64) -> String {
    const WEEKDAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let days = (unix_secs / 86_400) as i64;
    let rem = unix_secs % 86_400;
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;
    let wday = WEEKDAYS[(days.rem_euclid(7)) as usize];
    let (year, month, day) = civil_from_days(days);
    let mon = MONTHS[(month - 1) as usize];
    format!("{wday}, {day:02} {mon} {year:04} {hour:02}:{minute:02}:{second:02} GMT")
}

/// Howard Hinnant 的公历换算算法：由 1970-01-01 起的天数计算 `(year, month 1..=12, day 1..=31)`。
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32)
}

/// 按路径段对对象 Key 做百分号编码（保留 `/` 分隔符，对 `$` 等字符做安全编码）。
fn encode_object_key_path(key: &str) -> String {
    key.split('/')
        .map(percent_encode)
        .collect::<Vec<_>>()
        .join("/")
}

/// RFC 3986 非保留字符以外全部做 `%XX` 编码。
pub(crate) fn percent_encode(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0F) as usize] as char);
        }
    }
    out
}

/// 标准 Base64 编码（补 `=`）。
pub(crate) fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// 纯 Rust RFC 3174 SHA-1 摘要（用于阿里云 OSS V1 签名）。
pub(crate) fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 80];
    for chunk in msg.as_chunks::<64>().0 {
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for (i, h) in [h0, h1, h2, h3, h4].into_iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&h.to_be_bytes());
    }
    out
}

/// 纯 Rust RFC 2104 HMAC-SHA1。
pub(crate) fn hmac_sha1(key: &[u8], message: &[u8]) -> [u8; 20] {
    let mut block_key = [0u8; 64];
    if key.len() > 64 {
        block_key[..20].copy_from_slice(&sha1(key));
    } else {
        block_key[..key.len()].copy_from_slice(key);
    }
    let mut inner = Vec::with_capacity(64 + message.len());
    for byte in block_key {
        inner.push(byte ^ 0x36);
    }
    inner.extend_from_slice(message);
    let inner_hash = sha1(&inner);

    let mut outer = [0u8; 84];
    for (i, byte) in block_key.into_iter().enumerate() {
        outer[i] = byte ^ 0x5C;
    }
    outer[64..].copy_from_slice(&inner_hash);
    sha1(&outer)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn sha1_and_hmac_sha1_match_rfc_vectors() {
        assert_eq!(
            hex(&sha1(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        // RFC 2202 test case 2: key = "Jefe", data = "what do ya want for nothing?"
        assert_eq!(
            hex(&hmac_sha1(b"Jefe", b"what do ya want for nothing?")),
            "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79"
        );
    }

    #[test]
    fn parses_various_oss_addresses() {
        let p = parse_oss_address(
            "https://my-bucket.oss-cn-hangzhou.aliyuncs.com/arthas/hotfix/",
            None,
        )
        .unwrap();
        assert_eq!(p.bucket, "my-bucket");
        assert_eq!(p.endpoint, "oss-cn-hangzhou.aliyuncs.com");
        assert_eq!(p.prefix, "arthas/hotfix");

        let bare = parse_oss_address("demo.oss-cn-beijing.aliyuncs.com", None).unwrap();
        assert_eq!(bare.bucket, "demo");
        assert_eq!(bare.endpoint, "oss-cn-beijing.aliyuncs.com");
        assert_eq!(bare.prefix, "");

        let oss_uri =
            parse_oss_address("oss://demo/hotfix", Some("oss-cn-shanghai.aliyuncs.com")).unwrap();
        assert_eq!(oss_uri.bucket, "demo");
        assert_eq!(oss_uri.endpoint, "oss-cn-shanghai.aliyuncs.com");
        assert_eq!(oss_uri.prefix, "hotfix");
    }

    #[test]
    fn formats_rfc1123_http_date() {
        assert_eq!(http_date_gmt(0), "Thu, 01 Jan 1970 00:00:00 GMT");
        assert_eq!(
            http_date_gmt(1_700_000_000),
            "Tue, 14 Nov 2023 22:13:20 GMT"
        );
    }

    #[test]
    fn builds_signed_internal_download_url_and_encodes_dollar_sign() {
        let cfg = OssConfig {
            upload_endpoint: "oss-cn-hangzhou.aliyuncs.com".to_owned(),
            download_endpoint: Some("oss-cn-hangzhou-internal.aliyuncs.com".to_owned()),
            bucket: "erda-hotfix".to_owned(),
            prefix: "arthas".to_owned(),
            access_key_id: "LTAI5tDemo".to_owned(),
            access_key_secret: "secret-key".to_owned(),
            url_expire_secs: 900,
        };
        let url = build_download_url(&cfg, "arthas/123/OrderService$1.class", 1_700_000_000);
        assert!(url.starts_with(
            "https://erda-hotfix.oss-cn-hangzhou-internal.aliyuncs.com/arthas/123/OrderService%241.class?"
        ));
        assert!(url.contains("OSSAccessKeyId=LTAI5tDemo"));
        assert!(url.contains("Expires=1700000900"));
        assert!(url.contains("Signature="));
    }
}
