use serde_json::{Map, Value, json};

use super::{MAX_TEXT, clean_text};

const AGENT_WORKING_TTL_SECS: i64 = 3600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookTranslation {
    pub request: Option<String>,
    pub output: Option<&'static str>,
}

#[derive(Debug, Clone, Copy)]
enum HookStatus {
    Working,
    Permission,
    Waiting,
    Done,
    Failed,
    Ended,
}

fn sanitize_session_id(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '-'))
        .collect()
}

fn hook_request(
    agent: &str,
    product: &str,
    session: Option<&str>,
    folder: Option<&str>,
    status: Option<HookStatus>,
    text: Option<&str>,
) -> Option<String> {
    let status = status?;
    let mut id = format!(
        "{agent}-{}",
        sanitize_session_id(session.unwrap_or("session"))
    );
    if id.len() > 64 {
        id.truncate(64);
    }
    if matches!(status, HookStatus::Ended) {
        let mut map = Map::new();
        map.insert("op".to_string(), Value::String("end".to_string()));
        map.insert("id".to_string(), Value::String(id));
        return serde_json::to_string(&Value::Object(map)).ok();
    }

    let project = agent_hook_project_name(folder);
    let title = agent_hook_title(product, &project, None);
    let state_str = match status {
        HookStatus::Permission | HookStatus::Waiting => "attention",
        HookStatus::Done => "done",
        HookStatus::Failed => "failed",
        HookStatus::Working | HookStatus::Ended => "running",
    };
    let phrase_str = match status {
        HookStatus::Permission => "permission",
        HookStatus::Waiting => "waiting",
        HookStatus::Done => "done",
        HookStatus::Failed => "failed",
        HookStatus::Working | HookStatus::Ended => "working",
    };

    let mut map = Map::new();
    map.insert("op".to_string(), Value::String("set".to_string()));
    map.insert("id".to_string(), Value::String(id));
    map.insert("title".to_string(), Value::String(title));
    if let Some(t) = clean_text(text, MAX_TEXT).filter(|s| !s.is_empty()) {
        map.insert("text".to_string(), Value::String(t));
    }
    map.insert("icon".to_string(), Value::String(agent.to_string()));
    map.insert("state".to_string(), Value::String(state_str.to_string()));
    map.insert("phrase".to_string(), Value::String(phrase_str.to_string()));
    if matches!(status, HookStatus::Working) {
        map.insert("ttl".to_string(), json!(AGENT_WORKING_TTL_SECS));
    }
    serde_json::to_string(&Value::Object(map)).ok()
}

fn json_str<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    map.get(key).and_then(Value::as_str)
}

pub fn translate_agent_hook(agent: &str, payload: Option<&str>) -> HookTranslation {
    let raw = match payload {
        Some(s) if !s.trim().is_empty() => s,
        _ => "{}",
    };
    let Ok(doc) = serde_json::from_str::<Value>(raw) else {
        return HookTranslation {
            request: None,
            output: None,
        };
    };
    let Some(root) = doc.as_object() else {
        return HookTranslation {
            request: None,
            output: None,
        };
    };

    let (request, output): (Option<String>, Option<&'static str>) = match agent {
        "claude" => {
            let status = match json_str(root, "hook_event_name") {
                Some("UserPromptSubmit" | "PostToolUse" | "PostToolUseFailure") => {
                    Some(HookStatus::Working)
                }
                Some("PermissionRequest") => Some(HookStatus::Permission),
                Some("Notification") => match json_str(root, "notification_type") {
                    Some("permission_prompt") => Some(HookStatus::Permission),
                    Some("idle_prompt") => Some(HookStatus::Waiting),
                    _ => None,
                },
                Some("Stop") => Some(HookStatus::Done),
                Some("StopFailure") => Some(HookStatus::Failed),
                Some("SessionEnd") => Some(HookStatus::Ended),
                _ => None,
            };
            (
                hook_request(
                    "claude",
                    "Claude Code",
                    json_str(root, "session_id"),
                    json_str(root, "cwd"),
                    status,
                    None,
                ),
                None,
            )
        }
        "cursor" => {
            let name = json_str(root, "hook_event_name");
            let status = match name {
                Some(
                    "beforeSubmitPrompt"
                    | "postToolUse"
                    | "postToolUseFailure"
                    | "afterShellExecution"
                    | "afterMCPExecution"
                    | "afterFileEdit",
                ) => Some(HookStatus::Working),
                Some("stop") => match json_str(root, "status") {
                    Some("completed") => Some(HookStatus::Done),
                    Some("error") => Some(HookStatus::Failed),
                    _ => Some(HookStatus::Ended),
                },
                Some("sessionEnd") => Some(HookStatus::Ended),
                _ => None,
            };
            let folder = root
                .get("workspace_roots")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(Value::as_str);
            let output = match name {
                Some("beforeSubmitPrompt") => Some("{\"continue\":true}"),
                Some("stop") => Some("{}"),
                _ => None,
            };
            (
                hook_request(
                    "cursor",
                    "Cursor",
                    json_str(root, "conversation_id"),
                    folder,
                    status,
                    None,
                ),
                output,
            )
        }
        "codex" => {
            if json_str(root, "type") == Some("agent-turn-complete") {
                (
                    hook_request(
                        "codex",
                        "Codex",
                        json_str(root, "thread-id"),
                        json_str(root, "cwd"),
                        Some(HookStatus::Done),
                        None,
                    ),
                    None,
                )
            } else {
                let name = json_str(root, "hook_event_name");
                let status = match name {
                    Some("UserPromptSubmit" | "PostToolUse") => Some(HookStatus::Working),
                    Some("PermissionRequest") => Some(HookStatus::Permission),
                    Some("Stop") => Some(HookStatus::Done),
                    Some("Interrupt" | "SessionEnd") => Some(HookStatus::Ended),
                    _ => None,
                };
                let output = match name {
                    Some("Stop" | "Interrupt") => Some("{}"),
                    _ => None,
                };
                (
                    hook_request(
                        "codex",
                        "Codex",
                        json_str(root, "session_id"),
                        json_str(root, "cwd"),
                        status,
                        None,
                    ),
                    output,
                )
            }
        }
        "copilot" => {
            let name = json_str(root, "hook_event_name");
            let status = match name {
                Some(
                    "SessionStart"
                    | "sessionStart"
                    | "UserPromptSubmit"
                    | "userPromptSubmitted"
                    | "PreToolUse"
                    | "preToolUse"
                    | "PostToolUse"
                    | "postToolUse"
                    | "PreCompact"
                    | "SubagentStart"
                    | "SubagentStop"
                    | "subagentStop",
                ) => Some(HookStatus::Working),
                Some("Stop" | "agentStop") => Some(HookStatus::Done),
                Some("ErrorOccurred" | "errorOccurred") => Some(HookStatus::Failed),
                Some("SessionEnd" | "sessionEnd") => Some(HookStatus::Ended),
                _ => None,
            };
            let live_text: Option<String> = match name {
                Some("UserPromptSubmit" | "userPromptSubmitted") => json_str(root, "prompt")
                    .and_then(|p| clean_text(Some(p), 48))
                    .filter(|s| !s.is_empty())
                    .or_else(|| Some("Prompting".to_string())),
                Some("PreToolUse" | "preToolUse") => json_str(root, "tool_name")
                    .and_then(|t| clean_text(Some(t), 40))
                    .map(|t| format!("Using {t}")),
                Some("PostToolUse" | "postToolUse") => json_str(root, "tool_name")
                    .and_then(|t| clean_text(Some(t), 40))
                    .map(|t| format!("Ran {t}")),
                Some("SubagentStart") => Some("Running subagent".to_string()),
                Some("PreCompact") => Some("Compacting context".to_string()),
                Some("SessionStart" | "sessionStart") => Some("Session started".to_string()),
                _ => None,
            };
            let session = json_str(root, "session_id").or_else(|| json_str(root, "sessionId"));
            (
                hook_request(
                    "copilot",
                    "GitHub Copilot",
                    session,
                    json_str(root, "cwd"),
                    status,
                    live_text.as_deref(),
                ),
                None,
            )
        }
        _ => (None, None),
    };

    HookTranslation { request, output }
}

pub fn agent_hook_setup(agent: &str) -> Option<&'static str> {
    let text = match agent {
        "claude" => concat!(
            "Add to %USERPROFILE%\\.claude\\settings.json (merge with what's there), or install the plugin instead:\r\n",
            "/plugin marketplace add FahmiBahtiar/mochi-notch, then /plugin install mochi@mochi\r\n",
            "{\r\n",
            "  \"hooks\": {\r\n",
            "    \"UserPromptSubmit\":  [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook claude\", \"timeout\": 5 }] }],\r\n",
            "    \"PostToolUse\":       [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook claude\", \"timeout\": 5 }] }],\r\n",
            "    \"PostToolUseFailure\": [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook claude\", \"timeout\": 5 }] }],\r\n",
            "    \"PermissionRequest\": [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook claude\", \"timeout\": 5 }] }],\r\n",
            "    \"Notification\":      [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook claude\", \"timeout\": 5 }] }],\r\n",
            "    \"Stop\":              [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook claude\", \"timeout\": 5 }] }],\r\n",
            "    \"StopFailure\":       [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook claude\", \"timeout\": 5 }] }],\r\n",
            "    \"SessionEnd\":        [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook claude\", \"timeout\": 1 }] }]\r\n",
            "  }\r\n",
            "}"
        ),
        "cursor" => concat!(
            "Save as %USERPROFILE%\\.cursor\\hooks.json (merge with what's there):\r\n",
            "{\r\n",
            "  \"version\": 1,\r\n",
            "  \"hooks\": {\r\n",
            "    \"beforeSubmitPrompt\":  [{ \"command\": \"mochi-cli hook cursor\", \"timeout\": 5 }],\r\n",
            "    \"postToolUse\":         [{ \"command\": \"mochi-cli hook cursor\", \"timeout\": 5 }],\r\n",
            "    \"afterShellExecution\": [{ \"command\": \"mochi-cli hook cursor\", \"timeout\": 5 }],\r\n",
            "    \"afterFileEdit\":       [{ \"command\": \"mochi-cli hook cursor\", \"timeout\": 5 }],\r\n",
            "    \"stop\":                [{ \"command\": \"mochi-cli hook cursor\", \"timeout\": 5 }],\r\n",
            "    \"sessionEnd\":          [{ \"command\": \"mochi-cli hook cursor\", \"timeout\": 5 }]\r\n",
            "  }\r\n",
            "}\r\n",
            "Cursor has no event for \"waiting for your approval\", so that state isn't shown."
        ),
        "codex" => concat!(
            "Save as %USERPROFILE%\\.codex\\hooks.json (merge with what's there), then review and trust it with /hooks:\r\n",
            "{\r\n",
            "  \"hooks\": {\r\n",
            "    \"UserPromptSubmit\":  [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook codex\", \"timeout\": 5 }] }],\r\n",
            "    \"PostToolUse\":       [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook codex\", \"timeout\": 5 }] }],\r\n",
            "    \"PermissionRequest\": [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook codex\", \"timeout\": 5 }] }],\r\n",
            "    \"Stop\":              [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook codex\", \"timeout\": 5 }] }],\r\n",
            "    \"Interrupt\":         [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook codex\", \"timeout\": 2 }] }],\r\n",
            "    \"SessionEnd\":        [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook codex\", \"timeout\": 2 }] }]\r\n",
            "  }\r\n",
            "}\r\n",
            "Older Codex without hooks: put notify = [\"mochi-cli\", \"hook\", \"codex\"] at the top of\r\n",
            "%USERPROFILE%\\.codex\\config.toml (only \"done\" is shown then)."
        ),
        "copilot" => concat!(
            "Save as %USERPROFILE%\\.copilot\\hooks\\mochi.json (or .github\\hooks\\mochi.json in a repo):\r\n",
            "{\r\n",
            "  \"hooks\": {\r\n",
            "    \"SessionStart\":     [{ \"type\": \"command\", \"command\": \"mochi-cli hook copilot\", \"timeout\": 5 }],\r\n",
            "    \"UserPromptSubmit\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook copilot\", \"timeout\": 5 }],\r\n",
            "    \"PreToolUse\":       [{ \"type\": \"command\", \"command\": \"mochi-cli hook copilot\", \"timeout\": 5 }],\r\n",
            "    \"PostToolUse\":      [{ \"type\": \"command\", \"command\": \"mochi-cli hook copilot\", \"timeout\": 5 }],\r\n",
            "    \"SubagentStart\":    [{ \"type\": \"command\", \"command\": \"mochi-cli hook copilot\", \"timeout\": 5 }],\r\n",
            "    \"SubagentStop\":     [{ \"type\": \"command\", \"command\": \"mochi-cli hook copilot\", \"timeout\": 5 }],\r\n",
            "    \"Stop\":             [{ \"type\": \"command\", \"command\": \"mochi-cli hook copilot\", \"timeout\": 5 }],\r\n",
            "    \"ErrorOccurred\":    [{ \"type\": \"command\", \"command\": \"mochi-cli hook copilot\", \"timeout\": 5 }],\r\n",
            "    \"SessionEnd\":       [{ \"type\": \"command\", \"command\": \"mochi-cli hook copilot\", \"timeout\": 2 }]\r\n",
            "  }\r\n",
            "}"
        ),
        _ => return None,
    };
    Some(text)
}

pub fn agent_hook_title(product: &str, project: &str, host: Option<&str>) -> String {
    match (host, !project.is_empty()) {
        (Some(h), true) => format!("{h} · {project}"),
        (Some(h), false) => h.to_string(),
        (None, true) => project.to_string(),
        (None, false) => product.to_string(),
    }
}

pub fn agent_hook_project_name(folder: Option<&str>) -> String {
    let Some(folder) = folder else {
        return String::new();
    };
    if folder.trim().is_empty() {
        return String::new();
    }
    let trimmed = folder.trim_end_matches(['\\', '/']);
    match trimmed.rfind(['\\', '/']) {
        Some(cut) => trimmed[cut + 1..].to_string(),
        None => trimmed.to_string(),
    }
}
