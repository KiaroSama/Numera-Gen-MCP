//! Minimal HTML error page renderer for non-API 400 responses.
use crate::error::NumeraError;

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn error(err: &NumeraError) -> String {
    let msg = escape_html(&err.message);
    let code = escape_html(&err.code);
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Request rejected · Numera Gen</title></head><body><main role=\"alert\"><h1>Request rejected</h1><p>{msg}</p><p><small>Code: {code}</small></p></main></body></html>"
    )
}
