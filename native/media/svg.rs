//! Bounded validator for vector SVG outputs (rejects scripts, event handlers, foreignObject, and external refs).
use crate::error::Result;
use serde_json::{Value, json};

pub const MAX_SVG_BYTES: usize = 4 * 1024 * 1024;

pub fn inspect_svg(bytes: &[u8]) -> Result<Value> {
    if bytes.is_empty() || bytes.len() > MAX_SVG_BYTES {
        return Err(super::invalid(
            "SVG output is empty or exceeds the 4 MiB limit.",
        ));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| super::invalid("SVG output must be valid UTF-8."))?;
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("<svg") || lower.starts_with("<?xml") && lower.contains("<svg"))
        || !lower.contains("</svg>")
    {
        return Err(super::invalid("Expected a complete SVG document."));
    }
    for forbidden in [
        "<script",
        "<foreignobject",
        "<iframe",
        "<object",
        "<embed",
        "javascript:",
        "vbscript:",
        "<!entity",
        "<!doctype",
    ] {
        if lower.contains(forbidden) {
            return Err(super::invalid(
                "SVG contains disallowed active markup or external entity declarations.",
            ));
        }
    }
    // Reject inline event-handler attributes (e.g. onload=, onclick=).
    let bytes_low = lower.as_bytes();
    for win in bytes_low.windows(3) {
        if win[0].is_ascii_whitespace() && win[1] == b'o' && win[2] == b'n' {
            // Confirm it matches `\son[a-z]+\s*=`.
            let offset = win.as_ptr() as usize - bytes_low.as_ptr() as usize;
            let rest = &bytes_low[offset + 3..];
            let alpha_len = rest.iter().take_while(|b| b.is_ascii_alphabetic()).count();
            if alpha_len >= 2 {
                let after = rest[alpha_len..].iter().find(|b| !b.is_ascii_whitespace());
                if after == Some(&b'=') {
                    return Err(super::invalid(
                        "SVG contains disallowed inline event handlers.",
                    ));
                }
            }
        }
    }
    // Reject external http(s):// or data: URLs in href/xlink:href/src attributes.
    for needle in ["href=", "xlink:href=", "src="] {
        let mut cursor = lower.as_str();
        while let Some(idx) = cursor.find(needle) {
            let after = cursor[idx + needle.len()..].trim_start();
            let val = after
                .strip_prefix('"')
                .or_else(|| after.strip_prefix('\''))
                .unwrap_or(after);
            let val_trimmed = val.trim_start();
            if val_trimmed.starts_with("http://")
                || val_trimmed.starts_with("https://")
                || val_trimmed.starts_with("//")
                || val_trimmed.starts_with("data:")
            {
                return Err(super::invalid(
                    "SVG must not reference external or embedded active URLs.",
                ));
            }
            cursor = &cursor[idx + needle.len()..];
        }
    }
    Ok(json!({
        "format": "svg",
        "mime": "image/svg+xml",
        "bytes": bytes.len(),
        "sanitized_check": "passed"
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_validator_accepts_static_vector_and_rejects_active_content() {
        let clean = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M0 0h10v10H0z"/></svg>"#;
        let meta = inspect_svg(clean).unwrap();
        assert_eq!(meta["format"], "svg");
        for bad in [
            b"".as_slice(),
            &[0xff, 0xfe, 0xfd],
            br#"<svg><script>alert(1)</script></svg>"#,
            br#"<svg onload="alert(1)"></svg>"#,
            br#"<svg onclick = 'x()'></svg>"#,
            br#"<svg><foreignObject></foreignObject></svg>"#,
            br#"<svg><iframe src='//evil.test'></iframe></svg>"#,
            br#"<svg><image href="https://evil.example/x.png"/></svg>"#,
            br#"<svg><image href='http://evil.example/x.png'/></svg>"#,
            br#"<svg><image href="data:image/png;base64,AA=="/></svg>"#,
            br#"<svg><a xlink:href="javascript:alert(1)"></a></svg>"#,
            br#"<!DOCTYPE svg><svg></svg>"#,
            br#"not an svg"#,
        ] {
            assert!(inspect_svg(bad).is_err(), "expected rejection for {bad:?}");
        }
        let xml_svg = br#"<?xml version="1.0"?><svg><circle cx="1" cy="1" r="1"/></svg>"#;
        assert_eq!(inspect_svg(xml_svg).unwrap()["mime"], "image/svg+xml");
        let benign_on = br#"<svg><text>one on two</text><a href="\#local"></a></svg>"#;
        assert!(inspect_svg(benign_on).is_ok());
    }
}
