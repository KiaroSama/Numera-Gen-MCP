//! Generates `$OUT_DIR/studio.js` from `native/studio/client/studio.ts` at compile time
//! so no tracked `.js` bundle lives in the repository and builds need no Node runtime.
use std::{env, fs, io, path::PathBuf};

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$')
}

fn skip_quoted(src: &[u8], start: usize, quote: u8) -> usize {
    let mut i = start + 1;
    while i < src.len() {
        if src[i] == b'\\' {
            i += 2;
            continue;
        }
        if src[i] == quote {
            return i + 1;
        }
        i += 1;
    }
    src.len()
}

fn skip_balanced(src: &[u8], start: usize, open: u8, close: u8) -> usize {
    let mut depth = 0usize;
    let mut i = start;
    while i < src.len() {
        match src[i] {
            b'"' | b'\'' | b'`' => {
                i = skip_quoted(src, i, src[i]);
                continue;
            }
            b'/' if src.get(i + 1) == Some(&b'/') => {
                while i < src.len() && src[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            b'/' if src.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i + 1 < src.len() && !(src[i] == b'*' && src[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(src.len());
                continue;
            }
            c if c == open => depth += 1,
            c if c == close => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    src.len()
}

fn skip_type_expr(src: &[u8], mut i: usize) -> usize {
    let mut angle = 0usize;
    let mut paren = 0usize;
    let mut brace = 0usize;
    let mut bracket = 0usize;
    while i < src.len() {
        let c = src[i];
        match c {
            b'"' | b'\'' => {
                i = skip_quoted(src, i, c);
                continue;
            }
            b'<' => angle += 1,
            b'>' => {
                if angle > 0 {
                    angle -= 1;
                } else {
                    break;
                }
            }
            b'(' => paren += 1,
            b')' => {
                if paren > 0 {
                    paren -= 1;
                } else {
                    break;
                }
            }
            b'{' => {
                if angle == 0 && paren == 0 && bracket == 0 {
                    break;
                }
                brace += 1;
            }
            b'}' => {
                if brace > 0 {
                    brace -= 1;
                } else {
                    break;
                }
            }
            b'[' => bracket += 1,
            b']' => {
                if bracket > 0 {
                    bracket -= 1;
                } else {
                    break;
                }
            }
            b',' | b'=' | b';' | b'\n'
                if angle == 0 && paren == 0 && brace == 0 && bracket == 0 =>
            {
                break;
            }
            _ => {}
        }
        i += 1;
    }
    i
}

/// Strips the strict subset of TypeScript annotations used in `native/studio/client/studio.ts`.
pub fn strip_ts(input: &str) -> String {
    let mut lines_out = Vec::new();
    let mut skip_iface = false;
    let mut iface_depth = 0usize;
    for raw_line in input.lines() {
        let trimmed = raw_line.trim_start();
        if skip_iface {
            for b in raw_line.bytes() {
                if b == b'{' {
                    iface_depth += 1;
                } else if b == b'}' {
                    iface_depth = iface_depth.saturating_sub(1);
                }
            }
            if iface_depth == 0 {
                skip_iface = false;
            }
            lines_out.push(String::new());
            continue;
        }
        if trimmed.starts_with("interface ") || trimmed.starts_with("type ") {
            let mut open = 0usize;
            for b in raw_line.bytes() {
                if b == b'{' {
                    open += 1;
                } else if b == b'}' {
                    open = open.saturating_sub(1);
                }
            }
            if open > 0 {
                skip_iface = true;
                iface_depth = open;
            } else if !trimmed.ends_with(';') && trimmed.starts_with("type ") {
                skip_iface = true;
                iface_depth = 0;
            }
            lines_out.push(String::new());
            continue;
        }
        lines_out.push(raw_line.to_owned());
    }
    let stage1 = lines_out.join("\n");
    let src = stage1.as_bytes();
    let mut out = Vec::with_capacity(src.len());
    let mut i = 0;
    let mut paren_stack: Vec<bool> = Vec::new();
    while i < src.len() {
        if src[i] == b'/' && src.get(i + 1) == Some(&b'/') {
            while i < src.len() && src[i] != b'\n' {
                out.push(src[i]);
                i += 1;
            }
            continue;
        }
        if src[i] == b'/' && src.get(i + 1) == Some(&b'*') {
            while i < src.len() {
                let end = src[i] == b'*' && src.get(i + 1) == Some(&b'/');
                out.push(src[i]);
                i += 1;
                if end {
                    out.push(src[i]);
                    i += 1;
                    break;
                }
            }
            continue;
        }
        if matches!(src[i], b'"' | b'\'' | b'`') {
            let end = skip_quoted(src, i, src[i]);
            out.extend_from_slice(&src[i..end]);
            i = end;
            continue;
        }
        if src[i] == b'<' {
            let prev = out.last().copied().unwrap_or(0);
            if is_ident(prev) {
                let close = skip_balanced(src, i, b'<', b'>');
                if src.get(close) == Some(&b'(') {
                    let inner = &src[i + 1..close - 1];
                    if inner.iter().all(|b| {
                        is_ident(*b) || matches!(b, b' ' | b',' | b'|' | b'&' | b'[' | b']')
                    }) {
                        i = close;
                        continue;
                    }
                }
            }
        }
        if src[i] == b'(' {
            let prev_trimmed = out
                .iter()
                .rev()
                .copied()
                .find(|b| !b.is_ascii_whitespace())
                .unwrap_or(0);
            let is_arrow_or_fn = prev_trimmed == b'='
                || prev_trimmed == b','
                || prev_trimmed == b'('
                || is_ident(prev_trimmed);
            paren_stack.push(is_arrow_or_fn);
            out.push(b'(');
            i += 1;
            continue;
        }
        if src[i] == b')' {
            paren_stack.pop();
            out.push(b')');
            i += 1;
            let mut j = i;
            while j < src.len() && matches!(src[j], b' ' | b'\t') {
                j += 1;
            }
            if src.get(j) == Some(&b':') {
                let end = skip_type_expr(src, j + 1);
                let tail = &src[end..];
                let t = tail.iter().copied().find(|b| !matches!(b, b' ' | b'\t'));
                if matches!(t, Some(b'{') | Some(b'=')) {
                    i = end;
                    continue;
                }
            }
            continue;
        }
        if src[i] == b'a'
            && src.get(i + 1) == Some(&b's')
            && src.get(i + 2) == Some(&b' ')
            && !out.last().copied().is_some_and(is_ident)
        {
            let mut j = i + 3;
            while j < src.len() && matches!(src[j], b' ' | b'\t') {
                j += 1;
            }
            if j < src.len() && src[j].is_ascii_alphabetic() {
                let end = skip_type_expr(src, j);
                let next_non_ws = src[end..]
                    .iter()
                    .copied()
                    .find(|b| !matches!(b, b' ' | b'\t'));
                if matches!(
                    next_non_ws,
                    Some(b';' | b')' | b',' | b'.' | b'\n' | b'{' | b'=' | b'&' | b'|')
                ) || end == src.len()
                {
                    i = end;
                    continue;
                }
            }
        }
        if src[i] == b':' {
            let prev_trimmed = out
                .iter()
                .rev()
                .copied()
                .find(|b| !b.is_ascii_whitespace())
                .unwrap_or(0);
            if is_ident(prev_trimmed) || prev_trimmed == b'?' {
                let before = String::from_utf8_lossy(&out);
                let last_line = before.rsplit('\n').next().unwrap_or("");
                let trimmed_line = last_line.trim_start();
                let is_var_decl = (trimmed_line.starts_with("const ")
                    || trimmed_line.starts_with("let ")
                    || trimmed_line.starts_with("var "))
                    && !trimmed_line.contains('{');
                let end = skip_type_expr(src, i + 1);
                let next_ch = src.get(end).copied();
                let is_param_decl = paren_stack.last() == Some(&true)
                    && matches!(next_ch, Some(b',' | b')' | b'='))
                    && (trimmed_line.contains("function ")
                        || src[end..].starts_with(b") =>")
                        || src[end..].starts_with(b"): ")
                        || before.ends_with("item"));
                let is_fn_param = is_param_decl && !trimmed_line.contains('?');
                if is_var_decl && next_ch == Some(b'=') {
                    i = end;
                    continue;
                }
                if is_fn_param {
                    i = end;
                    continue;
                }
            }
        }
        out.push(src[i]);
        i += 1;
    }
    let mut result = String::from_utf8(out).expect("UTF-8 studio.js");
    result.push('\n');
    result
}

pub fn generate() -> io::Result<()> {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let studio_ts = manifest_dir.join("native/studio/client/studio.ts");
    let pickers_ts = manifest_dir.join("native/studio/client/pickers.ts");
    let interactions_ts = manifest_dir.join("native/studio/client/interactions.ts");
    println!("cargo:rerun-if-changed={}", studio_ts.display());
    println!("cargo:rerun-if-changed={}", pickers_ts.display());
    println!("cargo:rerun-if-changed={}", interactions_ts.display());
    println!("cargo:rerun-if-changed=build_studio_js.rs");
    let combined = format!(
        "{}\n{}\n{}\n",
        fs::read_to_string(&pickers_ts)?,
        fs::read_to_string(&interactions_ts)?,
        fs::read_to_string(&studio_ts)?
    );
    let js = strip_ts(&combined);
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out_dir.join("studio.js"), js)
}
