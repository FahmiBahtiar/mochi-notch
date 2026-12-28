use std::ffi::c_void;
use std::fmt;
use std::io::Write;
use std::path::Path;
use std::sync::OnceLock;

use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
    WINHTTP_DECOMPRESSION_FLAG_DEFLATE, WINHTTP_DECOMPRESSION_FLAG_GZIP, WINHTTP_FLAG_SECURE,
    WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_OPTION_DECOMPRESSION, WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL,
    WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
    WINHTTP_PROTOCOL_FLAG_HTTP2, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION,
    WINHTTP_QUERY_STATUS_CODE, WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WinHttpSetTimeouts,
};
use windows_core::PCWSTR;

use crate::error::HttpError;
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

struct SharedSession(*mut c_void);

// SAFETY: Per Microsoft WinHTTP documentation, a single session HINTERNET returned by
// `WinHttpOpen` is thread-safe for concurrent `WinHttpConnect` calls and pools TCP/TLS
// connections and WPAD proxy configuration across requests.
unsafe impl Send for SharedSession {}
// SAFETY: Same WinHTTP thread-safety guarantee for shared session handles.
unsafe impl Sync for SharedSession {}

fn shared_winhttp_session() -> Result<*mut c_void, HttpError> {
    static SESSION: OnceLock<Option<SharedSession>> = OnceLock::new();
    let opt = SESSION.get_or_init(|| {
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
            return None;
        }
        let http2 = WINHTTP_PROTOCOL_FLAG_HTTP2.to_ne_bytes();
        // SAFETY: Enabling HTTP/2 on valid session handle; best-effort if OS doesn't support it.
        unsafe {
            let _ = WinHttpSetOption(
                Some(session),
                WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL,
                Some(&http2),
            );
        }
        let decomp =
            (WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE).to_ne_bytes();
        // SAFETY: Enabling automatic gzip/deflate decompression on valid session handle.
        unsafe {
            let _ = WinHttpSetOption(Some(session), WINHTTP_OPTION_DECOMPRESSION, Some(&decomp));
        }
        Some(SharedSession(session))
    });
    opt.as_ref().map(|s| s.0).ok_or(HttpError::OpenFailed)
}

struct SentRequest {
    // Drop order matters: close request before connection (shared session outlives both).
    req: WinHttpHandle,
    _conn: WinHttpHandle,
    status: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedUrl {
    scheme: String,
    host: String,
    port: Option<u16>,
    path: String,
    query: Option<String>,
}

impl ParsedUrl {
    fn parse(raw: &str) -> Result<Self, HttpError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7F) {
            return Err(HttpError::InvalidUrl);
        }
        let (scheme_raw, rest) = trimmed.split_once("://").ok_or(HttpError::InvalidUrl)?;
        if scheme_raw.is_empty()
            || !scheme_raw
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
        {
            return Err(HttpError::InvalidUrl);
        }
        let scheme = scheme_raw.to_ascii_lowercase();
        let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let authority = &rest[..auth_end];
        if authority.is_empty() || authority.contains('\\') {
            return Err(HttpError::MissingHost);
        }
        let host_port = match authority.rsplit_once('@') {
            Some((_, hp)) => hp,
            None => authority,
        };
        let (host, port) = if let Some(after_open) = host_port.strip_prefix('[') {
            let close = after_open.find(']').ok_or(HttpError::InvalidUrl)?;
            let host_str = &host_port[..close + 2];
            let rem = &after_open[close + 1..];
            let port = if let Some(p) = rem.strip_prefix(':') {
                Some(p.parse::<u16>().map_err(|_| HttpError::InvalidUrl)?)
            } else if rem.is_empty() {
                None
            } else {
                return Err(HttpError::InvalidUrl);
            };
            (host_str.to_ascii_lowercase(), port)
        } else {
            let (h, port) = match host_port.split_once(':') {
                Some((h, p)) => (
                    h,
                    Some(p.parse::<u16>().map_err(|_| HttpError::InvalidUrl)?),
                ),
                None => (host_port, None),
            };
            if h.is_empty()
                || !h
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
            {
                return Err(HttpError::InvalidUrl);
            }
            (h.to_ascii_lowercase(), port)
        };

        let tail = &rest[auth_end..];
        let no_frag = tail.split_once('#').map_or(tail, |(before, _)| before);
        let (path_part, query) = match no_frag.split_once('?') {
            Some((p, q)) => (p, Some(q.to_string())),
            None => (no_frag, None),
        };
        let path = if path_part.is_empty() {
            "/".to_string()
        } else if path_part.starts_with('/') {
            path_part.to_string()
        } else {
            format!("/{path_part}")
        };

        Ok(Self {
            scheme,
            host,
            port,
            path,
            query,
        })
    }

    fn scheme(&self) -> &str {
        &self.scheme
    }

    fn host_str(&self) -> Option<&str> {
        (!self.host.is_empty()).then_some(self.host.as_str())
    }

    fn port_or_known_default(&self) -> Option<u16> {
        self.port.or(match self.scheme.as_str() {
            "http" => Some(80),
            "https" => Some(443),
            _ => None,
        })
    }

    fn path(&self) -> &str {
        &self.path
    }

    fn query(&self) -> Option<&str> {
        self.query.as_deref()
    }

    fn join(&self, location: &str) -> Result<Self, HttpError> {
        let loc = location.trim();
        if loc.is_empty() || loc.bytes().any(|b| b <= 0x20 || b == 0x7F) {
            return Err(HttpError::InvalidUrl);
        }
        if loc.contains("://") {
            return Self::parse(loc);
        }
        if let Some(rest) = loc.strip_prefix("//") {
            return Self::parse(&format!("{}://{rest}", self.scheme));
        }
        let no_frag = loc.split_once('#').map_or(loc, |(before, _)| before);
        if let Some(q) = no_frag.strip_prefix('?') {
            return Ok(Self {
                scheme: self.scheme.clone(),
                host: self.host.clone(),
                port: self.port,
                path: self.path.clone(),
                query: Some(q.to_string()),
            });
        }
        let (raw_path, query) = match no_frag.split_once('?') {
            Some((p, q)) => (p, Some(q.to_string())),
            None => (no_frag, None),
        };
        let combined = if raw_path.starts_with('/') {
            raw_path.to_string()
        } else {
            let base_dir = match self.path.rfind('/') {
                Some(idx) => &self.path[..=idx],
                None => "/",
            };
            format!("{base_dir}{raw_path}")
        };
        Ok(Self {
            scheme: self.scheme.clone(),
            host: self.host.clone(),
            port: self.port,
            path: normalize_path(&combined),
            query,
        })
    }
}

impl fmt::Display for ParsedUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}://{}", self.scheme, self.host)?;
        if let Some(p) = self.port {
            write!(f, ":{p}")?;
        }
        write!(f, "{}", self.path)?;
        if let Some(ref q) = self.query {
            write!(f, "?{q}")?;
        }
        Ok(())
    }
}

fn normalize_path(path: &str) -> String {
    let trailing_slash = path.ends_with('/') || path.ends_with("/.") || path.ends_with("/..");
    let mut segs: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                segs.pop();
            }
            s => segs.push(s),
        }
    }
    if segs.is_empty() {
        return "/".to_string();
    }
    let mut out = String::with_capacity(path.len());
    for s in segs {
        out.push('/');
        out.push_str(s);
    }
    if trailing_slash {
        out.push('/');
    }
    out
}

fn validate_http_url(url_str: &str) -> Result<ParsedUrl, HttpError> {
    let parsed = ParsedUrl::parse(url_str)?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(HttpError::UnsupportedScheme);
    }
    if parsed.host_str().is_none() {
        return Err(HttpError::MissingHost);
    }
    Ok(parsed)
}

fn validate_method(method: &str) -> Result<(), HttpError> {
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
        return Err(HttpError::InvalidMethod);
    }
    Ok(())
}

fn validate_header(name: &str, value: &str) -> Result<(), HttpError> {
    if name.is_empty()
        || name
            .chars()
            .any(|c| c.is_control() || c == ':' || c.is_whitespace())
        || value.chars().any(|c| c != '\t' && c.is_control())
    {
        return Err(HttpError::InvalidHeader);
    }
    Ok(())
}

fn same_origin(a: &ParsedUrl, b: &ParsedUrl) -> bool {
    a.scheme() == b.scheme()
        && a.host_str()
            .zip(b.host_str())
            .is_some_and(|(ha, hb)| ha.eq_ignore_ascii_case(hb))
        && a.port_or_known_default() == b.port_or_known_default()
}

fn filter_redirect_headers<'a>(
    headers: &[(&'a str, &'a str)],
    from: &ParsedUrl,
    to: &ParsedUrl,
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
    parsed: &ParsedUrl,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    timeout_ms: i32,
) -> Result<SentRequest, HttpError> {
    validate_method(method)?;
    let host = parsed.host_str().ok_or(HttpError::MissingHost)?;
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
        Some(b) if !b.is_empty() => {
            u32::try_from(b.len()).map_err(|_| HttpError::RequestBodyTooLarge)?
        }
        _ => 0,
    };

    let session = shared_winhttp_session()?;

    let host_w = to_wide(host);
    // SAFETY: `session` and `host_w` are valid.
    let conn = unsafe { WinHttpConnect(session, PCWSTR(host_w.as_ptr()), port, 0) };
    if conn.is_null() {
        return Err(HttpError::ConnectFailed);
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
        return Err(HttpError::OpenRequestFailed);
    }
    let req_guard = WinHttpHandle(req);

    // SAFETY: Setting per-request timeouts on `req` so concurrent requests don't race on session.
    if unsafe { WinHttpSetTimeouts(req, timeout_ms, timeout_ms, timeout_ms, timeout_ms) }.is_err() {
        return Err(HttpError::SetTimeoutsFailed);
    }

    let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
    // SAFETY: `req` is valid and `policy` is a 4-byte DWORD option value.
    if unsafe { WinHttpSetOption(Some(req), WINHTTP_OPTION_REDIRECT_POLICY, Some(&policy)) }
        .is_err()
    {
        return Err(HttpError::SetOptionFailed);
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
            return Err(HttpError::AddHeadersFailed);
        }
    }

    let ptr = match body {
        Some(b) if body_len > 0 => Some(b.as_ptr().cast::<c_void>()),
        _ => None,
    };
    // SAFETY: `req` and optional `ptr` (`body_len` bytes) are valid for the synchronous send.
    if unsafe { WinHttpSendRequest(req, None, ptr, body_len, body_len, 0) }.is_err() {
        return Err(HttpError::SendFailed);
    }
    // SAFETY: `req` is valid.
    if unsafe { WinHttpReceiveResponse(req, std::ptr::null_mut()) }.is_err() {
        return Err(HttpError::ReceiveFailed);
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
        return Err(HttpError::QueryHeadersFailed);
    }

    Ok(SentRequest {
        req: req_guard,
        _conn: conn_guard,
        status,
    })
}

pub fn http_request(
    method: &str,
    url_str: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    timeout_ms: i32,
) -> Result<HttpResponse, HttpError> {
    let parsed = validate_http_url(url_str)?;
    let sent = send_winhttp_request(method, &parsed, headers, body, timeout_ms)?;

    const MAX_HTTP_BODY_BYTES: usize = 32 * 1024 * 1024;
    let mut out = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        let mut avail = 0u32;
        // SAFETY: `sent.req.0` is valid.
        if unsafe { WinHttpQueryDataAvailable(sent.req.0, &raw mut avail) }.is_err() {
            return Err(HttpError::QueryDataAvailableFailed);
        }
        if avail == 0 {
            break;
        }
        let remaining = MAX_HTTP_BODY_BYTES.saturating_sub(out.len());
        if remaining == 0 {
            return Err(HttpError::ResponseTooLarge);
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
            return Err(HttpError::ReadDataFailed);
        }
        if read == 0 {
            break;
        }
        out.extend_from_slice(&chunk[..read as usize]);
        if out.len() >= MAX_HTTP_BODY_BYTES && (avail as usize) > (read as usize) {
            return Err(HttpError::ResponseTooLarge);
        }
    }

    let body = String::from_utf8(out)
        .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
    Ok(HttpResponse {
        status: sent.status,
        body,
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
) -> Result<u64, HttpError> {
    let mut current_url = url_str.to_string();
    let mut active_headers: Vec<(&str, &str)> = headers.to_vec();
    for _hop in 0..=5 {
        if !allow_url(&current_url) {
            return Err(HttpError::UntrustedDownloadUrl);
        }
        let parsed = validate_http_url(&current_url)?;
        let sent = send_winhttp_request("GET", &parsed, &active_headers, None, timeout_ms)?;

        if matches!(sent.status, 301 | 302 | 303 | 307 | 308) {
            let loc = query_location_header(sent.req.0).ok_or_else(|| {
                HttpError::Message("Redirect missing Location header".to_string())
            })?;
            let next = parsed.join(&loc)?;
            active_headers = filter_redirect_headers(&active_headers, &parsed, &next);
            current_url = next.to_string();
            continue;
        }

        if !(200..300).contains(&sent.status) {
            return Err(HttpError::HttpStatus(sent.status));
        }

        let mut total = 0usize;
        let mut chunk = [0u8; 16 * 1024];
        loop {
            let mut avail = 0u32;
            // SAFETY: `sent.req.0` is valid.
            if unsafe { WinHttpQueryDataAvailable(sent.req.0, &raw mut avail) }.is_err() {
                return Err(HttpError::QueryDataAvailableFailed);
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
                return Err(HttpError::ReadDataFailed);
            }
            if read == 0 {
                break;
            }
            let n = read as usize;
            total = total
                .checked_add(n)
                .ok_or(HttpError::DownloadSizeOverflow)?;
            if total > max_bytes {
                return Err(HttpError::DownloadTooLarge);
            }
            sink.write_all(&chunk[..n])?;
        }
        sink.flush()?;
        return Ok(total as u64);
    }
    Err(HttpError::TooManyRedirects)
}

fn ensure_parent_dir(dest: &Path) -> Result<(), HttpError> {
    if let Some(parent) = dest.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}

pub fn http_download_bytes(
    url_str: &str,
    headers: &[(&str, &str)],
    timeout_ms: i32,
    max_bytes: usize,
    allow_url: fn(&str) -> bool,
) -> Result<Vec<u8>, HttpError> {
    let mut buf = Vec::new();
    download_stream(url_str, headers, timeout_ms, max_bytes, allow_url, &mut buf)?;
    Ok(buf)
}

pub fn http_download_to_writer(
    url_str: &str,
    headers: &[(&str, &str)],
    timeout_ms: i32,
    max_bytes: usize,
    allow_url: fn(&str) -> bool,
    sink: &mut dyn Write,
) -> Result<u64, HttpError> {
    download_stream(url_str, headers, timeout_ms, max_bytes, allow_url, sink)
}

pub fn http_download_to_file(
    url_str: &str,
    dest: &Path,
    headers: &[(&str, &str)],
    timeout_ms: i32,
    max_bytes: usize,
    allow_url: fn(&str) -> bool,
) -> Result<u64, HttpError> {
    ensure_parent_dir(dest)?;
    let file = std::fs::File::create(dest)?;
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
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => {
                out.push('%');
                out.push(HEX[(b >> 4) as usize] as char);
                out.push(HEX[(b & 0x0F) as usize] as char);
            }
        }
    }
    out
}

pub fn is_safe_external_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.chars().any(char::is_control) {
        return false;
    }
    if trimmed
        .get(..12)
        .is_some_and(|p| p.eq_ignore_ascii_case("ms-settings:"))
    {
        return !trimmed
            .chars()
            .any(|c| c.is_whitespace() || c == '"' || c == '\'');
    }
    let Ok(parsed) = ParsedUrl::parse(trimmed) else {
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

    use super::{
        ParsedUrl, ensure_parent_dir, filter_redirect_headers, http_request, is_safe_external_url,
        is_safe_local_path, url_encode, validate_header, validate_http_url, validate_method,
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
        let origin = ParsedUrl::parse("https://github.com/a/b").unwrap();
        let same = ParsedUrl::parse("https://github.com/c/d").unwrap();
        let other_host = ParsedUrl::parse("https://objects.githubusercontent.com/asset").unwrap();
        let other_port = ParsedUrl::parse("https://github.com:8443/c/d").unwrap();

        assert_eq!(filter_redirect_headers(&headers, &origin, &same).len(), 4);
        assert_eq!(
            filter_redirect_headers(&headers, &origin, &other_host),
            vec![("Accept", "application/octet-stream")]
        );
        assert_eq!(
            filter_redirect_headers(&headers, &origin, &other_port),
            vec![("Accept", "application/octet-stream")]
        );
        assert_eq!(
            origin.join("../x?k=1").unwrap().to_string(),
            "https://github.com/x?k=1"
        );
        assert_eq!(url_encode("hello world+a/b"), "hello+world%2Ba%2Fb");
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
