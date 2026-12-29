//! Local Studio. The CLI prints a single-use entry link. Every other route needs the
//! session cookie, and every write needs the same origin and a separate form token.
mod actions;
mod actions_ext;
mod compose;
mod compose_controls;
mod dashboard;
mod forms;
mod gallery;
mod help;
pub(crate) mod icons;
mod pages;
mod providers;
mod relay;
mod settings;
mod shell;
mod usage;

tokio::task_local! {
    pub(super) static THEME: &'static str;
    pub(super) static BASE_PREFIX: String;
}

pub(super) fn current_theme() -> &'static str {
    THEME.try_with(|t| *t).unwrap_or("dark")
}

pub(super) fn current_base() -> String {
    BASE_PREFIX.try_with(Clone::clone).unwrap_or_default()
}

use crate::{
    compat::value::Value as Compat,
    error::{NumeraError, Result},
    mcp::application::Application,
    router::{catalog::invalid, typed},
};
use forms::Form;
use http_body_util::Full;
use hyper::{
    Method, Request, Response, StatusCode,
    body::{Bytes, Incoming},
    header::{self, HeaderValue},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use maud::Html;
use serde_json::Value;
use std::{
    collections::HashMap,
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
const SHEET: &str = concat!(include_str!("font.css"), "\n", include_str!("studio.css"));
const SCRIPT: &str = include_str!(concat!(env!("OUT_DIR"), "/studio.js"));
const GFLOW_CACHE_TTL: Duration = Duration::from_secs(60);

fn asset_etag(tag: &str, len: usize) -> String {
    format!("\"{tag}-{}-{len}\"", crate::build_identity::VERSION)
}

fn cached_static(
    req: &Request<Incoming>,
    mime: &str,
    bytes: &'static [u8],
    tag: &str,
) -> Result<Reply> {
    let etag = asset_etag(tag, bytes.len());
    let matched = req
        .headers()
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v == etag || v == "*");
    let mut resp = if matched {
        empty(StatusCode::NOT_MODIFIED)
    } else {
        binary(mime, Bytes::from_static(bytes))?
    };
    insert(
        &mut resp,
        header::CACHE_CONTROL,
        "private, max-age=3600, immutable",
    )?;
    insert(&mut resp, header::ETAG, &etag)?;
    Ok(resp)
}

fn token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}
fn same(left: &str, right: &str) -> bool {
    left.as_bytes().ct_eq(right.as_bytes()).into()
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
    review: Mutex<HashMap<Uuid, actions::Review>>,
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
            review: Mutex::new(HashMap::new()),
            uploads: tokio::sync::Semaphore::new(3),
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

    fn host_matches(&self, value: &str) -> bool {
        value == self.host || value == self.localhost
    }

    fn origin_matches(&self, value: &str) -> bool {
        value == format!("http://{}", self.host) || value == format!("http://{}", self.localhost)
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

    async fn call(&self, name: &str, args: Value) -> Result<Value> {
        typed(
            &self
                .app
                .call(
                    name,
                    Compat::from_serde(&args)?,
                    &self.app.stop.child_token(),
                )
                .await?,
        )
    }

    fn authorized(&self, req: &Request<Incoming>) -> bool {
        req.headers()
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|line| line.split(';'))
            .any(|v| same(v.trim(), &self.cookie))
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
        // Ignore speculative browser prefetch/HEAD so the session link is never disrupted.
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
        // If already signed in, redirect bare root or prefix without trailing slash to Overview.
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
        let query = Form::query(req.uri().query().unwrap_or_default())?;
        let cookie_theme = req
            .headers()
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|line| line.split(';'))
            .find_map(|pair| pair.trim().strip_prefix("numera_theme="))
            .map(|v| if v == "light" { "light" } else { "dark" });
        let requested_theme = match query.opt("theme") {
            Some("light") => Some("light"),
            Some("dark") => Some("dark"),
            _ => None,
        };
        let active_theme = requested_theme.or(cookie_theme).unwrap_or("dark");
        let with_theme_cookie = |mut reply: Reply| -> Result<Reply> {
            if let Some(t) = requested_theme {
                insert(
                    &mut reply,
                    header::SET_COOKIE,
                    &format!(
                        "numera_theme={t}; Path={}; HttpOnly; SameSite=Strict",
                        self.prefix
                    ),
                )?;
            }
            Ok(reply)
        };
        match *req.method() {
            Method::GET => match route {
                "studio.css" => {
                    cached_static(&req, "text/css; charset=utf-8", SHEET.as_bytes(), "css")
                }
                "studio.js" => cached_static(
                    &req,
                    "text/javascript; charset=utf-8",
                    SCRIPT.as_bytes(),
                    "js",
                ),
                "ping" => binary(
                    "application/json; charset=utf-8",
                    Bytes::from_static(b"{\"ok\":true}"),
                ),
                "logo.png" => cached_static(&req, "image/png", crate::build_identity::LOGO, "logo"),
                r if r.starts_with("provider-icon/")
                    && (r.ends_with(".svg") || r.ends_with(".png")) =>
                {
                    let filename = &r["provider-icon/".len()..];
                    if filename.is_empty()
                        || filename.contains('/')
                        || !filename.bytes().all(|b| {
                            b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.'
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
                    let id = query.required("id")?;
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
                    self.file(query.get("id"), route == "download", single(header::RANGE))
                }
                "usage" if matches!(query.get("export"), "csv" | "json") => {
                    self.usage_export(&query)
                }
                _ => {
                    let rendered = THEME
                        .scope(
                            active_theme,
                            BASE_PREFIX
                                .scope(self.prefix.clone(), Box::pin(self.screen(route, &query))),
                        )
                        .await?;
                    with_theme_cookie(page(rendered))
                }
            },
            Method::POST if route == "action" || route == "providers/action" => {
                if !single(header::ORIGIN).is_some_and(|o| self.origin_matches(o))
                    || headers
                        .get("sec-fetch-site")
                        .is_some_and(|v| v != "same-origin")
                {
                    return Ok(forbidden());
                }
                let _permit = self.uploads.try_acquire().map_err(|_| {
                    invalid(
                        "Studio is handling other requests. Check your jobs before trying again.",
                    )
                })?;
                let form =
                    tokio::time::timeout(Duration::from_secs(45), Form::read(req, &self.csrf))
                        .await
                        .map_err(|_| {
                            invalid("The local upload timed out. Reopen the form to try again.")
                        })??;
                if !same(form.get("csrf"), &self.csrf) {
                    return Ok(forbidden());
                }
                let rendered = THEME
                    .scope(
                        active_theme,
                        BASE_PREFIX.scope(self.prefix.clone(), Box::pin(self.handle_form(form))),
                    )
                    .await?;
                Ok(page(rendered))
            }
            _ => Ok(empty(StatusCode::METHOD_NOT_ALLOWED)),
        }
    }

    async fn respond(
        self: Arc<Self>,
        req: Request<Incoming>,
    ) -> std::result::Result<Reply, Infallible> {
        let mut response = match Box::pin(self.handle(req)).await {
            Ok(r) => r,
            Err(error) => {
                self.app.logger.log(
                    "WARNING",
                    "studio",
                    "Studio request rejected.",
                    crate::compat::value::json!({"code":error.code,"stage":error.stage}),
                );
                let mut r =
                    page(BASE_PREFIX.sync_scope(self.prefix.clone(), || shell::error(&error)));
                *r.status_mut() = StatusCode::BAD_REQUEST;
                r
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
        h.insert(header::CONTENT_SECURITY_POLICY,HeaderValue::from_static("default-src 'none'; script-src 'self'; connect-src 'self'; style-src 'self'; font-src data:; img-src 'self' https: data:; media-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'"));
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
                _=stop.cancelled()=>break Ok(()),
                done=tasks.join_next(), if !tasks.is_empty()=>{
                    if done.is_some_and(|r|r.is_err()){break Err(NumeraError::runtime());}
                }
                socket=listener.accept()=>{
                    while tasks.try_join_next().is_some() {}
                    let Ok((socket,peer))=socket else{break Err(NumeraError::runtime());};
                    if !peer.ip().is_loopback()||tasks.len()>=128{continue;}
                    let state=studio.clone();
                    let close=stop.clone();
                    tasks.spawn(async move{
                        let handler=service_fn(move|request| state.clone().respond(request));
                        let mut builder=http1::Builder::new();
                        builder.timer(TokioTimer::new()).header_read_timeout(Duration::from_secs(15)).max_buf_size(65536);
                        let future=builder.serve_connection(TokioIo::new(socket),handler);
                        tokio::pin!(future);
                        tokio::select!{
                            _=future.as_mut()=>{},
                            _=close.cancelled()=>{future.as_mut().graceful_shutdown();let _=tokio::time::timeout(Duration::from_secs(6),future).await;}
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
    let (lo, hi) = range.strip_prefix("bytes=")?.split_once('-')?;
    let end = total.checked_sub(1)?;
    if lo.is_empty() {
        let n = hi.parse::<usize>().ok()?;
        return (n > 0).then_some((total.saturating_sub(n), end));
    }
    let a = lo.parse::<usize>().ok()?;
    let b = if hi.is_empty() {
        end
    } else {
        hi.parse::<usize>().ok()?.min(end)
    };
    (a <= b).then_some((a, b))
}
fn insert(r: &mut Reply, k: header::HeaderName, v: &str) -> Result<()> {
    r.headers_mut().insert(
        k,
        HeaderValue::from_str(v).map_err(|_| NumeraError::runtime())?,
    );
    Ok(())
}
fn empty(code: StatusCode) -> Reply {
    let mut reply = Response::new(Full::new(Bytes::new()));
    *reply.status_mut() = code;
    reply
}
fn forbidden() -> Reply {
    let mut reply = Response::new(Full::new(Bytes::from_static(
        b"Open the session link printed by Numera-Gen studio. Restart Studio if you need a new link.",
    )));
    *reply.status_mut() = StatusCode::FORBIDDEN;
    reply.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    reply
}
fn forbidden_html(wants_html: bool) -> Reply {
    if !wants_html {
        return forbidden();
    }
    let body = "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Open Studio Link · Numera Gen</title></head><body><main class=\"card\"><h1>Open your Studio session link</h1><p>For security, bare root URLs and expired tabs cannot access Studio directly. Ctrl+Click the full link printed in the terminal where you started Studio.</p><code>Numera-Gen studio</code><p>You can reopen the link from the same running Studio process anytime. Restart Studio only if you closed that terminal.</p></main></body></html>";
    let mut reply = Response::new(Full::new(Bytes::from_static(body.as_bytes())));
    *reply.status_mut() = StatusCode::FORBIDDEN;
    reply.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    reply
}
fn page(html: Html) -> Reply {
    let mut r = Response::new(Full::new(Bytes::from(html.into_string())));
    r.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    r
}
fn binary(mime: &str, bytes: Bytes) -> Result<Reply> {
    let mut r = Response::new(Full::new(bytes));
    insert(&mut r, header::CONTENT_TYPE, mime)?;
    Ok(r)
}

#[cfg(test)]
mod branch_tests {
    use super::*;

    #[test]
    fn studio_helpers_cover_every_clause() {
        assert!(same("abc", "abc"));
        assert!(!same("abc", "ab"));
        assert!(!same("abc", "abd"));

        assert_eq!(span("bytes=0-3", 10), Some((0, 3)));
        assert_eq!(span("bytes=5-", 10), Some((5, 9)));
        assert_eq!(span("bytes=-4", 10), Some((6, 9)));
        assert_eq!(span("bytes=-0", 10), None);
        assert_eq!(span("bytes=8-3", 10), None);
        assert_eq!(span("bytes=0-99", 10), Some((0, 9)));
        assert_eq!(span("bytes=0-0", 0), None);
        assert_eq!(span("0-3", 10), None);
        assert_eq!(span("bytes=a-b", 10), None);
        assert_eq!(span("bytes=0-b", 10), None);
        assert_eq!(span("bytes=-b", 10), None);

        assert_eq!(
            empty(StatusCode::NO_CONTENT).status(),
            StatusCode::NO_CONTENT
        );
        assert_eq!(forbidden().status(), StatusCode::FORBIDDEN);
        assert_eq!(
            binary("image/png", Bytes::from_static(b"x"))
                .unwrap()
                .status(),
            StatusCode::OK
        );
        assert!(binary("image/png\r\nBad: 1", Bytes::new()).is_err());

        let mut h = hyper::HeaderMap::new();
        assert!(!Studio::is_prefetch(&h));
        h.insert("sec-purpose", HeaderValue::from_static("navigate"));
        assert!(!Studio::is_prefetch(&h));
        h.insert("sec-purpose", HeaderValue::from_static("prefetch"));
        assert!(Studio::is_prefetch(&h));
        h.clear();
        h.insert("purpose", HeaderValue::from_static("preview"));
        assert!(Studio::is_prefetch(&h));
        h.clear();
        h.insert("x-purpose", HeaderValue::from_static("prerender"));
        assert!(Studio::is_prefetch(&h));

        let dir = std::env::temp_dir().join(format!("numera-studio-mod-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = crate::config::managed::initialize(&dir).unwrap();
        let env = HashMap::new();
        let cfg = crate::config::load_config(&[], &env, &dir).unwrap();
        let reload = crate::config::ConfigReload::new(cfg.clone(), file, vec![], env.clone());
        let rt = crate::runtime_paths::RuntimePaths::new(&dir).unwrap();
        let stop = tokio_util::sync::CancellationToken::new();
        let app = Arc::new(
            Application::new(
                cfg,
                Some(reload),
                Arc::new(crate::logging::Logger::new(&dir.join("logs"), "INFO")),
                rt,
                env,
                stop,
            )
            .unwrap(),
        );
        assert!(Studio::new(app.clone(), 0).is_err());
        let st = Studio::new(app, 4321).unwrap();
        assert!(st.host_matches("127.0.0.1:4321"));
        assert!(st.host_matches("localhost:4321"));
        assert!(!st.host_matches("evil.example:4321"));
        assert!(st.origin_matches("http://127.0.0.1:4321"));
        assert!(st.origin_matches("http://localhost:4321"));
        assert!(!st.origin_matches("https://evil.example"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn compiled_studio_js_has_no_leaked_typescript_syntax() {
        assert!(!SCRIPT.is_empty());
        for bad in [
            "<T extends",
            ": HTMLElement",
            ": EventTarget",
            ": ParentNode",
            ": string",
            ": boolean",
            ": void",
            "t is Node",
        ] {
            assert!(
                !SCRIPT.contains(bad),
                "compiled studio.js leaked TypeScript syntax: {bad}"
            );
        }
    }
}
