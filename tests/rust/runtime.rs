use numera_gen_mcp::compat::value::json;
use numera_gen_mcp::{logging::redact, runtime_paths::RuntimePaths};
mod common;

#[test]
fn scratch_is_project_owned_and_escape_is_rejected() {
    let workspace = common::Workspace::new();
    let paths = RuntimePaths::new(&workspace.0).expect("local runtime directories");
    assert!(
        paths
            .temp
            .starts_with(std::fs::canonicalize(&workspace.0).unwrap())
    );
    assert!(
        paths
            .cache
            .starts_with(std::fs::canonicalize(&workspace.0).unwrap())
    );
    assert!(paths.verify(&workspace.0.join("../outside")).is_err());
    assert!(paths.verify(&paths.temp).is_ok());
}

#[cfg(windows)]
#[test]
fn external_command_paths_preserve_verified_disk_unc_and_unicode_identity() {
    use numera_gen_mcp::runtime_paths::command_path;
    use std::path::{Path, PathBuf};
    for (input, expected) in [
        (r"\\?\C:\owned root\東京\file", r"C:\owned root\東京\file"),
        (
            r"\\?\UNC\server\share\owned root",
            r"\\server\share\owned root",
        ),
        (r"C:\ordinary\file", r"C:\ordinary\file"),
    ] {
        assert_eq!(command_path(Path::new(input)), PathBuf::from(expected));
    }
    let workspace = common::Workspace::new();
    let paths = RuntimePaths::new(&workspace.0).unwrap();
    for (_, value) in paths.child_environment() {
        assert!(!value.starts_with(r"\\?\"));
        assert_eq!(std::fs::canonicalize(value).unwrap(), paths.temp);
    }
    assert_eq!(
        std::fs::canonicalize(command_path(&paths.root)).unwrap(),
        paths.root
    );
}

#[test]
fn exact_source_nested_signed_query_redaction_preserves_status_without_private_values() {
    let result = redact(
        &json!({
            "status": 401,
            "nested": {
                "authorization": "Bearer private",
                "prompt": "private prompt",
                "url": "https://a.example/img?signature=private"
            }
        }),
        0,
    )
    .to_string();
    assert!(!result.contains("private"));
    assert!(result.contains("401"));
}

#[test]
fn diagnostics_redact_quoted_headers_cookie_lines_and_websocket_url_fragments() {
    let diagnostic = r#"request failed {"x-api-key": "synthetic-quoted-key", "Authorization": "Bearer synthetic-quoted-auth"}"#;
    let redacted = numera_gen_mcp::logging::redact_text(diagnostic);
    assert!(!redacted.contains("synthetic-quoted-key"));
    assert!(!redacted.contains("synthetic-quoted-auth"));
    assert!(redacted.contains("request failed"));

    let redacted = numera_gen_mcp::logging::redact_text(
        "Cookie: session=synthetic-cookie; other=synthetic-cookie-two\nstatus 401",
    );
    assert!(!redacted.contains("synthetic-cookie"));
    assert!(redacted.contains("status 401"));

    let redacted = numera_gen_mcp::logging::redact_text(
        "wss://example.invalid/socket?token=synthetic-query#synthetic-fragment",
    );
    assert_eq!(redacted, "wss://example.invalid/socket");
    let quoted_partial = numera_gen_mcp::logging::redact_text(
        r#"x-goog-api-key: "synthetic-partial-value"#,
    );
    assert!(!quoted_partial.contains("synthetic-partial-value"));
}

#[test]
fn fixture_cleanup_retries_only_documented_windows_transient_errors() {
    for code in [32, 145, 303] {
        assert!(common::cleanup_retryable(
            &std::io::Error::from_raw_os_error(code)
        ));
    }
    for code in [5, 2, 87] {
        assert!(!common::cleanup_retryable(
            &std::io::Error::from_raw_os_error(code)
        ));
    }
    assert!(!common::cleanup_retryable(&std::io::Error::other(
        "unknown fixture error"
    )));
}

#[test]
fn secrets_are_redacted_without_replacing_safe_metadata() {
    let value = redact(
        &json!({
            "prompt": "private", "Authorization": "Bearer synthetic", "count": 1,
            "nested": {"path": "private", "url": "https://example.org/image?secret=value"}
        }),
        0,
    );
    assert_eq!(value["prompt"], "[REDACTED]");
    assert_eq!(value["Authorization"], "[REDACTED]");
    assert_eq!(value["count"], 1);
    assert_eq!(value["nested"]["path"], "[REDACTED]");
    assert_eq!(value["nested"]["url"], "https://example.org/image");
}
