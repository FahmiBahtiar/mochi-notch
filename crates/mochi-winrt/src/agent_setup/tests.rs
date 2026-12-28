use super::*;

#[test]
fn agent_setup_installs_and_removes_hooks_and_skills() {
    let dir = std::env::temp_dir().join(format!("mochi-agent-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join(".copilot")).unwrap();
    fs::create_dir_all(dir.join(".claude")).unwrap();
    fs::create_dir_all(dir.join(".cursor")).unwrap();
    fs::create_dir_all(dir.join(".codex")).unwrap();
    fs::create_dir_all(dir.join(".gemini").join("config")).unwrap();

    let setup = AgentSetup::new(
        dir.clone(),
        PathBuf::from(r"C:\Users\user\AppData\Local\Programs\Mochi\mochi-cli.exe"),
        EMBEDDED_SKILL.to_string(),
    );
    assert_eq!(setup.status("copilot"), AgentStatus::Off);
    assert_eq!(setup.status("claude"), AgentStatus::Off);
    assert_eq!(setup.status("cursor"), AgentStatus::Off);
    assert_eq!(setup.status("codex"), AgentStatus::Off);
    assert_eq!(setup.status("antigravity"), AgentStatus::Off);

    setup.set("copilot", true).unwrap();
    setup.set("claude", true).unwrap();
    setup.set("cursor", true).unwrap();
    setup.set("codex", true).unwrap();
    setup.set("antigravity", true).unwrap();
    let claude_json = fs::read_to_string(dir.join(".claude").join("settings.json")).unwrap();
    assert!(claude_json.contains("\"command\": \"mochi-cli hook claude\""));
    assert!(!claude_json.contains("\"args\""));
    let cursor_json = fs::read_to_string(dir.join(".cursor").join("hooks.json")).unwrap();
    assert!(cursor_json.contains(
        "\"command\": \"C:/Users/user/AppData/Local/Programs/Mochi/mochi-cli.exe hook cursor\""
    ));
    assert!(!cursor_json.contains("& '"));
    let copilot_json =
        fs::read_to_string(dir.join(".copilot").join("hooks").join("mochi.json")).unwrap();
    assert!(copilot_json.contains(
        "\"command\": \"C:/Users/user/AppData/Local/Programs/Mochi/mochi-cli.exe hook copilot\""
    ));
    assert!(!copilot_json.contains("& '"));
    let agy_json =
        fs::read_to_string(dir.join(".gemini").join("config").join("hooks.json")).unwrap();
    assert!(agy_json.contains("\"mochi\""));
    assert!(agy_json.contains(
        "\"command\": \"C:/Users/user/AppData/Local/Programs/Mochi/mochi-cli.exe hook antigravity\""
    ));
    assert!(agy_json.contains("\"matcher\": \"*\""));
    assert_eq!(setup.status("copilot"), AgentStatus::On);
    assert_eq!(setup.status("claude"), AgentStatus::On);
    assert_eq!(setup.status("cursor"), AgentStatus::On);
    assert_eq!(setup.status("codex"), AgentStatus::On);
    assert_eq!(setup.status("antigravity"), AgentStatus::On);
    assert!(
        dir.join(".copilot")
            .join("skills")
            .join("mochi-notch")
            .join("SKILL.md")
            .exists()
    );
    assert!(
        dir.join(".claude")
            .join("skills")
            .join("mochi-notch")
            .join("SKILL.md")
            .exists()
    );
    assert!(
        dir.join(".agents")
            .join("skills")
            .join("mochi-notch")
            .join("SKILL.md")
            .exists()
    );
    assert!(
        dir.join(".gemini")
            .join("config")
            .join("skills")
            .join("mochi-notch")
            .join("SKILL.md")
            .exists()
    );

    setup.set("copilot", false).unwrap();
    setup.set("claude", false).unwrap();
    setup.set("cursor", false).unwrap();
    setup.set("codex", false).unwrap();
    setup.set("antigravity", false).unwrap();
    assert_eq!(setup.status("copilot"), AgentStatus::Off);
    assert_eq!(setup.status("claude"), AgentStatus::Off);
    assert_eq!(setup.status("cursor"), AgentStatus::Off);
    assert_eq!(setup.status("codex"), AgentStatus::Off);
    assert_eq!(setup.status("antigravity"), AgentStatus::Off);
    assert!(
        !dir.join(".gemini")
            .join("config")
            .join("hooks.json")
            .exists()
    );
    assert!(
        !dir.join(".copilot")
            .join("skills")
            .join("mochi-notch")
            .join("SKILL.md")
            .exists()
    );
    assert!(
        !dir.join(".claude")
            .join("skills")
            .join("mochi-notch")
            .join("SKILL.md")
            .exists()
    );
    assert!(
        !dir.join(".agents")
            .join("skills")
            .join("mochi-notch")
            .join("SKILL.md")
            .exists()
    );
    assert!(
        !dir.join(".gemini")
            .join("config")
            .join("skills")
            .join("mochi-notch")
            .join("SKILL.md")
            .exists()
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn antigravity_hooks_preserve_other_hooks_and_upgrade() {
    let dir = std::env::temp_dir().join(format!("mochi-agy-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let cfg_dir = dir.join(".gemini").join("config");
    fs::create_dir_all(&cfg_dir).unwrap();
    let hooks_file = cfg_dir.join("hooks.json");
    fs::write(
        &hooks_file,
        r#"{
  "lint-checker": {
    "PostToolUse": [
      {
        "matcher": "run_command",
        "hooks": [{ "type": "command", "command": "./lint.sh", "timeout": 10 }]
      }
    ]
  },
  "mochi": {
    "SessionStart": [{ "type": "command", "command": "mochi-cli hook antigravity", "timeout": 5 }]
  }
}"#,
    )
    .unwrap();

    let cli = PathBuf::from(r"C:\Users\user\AppData\Local\Programs\Mochi\mochi-cli.exe");
    let setup = AgentSetup::new(dir.clone(), cli, EMBEDDED_SKILL.to_string());
    assert_eq!(setup.status("antigravity"), AgentStatus::On);
    assert!(setup.upgrade_antigravity_file_if_needed());
    let upgraded = fs::read_to_string(&hooks_file).unwrap();
    assert!(upgraded.contains("\"lint-checker\""));
    assert!(upgraded.contains("./lint.sh"));
    assert!(upgraded.contains(
        "\"command\": \"C:/Users/user/AppData/Local/Programs/Mochi/mochi-cli.exe hook antigravity\""
    ));
    assert!(!setup.upgrade_antigravity_file_if_needed());

    setup.set("antigravity", false).unwrap();
    assert_eq!(setup.status("antigravity"), AgentStatus::Off);
    let after_off = fs::read_to_string(&hooks_file).unwrap();
    assert!(after_off.contains("\"lint-checker\""));
    assert!(!after_off.contains("\"mochi\""));
    assert!(!after_off.contains("mochi-cli"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn upgrade_copilot_migrates_bare_and_legacy_commands() {
    let dir = std::env::temp_dir().join(format!("mochi-agent-upg-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let hooks_dir = dir.join(".copilot").join("hooks");
    fs::create_dir_all(&hooks_dir).unwrap();
    fs::write(
        hooks_dir.join("mochi.json"),
        r#"{"hooks":{"SessionStart":[{"type":"command","command":"mochi-cli hook copilot","timeout":5}]}}"#,
    )
    .unwrap();

    let cli = PathBuf::from(r"C:\Users\user\AppData\Local\Programs\Mochi\mochi-cli.exe");
    let setup = AgentSetup::new(dir.clone(), cli.clone(), EMBEDDED_SKILL.to_string());
    assert_eq!(setup.status("copilot"), AgentStatus::On);
    assert!(setup.upgrade_flat_if_needed("copilot", &setup.copilot_file()));
    let updated = fs::read_to_string(hooks_dir.join("mochi.json")).unwrap();
    assert!(updated.contains(
        "\"command\": \"C:/Users/user/AppData/Local/Programs/Mochi/mochi-cli.exe hook copilot\""
    ));
    assert!(!setup.upgrade_flat_if_needed("copilot", &setup.copilot_file()));

    let spaced = PathBuf::from(r"C:\NonExistent Space Dir\Mochi\mochi-cli.exe");
    assert_eq!(
        format_hook_command(&spaced, "copilot", true),
        r"& 'C:\NonExistent Space Dir\Mochi\mochi-cli.exe' hook copilot"
    );
    assert_eq!(
        format_hook_command(&spaced, "cursor", false),
        "\"C:/NonExistent Space Dir/Mochi/mochi-cli.exe\" hook cursor"
    );

    let space_dir = dir.join("space dir");
    fs::create_dir_all(&space_dir).unwrap();
    let real_spaced_cli = space_dir.join("mochi-cli.exe");
    fs::write(&real_spaced_cli, b"").unwrap();
    let cmd = format_hook_command(&real_spaced_cli, "cursor", false);
    assert!(cmd.to_ascii_lowercase().contains("mochi-cli.exe"));
    assert!(cmd.ends_with("hook cursor"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn user_path_update_preserves_existing_entries() {
    let existing = UserPath::parse_entries(r"C:\Tools;C:\Users\demo\bin;");
    let added = UserPath::update_entries(&existing, r"C:\Mochi\", true);
    assert_eq!(added, vec![r"C:\Tools", r"C:\Users\demo\bin", r"C:\Mochi\"]);
    let deduped = UserPath::update_entries(&added, r"c:\mochi", true);
    assert_eq!(
        deduped,
        vec![r"C:\Tools", r"C:\Users\demo\bin", r"c:\mochi"]
    );
    let removed = UserPath::update_entries(&deduped, r"C:\Mochi", false);
    assert_eq!(removed, vec![r"C:\Tools", r"C:\Users\demo\bin"]);
}
