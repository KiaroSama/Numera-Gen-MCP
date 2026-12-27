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
#[path = "gflow_tests.rs"]
mod tests;
