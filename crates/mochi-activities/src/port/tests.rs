use super::*;

#[test]
fn clean_never_splits_surrogate() {
    let text = format!("{}😀😀", "a".repeat(58));
    let cleaned = clean_text(Some(&text), 60).unwrap();
    assert_eq!(cleaned.encode_utf16().count(), 59);
    assert!(cleaned.ends_with('…'));
}

#[test]
fn build_command_matches_cli() {
    let json = build_activity_command(
        &[
            "set".into(),
            "build".into(),
            "--title".into(),
            "Build".into(),
            "--progress".into(),
            "40%".into(),
        ],
        None,
        None,
    )
    .unwrap();
    let parsed = parse_activity_request(&json).unwrap();
    assert_eq!(parsed.op, ActivityOp::Set);
    assert_eq!(parsed.id, "build");
    assert_eq!(parsed.title.as_deref(), Some("Build"));
    assert_eq!(parsed.progress, Some(0.4));
}

#[test]
fn copilot_hook_translates_prompt_tool_and_stop() {
    let prompt_res = translate_agent_hook(
        "copilot",
        Some(
            r#"{"hook_event_name":"UserPromptSubmit","session_id":"vs1","cwd":"C:\\src\\Mochi","prompt":"fix the build"}"#,
        ),
    );
    let req = prompt_res.request.unwrap();
    assert!(req.contains("\"icon\":\"copilot\""));
    assert!(req.contains("\"state\":\"running\""));
    assert!(req.contains("fix the build"));

    let tool_res = translate_agent_hook(
        "copilot",
        Some(
            r#"{"hook_event_name":"PreToolUse","session_id":"vs1","cwd":"C:\\src\\Mochi","tool_name":"run_in_terminal"}"#,
        ),
    );
    assert!(tool_res.request.unwrap().contains("Using run_in_terminal"));

    let stop_res = translate_agent_hook(
        "copilot",
        Some(r#"{"hook_event_name":"Stop","session_id":"vs1","cwd":"C:\\src\\Mochi"}"#),
    );
    assert!(stop_res.request.unwrap().contains("\"state\":\"done\""));
}

#[test]
fn antigravity_hook_translates_session_prompt_tools_and_stop() {
    let start = translate_agent_hook(
        "antigravity",
        Some(
            r#"{"hookEventName":"SessionStart","conversationId":"agy-1","workspacePaths":["C:\\src\\Mochi"]}"#,
        ),
    );
    assert_eq!(start.output, Some("{}"));
    assert_eq!(start.folder.as_deref(), Some("C:\\src\\Mochi"));
    let start_req = start.request.unwrap();
    assert!(start_req.contains("\"id\":\"antigravity-agy-1\""));
    assert!(start_req.contains("\"icon\":\"antigravity\""));
    assert!(start_req.contains("\"title\":\"Mochi\""));
    assert!(start_req.contains("Session started"));

    let prompt = translate_agent_hook(
        "antigravity",
        Some(
            r#"{"hookEventName":"PreInvocation","conversationId":"agy-1","cwd":"C:\\src\\Mochi","invocationNum":0,"lastUserInput":"audit performance"}"#,
        ),
    );
    assert_eq!(prompt.output, Some("{}"));
    assert!(prompt.request.unwrap().contains("audit performance"));

    let followup = translate_agent_hook(
        "antigravity",
        Some(
            r#"{"hookEventName":"PreInvocation","conversationId":"agy-1","cwd":"C:\\src\\Mochi","invocationNum":2,"lastUserInput":"audit performance"}"#,
        ),
    );
    assert_eq!(followup.output, Some("{}"));
    assert!(followup.request.unwrap().contains("Thinking"));

    let pre_tool = translate_agent_hook(
        "antigravity",
        Some(
            r#"{"hookEventName":"PreToolUse","conversationId":"agy-1","cwd":"C:\\src\\Mochi","toolCall":{"id":"t1","name":"run_command"}}"#,
        ),
    );
    assert_eq!(pre_tool.output, Some("{\"decision\":\"allow\"}"));
    assert!(pre_tool.request.unwrap().contains("Using run_command"));

    let post_ok = translate_agent_hook(
        "antigravity",
        Some(
            r#"{"hookEventName":"PostToolUse","conversationId":"agy-1","cwd":"C:\\src\\Mochi","toolCall":{"id":"t1","name":"run_command"}}"#,
        ),
    );
    assert_eq!(post_ok.output, Some("{}"));
    assert!(post_ok.request.unwrap().contains("Ran run_command"));

    let post_err = translate_agent_hook(
        "antigravity",
        Some(
            r#"{"hookEventName":"PostToolUse","conversationId":"agy-1","cwd":"C:\\src\\Mochi","toolCall":{"id":"t1","name":"run_command"},"error":"exit status 1"}"#,
        ),
    );
    assert_eq!(post_err.output, Some("{}"));
    assert!(
        post_err
            .request
            .unwrap()
            .contains("Tool error: run_command")
    );

    let stop_done = translate_agent_hook(
        "antigravity",
        Some(
            r#"{"hookEventName":"Stop","conversationId":"agy-1","cwd":"C:\\src\\Mochi","terminationReason":"NO_TOOL_CALL"}"#,
        ),
    );
    assert_eq!(stop_done.output, Some("{\"decision\":\"stop\"}"));
    assert!(stop_done.request.unwrap().contains("\"state\":\"done\""));

    let stop_fail = translate_agent_hook(
        "antigravity",
        Some(
            r#"{"hookEventName":"Stop","conversationId":"agy-1","cwd":"C:\\src\\Mochi","terminationReason":"ERROR","error":"rate limit"}"#,
        ),
    );
    assert_eq!(stop_fail.output, Some("{\"decision\":\"stop\"}"));
    let fail_req = stop_fail.request.unwrap();
    assert!(fail_req.contains("\"state\":\"failed\""));
    assert!(fail_req.contains("rate limit"));

    let stop_cancel = translate_agent_hook(
        "antigravity",
        Some(
            r#"{"hookEventName":"Stop","conversationId":"agy-1","terminationReason":"USER_CANCELED"}"#,
        ),
    );
    assert_eq!(stop_cancel.output, Some("{\"decision\":\"stop\"}"));
    assert_eq!(
        stop_cancel.request.as_deref(),
        Some(r#"{"op":"end","id":"antigravity-agy-1"}"#)
    );

    let setup = agent_hook_setup("antigravity").expect("antigravity setup");
    assert!(setup.contains(r"%USERPROFILE%\.gemini\config\hooks.json"));
    assert!(setup.contains("\"mochi\""));
    assert!(setup.contains("\"PreToolUse\""));
    assert!(setup.contains("\"matcher\": \"*\""));
}

#[test]
fn build_command_handles_unicode_and_edge_cases() {
    let unicode_samples = [
        "héllo wörld",
        "👍🏽 thumbs",
        "日本語",
        "",
        "e\u{0301}",
        "İstanbul",
        "straße",
        "ılık ırmak",
        "👨\u{200D}👩\u{200D}👧 family",
        "a\u{00A0}b",
    ];

    for sample in unicode_samples {
        let err = build_activity_command(&[sample.into()], None, None).unwrap_err();
        assert_eq!(err, "missing the action and the id");

        let err = build_activity_command(&[sample.into(), "x".into()], None, None).unwrap_err();
        assert_eq!(err, format!("unknown action \"{sample}\""));

        let err = build_activity_command(
            &["set".into(), sample.into(), "--bogus".into(), "1".into()],
            None,
            None,
        )
        .unwrap_err();
        assert_eq!(err, "unknown option --bogus");

        let err =
            build_activity_command(&["set".into(), sample.into(), "--title".into()], None, None)
                .unwrap_err();
        assert_eq!(err, "--title needs a value");

        let err = build_activity_command(
            &[
                "set".into(),
                "x".into(),
                "--title".into(),
                "T".into(),
                "--progress".into(),
                sample.into(),
            ],
            None,
            None,
        )
        .unwrap_err();
        assert_eq!(err, "--progress takes 0 to 1 (0.4) or a percentage (40%)");

        let err = build_activity_command(
            &[
                "set".into(),
                "x".into(),
                "--title".into(),
                "T".into(),
                "--icon".into(),
                sample.into(),
            ],
            None,
            None,
        )
        .unwrap_err();
        assert!(err.starts_with(&format!("unknown icon \"{sample}\"")));
    }

    for bad_ttl in [
        "-7",
        "-1",
        "2147483648",
        "9007199254740993",
        "9223372036854775807",
        "-9223372036854775808",
        "18446744073709551616",
    ] {
        let err = build_activity_command(
            &[
                "set".into(),
                "x".into(),
                "--title".into(),
                "T".into(),
                "--ttl".into(),
                bad_ttl.into(),
            ],
            None,
            None,
        )
        .unwrap_err();
        assert_eq!(err, "--ttl takes whole seconds");
    }

    for out_of_range_ttl in ["0", "1", "999999"] {
        let err = build_activity_command(
            &[
                "set".into(),
                "x".into(),
                "--title".into(),
                "T".into(),
                "--ttl".into(),
                out_of_range_ttl.into(),
            ],
            None,
            None,
        )
        .unwrap_err();
        assert_eq!(err, "--ttl takes 5 to 86400 seconds");
    }

    for invisible in ["", "\u{202E}\u{E73E} "] {
        let err = build_activity_command(
            &["set".into(), "x".into(), "--title".into(), invisible.into()],
            None,
            None,
        )
        .unwrap_err();
        assert_eq!(err, "--title has no visible characters");
    }

    for valid_title in [
        "héllo wörld",
        "👍🏽 thumbs",
        "日本語",
        "e\u{0301}",
        "İstanbul",
    ] {
        let json = build_activity_command(
            &[
                "set".into(),
                "x".into(),
                "--title".into(),
                valid_title.into(),
            ],
            None,
            None,
        )
        .unwrap();
        let parsed = parse_activity_request(&json).unwrap();
        assert_eq!(parsed.title.as_deref(), Some(valid_title));
    }
}
