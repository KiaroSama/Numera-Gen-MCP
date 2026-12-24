//! Local Studio. The CLI prints a single-use entry link. Every other route needs the
//! session cookie, and every write needs the same origin and a separate form token.
mod actions;
mod actions_ext;
mod compose;
mod compose_controls;
mod dashboard;
mod forms;
mod gallery;
mod icons;
mod pages;
mod providers;
mod relay;
mod settings;
mod shell;
mod usage;

tokio::task_local! {
    pub(super) static THEME: &'static str;
    pub(super) static BASE_PREFIX: &'static str;
}

pub(super) fn current_theme() -> &'static str {
    THEME.try_with(|t| *t).unwrap_or("dark")
}

pub(super) fn current_base() -> &'static str {
    BASE_PREFIX.try_with(|b| *b).unwrap_or("")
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

fn token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}
fn same(left: &str, right: &str) -> bool {
    left.as_bytes().ct_eq(right.as_bytes()).into()
}

pub struct Studio {
    app: Arc<Application>,
    host: String,
    prefix: String,
    open: String,
    entered: AtomicBool,
    cookie: String,
    csrf: String,
    review: Mutex<HashMap<Uuid, actions::Review>>,
    uploads: tokio::sync::Semaphore,
}
impl Studio {
    pub fn new(app: Arc<Application>, port: u16) -> Result<Self> {
        if port == 0 {
            return Err(invalid("Choose a local port."));
        }
        Ok(Self {
            app,
            host: format!("127.0.0.1:{port}"),
            prefix: format!("/desk/{}/", Uuid::new_v4().simple()),
            open: format!("/open/{}", token()),
            entered: AtomicBool::new(false),
            cookie: format!("numera_{port}={}", token()),
            csrf: token(),
            review: Mutex::new(HashMap::new()),
            uploads: tokio::sync::Semaphore::new(3),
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
        if single(header::HOST) != Some(&self.host) || req.uri().authority().is_some() {
            return Ok(forbidden());
        }
        if req.method() == Method::GET && same(path, &self.open) && req.uri().query().is_none() {
            if self.entered.swap(true, Ordering::AcqRel) {
                return Ok(forbidden());
            }
            let mut reply = empty(StatusCode::SEE_OTHER);
            insert(
                &mut reply,
                header::LOCATION,
                &format!("{}create", self.prefix),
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
        let Some(route) = path.strip_prefix(&self.prefix) else {
            return Ok(forbidden());
        };
        if !self.authorized(&req) {
            return Ok(forbidden());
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
                "studio.css" => binary(
                    "text/css; charset=utf-8",
                    Bytes::from_static(SHEET.as_bytes()),
                ),
                "studio.js" => binary(
                    "text/javascript; charset=utf-8",
                    Bytes::from_static(SCRIPT.as_bytes()),
                ),
                "ping" => binary(
                    "application/json; charset=utf-8",
                    Bytes::from_static(b"{\"ok\":true}"),
                ),
                "logo.png" => binary("image/png", Bytes::from_static(crate::build_identity::LOGO)),
                r if r.starts_with("provider-icon/") && r.ends_with(".svg") => {
                    let id = &r["provider-icon/".len()..r.len() - ".svg".len()];
                    if id.is_empty()
                        || !id
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                    {
                        return Ok(empty(StatusCode::NOT_FOUND));
                    }
                    match icons::svg_bytes(id) {
                        Some(svg) => binary(
                            "image/svg+xml; charset=utf-8",
                            Bytes::from_static(svg.as_bytes()),
                        ),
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
                    let base = if route.starts_with("providers/") {
                        "../"
                    } else {
                        ""
                    };
                    let rendered = THEME
                        .scope(
                            active_theme,
                            BASE_PREFIX.scope(base, Box::pin(self.screen(route, &query))),
                        )
                        .await?;
                    with_theme_cookie(page(rendered))
                }
            },
            Method::POST if route == "action" || route == "providers/action" => {
                let is_provider_route = route.starts_with("providers/");
                if single(header::ORIGIN) != Some(&format!("http://{}", self.host))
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
                let base = if is_provider_route { "../" } else { "" };
                let rendered = THEME
                    .scope(
                        active_theme,
                        BASE_PREFIX.scope(base, Box::pin(self.handle_form(form))),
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
                let mut r = page(shell::error(&error));
                *r.status_mut() = StatusCode::BAD_REQUEST;
                r
            }
        };
        let h = response.headers_mut();
        h.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-store"),
        );
        h.insert(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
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
                    let Ok((socket,peer))=socket else{break Err(NumeraError::runtime());};
                    if !peer.ip().is_loopback()||tasks.len()>=32{continue;}
                    let state=studio.clone();
                    let close=stop.clone();
                    tasks.spawn(async move{
                        let handler=service_fn(move|request| state.clone().respond(request));
                        let mut builder=http1::Builder::new();
                        builder.timer(TokioTimer::new()).header_read_timeout(Duration::from_secs(10)).max_buf_size(65536);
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
    let mut reply=Response::new(Full::new(Bytes::from_static(b"Open the one-time link printed by Numera-Gen studio. Restart Studio if you need a new link.")));
    *reply.status_mut() = StatusCode::FORBIDDEN;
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
    }
}
