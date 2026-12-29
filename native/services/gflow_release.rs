//! Cached latest-release discovery and allowlisted browser login helpers for `gflow-cli`.
use super::gflow::{LATEST_RELEASE_API, Status, is_newer_semver, parse_release_json};
use crate::error::{NumeraError, Result};
use serde_json::{Value, json};
use std::{
    process::Command,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

pub const LATEST_RELEASE_PAGE: &str = "https://github.com/ffroliva/gflow-cli/releases/latest";
const RELEASE_CACHE_TTL: Duration = Duration::from_secs(300);

#[derive(Default)]
struct ReleaseCache {
    fetched_at: Option<Instant>,
    etag: Option<String>,
    value: Option<(String, Option<String>)>,
}

fn release_cache() -> &'static Mutex<ReleaseCache> {
    static CACHE: OnceLock<Mutex<ReleaseCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(ReleaseCache::default()))
}

pub fn normalize_login_browser(raw: Option<&str>) -> &'static str {
    match raw
        .map(str::trim)
        .unwrap_or("chrome")
        .to_ascii_lowercase()
        .as_str()
    {
        "edge" | "msedge" => "edge",
        "firefox" => "firefox",
        "chromium" => "chromium",
        _ => "chrome",
    }
}

pub async fn fetch_latest_release_from(url: &str) -> Option<(String, Option<String>)> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(4))
        .user_agent(concat!("Numera-Gen-MCP/", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()?;
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body: Value = resp.json().await.ok()?;
    parse_release_json(&body)
}

async fn fetch_latest_release_redirect() -> Option<(String, Option<String>)> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(3))
        .user_agent(concat!("Numera-Gen-MCP/", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()?;
    let resp = client.head(LATEST_RELEASE_PAGE).send().await.ok()?;
    let loc = resp
        .headers()
        .get(reqwest::header::LOCATION)?
        .to_str()
        .ok()?;
    let tag = loc.rsplit("/tag/").next()?.trim_start_matches('v').trim();
    if tag.is_empty() || !tag.bytes().next().is_some_and(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((tag.to_owned(), None))
}

pub async fn fetch_latest_release() -> Option<(String, Option<String>)> {
    let (cached_val, cached_etag) = {
        let guard = release_cache().lock().ok()?;
        if let Some(at) = guard.fetched_at
            && at.elapsed() < RELEASE_CACHE_TTL
            && guard.value.is_some()
        {
            return guard.value.clone();
        }
        (guard.value.clone(), guard.etag.clone())
    };
    let mut fresh: Option<(String, Option<String>)> = None;
    let mut new_etag: Option<String> = cached_etag.clone();
    if let Ok(client) = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(4))
        .user_agent(concat!("Numera-Gen-MCP/", env!("CARGO_PKG_VERSION")))
        .build()
    {
        let mut req = client.get(LATEST_RELEASE_API);
        if let Some(ref etag) = cached_etag {
            req = req.header(reqwest::header::IF_NONE_MATCH, etag);
        }
        if let Ok(resp) = req.send().await {
            if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
                fresh = cached_val.clone();
            } else if resp.status().is_success() {
                new_etag = resp
                    .headers()
                    .get(reqwest::header::ETAG)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_owned);
                if let Ok(body) = resp.json::<Value>().await {
                    fresh = parse_release_json(&body);
                }
            }
        }
    }
    if fresh.is_none() {
        fresh = fetch_latest_release_redirect().await;
    }
    let result = fresh.or(cached_val);
    if let Ok(mut guard) = release_cache().lock() {
        guard.fetched_at = Some(Instant::now());
        guard.etag = new_etag;
        guard.value = result.clone();
    }
    result
}

pub fn apply_latest_tag(status: &mut Status, tag: Option<String>) {
    status.update_available = match (&status.version, &tag) {
        (Some(cur), Some(lat)) => is_newer_semver(cur, lat),
        _ => false,
    };
    status.latest_version = tag;
}

pub fn run_login_browser_with(bin: Option<&str>, browser: &str) -> Result<Value> {
    let browser = normalize_login_browser(Some(browser));
    let Some(bin) = bin else {
        return Err(NumeraError::new(
            "setup_required",
            "gflow-cli is not installed yet. Install it first to sign in to Google Flow.",
        ));
    };
    let status = Command::new(bin)
        .args(["auth", "login", "--browser", browser])
        .status()
        .map_err(|_| NumeraError::runtime())?;
    Ok(json!({
        "command": format!("gflow auth login --browser {browser}"),
        "browser": browser,
        "ok": status.success(),
        "exit_code": status.code()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_browser_and_apply_latest_cover_all_branches() {
        assert_eq!(normalize_login_browser(None), "chrome");
        assert_eq!(normalize_login_browser(Some("EDGE")), "edge");
        assert_eq!(normalize_login_browser(Some("msedge")), "edge");
        assert_eq!(normalize_login_browser(Some("firefox")), "firefox");
        assert_eq!(normalize_login_browser(Some("chromium")), "chromium");
        assert_eq!(normalize_login_browser(Some("safari")), "chrome");
        assert!(run_login_browser_with(None, "chrome").is_err());

        let mut st = Status {
            installed: true,
            binary_path: Some("gflow".into()),
            version: Some("0.123.0".into()),
            latest_version: None,
            update_available: false,
            authenticated: false,
            auth_detail: String::new(),
            credits: None,
            submodule_present: true,
            uv_available: true,
        };
        apply_latest_tag(&mut st, Some("0.124.0".into()));
        assert!(st.update_available);
        assert_eq!(st.latest_version.as_deref(), Some("0.124.0"));
        apply_latest_tag(&mut st, Some("0.122.0".into()));
        assert!(!st.update_available);
        apply_latest_tag(&mut st, None);
        assert!(!st.update_available);
        assert!(st.latest_version.is_none());
    }
}
