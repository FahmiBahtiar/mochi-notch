use serde_json::{Map, Value};

use super::{MAX_TEXT, MAX_TITLE, clean_text};

const MIN_TTL_SECS: i32 = 5;
const MAX_TTL_SECS: i32 = 24 * 3600;

const PHRASES: &[&str] = &["working", "permission", "waiting", "done", "failed"];

const ICON_NAMES: &[&str] = &[
    "activity",
    "code",
    "build",
    "download",
    "upload",
    "sync",
    "agent",
    "bell",
    "timer",
    "claude",
    "cursor",
    "codex",
    "copilot",
    "antigravity",
];

fn is_known_icon(name: &str) -> bool {
    ICON_NAMES.iter().any(|n| n.eq_ignore_ascii_case(name))
}

fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
}

fn json_depth_exceeds(v: &Value, depth: usize, max_depth: usize) -> bool {
    if depth > max_depth {
        return true;
    }
    match v {
        Value::Array(arr) => arr
            .iter()
            .any(|item| json_depth_exceeds(item, depth + 1, max_depth)),
        Value::Object(map) => map
            .values()
            .any(|val| json_depth_exceeds(val, depth + 1, max_depth)),
        _ => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityOp {
    Set,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityState {
    Running,
    Attention,
    Done,
    Failed,
}

impl ActivityState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Attention => "Attention",
            Self::Done => "Done",
            Self::Failed => "Failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedActivityRequest {
    pub op: ActivityOp,
    pub id: String,
    pub title: Option<String>,
    pub text: Option<String>,
    pub progress: Option<f64>,
    pub state: ActivityState,
    pub icon: Option<String>,
    pub ttl_seconds: Option<f64>,
    pub phrase: Option<String>,
    pub window_handle: Option<i64>,
    pub window_pid: Option<i64>,
}

fn get_opt_str<'a>(
    map: &'a Map<String, Value>,
    key: &str,
) -> Result<Option<&'a str>, &'static str> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err("a field has the wrong type"),
    }
}

/// Parses and validates a JSON activity request payload.
///
/// # Errors
///
/// Returns an error message if the JSON is malformed, nested too deeply, or has invalid fields.
///
/// # Examples
///
/// ```
/// use mochi_activities::port::{ActivityOp, ActivityState, parse_activity_request};
///
/// let req = parse_activity_request(r#"{"op":"set","id":"build","title":"Cargo","state":"running"}"#).unwrap();
/// assert_eq!(req.op, ActivityOp::Set);
/// assert_eq!(req.state, ActivityState::Running);
/// assert!(parse_activity_request("{bad").is_err());
/// ```
pub fn parse_activity_request(json_str: &str) -> Result<ParsedActivityRequest, String> {
    let doc: Value = serde_json::from_str(json_str).map_err(|_| "not valid JSON".to_string())?;
    if json_depth_exceeds(&doc, 0, 4) {
        return Err("not valid JSON".to_string());
    }
    let Some(root) = doc.as_object() else {
        return Err("expected a JSON object".to_string());
    };

    let op = match get_opt_str(root, "op").map_err(str::to_string)? {
        Some("set") => ActivityOp::Set,
        Some("end") => ActivityOp::End,
        _ => return Err("op must be \"set\" or \"end\"".to_string()),
    };

    let id = get_opt_str(root, "id").map_err(str::to_string)?;
    let Some(id) = id.filter(|s| is_valid_id(s)) else {
        return Err("id must be 1-64 letters, digits or . _ : -".to_string());
    };

    if op == ActivityOp::End {
        return Ok(ParsedActivityRequest {
            op,
            id: id.to_string(),
            title: None,
            text: None,
            progress: None,
            state: ActivityState::Running,
            icon: None,
            ttl_seconds: None,
            phrase: None,
            window_handle: None,
            window_pid: None,
        });
    }

    let state = match get_opt_str(root, "state").map_err(str::to_string)? {
        None | Some("running") => ActivityState::Running,
        Some("attention") => ActivityState::Attention,
        Some("done") => ActivityState::Done,
        Some("failed") => ActivityState::Failed,
        _ => return Err("state must be running, attention, done or failed".to_string()),
    };

    let icon = get_opt_str(root, "icon").map_err(str::to_string)?;
    if let Some(ic) = icon
        && !is_known_icon(ic)
    {
        return Err(format!(
            "unknown icon; use one of: {}",
            ICON_NAMES.join(", ")
        ));
    }

    let progress = match root.get("progress") {
        None | Some(Value::Null) => None,
        Some(Value::Number(n)) => {
            let Some(v) = n.as_f64() else {
                return Err("progress must be a number from 0 to 1".to_string());
            };
            if v.is_nan() || !(0.0..=1.0).contains(&v) {
                return Err("progress must be a number from 0 to 1".to_string());
            }
            Some(v)
        }
        Some(_) => return Err("progress must be a number from 0 to 1".to_string()),
    };

    let ttl_seconds = match root.get("ttl") {
        None | Some(Value::Null) => None,
        Some(Value::Number(n)) => {
            let Some(sec) = n.as_i64().and_then(|v| i32::try_from(v).ok()) else {
                return Err(format!(
                    "ttl must be {MIN_TTL_SECS} to {MAX_TTL_SECS} seconds"
                ));
            };
            if !(MIN_TTL_SECS..=MAX_TTL_SECS).contains(&sec) {
                return Err(format!(
                    "ttl must be {MIN_TTL_SECS} to {MAX_TTL_SECS} seconds"
                ));
            }
            Some(f64::from(sec))
        }
        Some(_) => {
            return Err(format!(
                "ttl must be {MIN_TTL_SECS} to {MAX_TTL_SECS} seconds"
            ));
        }
    };

    let phrase = get_opt_str(root, "phrase").map_err(str::to_string)?;
    if let Some(ph) = phrase
        && !PHRASES.contains(&ph)
    {
        return Err(format!("phrase must be one of: {}", PHRASES.join(", ")));
    }

    let (window_handle, window_pid) = match root.get("window") {
        None | Some(Value::Null) => (None, None),
        Some(Value::Object(w)) => {
            let h = w.get("handle").and_then(Value::as_i64).filter(|&v| v > 0);
            let p = w
                .get("pid")
                .and_then(Value::as_i64)
                .and_then(|v| i32::try_from(v).ok())
                .filter(|&v| v > 0);
            match (h, p) {
                (Some(hv), Some(pv)) => (Some(hv), Some(i64::from(pv))),
                _ => return Err("window must be {\"handle\": number, \"pid\": number}".to_string()),
            }
        }
        Some(_) => return Err("window must be {\"handle\": number, \"pid\": number}".to_string()),
    };

    let raw_title = get_opt_str(root, "title").map_err(str::to_string)?;
    let title = clean_text(raw_title, MAX_TITLE);
    if raw_title.is_some_and(|s| !s.is_empty()) && title.as_deref().is_none_or(str::is_empty) {
        return Err("title has no visible characters".to_string());
    }

    let raw_text = get_opt_str(root, "text").map_err(str::to_string)?;
    let text = clean_text(raw_text, MAX_TEXT);

    Ok(ParsedActivityRequest {
        op,
        id: id.to_string(),
        title,
        text,
        progress,
        state,
        icon: icon.map(str::to_string),
        ttl_seconds,
        phrase: phrase.map(str::to_string),
        window_handle,
        window_pid,
    })
}

fn parse_activity_progress(value: &str) -> Option<f64> {
    let percent = value.ends_with('%');
    let slice = if percent {
        &value[..value.len() - 1]
    } else {
        value
    };
    let trimmed = slice.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("nan")
        || trimmed.eq_ignore_ascii_case("infinity")
        || trimmed.eq_ignore_ascii_case("+infinity")
        || trimmed.eq_ignore_ascii_case("-infinity")
        || trimmed.eq_ignore_ascii_case("inf")
        || trimmed.eq_ignore_ascii_case("+inf")
        || trimmed.eq_ignore_ascii_case("-inf")
    {
        return None;
    }
    let mut number = trimmed.parse::<f64>().ok()?;
    if percent {
        number /= 100.0;
    }
    if (0.0..=1.0).contains(&number) {
        Some(number)
    } else {
        None
    }
}

pub fn build_activity_command(
    args: &[String],
    window_handle: Option<i64>,
    window_pid: Option<i64>,
) -> Result<String, String> {
    if args.len() < 2 {
        return Err("missing the action and the id".to_string());
    }

    let state = if args[0].eq_ignore_ascii_case("set") {
        Some("running")
    } else if args[0].eq_ignore_ascii_case("attention") {
        Some("attention")
    } else if args[0].eq_ignore_ascii_case("done") {
        Some("done")
    } else if args[0].eq_ignore_ascii_case("fail") || args[0].eq_ignore_ascii_case("failed") {
        Some("failed")
    } else if args[0].eq_ignore_ascii_case("end") {
        None
    } else {
        return Err(format!("unknown action \"{}\"", args[0]));
    };

    #[derive(serde::Serialize)]
    struct WindowField {
        handle: i64,
        pid: i64,
    }
    #[derive(serde::Serialize)]
    struct ActivityCmd<'a> {
        op: &'static str,
        id: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        state: Option<&'static str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        window: Option<WindowField>,
        #[serde(skip_serializing_if = "Option::is_none")]
        title: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        icon: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        progress: Option<f64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ttl: Option<i32>,
    }

    let window = if state.is_some()
        && let (Some(h), Some(p)) = (window_handle, window_pid)
        && h > 0
        && p > 0
        && i32::try_from(p).is_ok()
    {
        Some(WindowField { handle: h, pid: p })
    } else {
        None
    };

    let mut cmd = ActivityCmd {
        op: if state.is_none() { "end" } else { "set" },
        id: &args[1],
        state,
        window,
        title: None,
        text: None,
        icon: None,
        progress: None,
        ttl: None,
    };

    let mut i = 2;
    while i < args.len() {
        let option = &args[i];
        if i + 1 >= args.len() {
            return Err(format!("{option} needs a value"));
        }
        let value = &args[i + 1];
        i += 2;
        match option.as_str() {
            "--title" => {
                if clean_text(Some(value), MAX_TITLE)
                    .as_deref()
                    .is_none_or(str::is_empty)
                {
                    return Err("--title has no visible characters".to_string());
                }
                cmd.title = Some(value);
            }
            "--text" => {
                cmd.text = Some(value);
            }
            "--icon" => {
                if !is_known_icon(value) {
                    return Err(format!(
                        "unknown icon \"{value}\"; use one of: {}",
                        ICON_NAMES.join(", ")
                    ));
                }
                cmd.icon = Some(value);
            }
            "--progress" => {
                let Some(progress) = parse_activity_progress(value) else {
                    return Err("--progress takes 0 to 1 (0.4) or a percentage (40%)".to_string());
                };
                cmd.progress = Some(progress);
            }
            "--ttl" => {
                if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                    return Err("--ttl takes whole seconds".to_string());
                }
                let Ok(seconds) = value.parse::<i32>() else {
                    return Err("--ttl takes whole seconds".to_string());
                };
                if !(MIN_TTL_SECS..=MAX_TTL_SECS).contains(&seconds) {
                    return Err(format!(
                        "--ttl takes {MIN_TTL_SECS} to {MAX_TTL_SECS} seconds"
                    ));
                }
                cmd.ttl = Some(seconds);
            }
            _ => return Err(format!("unknown option {option}")),
        }
    }

    serde_json::to_string(&cmd).map_err(|e| e.to_string())
}
