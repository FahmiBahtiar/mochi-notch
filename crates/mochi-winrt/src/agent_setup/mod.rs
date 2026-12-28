mod hooks;
#[cfg(test)]
mod tests;
mod user_path;

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::paths::{AppPaths, SettingsData, atomic_write};
use hooks::{
    CLAUDE_EVENTS, CODEX_EVENTS, COPILOT_EVENTS, CURSOR_EVENTS, antigravity_needs_upgrade,
    format_hook_command, has_antigravity_ours, has_ours, has_plugin, is_ours, set_antigravity,
    set_copilot_flat, set_flat, set_grouped,
};
pub use user_path::{UserPath, copy_text_to_clipboard};

pub const EMBEDDED_SKILL: &str = mochi_activities::SKILL_MD;

const SKILL_NAME: &str = "mochi-notch";
const AGENTS: [&str; 5] = ["copilot", "claude", "cursor", "codex", "antigravity"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentStatus {
    NotFound,
    Off,
    On,
    OnByPlugin,
}

pub struct AgentSetup {
    home: PathBuf,
    cli: PathBuf,
    skill: String,
}

impl AgentSetup {
    pub fn new(home: PathBuf, cli: PathBuf, skill: impl Into<String>) -> Self {
        Self {
            home,
            cli,
            skill: skill.into(),
        }
    }

    pub fn installed_cli() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("mochi-cli.exe")))
            .unwrap_or_else(|| PathBuf::from("mochi-cli.exe"))
    }

    pub fn cli_dir() -> PathBuf {
        Self::installed_cli()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default()
    }

    pub fn has_cli() -> bool {
        Self::installed_cli().exists()
    }

    pub fn for_this_user() -> Self {
        let home = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_default();
        Self::new(home, Self::installed_cli(), EMBEDDED_SKILL.to_string())
    }

    pub fn remove_all() {
        let setup = Self::for_this_user();
        for agent in AGENTS {
            if setup.status(agent) == AgentStatus::On {
                let _ = setup.set(agent, false);
            }
        }
    }

    pub fn upgrade_copilot_if_needed(&self) {
        if !Self::has_cli() {
            return;
        }
        self.upgrade_flat_if_needed("copilot", &self.copilot_file());
    }

    pub fn upgrade_cursor_if_needed(&self) {
        if !Self::has_cli() {
            return;
        }
        self.upgrade_flat_if_needed("cursor", &self.cursor_file());
    }

    pub fn upgrade_antigravity_if_needed(&self) {
        if !Self::has_cli() {
            return;
        }
        self.upgrade_antigravity_file_if_needed();
    }

    fn upgrade_antigravity_file_if_needed(&self) -> bool {
        let expected = format_hook_command(&self.cli, "antigravity", false);
        let Ok(root) = read_json_obj(&self.antigravity_file()) else {
            return false;
        };
        if antigravity_needs_upgrade(&root, &expected) {
            return self.set("antigravity", true).is_ok();
        }
        false
    }

    fn upgrade_flat_if_needed(&self, agent: &str, file: &Path) -> bool {
        let expected = format_hook_command(&self.cli, agent, agent == "copilot");
        let Ok(root) = read_json_obj(file) else {
            return false;
        };
        let Some(hooks) = root.get("hooks").and_then(Value::as_object) else {
            return false;
        };
        let needs_upgrade = hooks.values().any(|list| {
            list.as_array().is_some_and(|arr| {
                arr.iter().any(|h| {
                    is_ours(h, agent)
                        && h.get("command").and_then(Value::as_str) != Some(expected.as_str())
                })
            })
        });
        if needs_upgrade {
            return self.set(agent, true).is_ok();
        }
        false
    }

    fn copilot_dir(&self) -> PathBuf {
        self.home.join(".copilot")
    }
    fn copilot_file(&self) -> PathBuf {
        self.copilot_dir().join("hooks").join("mochi.json")
    }
    fn claude_dir(&self) -> PathBuf {
        self.home.join(".claude")
    }
    fn claude_file(&self) -> PathBuf {
        self.claude_dir().join("settings.json")
    }
    fn cursor_dir(&self) -> PathBuf {
        self.home.join(".cursor")
    }
    fn cursor_file(&self) -> PathBuf {
        self.cursor_dir().join("hooks.json")
    }
    fn codex_dir(&self) -> PathBuf {
        self.home.join(".codex")
    }
    fn codex_file(&self) -> PathBuf {
        self.codex_dir().join("hooks.json")
    }
    fn antigravity_dir(&self) -> PathBuf {
        self.home.join(".gemini").join("config")
    }
    fn antigravity_detect_paths(&self) -> [PathBuf; 4] {
        let gemini = self.home.join(".gemini");
        [
            gemini.join("config"),
            gemini.join("antigravity"),
            gemini.join("antigravity-ide"),
            gemini.join("bin").join("agy.exe"),
        ]
    }
    fn antigravity_file(&self) -> PathBuf {
        self.antigravity_dir().join("hooks.json")
    }

    pub fn status(&self, agent: &str) -> AgentStatus {
        match agent {
            "copilot" => {
                let has_vscode = std::env::var_os("APPDATA")
                    .is_some_and(|a| PathBuf::from(a).join("Code").exists());
                if !self.copilot_dir().exists() && !has_vscode {
                    return AgentStatus::NotFound;
                }
                let Ok(root) = read_json_obj(&self.copilot_file()) else {
                    return AgentStatus::Off;
                };
                if has_ours(&root, "copilot", false) {
                    AgentStatus::On
                } else {
                    AgentStatus::Off
                }
            }
            "claude" => {
                if !self.claude_dir().exists() {
                    return AgentStatus::NotFound;
                }
                let Ok(root) = read_json_obj(&self.claude_file()) else {
                    return AgentStatus::Off;
                };
                if has_plugin(&root) {
                    AgentStatus::OnByPlugin
                } else if has_ours(&root, "claude", true) {
                    AgentStatus::On
                } else {
                    AgentStatus::Off
                }
            }
            "cursor" => {
                if !self.cursor_dir().exists() {
                    return AgentStatus::NotFound;
                }
                let Ok(root) = read_json_obj(&self.cursor_file()) else {
                    return AgentStatus::Off;
                };
                if has_ours(&root, "cursor", false) {
                    AgentStatus::On
                } else {
                    AgentStatus::Off
                }
            }
            "codex" => {
                if !self.codex_dir().exists() {
                    return AgentStatus::NotFound;
                }
                let Ok(root) = read_json_obj(&self.codex_file()) else {
                    return AgentStatus::Off;
                };
                if has_ours(&root, "codex", true) {
                    AgentStatus::On
                } else {
                    AgentStatus::Off
                }
            }
            "antigravity" => {
                if !self.antigravity_detect_paths().iter().any(|p| p.exists()) {
                    return AgentStatus::NotFound;
                }
                let Ok(root) = read_json_obj(&self.antigravity_file()) else {
                    return AgentStatus::Off;
                };
                if has_antigravity_ours(&root) {
                    AgentStatus::On
                } else {
                    AgentStatus::Off
                }
            }
            _ => AgentStatus::NotFound,
        }
    }

    pub fn set(&self, agent: &str, on: bool) -> Result<(), crate::error::ServiceError> {
        match agent {
            "copilot" => {
                let file = self.copilot_file();
                let command = format_hook_command(&self.cli, "copilot", true);
                update_json_obj(&file, |root| {
                    set_copilot_flat(root, &COPILOT_EVENTS, on, &command);
                })?;
                if !on
                    && let Ok(root) = read_json_obj(&file)
                    && root.is_empty()
                {
                    let _ = fs::remove_file(&file);
                }
            }
            "claude" => update_json_obj(&self.claude_file(), |root| {
                set_grouped(root, "claude", &CLAUDE_EVENTS, on, |timeout| {
                    json!({
                        "type": "command",
                        "command": "mochi-cli hook claude",
                        "timeout": timeout,
                    })
                });
            })?,
            "cursor" => {
                let command = format_hook_command(&self.cli, "cursor", false);
                update_json_obj(&self.cursor_file(), |root| {
                    if !root.contains_key("version") {
                        root.insert("version".to_string(), json!(1));
                    }
                    set_flat(root, "cursor", &CURSOR_EVENTS, on, &command);
                })?;
            }
            "codex" => update_json_obj(&self.codex_file(), |root| {
                set_grouped(root, "codex", &CODEX_EVENTS, on, |timeout| {
                    json!({
                        "type": "command",
                        "command": "mochi-cli hook codex",
                        "timeout": timeout,
                    })
                });
            })?,
            "antigravity" => {
                let file = self.antigravity_file();
                let command = format_hook_command(&self.cli, "antigravity", false);
                update_json_obj(&file, |root| {
                    set_antigravity(root, on, &command);
                })?;
                if !on
                    && let Ok(root) = read_json_obj(&file)
                    && root.is_empty()
                {
                    let _ = fs::remove_file(&file);
                }
            }
            _ => {
                return Err(crate::error::ServiceError::Message(format!(
                    "Unknown agent {agent}"
                )));
            }
        }
        self.sync_skills();
        Ok(())
    }

    fn sync_skills(&self) {
        let copilot_on = self.status("copilot") == AgentStatus::On;
        let claude_on = self.status("claude") == AgentStatus::On;
        let cursor_or_codex =
            self.status("cursor") == AgentStatus::On || self.status("codex") == AgentStatus::On;
        let antigravity_on = self.status("antigravity") == AgentStatus::On;
        self.set_skill(
            &self.home.join(".copilot").join("skills").join(SKILL_NAME),
            copilot_on,
        );
        self.set_skill(
            &self.home.join(".claude").join("skills").join(SKILL_NAME),
            claude_on,
        );
        self.set_skill(
            &self.home.join(".agents").join("skills").join(SKILL_NAME),
            cursor_or_codex,
        );
        self.set_skill(
            &self.antigravity_dir().join("skills").join(SKILL_NAME),
            antigravity_on,
        );
    }

    fn set_skill(&self, dir: &Path, on: bool) {
        let file = dir.join("SKILL.md");
        if on {
            let _ = fs::create_dir_all(dir);
            let _ = fs::write(&file, self.skill.as_bytes());
        } else if file.exists() {
            let _ = fs::remove_file(&file);
            if fs::read_dir(dir).is_ok_and(|mut it| it.next().is_none()) {
                let _ = fs::remove_dir(dir);
            }
        }
    }
}

fn read_json_obj(path: &Path) -> Result<Map<String, Value>, crate::error::ServiceError> {
    if !path.exists() {
        return Ok(Map::new());
    }
    let text = fs::read_to_string(path)?;
    let trimmed = text.trim_start_matches('\u{FEFF}').trim();
    if trimmed.is_empty() {
        return Ok(Map::new());
    }
    let val: Value = serde_json::from_str(trimmed)?;
    val.as_object().cloned().ok_or_else(|| {
        crate::error::ServiceError::Message(format!("{} is not a JSON object", path.display()))
    })
}

fn update_json_obj(
    path: &Path,
    change: impl FnOnce(&mut Map<String, Value>),
) -> Result<(), crate::error::ServiceError> {
    let mut root = read_json_obj(path)?;
    let before = serde_json::to_string(&root).unwrap_or_default();
    change(&mut root);
    let after = serde_json::to_string(&root).unwrap_or_default();
    if before == after {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if path.exists() {
        let mut backup = path.as_os_str().to_os_string();
        backup.push(".mochi-backup");
        let _ = fs::copy(path, PathBuf::from(backup));
    }
    let pretty = serde_json::to_string_pretty(&Value::Object(root))?;
    atomic_write(path, pretty.as_bytes())?;
    Ok(())
}

pub fn diagnostics_summary(settings: &SettingsData, google_status: &str) -> String {
    format!(
        "Mochi {} (Rust)\nOS: Windows\nDataDir: {}\nLanguage: {}\nGoogle: {}\nWeather: {}\nActivities: {}\n",
        env!("CARGO_PKG_VERSION"),
        AppPaths::data_dir().display(),
        settings.language.as_deref().unwrap_or("auto"),
        google_status,
        settings.weather_enabled,
        settings.activities_enabled,
    )
}
