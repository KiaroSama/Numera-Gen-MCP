//! Bounded Markdown ATX section replacement (pure Rust implementation for Spec Kit templates).
use serde_json::json;
use std::{
    fs,
    io::{self, Read, Write},
    path::PathBuf,
};

#[derive(Debug)]
struct Heading {
    level: usize,
    title: String,
    line: usize,
    start: usize,
    body_start: usize,
}

fn is_anchor_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_')
}

pub fn validate_selector(strategy: &str, selector: &str) -> io::Result<()> {
    if strategy != "replace-section" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "selector is only valid with strategy 'replace-section'",
        ));
    }
    if selector.is_empty()
        || selector != selector.to_lowercase()
        || !selector.chars().all(is_anchor_char)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "replace-section selector must be a non-empty lowercase anchor (letters, numbers, hyphens, underscores; no leading #)",
        ));
    }
    Ok(())
}

fn strip_link_labels(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let mut ticks = 0;
            while i + ticks < bytes.len() && bytes[i + ticks] == b'`' {
                ticks += 1;
            }
            let delim = &text[i..i + ticks];
            if let Some(rel_end) = text[i + ticks..].find(delim) {
                let end = i + ticks + rel_end + ticks;
                out.push_str(&text[i..end]);
                i = end;
                continue;
            }
            out.push_str(delim);
            i += ticks;
            continue;
        }
        if bytes[i] == b'['
            && let Some(close_bracket) = text[i + 1..].find(']')
        {
            let after_bracket = i + 1 + close_bracket + 1;
            if bytes.get(after_bracket) == Some(&b'(') {
                let mut depth = 1usize;
                let mut end = after_bracket + 1;
                while end < bytes.len() && depth > 0 {
                    if bytes[end] == b'\\' {
                        end += 2;
                        continue;
                    }
                    if bytes[end] == b'(' {
                        depth += 1;
                    } else if bytes[end] == b')' {
                        depth -= 1;
                    }
                    end += 1;
                }
                if depth == 0 {
                    out.push_str(&text[i + 1..i + 1 + close_bracket]);
                    i = end;
                    continue;
                }
            }
        }
        let ch = text[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub fn anchor(title: &str) -> String {
    let stripped = strip_link_labels(title);
    let mut out = String::with_capacity(stripped.len());
    let chars: Vec<char> = stripped.chars().collect();
    let mut i = 0;
    let mut in_code = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c == '`' {
            let mut ticks = 0;
            while i + ticks < chars.len() && chars[i + ticks] == '`' {
                ticks += 1;
            }
            if in_code == 0 {
                in_code = ticks;
            } else if in_code == ticks {
                in_code = 0;
            }
            i += ticks;
            continue;
        }
        if in_code == 0 && matches!(c, '*' | '~') {
            i += 1;
            continue;
        }
        if in_code == 0 && c == '_' {
            let prev_word = i > 0 && chars[i - 1].is_alphanumeric();
            let next_word = i + 1 < chars.len() && chars[i + 1].is_alphanumeric();
            if !(prev_word && next_word) {
                i += 1;
                continue;
            }
        }
        for lc in c.to_lowercase() {
            if lc == ' ' {
                out.push('-');
            } else if is_anchor_char(lc) {
                out.push(lc);
            }
        }
        i += 1;
    }
    out
}

pub fn replace_section(
    content: &str,
    replacement: &str,
    selector: &str,
    preset: &str,
    contribution: &str,
    artifact: &str,
) -> io::Result<String> {
    validate_selector("replace-section", selector)?;
    let mut offset = if content.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let mut metadata = content[offset..].starts_with("---\n")
        || content[offset..].starts_with("---\r\n")
        || content[offset..].starts_with("--- ");
    let mut fence_char: Option<char> = None;
    let mut fence_len = 0usize;
    let mut in_html_comment = false;
    let mut headings = Vec::<Heading>::new();
    let mut line_no = 0usize;
    while offset < content.len() {
        line_no += 1;
        let rest = &content[offset..];
        let line_len = rest.find(['\r', '\n']).map_or(rest.len(), |pos| {
            if rest[pos..].starts_with("\r\n") {
                pos + 2
            } else {
                pos + 1
            }
        });
        let start = offset;
        let end = offset + line_len;
        let text = content[start..end].trim_end_matches(['\r', '\n']);
        offset = end;

        if metadata {
            if line_no > 1 && text.trim_end_matches([' ', '\t']) == "---" {
                metadata = false;
            }
            continue;
        }
        let trimmed = text.trim_start_matches(' ');
        let indent = text.len() - trimmed.len();
        if let Some(fc) = fence_char {
            if indent <= 3 {
                let count = trimmed.chars().take_while(|c| *c == fc).count();
                if count >= fence_len && trimmed[count * fc.len_utf8()..].trim().is_empty() {
                    fence_char = None;
                }
            }
            continue;
        }
        if in_html_comment || (indent <= 3 && trimmed.starts_with("<!--")) {
            in_html_comment = !text.contains("-->");
            continue;
        }
        if indent <= 3 {
            let fc = trimmed.chars().next();
            if matches!(fc, Some('`' | '~')) {
                let marker = fc.unwrap_or('`');
                let count = trimmed.chars().take_while(|c| *c == marker).count();
                let info = &trimmed[count..];
                if count >= 3 && !(marker == '`' && info.contains('`')) {
                    fence_char = Some(marker);
                    fence_len = count;
                    continue;
                }
            }
            let level = trimmed.bytes().take_while(|b| *b == b'#').count();
            if (1..=6).contains(&level) {
                let after = &trimmed[level..];
                if after.is_empty() || after.starts_with([' ', '\t']) {
                    let raw_title = after.trim_matches([' ', '\t']);
                    let title = raw_title
                        .trim_end_matches('#')
                        .trim_end_matches([' ', '\t'])
                        .trim_start_matches([' ', '\t']);
                    headings.push(Heading {
                        level,
                        title: if raw_title.ends_with('#')
                            && raw_title.trim_end_matches('#').ends_with([' ', '\t'])
                        {
                            title.to_owned()
                        } else {
                            raw_title.to_owned()
                        },
                        line: line_no,
                        start,
                        body_start: end,
                    });
                }
            }
        }
    }

    let matches: Vec<usize> = headings
        .iter()
        .enumerate()
        .filter(|(_, h)| anchor(&h.title) == selector)
        .map(|(idx, _)| idx)
        .collect();
    if matches.len() != 1 {
        let diag = json!({
            "code": if matches.is_empty() { "SECTION_NOT_FOUND" } else { "SECTION_AMBIGUOUS" },
            "preset": preset,
            "contribution": contribution,
            "artifact": artifact,
            "selector": selector,
            "match_count": matches.len(),
            "candidates": matches.iter().map(|&idx| json!({
                "heading": headings[idx].title,
                "line": headings[idx].line,
            })).collect::<Vec<_>>(),
            "remediation": if matches.is_empty() {
                "Check the selector and current target headings."
            } else {
                "Make the target heading anchors unique."
            }
        });
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            diag.to_string(),
        ));
    }

    let idx = matches[0];
    let level = headings[idx].level;
    let body_start = headings[idx].body_start;
    let body_end = headings[idx + 1..]
        .iter()
        .find(|h| h.level <= level)
        .map_or(content.len(), |h| h.start);
    let mut rep = replacement.to_owned();
    if !rep.is_empty()
        && body_start == content.len()
        && !content.ends_with(['\n', '\r'])
        && !rep.starts_with(['\n', '\r'])
    {
        let sep = if content.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        rep.insert_str(0, sep);
    }
    if !rep.is_empty() && body_end < content.len() && !rep.ends_with(['\n', '\r']) {
        let sep = if content[..body_end].ends_with("\r\n") {
            "\r\n"
        } else {
            &content[body_end - 1..body_end]
        };
        rep.push_str(sep);
    }
    let mut result = String::with_capacity(body_start + rep.len() + (content.len() - body_end));
    result.push_str(&content[..body_start]);
    result.push_str(&rep);
    result.push_str(&content[body_end..]);
    Ok(result)
}

pub fn cli(args: &[String]) -> io::Result<()> {
    let mut positional = Vec::new();
    let mut preset = String::new();
    let mut artifact = String::new();
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut selector_b64 = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--preset" if i + 1 < args.len() => {
                preset = args[i + 1].clone();
                i += 2;
            }
            "--artifact" if i + 1 < args.len() => {
                artifact = args[i + 1].clone();
                i += 2;
            }
            "--input" if i + 1 < args.len() => {
                input = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--output" if i + 1 < args.len() => {
                output = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--selector-base64" => {
                selector_b64 = true;
                i += 1;
            }
            other => {
                positional.push(other.to_owned());
                i += 1;
            }
        }
    }
    if positional.len() != 2 || preset.is_empty() || artifact.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Usage: numera-task markdown-sections <selector> <replacement> --preset <name> --artifact <name> [--input FILE] [--output FILE] [--selector-base64]",
        ));
    }
    let selector = if selector_b64 {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let bytes = STANDARD
            .decode(&positional[0])
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "Invalid base64 selector."))?;
        String::from_utf8(bytes)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "Selector must be UTF-8."))?
    } else {
        positional[0].clone()
    };
    let content = match input {
        Some(path) => fs::read_to_string(path)?,
        None => {
            let mut buf = String::new();
            io::stdin().read_to_string(&mut buf)?;
            buf
        }
    };
    let replacement = fs::read_to_string(&positional[1])?;
    let updated = replace_section(
        &content,
        &replacement,
        &selector,
        &preset,
        &positional[1],
        &artifact,
    )?;
    match output {
        Some(path) => fs::write(path, updated.as_bytes()),
        None => io::stdout().write_all(updated.as_bytes()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_exact_section_and_reports_missing() {
        let doc = "# Title\n\n## Details\nold\n\n## Next\nkeep\n";
        let out = replace_section(doc, "new body\n\n", "details", "p", "r.md", "a.md").unwrap();
        assert_eq!(out, "# Title\n\n## Details\nnew body\n\n## Next\nkeep\n");
        let err = replace_section(doc, "x", "missing", "p", "r.md", "a.md").unwrap_err();
        assert!(err.to_string().contains("SECTION_NOT_FOUND"));
    }
}
