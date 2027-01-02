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

pub use super::gflow_release::{
    LATEST_RELEASE_PAGE, apply_latest_tag, fetch_latest_release, fetch_latest_release_from,
    normalize_login_browser, run_login_browser_with,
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

fn find_on_path(names: &[&str]) -> Option<String> {
    let path_var = std::env::var_os("PATH")?;
    #[cfg(windows)]
    let exts: Vec<String> = std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_owned())
        .split(';')
        .filter(|e| !e.is_empty())
        .map(|e| e.to_ascii_lowercase())
        .collect();
    for dir in std::env::split_paths(&path_var) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate.to_string_lossy().into_owned());
            }
            #[cfg(windows)]
            for ext in &exts {
                let with_ext = dir.join(format!("{name}{ext}"));
                if with_ext.is_file() {
                    return Some(with_ext.to_string_lossy().into_owned());
                }
            }
        }
    }
    None
}

fn find_program(names: &[&str]) -> Option<String> {
    find_on_path(names)
}

fn run_capture_bounded(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<(bool, String, String)> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut owned = crate::devtools::Owned::spawn(&mut cmd).map_err(|_| {
        NumeraError::new(
            "setup_required",
            &format!(
                "Could not run optional tool `{program}`. Install it only if you need Google Flow."
            ),
        )
    })?;
    let pipes = owned.pipes().map_err(|_| NumeraError::runtime())?;
    let out_handle = drain_bounded(Some(pipes.stdout));
    let err_handle = drain_bounded(Some(pipes.stderr));
    let start = std::time::Instant::now();
    let code = loop {
        if owned.exited().map_err(|_| NumeraError::runtime())? {
            break owned
                .stop(std::time::Instant::now() + Duration::from_secs(2))
                .unwrap_or(1);
        }
        if start.elapsed() >= timeout {
            let _ = owned.stop(std::time::Instant::now() + Duration::from_secs(2));
            return Err(NumeraError::new(
                "timeout",
                &format!("Optional tool `{program}` timed out before finishing."),
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let out_bytes = out_handle.join().unwrap_or_default();
    let err_bytes = err_handle.join().unwrap_or_default();
    Ok((
        code == 0,
        String::from_utf8_lossy(&out_bytes).into_owned(),
        String::from_utf8_lossy(&err_bytes).into_owned(),
    ))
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
            auth_detail: "gflow-cli is not installed yet. Click Install to set up Google Flow."
                .to_owned(),
            credits: None,
            submodule_present,
            uv_available,
        };
    };
    let (version, (authenticated, auth_detail)) = std::thread::scope(|scope| {
        let bin_v = bin.clone();
        let ver_handle = scope.spawn(move || {
            run_capture_bounded(&bin_v, &["--version"], Duration::from_secs(5))
                .ok()
                .and_then(|(ok, out, _)| ok.then(|| parse_version(&out)).flatten())
        });
        let bin_a = bin.clone();
        let auth_handle = scope.spawn(move || {
            match run_capture_bounded(&bin_a, &["auth", "status"], Duration::from_secs(6)) {
                Ok((ok, out, err)) => interpret_auth_output(ok, &out, &err),
                Err(_) => (false, "Could not read gflow auth status.".to_owned()),
            }
        });
        let v = ver_handle.join().unwrap_or(None);
        let a = auth_handle
            .join()
            .unwrap_or_else(|_| (false, "Could not read gflow auth status.".to_owned()));
        (v, a)
    });
    let update_available = match (&version, &latest_version) {
        (Some(cur), Some(lat)) => is_newer_semver(cur, lat),
        _ => false,
    };
    let credits = if authenticated {
        run_capture_bounded(&bin, &["credits", "user"], Duration::from_secs(8))
            .ok()
            .and_then(|(ok, out, _)| {
                let s = out.trim().to_owned();
                (ok && !s.is_empty()).then(|| s.chars().take(120).collect())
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

/// Non-blocking filesystem-only status check used for instant Studio page loads.
pub fn status_fast_local(root: &Path) -> Status {
    let submodule_present = root.join("integrations/gflow-cli/pyproject.toml").is_file();
    let uv_available = find_on_path(&["uv"]).is_some();
    let binary = find_on_path(&["gflow"]);
    let installed = binary.is_some();
    let auth_detail = if installed {
        "Checking local gflow-cli status…".to_owned()
    } else {
        "gflow-cli is not installed yet. Click Install to set up Google Flow.".to_owned()
    };
    Status {
        installed,
        binary_path: binary,
        version: None,
        latest_version: None,
        update_available: false,
        authenticated: false,
        auth_detail,
        credits: None,
        submodule_present,
        uv_available,
    }
}

pub fn status_local(root: &Path, latest_version: Option<String>) -> Status {
    let uv_available = find_on_path(&["uv"]).is_some();
    let binary = find_on_path(&["gflow"]);
    status_with_bin(root, binary, uv_available, latest_version)
}

pub async fn status(root: &Path, check_latest: bool) -> Status {
    let root_owned = root.to_path_buf();
    let local_fut = tokio::task::spawn_blocking(move || status_local(&root_owned, None));
    if check_latest {
        let (local_res, latest) = tokio::join!(local_fut, fetch_latest_release());
        let mut st = local_res.unwrap_or_else(|_| status_fast_local(root));
        apply_latest_tag(&mut st, latest.map(|(t, _)| t));
        st
    } else {
        local_fut.await.unwrap_or_else(|_| status_fast_local(root))
    }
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
    let (ok, _out, err) = run_capture_bounded(uv, &arg_refs, Duration::from_secs(120))?;
    if !ok {
        let msg: String = err.trim().chars().take(240).collect();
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
    let uv = find_on_path(&["uv"]);
    let latest = if uv.is_some() {
        fetch_latest_release().await
    } else {
        None
    };
    let root_owned = root.to_path_buf();
    tokio::task::spawn_blocking(move || {
        install_or_update_with(&root_owned, uv.as_deref(), latest, update)
    })
    .await
    .map_err(|_| NumeraError::runtime())?
}

pub fn login_command() -> &'static str {
    "gflow auth login --browser chrome"
}

pub fn run_login_with(bin: Option<&str>) -> Result<Value> {
    run_login_browser_with(bin, "chrome")
}

pub fn run_login_browser(browser: &str) -> Result<Value> {
    run_login_browser_with(find_program(&["gflow"]).as_deref(), browser)
}

pub fn run_login() -> Result<Value> {
    run_login_browser("chrome")
}

const IMAGE_ASPECTS: &[&str] = &[
    "9:16", "16:9", "1:1", "4:3", "3:4", "8:1", "4:1", "21:9", "3:2", "5:4", "1:8", "1:4", "2:3",
    "4:5",
];
const VIDEO_ASPECTS: &[&str] = &["9:16", "16:9"];
const MAX_PIPE_BYTES: u64 = 1024 * 1024;

/// Map a catalog Flow model ID strictly to a real `gflow-cli 0.125.0` alias.
pub fn validate_request_args(
    model_id: &str,
    mode: &str,
    prompt: &str,
    aspect: Option<&str>,
    duration: Option<u64>,
    resolution: Option<&str>,
) -> Result<(bool, &'static str)> {
    if prompt.trim().is_empty() || prompt.contains('\0') {
        return Err(NumeraError::new(
            "invalid_input",
            "Provide a non-empty prompt for Google Flow.",
        ));
    }
    let lower = model_id.trim().to_ascii_lowercase();
    let is_video = mode.ends_with("-video");
    let alias = if is_video {
        match lower.as_str() {
            "veo-lite" | "veo_3_1_lite" => "veo-lite",
            "veo-3.1-low-priority" | "veo-lp" | "veo-lite-lp" => "veo-lite-lp",
            "omni-1.2-flash" | "omni-1.2" => "omni-1.2-flash",
            "veo-3.1-fast" => {
                return Err(NumeraError::new(
                    "invalid_input",
                    "veo-3.1-fast is retired; select veo-lite instead.",
                ));
            }
            _ => {
                return Err(NumeraError::new(
                    "invalid_input",
                    "This video model has no direct gflow-cli 0.125.0 alias.",
                ));
            }
        }
    } else {
        match lower.as_str() {
            "nano-banana-2" | "nano2" | "nano2.1" => "nano2",
            "nano-banana-2-lite" | "nano2-lite" => "nano2-lite",
            "nano-banana-3" | "nano3" => "nano3",
            _ => {
                return Err(NumeraError::new(
                    "invalid_input",
                    "This image model has no direct gflow-cli 0.125.0 alias.",
                ));
            }
        }
    };
    if let Some(ratio) = aspect {
        let trimmed = ratio.trim();
        let allowed = if is_video {
            VIDEO_ASPECTS
        } else {
            IMAGE_ASPECTS
        };
        if !allowed.contains(&trimmed) {
            return Err(NumeraError::new(
                "invalid_input",
                "Select an aspect ratio supported by Google Flow for this modality.",
            ));
        }
    }
    if let Some(sec) = duration {
        let ok = if alias == "omni-1.2-flash" {
            (3..=15).contains(&sec)
        } else {
            is_video && matches!(sec, 4 | 6 | 8)
        };
        if !ok {
            return Err(NumeraError::new(
                "invalid_input",
                "Duration is outside the supported gflow-cli range for this model.",
            ));
        }
    }
    if let Some(res) = resolution {
        let rlow = res.trim().to_ascii_lowercase();
        let ok = if alias == "omni-1.2-flash" {
            matches!(rlow.as_str(), "360p" | "720p")
        } else if alias == "nano3" {
            matches!(rlow.as_str(), "1k" | "2k")
        } else {
            false
        };
        if !ok {
            return Err(NumeraError::new(
                "invalid_input",
                "Resolution is not supported by this gflow-cli model.",
            ));
        }
    }
    Ok((is_video, alias))
}

/// Build safe, shell-free argv for executing a Google Flow model (including `i2i`/`i2v` refs).
#[allow(clippy::too_many_arguments)]
pub fn build_media_args_with_refs(
    model_id: &str,
    mode: &str,
    prompt: &str,
    out_target: &Path,
    aspect: Option<&str>,
    duration: Option<u64>,
    resolution: Option<&str>,
    refs: &[std::path::PathBuf],
) -> Result<Vec<String>> {
    let (is_video, alias) =
        validate_request_args(model_id, mode, prompt, aspect, duration, resolution)?;
    let out_str = out_target.to_string_lossy().into_owned();
    let mut args = if is_video {
        let is_i2v = mode == "image-to-video";
        if is_i2v && refs.is_empty() {
            return Err(NumeraError::new(
                "invalid_input",
                "Provide an initial frame image for Google Flow image-to-video.",
            ));
        }
        if is_i2v && refs.len() > 2 {
            return Err(NumeraError::new(
                "invalid_input",
                "Google Flow image-to-video accepts at most 2 frames (initial and optional end frame).",
            ));
        }
        let mut v = vec![
            "video".to_owned(),
            if is_i2v { "i2v" } else { "t2v" }.to_owned(),
            prompt.to_owned(),
            "--model".to_owned(),
            alias.to_owned(),
            "--out-file".to_owned(),
            out_str,
            "--json".to_owned(),
        ];
        if is_i2v {
            v.push("-i".to_owned());
            v.push(refs[0].to_string_lossy().into_owned());
            if let Some(end_frame) = refs.get(1) {
                v.push("-e".to_owned());
                v.push(end_frame.to_string_lossy().into_owned());
            }
        }
        if let Some(d) = duration {
            v.push("--duration".to_owned());
            v.push(d.to_string());
        }
        if let Some(res) = resolution {
            v.push("--resolution".to_owned());
            v.push(res.trim().to_ascii_lowercase());
        }
        v
    } else {
        let is_i2i = mode == "image-to-image";
        if is_i2i && refs.is_empty() {
            return Err(NumeraError::new(
                "invalid_input",
                "Provide at least one reference image for Google Flow image-to-image.",
            ));
        }
        let mut v = vec![
            "image".to_owned(),
            if is_i2i { "i2i" } else { "t2i" }.to_owned(),
            prompt.to_owned(),
            "--model".to_owned(),
            alias.to_owned(),
            "--out".to_owned(),
            out_str,
            "--json".to_owned(),
        ];
        if is_i2i {
            for r in refs {
                v.push("--ref".to_owned());
                v.push(r.to_string_lossy().into_owned());
            }
        }
        if let Some(res) = resolution {
            v.push("--resolution".to_owned());
            v.push(res.trim().to_ascii_lowercase());
        }
        v
    };
    if let Some(ratio) = aspect {
        args.push("--aspect".to_owned());
        args.push(ratio.trim().to_owned());
    }
    Ok(args)
}

/// Build safe, shell-free argv for executing a text-only Google Flow model through `gflow-cli`.
pub fn build_media_args(
    model_id: &str,
    mode: &str,
    prompt: &str,
    out_file: &Path,
    aspect: Option<&str>,
) -> Result<Vec<String>> {
    build_media_args_with_refs(model_id, mode, prompt, out_file, aspect, None, None, &[])
}

fn drain_bounded<R: std::io::Read + Send + 'static>(
    pipe: Option<R>,
) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut r) = pipe {
            let mut chunk = [0u8; 8192];
            while let Ok(n) = r.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                if (buf.len() as u64) < MAX_PIPE_BYTES {
                    let room = (MAX_PIPE_BYTES as usize).saturating_sub(buf.len());
                    buf.extend_from_slice(&chunk[..n.min(room)]);
                }
                // Continue draining to EOF so verbose children never hit broken-pipe.
            }
        }
        buf
    })
}

// gflow-cli 0.125.0 reports a post-submit transport timeout as a structured
// reconciliation request. Ordinary transport timeouts may be retried upstream,
// so neither a process exit code nor diagnostic text alone proves ambiguity.
fn requires_media_reconciliation(args: &[String], code: i32, stdout: &str) -> bool {
    if !matches!(code, 9 | 44) || args.len() < 8 {
        return false;
    }
    let output_flag = match (args[0].as_str(), args[1].as_str()) {
        ("image", "t2i" | "i2i") => "--out",
        ("video", "t2v" | "i2v") => "--out-file",
        _ => return false,
    };
    if args[3] != "--model" || args[5] != output_flag || args[7] != "--json" {
        return false;
    }
    let Ok(report) = serde_json::from_str::<Value>(stdout) else {
        return false;
    };
    let error = &report["error"];
    report["status"] == "fail"
        && error["type"] == "https://gflow-cli.dev/errors/transport-timeout"
        && error["class"] == "TransportTimeoutError"
        && error["exit_code"].as_i64() == Some(i64::from(code))
        && error["exit_code_legacy"].as_i64() == Some(9)
        && error["retryable"].as_bool() == Some(false)
        && matches!(error["charged"].as_str(), Some("maybe" | "yes"))
        && error["next_action"] == "reconcile"
}

/// Run `gflow` with explicit argv, concurrent bounded pipe readers, timeout, cancellation, and redaction.
pub fn run_media_with_cancel(
    bin: Option<&str>,
    args: &[String],
    timeout: Duration,
    cancel: Option<&tokio_util::sync::CancellationToken>,
) -> Result<Value> {
    let Some(bin) = bin else {
        return Err(NumeraError::new(
            "setup_required",
            "Optional gflow-cli is not installed. Run `Numera-Gen gflow install` first.",
        ));
    };
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut owned = crate::devtools::Owned::spawn(&mut cmd).map_err(|_| {
        NumeraError::new(
            "setup_required",
            "Could not launch optional `gflow` CLI. Verify it is installed and on PATH.",
        )
    })?;
    let pipes = owned.pipes().map_err(|_| NumeraError::runtime())?;
    let out_handle = drain_bounded(Some(pipes.stdout));
    let err_handle = drain_bounded(Some(pipes.stderr));
    let start = std::time::Instant::now();
    let code = loop {
        if cancel.is_some_and(tokio_util::sync::CancellationToken::is_cancelled) {
            let _ = owned.stop(std::time::Instant::now() + Duration::from_secs(2));
            let _ = out_handle.join();
            let _ = err_handle.join();
            return Err(NumeraError::new(
                "cancelled",
                "Google Flow CLI run was cancelled.",
            ));
        }
        if owned.exited().map_err(|_| NumeraError::runtime())? {
            break owned
                .stop(std::time::Instant::now() + Duration::from_secs(2))
                .unwrap_or(1);
        }
        if start.elapsed() >= timeout {
            let _ = owned.stop(std::time::Instant::now() + Duration::from_secs(2));
            let _ = out_handle.join();
            let _ = err_handle.join();
            return Err(NumeraError::new(
                "timeout",
                "Google Flow CLI timed out before finishing.",
            ));
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    let out_bytes = out_handle.join().unwrap_or_default();
    let err_bytes = err_handle.join().unwrap_or_default();
    let stdout = String::from_utf8_lossy(&out_bytes).trim().to_owned();
    let stderr = String::from_utf8_lossy(&err_bytes).trim().to_owned();
    let combined_low = format!("{stdout} {stderr}").to_ascii_lowercase();
    if code != 0 {
        if requires_media_reconciliation(args, code, &stdout) {
            let mut error = NumeraError::new(
                "outcome_unknown",
                "Google Flow submission outcome is unknown; the original request may have been charged.",
            )
            .stage("network");
            error.next_action =
                "Inspect the original Flow project and credits. Do not resubmit.".into();
            return Err(error);
        }
        if combined_low.contains("not authenticated")
            || combined_low.contains("not logged in")
            || combined_low.contains("no profiles found")
        {
            return Err(NumeraError::new(
                "auth_required",
                "Sign in to Google Flow first with `Numera-Gen gflow login`.",
            ));
        }
        let raw_detail: String = if stderr.is_empty() {
            stdout.chars().take(240).collect()
        } else {
            stderr.chars().take(240).collect()
        };
        let redacted = crate::logging::redact_text(&raw_detail);
        return Err(NumeraError::new(
            "upstream_error",
            &format!("Google Flow CLI failed: {redacted}"),
        ));
    }
    Ok(serde_json::from_str::<Value>(&stdout)
        .unwrap_or_else(|_| json!({"ok": true, "stdout": crate::logging::redact_text(&stdout)})))
}

/// Run `gflow` with explicit argv and a strict wall-clock timeout (no shell interpolation).
pub fn run_media_with(bin: Option<&str>, args: &[String], timeout: Duration) -> Result<Value> {
    run_media_with_cancel(bin, args, timeout, None)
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
#[path = "gflow_tests.rs"]
mod tests;
