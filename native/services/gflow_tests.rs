use super::*;

#[test]
fn semver_and_version_parser_work() {
    assert_eq!(parse_version("gflow 0.123.0"), Some("0.123.0".to_owned()));
    assert_eq!(parse_version("v0.122.4\n"), Some("0.122.4".to_owned()));
    assert_eq!(parse_version("no version"), None);
    assert!(is_newer_semver("0.122.0", "0.123.0"));
    assert!(is_newer_semver("0.123.0", "v0.124.1"));
    assert!(!is_newer_semver("0.123.0", "0.123.0"));
    assert!(!is_newer_semver("0.124.0", "0.123.9"));
    assert_eq!(login_command(), "gflow auth login --browser chrome");
}

#[test]
fn release_auth_and_install_helpers_cover_branches() {
    let valid = json!({
        "tag_name": "v0.123.0",
        "assets": [
            {"name": "checksums.txt", "browser_download_url": "https://github.com/ffroliva/gflow-cli/releases/download/v0.123.0/checksums.txt"},
            {"name": "gflow.whl", "browser_download_url": "https://evil.example/gflow.whl"},
            {"name": "gflow-0.123.0-py3-none-any.whl", "browser_download_url": "https://github.com/ffroliva/gflow-cli/releases/download/v0.123.0/gflow-0.123.0-py3-none-any.whl"}
        ]
    });
    assert_eq!(
        parse_release_json(&valid),
        Some((
            "0.123.0".to_owned(),
            Some("https://github.com/ffroliva/gflow-cli/releases/download/v0.123.0/gflow-0.123.0-py3-none-any.whl".to_owned())
        ))
    );
    assert_eq!(
        parse_release_json(&json!({"tag_name": "v1.0.0"})),
        Some(("1.0.0".to_owned(), None))
    );
    assert_eq!(parse_release_json(&json!({"assets": []})), None);

    assert_eq!(
        interpret_auth_output(true, "", ""),
        (true, "Authenticated".to_owned())
    );
    assert_eq!(
        interpret_auth_output(false, "", ""),
        (false, "Not signed in".to_owned())
    );
    assert_eq!(
        interpret_auth_output(true, "User not authenticated", ""),
        (false, "User not authenticated".to_owned())
    );
    assert_eq!(
        interpret_auth_output(true, "", "not logged in"),
        (false, "not logged in".to_owned())
    );
    assert_eq!(
        interpret_auth_output(true, "Signed in as user", ""),
        (true, "Signed in as user".to_owned())
    );

    let wheel = "https://github.com/ffroliva/gflow-cli/releases/download/v1/g.whl";
    let empty = std::env::temp_dir().join(format!("numera-gflow-empty-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&empty).unwrap();
    assert_eq!(
        install_args(true, Some(wheel), &empty),
        vec!["tool", "install", "--force", wheel]
    );
    assert_eq!(
        install_args(true, None, &empty),
        vec!["tool", "upgrade", "gflow-cli"]
    );
    assert_eq!(
        install_args(false, Some(wheel), &empty),
        vec!["tool", "install", "--force", wheel]
    );
    assert_eq!(
        install_args(false, None, &empty),
        vec!["tool", "install", "gflow-cli"]
    );
    let sub = empty.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("pyproject.toml"), "[project]\nname='gflow'\n").unwrap();
    assert_eq!(
        install_args(false, None, &sub),
        vec![
            "tool".to_owned(),
            "install".to_owned(),
            "--force".to_owned(),
            sub.to_string_lossy().into_owned(),
        ]
    );
    let st = status_local(&empty, Some("9.9.9".to_owned()));
    assert!(!st.submodule_present);
    assert_eq!(st.latest_version.as_deref(), Some("9.9.9"));
    assert!(
        run_capture_bounded("numera-nonexistent-binary-xyz", &[], Duration::from_secs(2)).is_err()
    );
    assert!(find_on_path(&["numera-definitely-missing-cli-v29"]).is_none());
    let fast = status_fast_local(&empty);
    assert!(!fast.submodule_present);
    let _ = std::fs::remove_dir_all(&empty);
}

#[tokio::test]
async fn fetch_latest_release_from_handles_200_and_500() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        for (code, body) in [
            ("200 OK", r#"{"tag_name":"v0.123.0","assets":[]}"#),
            ("500 Internal Server Error", "{}"),
        ] {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 512];
            let _ = s.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = s.write_all(resp.as_bytes()).await;
        }
    });
    let url = format!("http://{addr}/releases/latest");
    assert_eq!(
        fetch_latest_release_from(&url).await,
        Some(("0.123.0".to_owned(), None))
    );
    assert_eq!(fetch_latest_release_from(&url).await, None);
    srv.await.unwrap();
}

#[test]
fn missing_tools_and_find_program_cover_branches() {
    let dir = std::env::temp_dir().join(format!("numera-gflow-none-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(
        install_or_update_with(&dir, None, None, false)
            .unwrap_err()
            .code,
        "setup_required"
    );
    assert_eq!(run_login_with(None).unwrap_err().code, "setup_required");
    let missing = status_with_bin(&dir, None, false, Some("1.0.0".to_owned()));
    assert!(!missing.installed);
    assert!(!missing.uv_available);
    let bad_bin = status_with_bin(
        &dir,
        Some("numera-nonexistent-gflow-xyz".to_owned()),
        true,
        None,
    );
    assert!(bad_bin.installed);
    assert!(!bad_bin.authenticated);
    assert!(bad_bin.version.is_none());
    assert!(!bad_bin.update_available);
    assert!(bad_bin.credits.is_none());
    assert!(find_program(&["numera-missing-a", "numera-missing-b"]).is_none());
    assert!(find_program(&["cargo", "rustc"]).is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn media_reconciliation_requires_exact_structured_failure() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("numera-gflow-reconcile-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("gflow");
    let image = build_media_args("nano-banana-2", "text-to-image", "test", Path::new("x.png"), None)
        .unwrap();
    let video = build_media_args("veo-lite", "text-to-video", "test", Path::new("x.mp4"), None)
        .unwrap();
    let report = json!({
        "status": "fail",
        "error": {
            "type": "https://gflow-cli.dev/errors/transport-timeout",
            "class": "TransportTimeoutError",
            "exit_code": 9,
            "exit_code_legacy": 9,
            "retryable": false,
            "charged": "maybe",
            "next_action": "reconcile"
        }
    });
    let run = |args: &[String], code: i32, stdout: &str| {
        std::fs::write(
            &script,
            format!("#!/bin/sh\nprintf '%s\\n' '{stdout}'\nexit {code}\n"),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        run_media_with(script.to_str(), args, Duration::from_secs(2)).unwrap_err()
    };
    for (args, code) in [(&image, 9), (&video, 44)] {
        let mut value = report.clone();
        value["error"]["exit_code"] = json!(code);
        value["error"]["detail"] = json!("not authenticated; synthetic private diagnostic");
        let error = run(args, code, &value.to_string());
        assert_eq!(error.code, "outcome_unknown");
        assert_eq!(error.stage, "network");
        assert!(error.next_action.contains("Do not resubmit."));
        assert!(!error.message.contains("synthetic private diagnostic"));
    }
    for (key, value) in [
        ("retryable", json!(true)),
        ("next_action", json!("retry")),
        ("charged", json!("no")),
        ("class", json!("OtherError")),
        ("exit_code", json!(44)),
    ] {
        let mut invalid = report.clone();
        invalid["error"][key] = value;
        assert_eq!(run(&image, 9, &invalid.to_string()).code, "upstream_error");
    }
    assert_eq!(run(&image, 9, "{bad json").code, "upstream_error");
    assert_eq!(
        run(
            &["auth".into(), "status".into(), "--json".into()],
            9,
            &report.to_string()
        )
        .code,
        "upstream_error"
    );
    assert_eq!(run(&image, 1, &report.to_string()).code, "upstream_error");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn unix_fake_gflow_and_uv_cover_runtime_branches() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("numera-gflow-unix-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let write_script = |name: &str, body: &str| -> String {
        let p = dir.join(name);
        std::fs::write(&p, body).unwrap();
        let mut perms = std::fs::metadata(&p).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&p, perms).unwrap();
        p.to_string_lossy().into_owned()
    };
    let gflow_ok = write_script(
        "gflow-ok",
        "#!/bin/sh\ncase \"$1 $2\" in\n  \"--version \") echo \"gflow 0.120.0\";;\n  \"auth status\") echo \"Signed in\";;\n  \"credits user\") echo \"420\";;\n  \"auth login\") exit 0;;\nesac\n",
    );
    let st_ok = status_with_bin(&dir, Some(gflow_ok.clone()), true, Some("0.123.0".into()));
    assert!(st_ok.installed);
    assert!(st_ok.authenticated);
    assert!(st_ok.update_available);
    assert_eq!(st_ok.credits.as_deref(), Some("420"));
    assert_eq!(run_login_with(Some(&gflow_ok)).unwrap()["ok"], true);

    let gflow_no_auth = write_script(
        "gflow-noauth",
        "#!/bin/sh\ncase \"$1 $2\" in\n  \"--version \") echo \"gflow 0.123.0\";;\n  \"auth status\") echo \"not logged in\"; exit 1;;\nesac\n",
    );
    let st_no = status_with_bin(&dir, Some(gflow_no_auth), false, Some("0.123.0".into()));
    assert!(st_no.installed);
    assert!(!st_no.authenticated);
    assert!(!st_no.update_available);
    assert!(st_no.credits.is_none());

    let uv_ok = write_script("uv-ok", "#!/bin/sh\nexit 0\n");
    let uv_err_msg = write_script("uv-errmsg", "#!/bin/sh\necho 'boom' >&2\nexit 1\n");
    let uv_err_empty = write_script("uv-errempty", "#!/bin/sh\nexit 1\n");
    assert_eq!(
        install_or_update_with(&dir, Some(&uv_ok), Some(("0.123.0".into(), None)), false).unwrap()
            ["action"],
        "install"
    );
    assert_eq!(
        install_or_update_with(&dir, Some(&uv_ok), None, true).unwrap()["action"],
        "update"
    );
    assert!(
        install_or_update_with(&dir, Some(&uv_err_msg), None, false)
            .unwrap_err()
            .message
            .contains("boom")
    );
    assert_eq!(
        install_or_update_with(&dir, Some(&uv_err_empty), None, false)
            .unwrap_err()
            .message,
        "gflow-cli installation failed."
    );

    let gflow_media = write_script(
        "gflow-media",
        "#!/bin/sh\ncase \"$1\" in\n  json) echo '{\"id\":\"1\"}';;\n  plain) echo 'done';;\n  noprof) echo 'No profiles found' >&2; exit 1;;\n  notlog) echo 'not logged in'; exit 1;;\n  notauth) echo 'not authenticated'; exit 1;;\n  errstderr) echo 'boom' >&2; exit 1;;\n  errstdout) echo 'bad'; exit 1;;\n  slow) sleep 2;;\nesac\n",
    );
    let a = |s: &str| vec![s.to_owned()];
    assert_eq!(
        run_media_with(Some(&gflow_media), &a("json"), Duration::from_secs(2)).unwrap()["id"],
        "1"
    );
    assert_eq!(
        run_media_with(Some(&gflow_media), &a("plain"), Duration::from_secs(2)).unwrap()["stdout"],
        "done"
    );
    for mode in ["noprof", "notlog", "notauth"] {
        assert_eq!(
            run_media_with(Some(&gflow_media), &a(mode), Duration::from_secs(2))
                .unwrap_err()
                .code,
            "auth_required"
        );
    }
    assert!(
        run_media_with(Some(&gflow_media), &a("errstderr"), Duration::from_secs(2))
            .unwrap_err()
            .message
            .contains("boom")
    );
    assert!(
        run_media_with(Some(&gflow_media), &a("errstdout"), Duration::from_secs(2))
            .unwrap_err()
            .message
            .contains("bad")
    );
    assert_eq!(
        run_media_with(Some(&gflow_media), &a("slow"), Duration::from_millis(80))
            .unwrap_err()
            .code,
        "timeout"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn build_media_args_and_missing_run_media_cover_branches() {
    let out = Path::new("out");
    let i1 = build_media_args("nano-banana-2", "text-to-image", "cat", out, Some("16:9")).unwrap();
    assert_eq!(i1[0..2], ["image", "t2i"]);
    assert!(i1.contains(&"nano2".to_owned()));
    assert!(i1.contains(&"16:9".to_owned()));
    for (id, mode, expected) in [
        ("nano-banana-3", "text-to-image", "nano3"),
        ("nano-banana-2-lite", "text-to-image", "nano2-lite"),
        ("nano3", "text-to-image", "nano3"),
        ("veo-3.1-low-priority", "text-to-video", "veo-lite-lp"),
        ("omni-1.2-flash", "text-to-video", "omni-1.2-flash"),
        ("veo-lite", "text-to-video", "veo-lite"),
    ] {
        let built = build_media_args(id, mode, "prompt", out, None).unwrap();
        assert!(built.contains(&expected.to_owned()), "{id} -> {built:?}");
    }
    // Reject retired or unmapped model IDs instead of silent fallback.
    assert!(build_media_args("veo-3.1-fast", "text-to-video", "wave", out, None).is_err());
    assert!(build_media_args("imagen-4", "text-to-image", "cat", out, None).is_err());
    assert!(build_media_args("nano-pro", "text-to-image", "cat", out, None).is_err());
    assert!(build_media_args("veo-3.1-quality", "text-to-video", "cat", out, None).is_err());

    // Reference modes (i2i / i2v)
    let refs = vec![
        Path::new("ref1.png").to_path_buf(),
        Path::new("end.png").to_path_buf(),
    ];
    let i2i = build_media_args_with_refs(
        "nano-banana-2",
        "image-to-image",
        "edit",
        out,
        Some("1:1"),
        None,
        None,
        &refs[..1],
    )
    .unwrap();
    assert_eq!(i2i[0..2], ["image", "i2i"]);
    assert!(i2i.contains(&"--ref".to_owned()));
    let i2v = build_media_args_with_refs(
        "omni-1.2-flash",
        "image-to-video",
        "pan",
        out,
        Some("16:9"),
        Some(5),
        Some("720p"),
        &refs,
    )
    .unwrap();
    assert_eq!(i2v[0..2], ["video", "i2v"]);
    assert!(i2v.contains(&"-i".to_owned()) && i2v.contains(&"-e".to_owned()));
    assert!(
        build_media_args_with_refs(
            "nano-banana-2",
            "image-to-image",
            "edit",
            out,
            None,
            None,
            None,
            &[]
        )
        .is_err()
    );
    assert!(
        build_media_args_with_refs(
            "veo-lite",
            "image-to-video",
            "pan",
            out,
            None,
            None,
            None,
            &[]
        )
        .is_err()
    );
    let three_refs = vec![
        Path::new("r1.png").to_path_buf(),
        Path::new("r2.png").to_path_buf(),
        Path::new("r3.png").to_path_buf(),
    ];
    assert!(
        build_media_args_with_refs(
            "veo-lite",
            "image-to-video",
            "pan",
            out,
            None,
            None,
            None,
            &three_refs
        )
        .is_err()
    );

    let v1 = build_media_args("veo-lite", "text-to-video", "wave", out, None).unwrap();
    assert_eq!(v1[0..2], ["video", "t2v"]);
    assert!(v1.contains(&"veo-lite".to_owned()));
    for bad in [
        Some(""),
        Some("bad"),
        Some("4:3"),
        Some("12345678901234567:9"),
    ] {
        assert!(build_media_args("veo-lite", "text-to-video", "cat", out, bad).is_err());
    }
    assert!(build_media_args("nano-banana-2", "text-to-image", "cat", out, Some("bad")).is_err());
    assert!(
        validate_request_args(
            "omni-1.2-flash",
            "text-to-video",
            "ok",
            None,
            Some(20),
            None
        )
        .is_err()
    );
    assert!(
        validate_request_args(
            "omni-1.2-flash",
            "text-to-video",
            "ok",
            None,
            Some(5),
            Some("4k")
        )
        .is_err()
    );
    assert!(
        validate_request_args(
            "nano-banana-3",
            "text-to-image",
            "ok",
            None,
            None,
            Some("2k")
        )
        .is_ok()
    );

    let tok = tokio_util::sync::CancellationToken::new();
    tok.cancel();
    assert_eq!(
        run_media_with_cancel(
            Some("numera-nonexistent-gflow-xyz"),
            &i1,
            Duration::from_secs(1),
            Some(&tok)
        )
        .unwrap_err()
        .code,
        "setup_required"
    );
    assert_eq!(
        execute_media(
            "nano2",
            "text-to-image",
            "",
            Path::new("x.png"),
            None,
            Duration::from_secs(1)
        )
        .unwrap_err()
        .code,
        "invalid_input"
    );
    assert_eq!(
        build_media_args("nano2", "text-to-image", "  ", out, None)
            .unwrap_err()
            .code,
        "invalid_input"
    );
    assert_eq!(
        build_media_args("nano2", "text-to-image", "a\0b", out, None)
            .unwrap_err()
            .code,
        "invalid_input"
    );
    assert_eq!(
        run_media_with(None, &i1, Duration::from_secs(1))
            .unwrap_err()
            .code,
        "setup_required"
    );
    assert_eq!(
        run_media_with(
            Some("numera-nonexistent-gflow-xyz"),
            &i1,
            Duration::from_secs(1)
        )
        .unwrap_err()
        .code,
        "setup_required"
    );
}
