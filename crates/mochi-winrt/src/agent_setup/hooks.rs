use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use windows::Win32::Storage::FileSystem::GetShortPathNameW;
use windows_core::PCWSTR;

pub(super) const COPILOT_EVENTS: [(&str, u64); 9] = [
    ("SessionStart", 5),
    ("UserPromptSubmit", 5),
    ("PreToolUse", 5),
    ("PostToolUse", 5),
    ("SubagentStart", 5),
    ("SubagentStop", 5),
    ("Stop", 5),
    ("ErrorOccurred", 5),
    ("SessionEnd", 2),
];

pub(super) const CLAUDE_EVENTS: [(&str, u64); 8] = [
    ("UserPromptSubmit", 5),
    ("PostToolUse", 5),
    ("PostToolUseFailure", 5),
    ("PermissionRequest", 5),
    ("Notification", 5),
    ("Stop", 5),
    ("StopFailure", 5),
    ("SessionEnd", 1),
];

pub(super) const CURSOR_EVENTS: [(&str, u64); 6] = [
    ("beforeSubmitPrompt", 5),
    ("postToolUse", 5),
    ("afterShellExecution", 5),
    ("afterFileEdit", 5),
    ("stop", 5),
    ("sessionEnd", 5),
];

pub(super) const CODEX_EVENTS: [(&str, u64); 6] = [
    ("UserPromptSubmit", 5),
    ("PostToolUse", 5),
    ("PermissionRequest", 5),
    ("Stop", 5),
    ("Interrupt", 2),
    ("SessionEnd", 2),
];

pub(super) fn has_plugin(root: &Map<String, Value>) -> bool {
    root.get("enabledPlugins")
        .and_then(Value::as_object)
        .and_then(|p| p.get("mochi@mochi"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

pub(super) fn is_ours(handler: &Value, agent: &str) -> bool {
    let Some(obj) = handler.as_object() else {
        return false;
    };
    let cmd = obj.get("command").and_then(Value::as_str).unwrap_or("");
    if !cmd.to_ascii_lowercase().contains("mochi-cli") {
        return false;
    }
    if let Some(args) = obj.get("args").and_then(Value::as_array) {
        return args.len() >= 2
            && args[0].as_str() == Some("hook")
            && args[1].as_str() == Some(agent);
    }
    cmd.ends_with(&format!("hook {agent}"))
}

pub(super) fn has_ours(root: &Map<String, Value>, agent: &str, grouped: bool) -> bool {
    let Some(hooks) = root.get("hooks").and_then(Value::as_object) else {
        return false;
    };
    hooks.values().any(|list| {
        let Some(arr) = list.as_array() else {
            return false;
        };
        if grouped {
            arr.iter().any(|g| {
                g.get("hooks")
                    .and_then(Value::as_array)
                    .is_some_and(|hs| hs.iter().any(|h| is_ours(h, agent)))
            })
        } else {
            arr.iter().any(|h| is_ours(h, agent))
        }
    })
}

pub(super) fn set_grouped(
    root: &mut Map<String, Value>,
    agent: &str,
    events: &[(&str, u64)],
    on: bool,
    handler: impl Fn(u64) -> Value,
) {
    if let Some(Value::Object(hooks)) = root.get_mut("hooks") {
        let keys: Vec<String> = hooks.keys().cloned().collect();
        for name in keys {
            if let Some(Value::Array(groups)) = hooks.get_mut(&name) {
                for g in groups.iter_mut() {
                    if let Some(Value::Array(hs)) = g.get_mut("hooks") {
                        hs.retain(|h| !is_ours(h, agent));
                    }
                }
                groups.retain(|g| {
                    g.get("hooks")
                        .and_then(Value::as_array)
                        .is_none_or(|hs| !hs.is_empty())
                });
            }
            if hooks
                .get(&name)
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty)
            {
                hooks.remove(&name);
            }
        }
        if hooks.is_empty() && !on {
            root.remove("hooks");
        }
    }
    if !on {
        return;
    }
    let target = root
        .entry("hooks".to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(hooks_obj) = target.as_object_mut() else {
        return;
    };
    for &(name, timeout) in events {
        let groups = hooks_obj
            .entry(name.to_string())
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Some(arr) = groups.as_array_mut() {
            arr.push(json!({ "hooks": [handler(timeout)] }));
        }
    }
}

fn needs_shell_quoting(s: &str) -> bool {
    s.chars().any(|c| {
        c.is_whitespace()
            || matches!(
                c,
                '\'' | '"' | '&' | '(' | ')' | ';' | '$' | '`' | '|' | '<' | '>' | '^' | '%'
            )
    })
}

fn short_path_name(path: &Path) -> Option<PathBuf> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    // SAFETY: `wide` is NUL-terminated UTF-16; passing `None` queries the required buffer length.
    let needed = unsafe { GetShortPathNameW(PCWSTR(wide.as_ptr()), None) };
    if needed == 0 {
        return None;
    }
    let mut buf = vec![0u16; needed as usize];
    // SAFETY: `wide` is NUL-terminated UTF-16 and `buf` has `needed` u16 capacity.
    let written = unsafe { GetShortPathNameW(PCWSTR(wide.as_ptr()), Some(&mut buf)) };
    if written == 0 || written >= needed {
        return None;
    }
    Some(PathBuf::from(std::ffi::OsString::from_wide(
        &buf[..written as usize],
    )))
}

fn shell_safe_cli_path(cli: &Path) -> String {
    let raw = cli.to_string_lossy().replace('\\', "/");
    if !needs_shell_quoting(&raw) {
        return raw;
    }
    if let (Some(parent), Some(name)) = (cli.parent(), cli.file_name())
        && let Some(short_parent) = short_path_name(parent)
    {
        let candidate = short_parent.join(name).to_string_lossy().replace('\\', "/");
        if !needs_shell_quoting(&candidate) {
            return candidate;
        }
    }
    raw
}

pub(super) fn format_hook_command(cli: &Path, agent: &str, powershell_fallback: bool) -> String {
    let safe = shell_safe_cli_path(cli);
    if !needs_shell_quoting(&safe) {
        return format!("{safe} hook {agent}");
    }
    if powershell_fallback {
        let native = cli.to_string_lossy();
        format!("& '{}' hook {agent}", native.replace('\'', "''"))
    } else {
        format!("\"{safe}\" hook {agent}")
    }
}

pub(super) fn set_flat(
    root: &mut Map<String, Value>,
    agent: &str,
    events: &[(&str, u64)],
    on: bool,
    command: &str,
) {
    if let Some(Value::Object(hooks)) = root.get_mut("hooks") {
        let keys: Vec<String> = hooks.keys().cloned().collect();
        for name in keys {
            if let Some(Value::Array(handlers)) = hooks.get_mut(&name) {
                handlers.retain(|h| !is_ours(h, agent));
            }
            if hooks
                .get(&name)
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty)
            {
                hooks.remove(&name);
            }
        }
    }
    if !on {
        return;
    }
    let target = root
        .entry("hooks".to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(hooks_obj) = target.as_object_mut() else {
        return;
    };
    for &(name, timeout) in events {
        let handlers = hooks_obj
            .entry(name.to_string())
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Some(arr) = handlers.as_array_mut() {
            arr.push(json!({ "command": command, "timeout": timeout }));
        }
    }
}

pub(super) fn set_copilot_flat(
    root: &mut Map<String, Value>,
    events: &[(&str, u64)],
    on: bool,
    command: &str,
) {
    if let Some(Value::Object(hooks)) = root.get_mut("hooks") {
        let keys: Vec<String> = hooks.keys().cloned().collect();
        for name in keys {
            if let Some(Value::Array(handlers)) = hooks.get_mut(&name) {
                handlers.retain(|h| !is_ours(h, "copilot"));
            }
            if hooks
                .get(&name)
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty)
            {
                hooks.remove(&name);
            }
        }
        if hooks.is_empty() && !on {
            root.remove("hooks");
        }
    }
    if !on {
        return;
    }
    let target = root
        .entry("hooks".to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(hooks_obj) = target.as_object_mut() else {
        return;
    };
    for &(name, timeout) in events {
        let handlers = hooks_obj
            .entry(name.to_string())
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Some(arr) = handlers.as_array_mut() {
            arr.push(json!({
                "type": "command",
                "command": command,
                "timeout": timeout,
            }));
        }
    }
}
