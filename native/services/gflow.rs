//! Optional bridge to `ffroliva/gflow-cli` (`https://github.com/ffroliva/gflow-cli`).
//! Users who do not need Google Flow never have to install or run it.
use crate::error::{NumeraError, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

pub const REPO_URL: &str = "https://github.com/ffroliva/gflow-cli";
pub const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/ffroliva/gflow-cli/releases/latest";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Status {
    pub installed: bool,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub authenticated: bool,
    pub auth_detail: String,
    pub credits: Option<String>,
    pub submodule_present: bool,
    pub uv_available: bool,
}

fn find_program(names: &[&str]) -> Option<String> {
    for name in names {
        let mut cmd = Command::new(name);
        cmd.arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if cmd.output().is_ok_and(|o| o.status.success()) {
            return Some((*name).to_owned());
        }
    }
    None
}

fn run_capture(program: &str, args: &[&str]) -> Result<std::process::Output> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd.output().map_err(|_| {
        NumeraError::new(
            "setup_required",
            &format!(
                "Could not run optional tool `{program}`. Install it only if you need Google Flow."
            ),
        )
    })
}

fn parse_version(raw: &str) -> Option<String> {
    raw.split_whitespace().find_map(|tok| {
        let trimmed = tok
            .trim_start_matches('v')
            .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.');
        (trimmed.contains('.') && trimmed.bytes().next().is_some_and(|b| b.is_ascii_digit()))
            .then(|| trimmed.to_owned())
    })
}

pub fn is_newer_semver(current: &str, latest: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.trim()
            .trim_start_matches('v')
            .split(['.', '-', '+'])
            .take(3)
            .filter_map(|p| p.parse::<u64>().ok())
            .collect()
    };
    let a = parse(current);
    let b = parse(latest);
    for i in 0..3 {
        let av = a.get(i).copied().unwrap_or(0);
        let bv = b.get(i).copied().unwrap_or(0);
        if bv != av {
            return bv > av;
        }
    }
    false
}

pub fn parse_release_json(body: &Value) -> Option<(String, Option<String>)> {
    let tag = body["tag_name"]
        .as_str()?
        .trim_start_matches('v')
        .to_owned();
    let wheel = body["assets"].as_array().and_then(|assets| {
        assets.iter().find_map(|a| {
            let name = a["name"].as_str()?;
            let url = a["browser_download_url"].as_str()?;
            (name.ends_with(".whl") && url.starts_with("https://github.com/ffroliva/gflow-cli/"))
                .then(|| url.to_owned())
        })
    });
    Some((tag, wheel))
}

pub async fn fetch_latest_release_from(url: &str) -> Option<(String, Option<String>)> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("Numera-Gen-MCP/2.6.0")
        .build()
        .ok()?;
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body: Value = resp.json().await.ok()?;
    parse_release_json(&body)
}

pub async fn fetch_latest_release() -> Option<(String, Option<String>)> {
    fetch_latest_release_from(LATEST_RELEASE_API).await
}

pub fn interpret_auth_output(success: bool, stdout: &str, stderr: &str) -> (bool, String) {
    let txt = format!("{} {}", stdout.trim(), stderr.trim())
        .trim()
        .to_owned();
    let lower = txt.to_ascii_lowercase();
    let ok = success && !lower.contains("not authenticated") && !lower.contains("not logged in");
    let summary = if txt.is_empty() {
        if ok {
            "Authenticated".to_owned()
        } else {
            "Not signed in".to_owned()
        }
    } else {
        txt.chars().take(240).collect()
    };
    (ok, summary)
}

pub fn install_args(update: bool, wheel_url: Option<&str>, submodule_dir: &Path) -> Vec<String> {
    let args: Vec<String> = if update {
        if let Some(url) = wheel_url {
            vec!["tool", "install", "--force", url]
        } else {
            vec!["tool", "upgrade", "gflow-cli"]
        }
        .into_iter()
        .map(str::to_owned)
        .collect()
    } else if let Some(url) = wheel_url {
        ["tool", "install", "--force", url]
            .into_iter()
            .map(str::to_owned)
            .collect()
    } else if submodule_dir.join("pyproject.toml").is_file() {
        vec![
            "tool".to_owned(),
            "install".to_owned(),
            "--force".to_owned(),
            submodule_dir.to_string_lossy().into_owned(),
        ]
    } else {
        ["tool", "install", "gflow-cli"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    };
    args
}

pub fn status_with_bin(
    root: &Path,
    bin: Option<String>,
    uv_available: bool,
    latest_version: Option<String>,
) -> Status {
    let submodule_present = root.join("integrations/gflow-cli/pyproject.toml").is_file();
    let Some(bin) = bin else {
        return Status {
            installed: false,
            binary_path: None,
            version: None,
            latest_version,
            update_available: false,
            authenticated: false,
            auth_detail: "Optional gflow-cli is not installed.".to_owned(),
            credits: None,
            submodule_present,
            uv_available,
        };
    };
    let version = run_capture(&bin, &["--version"])
        .ok()
        .and_then(|o| parse_version(&String::from_utf8_lossy(&o.stdout)));
    let update_available = match (&version, &latest_version) {
        (Some(cur), Some(lat)) => is_newer_semver(cur, lat),
        _ => false,
    };
    let (authenticated, auth_detail) = match run_capture(&bin, &["auth", "status"]) {
        Ok(o) => interpret_auth_output(
            o.status.success(),
            &String::from_utf8_lossy(&o.stdout),
            &String::from_utf8_lossy(&o.stderr),
        ),
        Err(_) => (false, "Could not read gflow auth status.".to_owned()),
    };
    let credits = if authenticated {
        run_capture(&bin, &["credits", "user"]).ok().and_then(|o| {
            let s = String::from_utf8_lossy(&o.stdout).trim().to_owned();
            (!s.is_empty() && o.status.success()).then(|| s.chars().take(120).collect())
        })
    } else {
        None
    };
    Status {
        installed: true,
        binary_path: Some(bin),
        version,
        latest_version,
        update_available,
        authenticated,
        auth_detail,
        credits,
        submodule_present,
        uv_available,
    }
}

pub fn status_local(root: &Path, latest_version: Option<String>) -> Status {
    let uv_available = find_program(&["uv"]).is_some();
    let binary = find_program(&["gflow"]);
    status_with_bin(root, binary, uv_available, latest_version)
}

pub async fn status(root: &Path, check_latest: bool) -> Status {
    let latest = if check_latest {
        fetch_latest_release().await.map(|(tag, _)| tag)
    } else {
        None
    };
    status_local(root, latest)
}

pub fn install_or_update_with(
    root: &Path,
    uv: Option<&str>,
    latest: Option<(String, Option<String>)>,
    update: bool,
) -> Result<Value> {
    let Some(uv) = uv else {
        return Err(NumeraError::new(
            "setup_required",
            "Install `uv` first (https://docs.astral.sh/uv/), then run `Numera-Gen gflow install`.",
        ));
    };
    let submodule = root.join("integrations/gflow-cli");
    let wheel_url = latest.as_ref().and_then(|(_, w)| w.as_deref());
    let args = install_args(update, wheel_url, &submodule);
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = run_capture(uv, &arg_refs)?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let msg: String = stderr.trim().chars().take(240).collect();
        let text = if msg.is_empty() {
            "gflow-cli installation failed.".to_owned()
        } else {
            format!("gflow-cli installation failed: {msg}")
        };
        return Err(NumeraError::new("runtime_error", &text));
    }
    let st = status_local(root, latest.map(|(t, _)| t));
    Ok(json!({
        "action": if update { "update" } else { "install" },
        "installed": st.installed,
        "version": st.version,
        "latest_version": st.latest_version,
        "next_step": "Run `Numera-Gen gflow login` (runs `gflow auth login --browser chrome`) to sign in to Google Flow."
    }))
}

pub async fn install_or_update(root: &Path, update: bool) -> Result<Value> {
    let uv = find_program(&["uv"]);
    let latest = if uv.is_some() {
        fetch_latest_release().await
    } else {
        None
    };
    install_or_update_with(root, uv.as_deref(), latest, update)
}

pub fn login_command() -> &'static str {
    "gflow auth login --browser chrome"
}

pub fn run_login_with(bin: Option<&str>) -> Result<Value> {
    let Some(bin) = bin else {
        return Err(NumeraError::new(
            "setup_required",
            "Optional gflow-cli is not installed. Run `Numera-Gen gflow install` first.",
        ));
    };
    let status = Command::new(bin)
        .args(["auth", "login", "--browser", "chrome"])
        .status()
        .map_err(|_| NumeraError::runtime())?;
    Ok(json!({
        "command": login_command(),
        "ok": status.success(),
        "exit_code": status.code()
    }))
}

pub fn run_login() -> Result<Value> {
    run_login_with(find_program(&["gflow"]).as_deref())
}

/// Build safe, shell-free argv for executing a Google Flow model through `gflow-cli`.
pub fn build_media_args(
    model_id: &str,
    mode: &str,
    prompt: &str,
    out_file: &Path,
    aspect: Option<&str>,
) -> Result<Vec<String>> {
    if prompt.trim().is_empty() || prompt.contains('\0') {
        return Err(NumeraError::new(
            "invalid_input",
            "Provide a non-empty prompt for Google Flow.",
        ));
    }
    let out_str = out_file.to_string_lossy().into_owned();
    let lower = model_id.to_ascii_lowercase();
    let is_video = mode.ends_with("-to-video")
        || lower.contains("veo")
        || lower.contains("omni_1_2")
        || lower.contains("omni-1.2");
    let mut args = if is_video {
        let alias = if lower.contains("omni") {
            "omni-1.2-flash"
        } else if lower.contains("lower") || lower.ends_with("-lp") {
            "veo-lite-lp"
        } else {
            "veo-lite"
        };
        vec![
            "video".to_owned(),
            "t2v".to_owned(),
            prompt.to_owned(),
            "--model".to_owned(),
            alias.to_owned(),
            "--out-file".to_owned(),
            out_str,
            "--json".to_owned(),
        ]
    } else {
        let alias = if lower.contains("nano3") || lower.contains("beluga") {
            "nano3"
        } else if lower.contains("lite") || lower.contains("harbor") {
            "nano2-lite"
        } else if lower.contains("pro") || lower.contains("gem_pix") {
            "nano-pro"
        } else {
            "nano2"
        };
        vec![
            "image".to_owned(),
            "t2i".to_owned(),
            prompt.to_owned(),
            "--model".to_owned(),
            alias.to_owned(),
            "--out-file".to_owned(),
            out_str,
            "--json".to_owned(),
        ]
    };
    if let Some(ratio) = aspect
        && !ratio.trim().is_empty()
        && ratio.len() <= 16
        && ratio.bytes().all(|b| b.is_ascii_digit() || b == b':')
    {
        args.push("--aspect".to_owned());
        args.push(ratio.to_owned());
    }
    Ok(args)
}

/// Run `gflow` with explicit argv and a strict wall-clock timeout (no shell interpolation).
pub fn run_media_with(bin: Option<&str>, args: &[String], timeout: Duration) -> Result<Value> {
    let Some(bin) = bin else {
        return Err(NumeraError::new(
            "setup_required",
            "Optional gflow-cli is not installed. Run `Numera-Gen gflow install` first.",
        ));
    };
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| {
            NumeraError::new(
                "setup_required",
                "Could not launch optional `gflow` CLI. Verify it is installed and on PATH.",
            )
        })?;
    let start = std::time::Instant::now();
    let status = loop {
        match child.try_wait().map_err(|_| NumeraError::runtime())? {
            Some(s) => break s,
            None if start.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(NumeraError::new(
                    "timeout",
                    "Google Flow CLI timed out before finishing.",
                ));
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    let output = child
        .wait_with_output()
        .map_err(|_| NumeraError::runtime())?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let combined_low = format!("{stdout} {stderr}").to_ascii_lowercase();
    if !status.success() {
        if combined_low.contains("not authenticated")
            || combined_low.contains("not logged in")
            || combined_low.contains("no profiles found")
        {
            return Err(NumeraError::new(
                "auth_required",
                "Sign in to Google Flow first with `Numera-Gen gflow login`.",
            ));
        }
        let detail: String = if stderr.is_empty() {
            stdout.chars().take(240).collect()
        } else {
            stderr.chars().take(240).collect()
        };
        return Err(NumeraError::new(
            "upstream_error",
            &format!("Google Flow CLI failed: {detail}"),
        ));
    }
    Ok(serde_json::from_str::<Value>(&stdout)
        .unwrap_or_else(|_| json!({"ok": true, "stdout": stdout})))
}

pub(super) fn default_bin() -> Option<String> {
    find_program(&["gflow"])
}

pub fn execute_media(
    model_id: &str,
    mode: &str,
    prompt: &str,
    out_file: &Path,
    aspect: Option<&str>,
    timeout: Duration,
) -> Result<Value> {
    let args = build_media_args(model_id, mode, prompt, out_file, aspect)?;
    run_media_with(find_program(&["gflow"]).as_deref(), &args, timeout)
}

#[cfg(test)]
mod tests {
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
        let empty =
            std::env::temp_dir().join(format!("numera-gflow-empty-{}", uuid::Uuid::new_v4()));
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
        assert!(run_capture("numera-nonexistent-binary-xyz", &[]).is_err());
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
            install_or_update_with(&dir, Some(&uv_ok), Some(("0.123.0".into(), None)), false)
                .unwrap()["action"],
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
        let out = Path::new("out.png");
        let i1 =
            build_media_args("nano-banana-2", "text-to-image", "cat", out, Some("16:9")).unwrap();
        assert_eq!(i1[0..2], ["image", "t2i"]);
        assert!(i1.contains(&"nano2".to_owned()));
        assert!(i1.contains(&"16:9".to_owned()));
        for (id, mode, expected) in [
            ("nano3", "text-to-image", "nano3"),
            ("harbor-lite", "text-to-image", "nano2-lite"),
            ("nano-pro", "text-to-image", "nano-pro"),
            ("beluga-x", "text-to-image", "nano3"),
            ("gem_pix_2", "text-to-image", "nano-pro"),
            ("veo-lp", "text-to-video", "veo-lite-lp"),
            ("omni-1.2-flash", "text-to-video", "omni-1.2-flash"),
            ("omni_1_2", "text-to-video", "omni-1.2-flash"),
            ("veo_lower", "text-to-video", "veo-lite-lp"),
        ] {
            let built = build_media_args(id, mode, "prompt", out, None).unwrap();
            assert!(built.contains(&expected.to_owned()), "{id} -> {built:?}");
        }
        let v1 = build_media_args("veo-3.1-fast", "text-to-video", "wave", out, None).unwrap();
        assert_eq!(v1[0..2], ["video", "t2v"]);
        assert!(v1.contains(&"veo-lite".to_owned()));
        for bad in [Some(""), Some("bad"), Some("12345678901234567:9")] {
            assert!(
                !build_media_args("nano2", "text-to-image", "cat", out, bad)
                    .unwrap()
                    .contains(&"--aspect".to_owned())
            );
        }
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
}
