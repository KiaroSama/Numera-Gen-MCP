//! Local Studio HTTP server hosting the embedded Next.js static export (`web_bundle.zip`)
//! and same-origin JSON/SSE APIs protected by a one-time entry link, session cookie, and CSRF token.
mod api;
mod api_create;
mod api_create_jobs;
mod api_jobs;
mod api_providers;
pub(crate) mod icons;
#[cfg(test)]
mod mod_tests;
mod shell;
mod web_assets;

use crate::{
    error::{NumeraError, Result},
    mcp::application::Application,
    router::catalog::invalid,
};
use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    Method, Request, Response, StatusCode,
    body::{Bytes, Incoming},
    header::{self, HeaderValue},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    convert::Infallible,
    net::Ipv4Addr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use subtle::ConstantTimeEq;
use tokio::{net::TcpListener, task::JoinSet};
use uuid::Uuid;

type Reply = Response<Full<Bytes>>;
const FONT_CSS: &str = include_str!("font.css");
const GFLOW_CACHE_TTL: Duration = Duration::from_secs(60);
const MAX_JSON_BODY: usize = 4 * 1024 * 1024;
const CSP_HEADER: &str = "default-src 'none'; script-src 'self'; connect-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self' data:; img-src 'self' https: data: blob:; media-src 'self' blob:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'";

fn asset_etag(tag: &str, len: usize) -> String {
    format!("\"{tag}-{}-{len}\"", crate::build_identity::VERSION)
}

fn if_none_matches(req: &Request<Incoming>, etag: &str) -> bool {
    req.headers()
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v == etag || v == "*")
}

fn cached_static(
    req: &Request<Incoming>,
    mime: &str,
    bytes: &'static [u8],
    tag: &str,
    cache_control: &str,
) -> Result<Reply> {
    let etag = asset_etag(tag, bytes.len());
    let mut resp = if if_none_matches(req, &etag) {
        empty(StatusCode::NOT_MODIFIED)
    } else {
        binary(mime, Bytes::from_static(bytes))?
    };
    insert(&mut resp, header::CACHE_CONTROL, cache_control)?;
    insert(&mut resp, header::ETAG, &etag)?;
    Ok(resp)
}

fn token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

fn same(left: &str, right: &str) -> bool {
    left.as_bytes().ct_eq(right.as_bytes()).into()
}

fn query_map(raw: &str) -> BTreeMap<String, String> {
    url::form_urlencoded::parse(raw.as_bytes())
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

async fn read_json_body(req: Request<Incoming>) -> Result<Value> {
    let bytes = Limited::new(req.into_body(), MAX_JSON_BODY)
        .collect()
        .await
        .map_err(|_| invalid("Request body is too large or could not be read."))?
        .to_bytes();
    if bytes.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice(&bytes).map_err(|_| invalid("Request body must be valid JSON."))
}

pub struct Studio {
    app: Arc<Application>,
    host: String,
    localhost: String,
    prefix: String,
    open: String,
    entered: AtomicBool,
    cookie: String,
    csrf: String,
    plan_tickets: Mutex<HashMap<Uuid, api_create::PlanTicket>>,
    uploads: tokio::sync::Semaphore,
    gflow_cache: Arc<Mutex<Option<(std::time::Instant, crate::services::gflow::Status)>>>,
    gflow_warming: Arc<AtomicBool>,
}

impl Studio {
    pub fn new(app: Arc<Application>, port: u16) -> Result<Self> {
        if port == 0 {
            return Err(invalid("Choose a local port."));
        }
        Ok(Self {
            app,
            host: format!("127.0.0.1:{port}"),
            localhost: format!("localhost:{port}"),
            prefix: format!("/desk/{}/", Uuid::new_v4().simple()),
            open: format!("/open/{}", token()),
            entered: AtomicBool::new(false),
            cookie: format!("numera_{port}={}", token()),
            csrf: token(),
            plan_tickets: Mutex::new(HashMap::new()),
            uploads: tokio::sync::Semaphore::new(4),
            gflow_cache: Arc::new(Mutex::new(None)),
            gflow_warming: Arc::new(AtomicBool::new(false)),
        })
    }

    pub(super) fn store_gflow_status(&self, st: crate::services::gflow::Status) {
        if let Ok(mut guard) = self.gflow_cache.lock() {
            *guard = Some((std::time::Instant::now(), st));
        }
    }

    pub(super) fn cached_or_fast_gflow_status(
        &self,
        root: &std::path::Path,
    ) -> crate::services::gflow::Status {
        let now = std::time::Instant::now();
        if let Ok(guard) = self.gflow_cache.lock()
            && let Some((ts, ref st)) = *guard
            && now.duration_since(ts) < GFLOW_CACHE_TTL
        {
            return st.clone();
        }
        let fast = crate::services::gflow::status_fast_local(root);
        if fast.installed
            && self
                .gflow_warming
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            let cache = self.gflow_cache.clone();
            let warming = self.gflow_warming.clone();
            let root_owned = root.to_path_buf();
            tokio::spawn(async move {
                let st = crate::services::gflow::status(&root_owned, false).await;
                if let Ok(mut guard) = cache.lock() {
                    *guard = Some((std::time::Instant::now(), st));
                }
                warming.store(false, Ordering::Release);
            });
        }
        fast
    }

    pub(super) async fn local_or_cached_gflow_status(
        &self,
        root: &std::path::Path,
    ) -> crate::services::gflow::Status {
        let now = std::time::Instant::now();
        if let Ok(guard) = self.gflow_cache.lock()
            && let Some((ts, ref st)) = *guard
            && now.duration_since(ts) < GFLOW_CACHE_TTL
        {
            return st.clone();
        }
        let st = crate::services::gflow::status(root, false).await;
        self.store_gflow_status(st.clone());
        st
    }

    fn host_matches(&self, value: &str) -> bool {
        value == self.host || value == self.localhost
    }

    fn origin_matches(&self, value: &str, host: &str) -> bool {
        self.host_matches(host) && value == format!("http://{host}")
    }

    fn is_prefetch(headers: &hyper::HeaderMap) -> bool {
        headers
            .get("sec-purpose")
            .or_else(|| headers.get("purpose"))
            .or_else(|| headers.get("x-purpose"))
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| {
                let lower = v.to_ascii_lowercase();
                lower.contains("prefetch")
                    || lower.contains("preview")
                    || lower.contains("prerender")
            })
    }

    pub fn entry(&self) -> String {
        format!("http://{}{}", self.host, self.open)
    }

    fn authorized(&self, req: &Request<Incoming>) -> bool {
        req.headers()
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|line| line.split(';'))
            .any(|v| same(v.trim(), &self.cookie))
    }

    fn write_authorized(&self, req: &Request<Incoming>) -> bool {
        let headers = req.headers();
        // Each security-sensitive header has one unambiguous value. The
        // Origin must match the actual Host, not merely another local alias.
        let origin_ok = headers.get_all(header::ORIGIN).iter().count() == 1
            && headers
                .get(header::ORIGIN)
                .and_then(|v| v.to_str().ok())
                .zip(headers.get(header::HOST).and_then(|v| v.to_str().ok()))
                .is_some_and(|(origin, host)| self.origin_matches(origin, host));
        let fetch_ok = headers.get_all("sec-fetch-site").iter().count() <= 1
            && headers
                .get("sec-fetch-site")
                .is_none_or(|v| v == "same-origin");
        let csrf_ok = headers.get_all("x-numera-csrf").iter().count() == 1
            && headers
                .get("x-numera-csrf")
                .and_then(|v| v.to_str().ok())
                .is_some_and(|t| same(t, &self.csrf));
        origin_ok && fetch_ok && csrf_ok
    }

    fn file(&self, id: &str, save: bool, range: Option<&str>) -> Result<Reply> {
        if Uuid::parse_str(id).is_err() {
            return Err(invalid("Use an output ID from your library."));
        }
        let (meta, bytes) = self.app.original_media(id)?;
        let mime = meta["mime_type"]
            .as_str()
            .ok_or_else(NumeraError::storage)?;
        let ext = match mime {
            "image/png" => "png",
            "image/jpeg" => "jpg",
            "image/webp" => "webp",
            "image/gif" => "gif",
            "audio/wav" => "wav",
            "audio/mpeg" => "mp3",
            "audio/flac" => "flac",
            "audio/ogg" => "opus",
            "video/mp4" => "mp4",
            "model/gltf-binary" => "glb",
            _ => return Err(invalid("Unsupported original file type.")),
        };
        let bytes = Bytes::from(bytes);
        let total = bytes.len();
        let mut reply = if let Some(range) = range {
            let Some((a, b)) = span(range, total) else {
                let mut response = empty(StatusCode::RANGE_NOT_SATISFIABLE);
                insert(
                    &mut response,
                    header::CONTENT_RANGE,
                    &format!("bytes */{total}"),
                )?;
                return Ok(response);
            };
            let mut response = binary(mime, bytes.slice(a..=b))?;
            *response.status_mut() = StatusCode::PARTIAL_CONTENT;
            insert(
                &mut response,
                header::CONTENT_RANGE,
                &format!("bytes {a}-{b}/{total}"),
            )?;
            response
        } else {
            binary(mime, bytes)?
        };
        insert(&mut reply, header::ACCEPT_RANGES, "bytes")?;
        if save || ext == "glb" {
            insert(
                &mut reply,
                header::CONTENT_DISPOSITION,
                &format!("attachment; filename=\"{id}.{ext}\""),
            )?;
        }
        Ok(reply)
    }

    async fn handle_api_get(
        &self,
        sub: &str,
        params: &BTreeMap<String, String>,
        accept: &str,
        theme: &str,
    ) -> Result<Reply> {
        if let Some(id) = sub.strip_prefix("previews/") {
            return self.api_preview_asset(id);
        }
        if let Some(rest) = sub.strip_prefix("jobs/")
            && let Some(id) = rest.strip_suffix("/events")
        {
            let wants_sse = accept.contains("text/event-stream");
            return self.api_job_events(id, params, wants_sse).await;
        }
        if sub == "preview-coverage" {
            return self.api_preview_coverage();
        }
        if sub == "usage/export" {
            let csv = self.api_usage_csv(params).await?;
            let mut r = binary("text/csv; charset=utf-8", Bytes::from(csv))?;
            insert(
                &mut r,
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"numera-usage.csv\"",
            )?;
            return Ok(r);
        }
        let val = match sub {
            "bootstrap" => self.api_bootstrap(theme).await?,
            "providers" => self.api_providers(params).await?,
            s if s.starts_with("providers/") => {
                self.api_provider_detail(&s["providers/".len()..]).await?
            }
            "models" => self.api_models(params).await?,
            "connections" => self.api_connections().await?,
            "library" => self.api_library_list(params).await?,
            s if s.starts_with("library/") => {
                self.api_library_detail(&s["library/".len()..]).await?
            }
            "usage" => self.api_usage(params).await?,
            "jobs" => self.api_jobs_list(params).await?,
            s if s.starts_with("jobs/") => {
                let id = &s["jobs/".len()..];
                // A refresh can contact a provider or recover retained outputs.
                // Keep GET read-only; the authenticated POST /refresh owns that action.
                if params.get("refresh").map(String::as_str) == Some("true") {
                    return Err(invalid("Use the protected POST job refresh endpoint."));
                }
                self.api_job_detail(id, false).await?
            }
            "handoff" => self.api_handoff(params).await?,
            "storage" => self.api_storage().await?,
            "tools" => self.api_tools().await?,
            "help" => self.api_help().await?,
            "relay" => self.api_relay_status().await?,
            _ => return Ok(empty(StatusCode::NOT_FOUND)),
        };
        json_reply(StatusCode::OK, &val)
    }

    async fn handle_api_post(&self, sub: &str, body: &Value) -> Result<Reply> {
        let mut set_theme: Option<&'static str> = None;
        let val = match sub {
            "create/discard" => self.api_create_discard(body)?,
            "create/plan" => self.api_create_plan(body).await?,
            "create/submit" => self.api_create_submit(body).await?,
            "create/batch/plan" => self.api_create_batch_plan(body).await?,
            "create/batch/submit" => self.api_create_batch_submit(body).await?,
            "models/test" => self.api_models_test(body).await?,
            "connections" => self.api_connections_save(body).await?,
            "providers/flow/action" => self.api_flow_action(body).await?,
            "storage/cleanup" => self.api_storage_cleanup().await?,
            "usage/budget" => self.api_usage_save_budget(body).await?,
            "relay" => self.api_relay_save(body).await?,
            "theme" => {
                let t = if body["theme"].as_str() == Some("light") {
                    "light"
                } else {
                    "dark"
                };
                set_theme = Some(t);
                json!({ "theme": t })
            }
            s if s.starts_with("jobs/") && s.ends_with("/refresh") => {
                let id = &s["jobs/".len()..s.len() - "/refresh".len()];
                self.api_job_detail(id, true).await?
            }
            s if s.starts_with("jobs/") && s.ends_with("/cancel") => {
                let id = &s["jobs/".len()..s.len() - "/cancel".len()];
                self.api_job_cancel(id).await?
            }
            _ => return Ok(empty(StatusCode::NOT_FOUND)),
        };
        let mut r = json_reply(StatusCode::OK, &val)?;
        if let Some(t) = set_theme {
            insert(
                &mut r,
                header::SET_COOKIE,
                &format!(
                    "numera_theme={t}; Path={}; HttpOnly; SameSite=Strict",
                    self.prefix
                ),
            )?;
        }
        Ok(r)
    }

    async fn handle(&self, req: Request<Incoming>) -> Result<Reply> {
        let headers = req.headers();
        let single = |name| {
            let mut items = headers.get_all(name).iter();
            let first = items.next()?.to_str().ok()?;
            items.next().is_none().then_some(first)
        };
        let path = req.uri().path();
        if !single(header::HOST).is_some_and(|h| self.host_matches(h))
            || req.uri().authority().is_some()
        {
            return Ok(forbidden());
        }
        if same(path, &self.open) && (req.method() == Method::HEAD || Self::is_prefetch(headers)) {
            return Ok(empty(StatusCode::NO_CONTENT));
        }
        if req.method() == Method::GET && same(path, &self.open) && req.uri().query().is_none() {
            self.entered.store(true, Ordering::Release);
            let mut reply = empty(StatusCode::SEE_OTHER);
            insert(
                &mut reply,
                header::LOCATION,
                &format!("{}home", self.prefix),
            )?;
            insert(
                &mut reply,
                header::SET_COOKIE,
                &format!(
                    "{}; Path={}; HttpOnly; SameSite=Strict",
                    self.cookie, self.prefix
                ),
            )?;
            return Ok(reply);
        }
        if req.method() == Method::GET
            && self.authorized(&req)
            && (path == "/" || path == self.prefix.trim_end_matches('/'))
        {
            let mut reply = empty(StatusCode::SEE_OTHER);
            insert(
                &mut reply,
                header::LOCATION,
                &format!("{}home", self.prefix),
            )?;
            return Ok(reply);
        }
        let Some(route) = path.strip_prefix(&self.prefix) else {
            return Ok(forbidden_html(req.method() == Method::GET));
        };
        if !self.authorized(&req) {
            return Ok(forbidden_html(req.method() == Method::GET));
        }
        let params = query_map(req.uri().query().unwrap_or_default());
        let active_theme = req
            .headers()
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|line| line.split(';'))
            .find_map(|pair| pair.trim().strip_prefix("numera_theme="))
            .map(|v| if v == "light" { "light" } else { "dark" })
            .unwrap_or("dark");
        let accept = single(header::ACCEPT).unwrap_or("").to_owned();

        match *req.method() {
            Method::GET => {
                if let Some(sub) = route.strip_prefix("api/") {
                    return self
                        .handle_api_get(sub, &params, &accept, active_theme)
                        .await;
                }
                match route {
                    "ping" => binary(
                        "application/json; charset=utf-8",
                        Bytes::from_static(b"{\"ok\":true}"),
                    ),
                    "font.css" => cached_static(
                        &req,
                        "text/css; charset=utf-8",
                        FONT_CSS.as_bytes(),
                        "fonts",
                        "private, max-age=86400, immutable",
                    ),
                    "logo.png" => cached_static(
                        &req,
                        "image/png",
                        include_bytes!("../../docs/assets/logo-hero.png"),
                        "logo-hero",
                        "private, max-age=86400, immutable",
                    ),
                    r if r.starts_with("provider-icon/")
                        && (r.ends_with(".svg") || r.ends_with(".png")) =>
                    {
                        let filename = &r["provider-icon/".len()..];
                        if filename.is_empty()
                            || filename.contains('/')
                            || !filename.bytes().all(|b| {
                                b.is_ascii_lowercase()
                                    || b.is_ascii_digit()
                                    || b == b'-'
                                    || b == b'.'
                            })
                        {
                            return Ok(empty(StatusCode::NOT_FOUND));
                        }
                        match icons::asset_by_filename(filename) {
                            Some(asset) => {
                                let mut resp =
                                    binary(asset.content_type, Bytes::from_static(asset.bytes))?;
                                insert(
                                    &mut resp,
                                    header::CACHE_CONTROL,
                                    "public, max-age=86400, immutable",
                                )?;
                                insert(
                                    &mut resp,
                                    header::ETAG,
                                    &format!("\"{}\"", icons::asset_version(asset.filename)),
                                )?;
                                Ok(resp)
                            }
                            None => Ok(empty(StatusCode::NOT_FOUND)),
                        }
                    }
                    "thumbnail" => {
                        use base64::{Engine, engine::general_purpose::STANDARD};
                        let id = params
                            .get("id")
                            .map(String::as_str)
                            .ok_or_else(|| invalid("Select a valid output ID."))?;
                        if Uuid::parse_str(id).is_err() {
                            return Err(invalid("Select a valid output ID."));
                        }
                        let preview = self.app.preview(id)?;
                        let bytes = STANDARD
                            .decode(preview["data"].as_str().ok_or_else(NumeraError::runtime)?)
                            .map_err(|_| NumeraError::runtime())?;
                        binary("image/png", Bytes::from(bytes))
                    }
                    "original" | "download" => {
                        let id = params.get("id").map(String::as_str).unwrap_or("");
                        self.file(id, route == "download", single(header::RANGE))
                    }
                    r if r.starts_with("_next/") || r.starts_with("__next.") => {
                        match web_assets::get_asset(r) {
                            Some(asset) => {
                                let (body, etag, cc) =
                                    web_assets::render_asset(asset, &self.prefix);
                                let mut resp = if if_none_matches(&req, &etag) {
                                    empty(StatusCode::NOT_MODIFIED)
                                } else {
                                    binary(asset.mime, body)?
                                };
                                insert(&mut resp, header::CACHE_CONTROL, cc)?;
                                insert(&mut resp, header::ETAG, &etag)?;
                                Ok(resp)
                            }
                            None => Ok(empty(StatusCode::NOT_FOUND)),
                        }
                    }
                    _ => match web_assets::render_index_html(&self.prefix, active_theme) {
                        Some(bytes) => binary("text/html; charset=utf-8", Bytes::from(bytes)),
                        None => Ok(empty(StatusCode::INTERNAL_SERVER_ERROR)),
                    },
                }
            }
            Method::POST if route.starts_with("api/") => {
                if !self.write_authorized(&req) {
                    return Ok(forbidden());
                }
                let _permit = self.uploads.try_acquire().map_err(|_| {
                    invalid(
                        "Studio is handling other requests. Check your jobs before trying again.",
                    )
                })?;
                let sub = route["api/".len()..].to_owned();
                let body = read_json_body(req).await?;
                self.handle_api_post(&sub, &body).await
            }
            Method::DELETE if route.starts_with("api/library/") => {
                if !self.write_authorized(&req) {
                    return Ok(forbidden());
                }
                let id = &route["api/library/".len()..];
                let val = self.api_library_delete(id).await?;
                json_reply(StatusCode::OK, &val)
            }
            _ => Ok(empty(StatusCode::METHOD_NOT_ALLOWED)),
        }
    }

    async fn respond(
        self: Arc<Self>,
        req: Request<Incoming>,
    ) -> std::result::Result<Reply, Infallible> {
        let wants_json = req.uri().path().contains("/api/");
        let mut response = match Box::pin(self.handle(req)).await {
            Ok(r) => r,
            Err(error) => {
                self.app.logger.log(
                    "WARNING",
                    "studio",
                    "Studio request rejected.",
                    crate::compat::value::json!({"code":error.code,"stage":error.stage}),
                );
                if wants_json {
                    let body = json!({
                        "error": {
                            "code": error.code,
                            "message": error.message,
                            "stage": error.stage,
                        }
                    });
                    json_reply(StatusCode::BAD_REQUEST, &body)
                        .unwrap_or_else(|_| empty(StatusCode::BAD_REQUEST))
                } else {
                    let mut r = page_html(shell::error(&error));
                    *r.status_mut() = StatusCode::BAD_REQUEST;
                    r
                }
            }
        };
        let h = response.headers_mut();
        if !h.contains_key(header::CACHE_CONTROL) {
            h.insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("private, no-store"),
            );
        }
        h.insert(
            header::REFERRER_POLICY,
            HeaderValue::from_static("same-origin"),
        );
        h.insert(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        );
        h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
        h.insert(
            "cross-origin-resource-policy",
            HeaderValue::from_static("same-origin"),
        );
        h.insert(
            "cross-origin-opener-policy",
            HeaderValue::from_static("same-origin"),
        );
        h.insert(
            "permissions-policy",
            HeaderValue::from_static("camera=(), microphone=(), geolocation=()"),
        );
        h.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(CSP_HEADER),
        );
        Ok(response)
    }

    pub async fn serve(self, listener: TcpListener) -> Result<()> {
        let address = listener.local_addr().map_err(|_| NumeraError::runtime())?;
        if address.ip() != Ipv4Addr::LOCALHOST || address.to_string() != self.host {
            return Err(invalid("Studio requires a matching loopback listener."));
        }
        let stop = self.app.stop.clone();
        let studio = Arc::new(self);
        let mut tasks = JoinSet::new();
        studio.app.logger.log(
            "INFO",
            "studio",
            "Studio is listening on loopback.",
            crate::compat::value::json!({"port":address.port()}),
        );
        let result = loop {
            tokio::select! {
                _ = stop.cancelled() => break Ok(()),
                done = tasks.join_next(), if !tasks.is_empty() => {
                    if done.is_some_and(|r| r.is_err()) {
                        break Err(NumeraError::runtime());
                    }
                }
                socket = listener.accept() => {
                    while tasks.try_join_next().is_some() {}
                    let Ok((socket, peer)) = socket else { break Err(NumeraError::runtime()); };
                    if !peer.ip().is_loopback() || tasks.len() >= 128 {
                        continue;
                    }
                    let state = studio.clone();
                    let close = stop.clone();
                    tasks.spawn(async move {
                        let handler = service_fn(move |request| state.clone().respond(request));
                        let mut builder = http1::Builder::new();
                        builder
                            .timer(TokioTimer::new())
                            .header_read_timeout(Duration::from_secs(15))
                            .max_buf_size(65536);
                        let future = builder.serve_connection(TokioIo::new(socket), handler);
                        tokio::pin!(future);
                        tokio::select! {
                            _ = future.as_mut() => {},
                            _ = close.cancelled() => {
                                future.as_mut().graceful_shutdown();
                                let _ = tokio::time::timeout(Duration::from_secs(6), future).await;
                            }
                        }
                    });
                }
            }
        };
        studio.app.shutdown();
        if tokio::time::timeout(Duration::from_secs(8), async {
            while tasks.join_next().await.is_some() {}
        })
        .await
        .is_err()
        {
            tasks.shutdown().await;
        }
        result
    }
}

fn span(range: &str, total: usize) -> Option<(usize, usize)> {
    let raw = range.strip_prefix("bytes=")?;
    let (a, b) = raw.split_once('-')?;
    if a.is_empty() || total == 0 {
        return None;
    }
    let start = a.parse::<usize>().ok()?;
    let end = if b.is_empty() {
        total - 1
    } else {
        b.parse::<usize>().ok()?.min(total - 1)
    };
    (start <= end).then_some((start, end))
}

fn insert(r: &mut Reply, k: header::HeaderName, v: &str) -> Result<()> {
    let value = HeaderValue::from_str(v).map_err(|_| NumeraError::runtime())?;
    r.headers_mut().insert(k, value);
    Ok(())
}

fn empty(code: StatusCode) -> Reply {
    let mut r = Response::new(Full::new(Bytes::new()));
    *r.status_mut() = code;
    r
}

fn forbidden() -> Reply {
    empty(StatusCode::FORBIDDEN)
}

fn forbidden_html(wants_html: bool) -> Reply {
    if !wants_html {
        return forbidden();
    }
    let html = "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Open Studio Link</title></head><body><main><h1>Open the link printed by Numera Gen</h1><p>Open the one-time entry link printed when Studio started. Restart Studio if you need a new link.</p></main></body></html>";
    let mut r = Response::new(Full::new(Bytes::from_static(html.as_bytes())));
    *r.status_mut() = StatusCode::FORBIDDEN;
    r.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    r
}

fn page_html(html: String) -> Reply {
    let mut r = Response::new(Full::new(Bytes::from(html)));
    r.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    r
}

fn json_reply(code: StatusCode, value: &Value) -> Result<Reply> {
    let bytes = serde_json::to_vec(value).map_err(|_| NumeraError::runtime())?;
    let mut r = binary("application/json; charset=utf-8", Bytes::from(bytes))?;
    *r.status_mut() = code;
    Ok(r)
}

fn binary(mime: &str, bytes: Bytes) -> Result<Reply> {
    let mut r = Response::new(Full::new(bytes));
    insert(&mut r, header::CONTENT_TYPE, mime)?;
    Ok(r)
}
