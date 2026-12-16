use std::ffi::c_void;
use std::io::Write;
use std::path::Path;

use url::Url;
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_FLAG_SECURE,
    WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_OPTION_REDIRECT_POLICY,
    WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION,
    WINHTTP_QUERY_STATUS_CODE, WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WinHttpSetTimeouts,
};
use windows_core::PCWSTR;

use crate::native::to_wide;

pub struct HttpResponse {
    pub status: u32,
    pub body: String,
}

struct WinHttpHandle(*mut c_void);
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` is a valid WinHTTP handle returned by WinHttpOpen/Connect/OpenRequest.
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

struct SentRequest {
    // Drop order matters: close request before connection before session.
    req: WinHttpHandle,
    _conn: WinHttpHandle,
    _session: WinHttpHandle,
    status: u32,
}

fn validate_http_url(url_str: &str) -> Result<Url, String> {
    let parsed = Url::parse(url_str).map_err(|e| e.to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Unsupported URL scheme".to_string());
    }
    if parsed.host_str().is_none() {
        return Err("missing host".to_string());
    }
    Ok(parsed)
}

fn validate_method(method: &str) -> Result<(), String> {
    if method.is_empty()
        || method.bytes().any(|b| {
            b <= 0x20
                || b >= 0x7f
                || matches!(
                    b,
                    b'(' | b')'
                        | b'<'
                        | b'>'
                        | b'@'
                        | b','
                        | b';'
                        | b':'
                        | b'\\'
                        | b'"'
                        | b'/'
                        | b'['
                        | b']'
                        | b'?'
                        | b'='
                        | b'{'
                        | b'}'
                )
        })
    {
        return Err("Invalid HTTP method".to_string());
    }
    Ok(())
}

fn validate_header(name: &str, value: &str) -> Result<(), String> {
    if name.is_empty()
        || name
            .chars()
            .any(|c| c.is_control() || c == ':' || c.is_whitespace())
        || value.chars().any(|c| c != '\t' && c.is_control())
    {
        return Err("Invalid header".to_string());
    }
    Ok(())
}

fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme() == b.scheme()
        && a.host_str()
            .zip(b.host_str())
            .is_some_and(|(ha, hb)| ha.eq_ignore_ascii_case(hb))
        && a.port_or_known_default() == b.port_or_known_default()
}

fn filter_redirect_headers<'a>(
    headers: &[(&'a str, &'a str)],
    from: &Url,
    to: &Url,
) -> Vec<(&'a str, &'a str)> {
    if same_origin(from, to) {
        return headers.to_vec();
    }
    headers
        .iter()
        .copied()
        .filter(|(k, _)| {
            !k.eq_ignore_ascii_case("authorization")
                && !k.eq_ignore_ascii_case("cookie")
                && !k.eq_ignore_ascii_case("proxy-authorization")
        })
        .collect()
}

fn send_winhttp_request(
    method: &str,
    parsed: &Url,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    timeout_ms: i32,
) -> Result<SentRequest, String> {
    validate_method(method)?;
    let host = parsed.host_str().ok_or("missing host")?;
    let is_https = parsed.scheme() == "https";
    let port = parsed
        .port_or_known_default()
        .unwrap_or(if is_https { 443 } else { 80 });
    let mut path = parsed.path().to_string();
    if let Some(q) = parsed.query() {
        path.push('?');
        path.push_str(q);
    }

    let body_len = match body {
        Some(b) if !b.is_empty() => u32::try_from(b.len())
            .map_err(|_| "HTTP request body exceeds maximum size".to_string())?,
        _ => 0,
    };

    let ua = to_wide("Mochi/1.0");
    // SAFETY: `ua` is NUL-terminated UTF-16.
    let session = unsafe {
        WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    };
    if session.is_null() {
        return Err("WinHttpOpen failed".to_string());
    }
    let session_guard = WinHttpHandle(session);
    // SAFETY: `session` is valid.
    if unsafe { WinHttpSetTimeouts(session, timeout_ms, timeout_ms, timeout_ms, timeout_ms) }
        .is_err()
    {
        return Err("WinHttpSetTimeouts failed".to_string());
    }

    let host_w = to_wide(host);
    // SAFETY: `session` and `host_w` are valid.
    let conn = unsafe { WinHttpConnect(session, PCWSTR(host_w.as_ptr()), port, 0) };
    if conn.is_null() {
        return Err("WinHttpConnect failed".to_string());
    }
    let conn_guard = WinHttpHandle(conn);

    let method_w = to_wide(method);
    let path_w = to_wide(&path);
    let flags = if is_https {
        WINHTTP_FLAG_SECURE
    } else {
        WINHTTP_OPEN_REQUEST_FLAGS(0)
    };
    // SAFETY: `conn`, `method_w`, and `path_w` are valid.
    let req = unsafe {
        WinHttpOpenRequest(
            conn,
            PCWSTR(method_w.as_ptr()),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        )
    };
    if req.is_null() {
        return Err("WinHttpOpenRequest failed".to_string());
    }
    let req_guard = WinHttpHandle(req);

    let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
    // SAFETY: `req` is valid and `policy` is a 4-byte DWORD option value.
    if unsafe { WinHttpSetOption(Some(req), WINHTTP_OPTION_REDIRECT_POLICY, Some(&policy)) }
        .is_err()
    {
        return Err("WinHttpSetOption failed".to_string());
    }

    for (k, v) in headers {
        validate_header(k, v)?;
        let line = to_wide(&format!("{k}: {v}\r\n"));
        // SAFETY: `req` and `line` are valid; slice excludes trailing NUL.
        if unsafe {
            WinHttpAddRequestHeaders(req, &line[..line.len() - 1], WINHTTP_ADDREQ_FLAG_ADD)
        }
        .is_err()
        {
            return Err("WinHttpAddRequestHeaders failed".to_string());
        }
    }

    let ptr = match body {
        Some(b) if body_len > 0 => Some(b.as_ptr().cast::<c_void>()),
        _ => None,
    };
    // SAFETY: `req` and optional `ptr` (`body_len` bytes) are valid for the synchronous send.
    if unsafe { WinHttpSendRequest(req, None, ptr, body_len, body_len, 0) }.is_err() {
        return Err("WinHttpSendRequest failed".to_string());
    }
    // SAFETY: `req` is valid.
    if unsafe { WinHttpReceiveResponse(req, std::ptr::null_mut()) }.is_err() {
        return Err("WinHttpReceiveResponse failed".to_string());
    }

    let mut status = 0u32;
    let mut status_len = std::mem::size_of::<u32>() as u32;
    // SAFETY: `req` is valid and `status` is a 4-byte u32.
    if unsafe {
        WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &raw mut status_len,
            std::ptr::null_mut(),
        )
    }
    .is_err()
    {
        return Err("WinHttpQueryHeaders failed".to_string());
    }

    Ok(SentRequest {
        req: req_guard,
        _conn: conn_guard,
        _session: session_guard,
        status,
    })
}

pub fn http_request(
    method: &str,
    url_str: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    timeout_ms: i32,
) -> Result<HttpResponse, String> {
    let parsed = validate_http_url(url_str)?;
    let sent = send_winhttp_request(method, &parsed, headers, body, timeout_ms)?;

    const MAX_HTTP_BODY_BYTES: usize = 32 * 1024 * 1024;
    let mut out = Vec::new();
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let mut avail = 0u32;
        // SAFETY: `sent.req.0` is valid.
        if unsafe { WinHttpQueryDataAvailable(sent.req.0, &raw mut avail) }.is_err() {
            return Err("WinHttpQueryDataAvailable failed".to_string());
        }
        if avail == 0 {
            break;
        }
        let remaining = MAX_HTTP_BODY_BYTES.saturating_sub(out.len());
        if remaining == 0 {
            return Err("HTTP response exceeded size limit".to_string());
        }
        let to_read = (avail as usize).min(chunk.len()).min(remaining) as u32;
        let mut read = 0u32;
        // SAFETY: `sent.req.0` is valid and `chunk` has at least `to_read` bytes.
        if unsafe {
            WinHttpReadData(
                sent.req.0,
                chunk.as_mut_ptr().cast(),
                to_read,
                &raw mut read,
            )
        }
        .is_err()
        {
            return Err("WinHttpReadData failed".to_string());
        }
        if read == 0 {
            break;
        }
        out.extend_from_slice(&chunk[..read as usize]);
        if out.len() >= MAX_HTTP_BODY_BYTES && (avail as usize) > (read as usize) {
            return Err("HTTP response exceeded size limit".to_string());
        }
    }

    Ok(HttpResponse {
        status: sent.status,
        body: String::from_utf8_lossy(&out).into_owned(),
    })
}

fn query_location_header(req: *mut c_void) -> Option<String> {
    let mut bytes = 0u32;
    // SAFETY: Querying required buffer size for `Location` header.
    let _ = unsafe {
        WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_LOCATION,
            PCWSTR::null(),
            None,
            &raw mut bytes,
            std::ptr::null_mut(),
        )
    };
    if bytes == 0 || bytes > 16 * 1024 {
        return None;
    }
    let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
    let mut actual = (buf.len() * 2) as u32;
    // SAFETY: `req` is valid and `buf` has `actual` bytes capacity.
    if unsafe {
        WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_LOCATION,
            PCWSTR::null(),
            Some(buf.as_mut_ptr().cast()),
            &raw mut actual,
            std::ptr::null_mut(),
        )
    }
    .is_err()
    {
        return None;
    }
    let units = (actual as usize / 2).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..units]);
    let trimmed = s.trim_end_matches('\0').trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn download_stream(
    url_str: &str,
    headers: &[(&str, &str)],
    timeout_ms: i32,
    max_bytes: usize,
    allow_url: fn(&str) -> bool,
    sink: &mut dyn Write,
) -> Result<u64, String> {
    let mut current_url = url_str.to_string();
    let mut active_headers: Vec<(&str, &str)> = headers.to_vec();
    for _hop in 0..=5 {
        if !allow_url(&current_url) {
            return Err("Untrusted download URL".to_string());
        }
        let parsed = validate_http_url(&current_url)?;
        let sent = send_winhttp_request("GET", &parsed, &active_headers, None, timeout_ms)?;

        if matches!(sent.status, 301 | 302 | 303 | 307 | 308) {
            let loc =
                query_location_header(sent.req.0).ok_or("Redirect missing Location header")?;
            let next = parsed.join(&loc).map_err(|e| e.to_string())?;
            active_headers = filter_redirect_headers(&active_headers, &parsed, &next);
            current_url = next.to_string();
            continue;
        }

        if !(200..300).contains(&sent.status) {
            return Err(format!("HTTP {}", sent.status));
        }

        let mut total = 0usize;
        let mut chunk = [0u8; 64 * 1024];
        loop {
            let mut avail = 0u32;
            // SAFETY: `sent.req.0` is valid.
            if unsafe { WinHttpQueryDataAvailable(sent.req.0, &raw mut avail) }.is_err() {
                return Err("WinHttpQueryDataAvailable failed".to_string());
            }
            if avail == 0 {
                break;
            }
            let to_read = (avail as usize).min(chunk.len()) as u32;
            let mut read = 0u32;
            // SAFETY: `sent.req.0` is valid and `chunk` has at least `to_read` bytes.
            if unsafe {
                WinHttpReadData(
                    sent.req.0,
                    chunk.as_mut_ptr().cast(),
                    to_read,
                    &raw mut read,
                )
            }
            .is_err()
            {
                return Err("WinHttpReadData failed".to_string());
            }
            if read == 0 {
                break;
            }
            let n = read as usize;
            total = total
                .checked_add(n)
                .ok_or_else(|| "Download size overflow".to_string())?;
            if total > max_bytes {
                return Err("Download exceeded size limit".to_string());
            }
            sink.write_all(&chunk[..n]).map_err(|e| e.to_string())?;
        }
        sink.flush().map_err(|e| e.to_string())?;
        return Ok(total as u64);
    }
    Err("Too many redirects".to_string())
}

fn ensure_parent_dir(dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn http_download_bytes(
    url_str: &str,
    headers: &[(&str, &str)],
    timeout_ms: i32,
    max_bytes: usize,
    allow_url: fn(&str) -> bool,
) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    download_stream(url_str, headers, timeout_ms, max_bytes, allow_url, &mut buf)?;
    Ok(buf)
}

pub fn http_download_to_file(
    url_str: &str,
    dest: &Path,
    headers: &[(&str, &str)],
    timeout_ms: i32,
    max_bytes: usize,
    allow_url: fn(&str) -> bool,
) -> Result<u64, String> {
    ensure_parent_dir(dest)?;
    let file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut writer = std::io::BufWriter::new(file);
    let res = download_stream(
        url_str,
        headers,
        timeout_ms,
        max_bytes,
        allow_url,
        &mut writer,
    );
    if res.is_err() {
        drop(writer);
        let _ = std::fs::remove_file(dest);
    }
    res
}

pub fn url_encode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

pub fn is_safe_external_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.chars().any(char::is_control) {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("ms-settings:") {
        return !trimmed
            .chars()
            .any(|c| c.is_whitespace() || c == '"' || c == '\'');
    }
    let Ok(parsed) = Url::parse(trimmed) else {
        return false;
    };
    match parsed.scheme() {
        "https" => parsed.host_str().is_some(),
        "http" => parsed.host_str().is_some_and(|h| {
            h.eq_ignore_ascii_case("localhost") || h == "127.0.0.1" || h == "[::1]" || h == "::1"
        }),
        _ => false,
    }
}

pub fn is_safe_local_path(path: &str) -> bool {
    let trimmed = path.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("\\\\")
        || trimmed.starts_with("//")
        || trimmed.chars().any(char::is_control)
    {
        return false;
    }
    let bytes = trimmed.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

pub fn open_url(url: &str) {
    if !is_safe_external_url(url) {
        return;
    }
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let verb = to_wide("open");
    let target = to_wide(url.trim());
    // SAFETY: `verb` and `target` are NUL-terminated UTF-16 strings.
    unsafe {
        let _ = ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Opens a local drive-rooted file or directory path via `ShellExecuteW`.
/// Rejects UNC paths (`\\`) and URI schemes to prevent SMB hash leaks and scheme abuse.
pub fn open_local_path(path: &str) {
    if !is_safe_local_path(path) {
        return;
    }
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let verb = to_wide("open");
    let target = to_wide(path.trim());
    // SAFETY: `verb` and `target` are NUL-terminated UTF-16 strings.
    unsafe {
        let _ = ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use url::Url;

    use super::{
        ensure_parent_dir, filter_redirect_headers, http_request, is_safe_external_url,
        is_safe_local_path, validate_header, validate_http_url, validate_method,
    };

    #[test]
    fn external_url_allows_only_https_loopback_http_and_ms_settings() {
        assert!(is_safe_external_url("https://meet.google.com/abc-defg-hij"));
        assert!(is_safe_external_url("http://127.0.0.1:8080/cb"));
        assert!(is_safe_external_url("http://localhost:3000/cb"));
        assert!(is_safe_external_url("http://[::1]:8080/cb"));
        assert!(is_safe_external_url("ms-settings:"));
        assert!(is_safe_external_url("ms-settings:notifications"));
        assert!(!is_safe_external_url("ms-settings:foo bar"));
        assert!(!is_safe_external_url("http://example.com/insecure"));
        assert!(!is_safe_external_url("file:///C:/Windows/System32/cmd.exe"));
        assert!(!is_safe_external_url("ms-msdt:/id PCWDiagnostic"));
        assert!(!is_safe_external_url("javascript:alert(1)"));
        assert!(!is_safe_external_url(r"\\attacker\share\payload.exe"));
    }

    #[test]
    fn local_path_allows_drive_paths_and_rejects_unc_and_schemes() {
        assert!(is_safe_local_path(r"C:\Users\demo\notes.md"));
        assert!(is_safe_local_path("D:/Projects/Mochi"));
        assert!(!is_safe_local_path(r"\\attacker\share\file.txt"));
        assert!(!is_safe_local_path("//attacker/share/file.txt"));
        assert!(!is_safe_local_path("https://example.com"));
        assert!(!is_safe_local_path("ms-msdt:foo"));
    }

    #[test]
    fn http_validation_rejects_non_http_schemes_and_invalid_methods_or_headers() {
        assert!(validate_http_url("https://api.github.com/repos").is_ok());
        assert!(validate_http_url("http://127.0.0.1:8080/cb").is_ok());
        assert!(validate_http_url("file:///C:/Windows/win.ini").is_err());
        assert!(validate_http_url("ftp://example.com/file").is_err());
        assert!(http_request("GET", "file:///C:/Windows/win.ini", &[], None, 1000).is_err());

        assert!(validate_method("GET").is_ok());
        assert!(validate_method("POST").is_ok());
        assert!(validate_method("").is_err());
        assert!(validate_method("GET\0").is_err());
        assert!(validate_method("GET /").is_err());

        assert!(validate_header("Accept", "application/json").is_ok());
        assert!(validate_header("X-Tab", "a\tb").is_ok());
        assert!(validate_header("", "val").is_err());
        assert!(validate_header("Bad:Name", "val").is_err());
        assert!(validate_header("X-Test", "bad\r\nInjected: 1").is_err());
        assert!(validate_header("X-Test", "bad\0val").is_err());
    }

    #[test]
    fn redirect_headers_strip_credentials_across_origins() {
        let headers = [
            ("Authorization", "Bearer secret"),
            ("Cookie", "sid=123"),
            ("Proxy-Authorization", "Basic abc"),
            ("Accept", "application/octet-stream"),
        ];
        let origin = Url::parse("https://github.com/a/b").unwrap();
        let same = Url::parse("https://github.com/c/d").unwrap();
        let other_host = Url::parse("https://objects.githubusercontent.com/asset").unwrap();
        let other_port = Url::parse("https://github.com:8443/c/d").unwrap();

        assert_eq!(filter_redirect_headers(&headers, &origin, &same).len(), 4);
        assert_eq!(
            filter_redirect_headers(&headers, &origin, &other_host),
            vec![("Accept", "application/octet-stream")]
        );
        assert_eq!(
            filter_redirect_headers(&headers, &origin, &other_port),
            vec![("Accept", "application/octet-stream")]
        );
    }

    #[test]
    fn ensure_parent_dir_handles_bare_filename_and_nested_paths() {
        assert!(ensure_parent_dir(Path::new("installer.exe")).is_ok());
        let dir = std::env::temp_dir().join(format!("mochi-http-dir-{}", std::process::id()));
        let nested = dir.join("sub").join("file.bin");
        assert!(ensure_parent_dir(&nested).is_ok());
        assert!(dir.join("sub").is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
