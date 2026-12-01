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
