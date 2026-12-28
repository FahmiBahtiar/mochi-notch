//! Pure Google Calendar event parsing, SafeLinks unwrapping, and OAuth helpers.

#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, FixedOffset, Local, NaiveDate, NaiveDateTime, TimeZone};
use percent_encoding::percent_decode_str;
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};

const MEETING_HOSTS: &[&str] = &[
    "meet.google.com",
    "zoom.us",
    "zoomgov.com",
    "teams.microsoft.com",
    "teams.cloud.microsoft",
    "teams.live.com",
    "webex.com",
    "whereby.com",
    "meet.jit.si",
];

const SAFE_LINKS_HOST: &str = "safelinks.protection.outlook.com";
const UNTITLED: &str = "(No title)";
const MAX_SAFELINK_DEPTH: u8 = 4;

static URL_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(?i)https://[^\s"'<>\\]+"#).ok());

#[derive(Debug, Clone)]
pub struct CalendarEvent {
    pub id: String,
    pub title: String,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub all_day: bool,
    pub meeting_url: Option<String>,
    pub key: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DtKind {
    Local,
    Unspecified,
}

#[derive(Debug, Clone, Copy)]
struct DotNetDateTime {
    naive: NaiveDateTime,
    kind: DtKind,
}

impl DotNetDateTime {
    fn format_o(self) -> String {
        use std::fmt::Write as _;
        let mut out = String::with_capacity(33);
        let _ = write!(out, "{}", self.naive.format("%Y-%m-%dT%H:%M:%S"));
        let ticks_frac = self.naive.and_utc().timestamp_subsec_nanos() / 100;
        let _ = write!(out, ".{ticks_frac:07}");
        if self.kind == DtKind::Local {
            let offset = Local
                .from_local_datetime(&self.naive)
                .earliest()
                .map(|dt| dt.offset().local_minus_utc())
                .unwrap_or(0);
            let sign = if offset >= 0 { '+' } else { '-' };
            let abs = offset.abs();
            let hh = abs / 3600;
            let mm = (abs % 3600) / 60;
            let _ = write!(out, "{sign}{hh:02}:{mm:02}");
        }
        out
    }
}

fn parse_dto_to_local(s: &str) -> Option<DotNetDateTime> {
    if let Ok(dt) = DateTime::<FixedOffset>::parse_from_rfc3339(s) {
        let local = dt.with_timezone(&Local);
        return Some(DotNetDateTime {
            naive: local.naive_local(),
            kind: DtKind::Local,
        });
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f")
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S"))
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S"))
    {
        return Some(DotNetDateTime {
            naive,
            kind: DtKind::Local,
        });
    }
    None
}

fn json_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.as_object()?.get(key)?.as_str()
}

fn declined_by_self(item: &Value) -> bool {
    let Some(attendees) = item.get("attendees").and_then(Value::as_array) else {
        return false;
    };
    attendees.iter().any(|a| {
        a.get("self").and_then(Value::as_bool) == Some(true)
            && json_str(a, "responseStatus") == Some("declined")
    })
}

fn host_matches_domain(host: &str, domain: &str) -> bool {
    host.eq_ignore_ascii_case(domain)
        || host
            .len()
            .checked_sub(domain.len() + 1)
            .is_some_and(|dot_idx| {
                host.as_bytes()[dot_idx] == b'.' && host[dot_idx + 1..].eq_ignore_ascii_case(domain)
            })
}

fn host_is_subdomain(host: &str, domain: &str) -> bool {
    host.len()
        .checked_sub(domain.len() + 1)
        .is_some_and(|dot_idx| {
            host.as_bytes()[dot_idx] == b'.' && host[dot_idx + 1..].eq_ignore_ascii_case(domain)
        })
}

fn parse_https_host_and_query(raw: &str) -> Option<(&str, Option<&str>)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7F) {
        return None;
    }
    let rest = trimmed.get(8..).filter(|_| {
        trimmed
            .get(..8)
            .is_some_and(|s| s.eq_ignore_ascii_case("https://"))
    })?;
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..auth_end];
    if authority.is_empty() || authority.contains('\\') {
        return None;
    }
    let host_port = match authority.rsplit_once('@') {
        Some((_, hp)) => hp,
        None => authority,
    };
    let host = if let Some(after_open) = host_port.strip_prefix('[') {
        let close = after_open.find(']')?;
        let remainder = &after_open[close + 1..];
        if let Some(p) = remainder.strip_prefix(':') {
            p.parse::<u16>().ok()?;
        } else if !remainder.is_empty() {
            return None;
        }
        &host_port[..close + 2]
    } else {
        match host_port.split_once(':') {
            Some((h, p)) => {
                p.parse::<u16>().ok()?;
                h
            }
            None => host_port,
        }
    };
    if host.is_empty()
        || (!host.starts_with('[')
            && !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.'))
    {
        return None;
    }
    let tail = &rest[auth_end..];
    let no_frag = tail.split_once('#').map_or(tail, |(before, _)| before);
    let query = no_frag.split_once('?').map(|(_, q)| q);
    Some((host, query))
}

fn find_query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return Some(if v.as_bytes().contains(&b'+') {
                percent_decode_str(&v.replace('+', " "))
                    .decode_utf8_lossy()
                    .into_owned()
            } else {
                percent_decode_str(v).decode_utf8_lossy().into_owned()
            });
        }
    }
    None
}

fn safe_url(candidate: Option<&str>, any_host: bool) -> Option<String> {
    safe_url_depth(candidate, any_host, MAX_SAFELINK_DEPTH)
}

fn safe_url_depth(candidate: Option<&str>, any_host: bool, depth: u8) -> Option<String> {
    let candidate = candidate?.trim();
    let (host, query) = parse_https_host_and_query(candidate)?;
    if depth > 0
        && host_is_subdomain(host, SAFE_LINKS_HOST)
        && let Some(q) = query
        && let Some(wrapped) = find_query_param(q, "url")
    {
        return safe_url_depth(Some(wrapped.as_str()), any_host, depth - 1);
    }
    if !any_host && !MEETING_HOSTS.iter().any(|h| host_matches_domain(host, h)) {
        return None;
    }
    Some(candidate.to_string())
}

fn find_meeting_url_val(item: &Value) -> Option<String> {
    if let Some(entry_points) = item
        .get("conferenceData")
        .and_then(|c| c.get("entryPoints"))
        .and_then(Value::as_array)
    {
        for entry in entry_points {
            if json_str(entry, "entryPointType") == Some("video")
                && let Some(uri) = safe_url(json_str(entry, "uri"), true)
            {
                return Some(uri);
            }
        }
    }

    if let Some(hangout) = safe_url(json_str(item, "hangoutLink"), true) {
        return Some(hangout);
    }

    let url_re = URL_RE.as_ref()?;
    for field in ["location", "description"] {
        let Some(text) = json_str(item, field) else {
            continue;
        };
        for m in url_re.find_iter(text) {
            let trimmed = m.as_str().trim_end_matches(['.', ',', ')', ';']);
            if let Some(url) = safe_url(Some(trimmed), false) {
                return Some(url);
            }
        }
    }
    None
}

pub fn parse_calendar_event(item: &Value) -> Option<CalendarEvent> {
    if !item.is_object() {
        return None;
    }
    if json_str(item, "status") == Some("cancelled")
        || json_str(item, "eventType") == Some("workingLocation")
        || declined_by_self(item)
    {
        return None;
    }

    let start = item.get("start")?;
    let end = item.get("end")?;

    let (from, to, all_day) =
        if let (Some(st), Some(et)) = (json_str(start, "dateTime"), json_str(end, "dateTime")) {
            let (Some(f), Some(t)) = (parse_dto_to_local(st), parse_dto_to_local(et)) else {
                return None;
            };
            (f, t, false)
        } else if let (Some(sd), Some(ed)) = (json_str(start, "date"), json_str(end, "date")) {
            let (Ok(fd), Ok(ed)) = (
                NaiveDate::parse_from_str(sd, "%Y-%m-%d"),
                NaiveDate::parse_from_str(ed, "%Y-%m-%d"),
            ) else {
                return None;
            };
            let (Some(fnv), Some(env)) = (fd.and_hms_opt(0, 0, 0), ed.and_hms_opt(0, 0, 0)) else {
                return None;
            };
            (
                DotNetDateTime {
                    naive: fnv,
                    kind: DtKind::Unspecified,
                },
                DotNetDateTime {
                    naive: env,
                    kind: DtKind::Unspecified,
                },
                true,
            )
        } else {
            return None;
        };

    let title = json_str(item, "summary")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(UNTITLED)
        .to_string();
    let id = json_str(item, "iCalUID")
        .or_else(|| json_str(item, "id"))
        .unwrap_or(&title)
        .to_string();
    let key = format!("{id}|{}", from.format_o());
    let meeting_url = find_meeting_url_val(item);

    Some(CalendarEvent {
        id,
        title,
        start: from.naive,
        end: to.naive,
        all_day,
        meeting_url,
        key,
    })
}

/// Computes the RFC 7636 S256 PKCE code challenge for a verifier string.
///
/// # Examples
///
/// ```
/// use mochi_calendar::port::pkce_challenge;
///
/// assert_eq!(
///     pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
///     "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
/// );
/// ```
pub fn pkce_challenge(verifier: &str) -> String {
    // .NET Encoding.ASCII.GetBytes maps each UTF-16 code unit > 0x7F to b'?' (0x3F).
    let ascii_bytes: Vec<u8> = verifier
        .encode_utf16()
        .map(|u| if u <= 0x7F { u as u8 } else { b'?' })
        .collect();
    let hash = Sha256::digest(&ascii_bytes);
    URL_SAFE_NO_PAD.encode(hash)
}

pub fn parse_o_auth_redirect(target: &str) -> Option<HashMap<String, String>> {
    let q = target.find('?');
    let path = match q {
        Some(idx) => &target[..idx],
        None => target,
    };
    if path != "/" {
        return None;
    }
    let mut map = HashMap::new();
    if let Some(idx) = q {
        for pair in target[idx + 1..].split('&').filter(|s| !s.is_empty()) {
            let eq = pair.find('=');
            let (raw_k, raw_v) = match eq {
                Some(i) => (&pair[..i], &pair[i + 1..]),
                None => (pair, ""),
            };
            let decode = |s: &str| {
                if s.as_bytes().contains(&b'+') {
                    percent_decode_str(&s.replace('+', " "))
                        .decode_utf8_lossy()
                        .into_owned()
                } else {
                    percent_decode_str(s).decode_utf8_lossy().into_owned()
                }
            };
            map.insert(decode(raw_k), decode(raw_v));
        }
    }
    Some(map)
}

pub fn has_o_auth_scopes(granted: &str, required: &[&str]) -> bool {
    let set: HashSet<&str> = granted.split(' ').filter(|s| !s.is_empty()).collect();
    required.iter().all(|r| set.contains(r))
}

pub fn email_from_id_token(id_token: Option<&str>) -> Option<String> {
    let token = id_token?;
    let mut parts = token.split('.');
    let _hdr = parts.next()?;
    let payload = parts.next()?;
    let _sig = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let bytes = URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    let doc = serde_json::from_slice::<Value>(&bytes).ok()?;
    doc.get("email").and_then(Value::as_str).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pkce_matches_rfc7636() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn parses_calendar_events_and_filters_cancelled_or_declined() {
        let cancelled = json!({
            "status": "cancelled",
            "start": { "dateTime": "2026-11-24T10:00:00Z" },
            "end": { "dateTime": "2026-11-24T11:00:00Z" }
        });
        assert!(parse_calendar_event(&cancelled).is_none());

        let declined = json!({
            "summary": "Sync",
            "attendees": [{ "self": true, "responseStatus": "declined" }],
            "start": { "dateTime": "2026-11-24T10:00:00Z" },
            "end": { "dateTime": "2026-11-24T11:00:00Z" }
        });
        assert!(parse_calendar_event(&declined).is_none());

        let all_day = json!({
            "id": "ev-all-day",
            "start": { "date": "2026-11-24" },
            "end": { "date": "2026-11-25" }
        });
        let parsed_all_day = parse_calendar_event(&all_day).expect("all-day event");
        assert_eq!(parsed_all_day.title, UNTITLED);
        assert!(parsed_all_day.all_day);
        assert_eq!(
            parsed_all_day.start,
            NaiveDate::from_ymd_opt(2026, 11, 24)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap()
        );

        let with_safelink = json!({
            "iCalUID": "uid-1",
            "summary": "  Design Review  ",
            "location": "https://eur01.safelinks.protection.outlook.com/?url=https%3A%2F%2Fmeet.google.com%2Fabc-defg-hij&data=1",
            "start": { "dateTime": "2026-11-24T10:00:00+07:00" },
            "end": { "dateTime": "2026-11-24T11:00:00+07:00" }
        });
        let ev = parse_calendar_event(&with_safelink).expect("safelink event");
        assert_eq!(ev.title, "Design Review");
        assert_eq!(
            ev.meeting_url.as_deref(),
            Some("https://meet.google.com/abc-defg-hij")
        );

        let untrusted_link = json!({
            "id": "ev-untrusted",
            "summary": "Coffee",
            "description": "http://meet.google.com/insecure https://evil.example.com/phish",
            "start": { "dateTime": "2026-11-24T10:00:00+07:00" },
            "end": { "dateTime": "2026-11-24T11:00:00+07:00" }
        });
        let ev_untrusted = parse_calendar_event(&untrusted_link).expect("untrusted link event");
        assert!(ev_untrusted.meeting_url.is_none());
    }

    #[test]
    fn parses_oauth_redirect_scopes_and_id_token_email() {
        assert!(parse_o_auth_redirect("/other?code=1").is_none());
        let params = parse_o_auth_redirect("/?code=abc%20123&state=s+1&empty").expect("root query");
        assert_eq!(params.get("code").map(String::as_str), Some("abc 123"));
        assert_eq!(params.get("state").map(String::as_str), Some("s 1"));
        assert_eq!(params.get("empty").map(String::as_str), Some(""));

        assert!(has_o_auth_scopes("openid email cal", &["email", "cal"]));
        assert!(!has_o_auth_scopes("openid email", &["email", "cal"]));

        let payload = URL_SAFE_NO_PAD.encode(br#"{"email":"pilot@mochi.dev"}"#);
        let jwt = format!("hdr.{payload}.sig");
        assert_eq!(
            email_from_id_token(Some(&jwt)).as_deref(),
            Some("pilot@mochi.dev")
        );
        assert!(email_from_id_token(Some("not-a-jwt")).is_none());
        assert!(email_from_id_token(None).is_none());
    }
}
