//! Extracts the deterministic Next.js static-export bundle (`web_bundle.zip`) once into memory
//! and serves assets with ETag/304 caching and runtime `/desk/<session>` prefix rewriting.
use std::{
    collections::HashMap,
    io::{Cursor, Read},
    sync::{OnceLock, RwLock},
};

const BUNDLE_ZIP: &[u8] = include_bytes!("web_bundle.zip");
pub const BASE_PLACEHOLDER: &str = "/__NUMERA_BASE__";

pub struct EmbeddedAsset {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
    pub etag: String,
    pub immutable: bool,
    pub needs_base_rewrite: bool,
}

fn mime_for(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn hex_etag(tag: &str, bytes: &[u8]) -> String {
    use ring::digest::{SHA256, digest};
    let d = digest(&SHA256, bytes);
    let mut s = String::with_capacity(20);
    s.push('"');
    s.push_str(tag);
    s.push('-');
    for b in &d.as_ref()[..6] {
        s.push_str(&format!("{b:02x}"));
    }
    s.push('"');
    s
}

fn bundle_map() -> &'static HashMap<String, EmbeddedAsset> {
    static MAP: OnceLock<HashMap<String, EmbeddedAsset>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut out = HashMap::new();
        let cursor = Cursor::new(BUNDLE_ZIP);
        let Ok(mut archive) = zip::ZipArchive::new(cursor) else {
            return out;
        };
        for i in 0..archive.len() {
            let Ok(mut entry) = archive.by_index(i) else {
                continue;
            };
            if entry.is_dir() {
                continue;
            }
            let Ok(raw_name) = entry.name() else {
                continue;
            };
            let name = raw_name.replace('\\', "/");
            if name.is_empty()
                || name.starts_with('/')
                || name.split('/').any(|p| p == ".." || p == ".")
            {
                continue;
            }
            let mut bytes = Vec::with_capacity(entry.size() as usize);
            if entry.read_to_end(&mut bytes).is_err() {
                continue;
            }
            let mime = mime_for(&name);
            let immutable = name.starts_with("_next/static/");
            let is_text = mime.starts_with("text/") || mime.starts_with("application/json");
            let needs_base_rewrite = is_text
                && bytes
                    .windows(BASE_PLACEHOLDER.len())
                    .any(|w| w == BASE_PLACEHOLDER.as_bytes());
            let etag = hex_etag(if immutable { "nx" } else { "pg" }, &bytes);
            out.insert(
                name,
                EmbeddedAsset {
                    mime,
                    bytes,
                    etag,
                    immutable,
                    needs_base_rewrite,
                },
            );
        }
        out
    })
}

pub fn get_asset(rel_path: &str) -> Option<&'static EmbeddedAsset> {
    let key = rel_path.trim_start_matches('/');
    if key.is_empty()
        || key.contains('\\')
        || key
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == "..")
    {
        return None;
    }
    bundle_map().get(key)
}

type RewriteCacheMap = HashMap<(String, String), (hyper::body::Bytes, String)>;
type RewriteCache = RwLock<RewriteCacheMap>;

const MAX_REWRITE_CACHE_ENTRIES: usize = 256;

/// Render an embedded static asset, rewriting `/__NUMERA_BASE__` inside text/JS chunks
/// that contain the export placeholder and caching the rewritten bytes + ETag per prefix.
pub fn render_asset(
    asset: &'static EmbeddedAsset,
    base_prefix: &str,
) -> (hyper::body::Bytes, String, &'static str) {
    if !asset.needs_base_rewrite {
        let cc = if asset.immutable {
            "public, max-age=31536000, immutable"
        } else {
            "private, no-store"
        };
        return (
            hyper::body::Bytes::from_static(&asset.bytes),
            asset.etag.clone(),
            cc,
        );
    }
    let trimmed = base_prefix.trim_end_matches('/');
    let cache_key = (asset.etag.as_str(), trimmed);
    static REWRITE_CACHE: OnceLock<RewriteCache> = OnceLock::new();
    let cache = REWRITE_CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    if let Ok(guard) = cache.read()
        && let Some((bytes, etag)) = guard.get(&(cache_key.0.to_owned(), cache_key.1.to_owned()))
    {
        return (
            bytes.clone(),
            etag.clone(),
            "private, max-age=0, must-revalidate",
        );
    }
    let rewritten = String::from_utf8_lossy(&asset.bytes)
        .replace(BASE_PLACEHOLDER, trimmed)
        .into_bytes();
    let etag = hex_etag("rw", &rewritten);
    let body = hyper::body::Bytes::from(rewritten);
    if let Ok(mut guard) = cache.write() {
        if guard.len() >= MAX_REWRITE_CACHE_ENTRIES {
            guard.clear();
        }
        guard.insert(
            (asset.etag.clone(), trimmed.to_owned()),
            (body.clone(), etag.clone()),
        );
    }
    (body, etag, "private, max-age=0, must-revalidate")
}

/// Render the exported Next.js SPA shell with `/__NUMERA_BASE__` rewritten to the active prefix.
pub fn render_index_html(base_prefix: &str, theme: &str) -> Option<Vec<u8>> {
    let asset = bundle_map().get("index.html")?;
    let trimmed = base_prefix.trim_end_matches('/');
    let text = std::str::from_utf8(&asset.bytes).ok()?;
    let rewritten = text
        .replace(BASE_PLACEHOLDER, trimmed)
        .replace("data-theme=\"dark\"", &format!("data-theme=\"{theme}\""));
    Some(rewritten.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mime_lookup_and_path_traversal_guards_cover_all_extensions() {
        for (path, expected) in [
            ("a.html", "text/html; charset=utf-8"),
            ("a.js", "text/javascript; charset=utf-8"),
            ("a.mjs", "text/javascript; charset=utf-8"),
            ("a.css", "text/css; charset=utf-8"),
            ("a.json", "application/json; charset=utf-8"),
            ("a.svg", "image/svg+xml"),
            ("a.png", "image/png"),
            ("a.jpg", "image/jpeg"),
            ("a.webp", "image/webp"),
            ("a.gif", "image/gif"),
            ("a.ico", "image/x-icon"),
            ("a.woff2", "font/woff2"),
            ("a.woff", "font/woff"),
            ("a.txt", "text/plain; charset=utf-8"),
            ("a.bin", "application/octet-stream"),
        ] {
            assert_eq!(mime_for(path), expected, "{path}");
        }
        assert!(get_asset("").is_none());
        assert!(get_asset("../secret").is_none());
        assert!(get_asset("a\\b.js").is_none());
        assert!(get_asset("a/./b.js").is_none());
        assert!(get_asset("index.html").is_some());
        let html =
            String::from_utf8(render_index_html("/desk/testtok/", "light").unwrap()).unwrap();
        assert!(!html.contains(BASE_PLACEHOLDER));
        assert!(html.contains("/desk/testtok/"));

        let mut saw_rewritten = false;
        let mut saw_static = false;
        for (name, asset) in bundle_map() {
            if !name.starts_with("_next/") {
                continue;
            }
            let (body_a, etag_a, cc_a) = render_asset(asset, "/desk/abc12345/");
            let text_a = String::from_utf8_lossy(&body_a);
            assert!(
                !text_a.contains(BASE_PLACEHOLDER),
                "unrewritten placeholder in {name}"
            );
            if asset.needs_base_rewrite {
                saw_rewritten = true;
                assert_eq!(cc_a, "private, max-age=0, must-revalidate", "{name}");
                let (_body_b, etag_b, _) = render_asset(asset, "/desk/zzz99999/");
                assert_ne!(
                    etag_a, etag_b,
                    "ETag must vary by session prefix for {name}"
                );
                if name.ends_with(".js") {
                    assert!(
                        text_a.contains("/desk/abc12345/_next/"),
                        "missing rewritten prefix in {name}"
                    );
                }
            } else if asset.immutable {
                saw_static = true;
                assert_eq!(cc_a, "public, max-age=31536000, immutable", "{name}");
            }
        }
        assert!(saw_rewritten, "expected rewritten _next/ chunks in bundle");
        assert!(saw_static, "expected immutable _next/ chunks in bundle");
    }
}
