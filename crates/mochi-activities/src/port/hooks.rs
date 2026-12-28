use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use super::{MAX_TEXT, clean_text};

const AGENT_WORKING_TTL_SECS: i64 = 3600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookTranslation {
    pub request: Option<String>,
    pub output: Option<&'static str>,
    pub folder: Option<String>,
    pub is_set: bool,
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

#[derive(Deserialize)]
struct RawToolCall<'a> {
    #[serde(borrow)]
    name: Option<Cow<'a, str>>,
}

#[derive(Deserialize)]
struct RawHookPayload<'a> {
    #[serde(borrow)]
    hook_event_name: Option<Cow<'a, str>>,
    #[serde(borrow, rename = "hookEventName")]
    hook_event_name_camel: Option<Cow<'a, str>>,
    #[serde(borrow)]
    notification_type: Option<Cow<'a, str>>,
    #[serde(borrow)]
    session_id: Option<Cow<'a, str>>,
    #[serde(borrow, rename = "sessionId")]
    session_id_camel: Option<Cow<'a, str>>,
    #[serde(borrow)]
    conversation_id: Option<Cow<'a, str>>,
    #[serde(borrow, rename = "conversationId")]
    conversation_id_camel: Option<Cow<'a, str>>,
    #[serde(borrow, rename = "thread-id")]
    thread_id: Option<Cow<'a, str>>,
    #[serde(borrow)]
    cwd: Option<Cow<'a, str>>,
    #[serde(borrow)]
    workspace_roots: Option<Vec<Cow<'a, str>>>,
    #[serde(borrow, rename = "workspacePaths")]
    workspace_paths: Option<Vec<Cow<'a, str>>>,
    #[serde(borrow)]
    status: Option<Cow<'a, str>>,
    #[serde(borrow, rename = "type")]
    event_type: Option<Cow<'a, str>>,
    #[serde(borrow)]
    prompt: Option<Cow<'a, str>>,
    #[serde(borrow, rename = "lastUserInput")]
    last_user_input: Option<Cow<'a, str>>,
    #[serde(borrow)]
    tool_name: Option<Cow<'a, str>>,
    #[serde(borrow, rename = "toolCall")]
    tool_call: Option<RawToolCall<'a>>,
    #[serde(borrow, rename = "terminationReason")]
    termination_reason: Option<Cow<'a, str>>,
    #[serde(borrow)]
    error: Option<Cow<'a, str>>,
    #[serde(rename = "invocationNum")]
    invocation_num: Option<u64>,
}

#[derive(Serialize)]
struct EndHookRequest<'a> {
    op: &'static str,
    id: &'a str,
}

#[derive(Serialize)]
struct SetHookRequest<'a> {
    op: &'static str,
    id: &'a str,
    title: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    icon: &'a str,
    state: &'static str,
    phrase: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    ttl: Option<i64>,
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
) -> (Option<String>, bool) {
    let Some(status) = status else {
        return (None, false);
    };
    let mut id = format!(
        "{agent}-{}",
        sanitize_session_id(session.unwrap_or("session"))
    );
    if id.len() > 64 {
        id.truncate(64);
    }
    if matches!(status, HookStatus::Ended) {
        let req = EndHookRequest { op: "end", id: &id };
        return (serde_json::to_string(&req).ok(), false);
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

    let req = SetHookRequest {
        op: "set",
        id: &id,
        title: &title,
        text: clean_text(text, MAX_TEXT).filter(|s| !s.is_empty()),
        icon: agent,
        state: state_str,
        phrase: phrase_str,
        ttl: matches!(status, HookStatus::Working).then_some(AGENT_WORKING_TTL_SECS),
    };
    (serde_json::to_string(&req).ok(), true)
}

pub fn translate_agent_hook(agent: &str, payload: Option<&str>) -> HookTranslation {
    let raw = match payload {
        Some(s) if !s.trim().is_empty() => s,
        _ => "{}",
    };
    let Ok(root) = serde_json::from_str::<RawHookPayload<'_>>(raw) else {
        return HookTranslation {
            request: None,
            output: None,
            folder: None,
            is_set: false,
        };
    };

    let event_name = root.hook_event_name.as_deref();
    let cwd = root.cwd.as_deref();
    let (request, is_set, output, folder): (
        Option<String>,
        bool,
        Option<&'static str>,
        Option<String>,
    ) = match agent {
        "claude" => {
            let status = match event_name {
                Some("UserPromptSubmit" | "PostToolUse" | "PostToolUseFailure") => {
                    Some(HookStatus::Working)
                }
                Some("PermissionRequest") => Some(HookStatus::Permission),
                Some("Notification") => match root.notification_type.as_deref() {
                    Some("permission_prompt") => Some(HookStatus::Permission),
                    Some("idle_prompt") => Some(HookStatus::Waiting),
                    _ => None,
                },
                Some("Stop") => Some(HookStatus::Done),
                Some("StopFailure") => Some(HookStatus::Failed),
                Some("SessionEnd") => Some(HookStatus::Ended),
                _ => None,
            };
            let (req, is_set) = hook_request(
                "claude",
                "Claude Code",
                root.session_id.as_deref(),
                cwd,
                status,
                None,
            );
            (req, is_set, None, cwd.map(str::to_string))
        }
        "cursor" => {
            let status = match event_name {
                Some(
                    "beforeSubmitPrompt"
                    | "postToolUse"
                    | "postToolUseFailure"
                    | "afterShellExecution"
                    | "afterMCPExecution"
                    | "afterFileEdit",
                ) => Some(HookStatus::Working),
                Some("stop") => match root.status.as_deref() {
                    Some("completed") => Some(HookStatus::Done),
                    Some("error") => Some(HookStatus::Failed),
                    _ => Some(HookStatus::Ended),
                },
                Some("sessionEnd") => Some(HookStatus::Ended),
                _ => None,
            };
            let folder = root
                .workspace_roots
                .as_deref()
                .and_then(|arr| arr.first())
                .map(Cow::as_ref);
            let output = match event_name {
                Some("beforeSubmitPrompt") => Some("{\"continue\":true}"),
                Some("stop") => Some("{}"),
                _ => None,
            };
            let (req, is_set) = hook_request(
                "cursor",
                "Cursor",
                root.conversation_id.as_deref(),
                folder,
                status,
                None,
            );
            (req, is_set, output, folder.map(str::to_string))
        }
        "codex" => {
            if root.event_type.as_deref() == Some("agent-turn-complete") {
                let (req, is_set) = hook_request(
                    "codex",
                    "Codex",
                    root.thread_id.as_deref(),
                    cwd,
                    Some(HookStatus::Done),
                    None,
                );
                (req, is_set, None, cwd.map(str::to_string))
            } else {
                let status = match event_name {
                    Some("UserPromptSubmit" | "PostToolUse") => Some(HookStatus::Working),
                    Some("PermissionRequest") => Some(HookStatus::Permission),
                    Some("Stop") => Some(HookStatus::Done),
                    Some("Interrupt" | "SessionEnd") => Some(HookStatus::Ended),
                    _ => None,
                };
                let output = match event_name {
                    Some("Stop" | "Interrupt") => Some("{}"),
                    _ => None,
                };
                let (req, is_set) = hook_request(
                    "codex",
                    "Codex",
                    root.session_id.as_deref(),
                    cwd,
                    status,
                    None,
                );
                (req, is_set, output, cwd.map(str::to_string))
            }
        }
        "copilot" => {
            let status = match event_name {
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
            let live_text: Option<String> = match event_name {
                Some("UserPromptSubmit" | "userPromptSubmitted") => root
                    .prompt
                    .as_deref()
                    .and_then(|p| clean_text(Some(p), 48))
                    .filter(|s| !s.is_empty())
                    .or_else(|| Some("Prompting".to_string())),
                Some("PreToolUse" | "preToolUse") => root
                    .tool_name
                    .as_deref()
                    .and_then(|t| clean_text(Some(t), 40))
                    .map(|t| format!("Using {t}")),
                Some("PostToolUse" | "postToolUse") => root
                    .tool_name
                    .as_deref()
                    .and_then(|t| clean_text(Some(t), 40))
                    .map(|t| format!("Ran {t}")),
                Some("SubagentStart") => Some("Running subagent".to_string()),
                Some("PreCompact") => Some("Compacting context".to_string()),
                Some("SessionStart" | "sessionStart") => Some("Session started".to_string()),
                _ => None,
            };
            let session = root
                .session_id
                .as_deref()
                .or(root.session_id_camel.as_deref());
            let (req, is_set) = hook_request(
                "copilot",
                "GitHub Copilot",
                session,
                cwd,
                status,
                live_text.as_deref(),
            );
            (req, is_set, None, cwd.map(str::to_string))
        }
        "antigravity" => {
            let agy_event = root.hook_event_name_camel.as_deref().or(event_name);
            let error_text = root
                .error
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let status = match agy_event {
                Some(
                    "SessionStart" | "PreInvocation" | "PostInvocation" | "PreToolUse"
                    | "PostToolUse",
                ) => Some(HookStatus::Working),
                Some("Stop") => match root.termination_reason.as_deref() {
                    Some("ERROR") => Some(HookStatus::Failed),
                    Some("USER_CANCELED") => Some(HookStatus::Ended),
                    _ if error_text.is_some() => Some(HookStatus::Failed),
                    _ => Some(HookStatus::Done),
                },
                _ => None,
            };
            let tool_name = root
                .tool_call
                .as_ref()
                .and_then(|t| t.name.as_deref())
                .or(root.tool_name.as_deref());
            let live_text: Option<String> = match agy_event {
                Some("SessionStart") => Some("Session started".to_string()),
                Some("PreInvocation") => {
                    if root.invocation_num.unwrap_or(0) == 0 {
                        root.last_user_input
                            .as_deref()
                            .and_then(|p| clean_text(Some(p), 48))
                            .filter(|s| !s.is_empty())
                            .or_else(|| Some("Thinking".to_string()))
                    } else {
                        Some("Thinking".to_string())
                    }
                }
                Some("PreToolUse") => tool_name
                    .and_then(|t| clean_text(Some(t), 40))
                    .filter(|s| !s.is_empty())
                    .map(|t| format!("Using {t}")),
                Some("PostToolUse") => {
                    let clean_tool = tool_name
                        .and_then(|t| clean_text(Some(t), 40))
                        .filter(|s| !s.is_empty());
                    if error_text.is_some() {
                        Some(match clean_tool {
                            Some(t) => format!("Tool error: {t}"),
                            None => "Tool error".to_string(),
                        })
                    } else {
                        clean_tool.map(|t| format!("Ran {t}"))
                    }
                }
                Some("Stop") if matches!(status, Some(HookStatus::Failed)) => {
                    error_text.and_then(|e| clean_text(Some(e), 48))
                }
                _ => None,
            };
            let output = match agy_event {
                Some("PreToolUse") => Some("{\"decision\":\"allow\"}"),
                Some("Stop") => Some("{\"decision\":\"stop\"}"),
                Some("SessionStart" | "PreInvocation" | "PostInvocation" | "PostToolUse") => {
                    Some("{}")
                }
                _ => None,
            };
            let session = root
                .conversation_id_camel
                .as_deref()
                .or(root.conversation_id.as_deref())
                .or(root.session_id.as_deref())
                .or(root.session_id_camel.as_deref());
            let folder = cwd.filter(|s| !s.trim().is_empty()).or_else(|| {
                root.workspace_paths
                    .as_deref()
                    .and_then(|arr| arr.first())
                    .map(Cow::as_ref)
            });
            let (req, is_set) = hook_request(
                "antigravity",
                "Antigravity",
                session,
                folder,
                status,
                live_text.as_deref(),
            );
            (req, is_set, output, folder.map(str::to_string))
        }
        _ => (None, false, None, None),
    };

    HookTranslation {
        request,
        output,
        folder,
        is_set,
    }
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
        "antigravity" => concat!(
            "Save as %USERPROFILE%\\.gemini\\config\\hooks.json (merge with what's there, or .agents\\hooks.json in a workspace):\r\n",
            "{\r\n",
            "  \"mochi\": {\r\n",
            "    \"SessionStart\":  [{ \"type\": \"command\", \"command\": \"mochi-cli hook antigravity\", \"timeout\": 5 }],\r\n",
            "    \"PreInvocation\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook antigravity\", \"timeout\": 5 }],\r\n",
            "    \"PreToolUse\":    [{ \"matcher\": \"*\", \"hooks\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook antigravity\", \"timeout\": 5 }] }],\r\n",
            "    \"PostToolUse\":   [{ \"matcher\": \"*\", \"hooks\": [{ \"type\": \"command\", \"command\": \"mochi-cli hook antigravity\", \"timeout\": 5 }] }],\r\n",
            "    \"Stop\":          [{ \"type\": \"command\", \"command\": \"mochi-cli hook antigravity\", \"timeout\": 5 }]\r\n",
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
