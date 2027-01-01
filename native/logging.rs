use crate::compat::value::{Object, Value, json};
use crate::runtime_paths::private_directory;
use regex::Regex;
use std::fs::File;
use std::io::{IsTerminal, Write};
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use uuid::Uuid;

struct Patterns {
    sensitive: Regex,
    urls: Regex,
    bearer: Regex,
    key_scheme: Regex,
    basic_scheme: Regex,
    api_headers: Regex,
    quoted_headers: Regex,
    cookie_headers: Regex,
    data_urls: Regex,
}

fn patterns() -> &'static Patterns {
    static PATTERNS: OnceLock<Patterns> = OnceLock::new();
    PATTERNS.get_or_init(|| Patterns {
        sensitive: Regex::new("(?i)authorization|proxy-authorization|cookie|set-cookie|token|key|secret|password|signature|prompt|base64|b64_json|inlineData|data_url|path|credential")
            .expect("static sensitive field pattern"),
        urls: Regex::new(r#"(?:https?|wss?)://[^\s\"<>]+"#).expect("static URL pattern"),
        bearer: Regex::new(r"(?i)\bBearer\s+\S+").expect("static bearer pattern"),
        key_scheme: Regex::new(r"(?i)\bKey\s+\S+").expect("static key auth pattern"),
        basic_scheme: Regex::new(r"(?i)\bBasic\s+[A-Za-z0-9+/=_-]+").expect("static basic auth pattern"),
        // Child-tool diagnostics can contain JSON-style quoted header names or values.
        quoted_headers: Regex::new(r#"(?i)\b(x-api-key|x-goog-api-key|proxy-authorization|authorization|set-cookie|cookie)["']?\s*[:=]\s*(?:"(?:\\.|[^"\\\r\n])*"?|'(?:\\.|[^'\\\r\n])*'?)"#)
            .expect("static quoted header secret pattern"),
        cookie_headers: Regex::new(r#"(?i)\b(set-cookie|cookie)["']?[ \t]*[:=][ \t]*[^ \t"'\r\n][^\r\n]*"#)
            .expect("static cookie header secret pattern"),
        api_headers: Regex::new(r#"(?i)\b(x-api-key|x-goog-api-key|proxy-authorization|authorization)\s*[:=]\s*[^\s\"';,]+"#).expect("static header secret pattern"),
        data_urls: Regex::new(r"(?i)data:[a-z0-9.+-]+/[a-z0-9.+-]+;base64,[A-Za-z0-9+/=_-]+").expect("static data URL pattern"),
    })
}

pub fn redact_text(raw: &str) -> String {
    match redact(&Value::String(raw.into()), 0) {
        Value::String(ref s) => s.as_str().unwrap_or("[REDACTED]").to_owned(),
        _ => "[REDACTED]".to_owned(),
    }
}

pub fn redact(value: &Value, depth: usize) -> Value {
    if depth > 8 {
        return Value::String("[REDACTED]".into());
    }
    let p = patterns();
    match value {
        Value::String(text) => {
            let Some(text) = text.as_str() else {
                return json!("[REDACTED]");
            };
            let text = p.urls.replace_all(text, |capture: &regex::Captures<'_>| {
                url::Url::parse(&capture[0]).map_or_else(
                    |_| "[REDACTED]".into(),
                    |mut url| {
                        url.set_query(None);
                        url.set_fragment(None);
                        let _ = url.set_username("");
                        let _ = url.set_password(None);
                        url.to_string()
                    },
                )
            });
            let text = p.cookie_headers.replace_all(&text, "$1: [REDACTED]");
            let text = p.quoted_headers.replace_all(&text, "$1: [REDACTED]");
            let text = p.data_urls.replace_all(&text, "data:[REDACTED]");
            let text = p.bearer.replace_all(&text, "Bearer [REDACTED]");
            let text = p.key_scheme.replace_all(&text, "Key [REDACTED]");
            let text = p.basic_scheme.replace_all(&text, "Basic [REDACTED]");
            let text = p.api_headers.replace_all(&text, "$1: [REDACTED]");
            Value::String(text.into_owned().into())
        }
        Value::Array(values) => Value::Array(
            values
                .iter()
                .take(30)
                .map(|v| redact(v, depth + 1))
                .collect(),
        ),
        Value::Object(values) => Value::Object(
            values
                .iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        if k.as_str().is_none_or(|key| p.sensitive.is_match(key)) {
                            json!("[REDACTED]")
                        } else {
                            redact(v, depth + 1)
                        },
                    )
                })
                .collect(),
        ),
        value => value.clone(),
    }
}

pub struct Logger {
    file: Mutex<Option<File>>,
    level: usize,
    run_id: String,
}

impl Logger {
    pub fn new(directory: &Path, level: &str) -> Self {
        Self::with_retention(directory, level, 14)
    }

    pub fn with_retention(directory: &Path, level: &str, retention_days: u64) -> Self {
        let run_id = Uuid::new_v4().to_string();
        let file = (|| {
            private_directory(directory).ok()?;
            let name = format!(
                "numera-gen-mcp_{}_UTC-{}-{}.log",
                crate::time_utc::log_file_stamp(),
                std::process::id(),
                run_id
            );
            crate::devtools::private_files::create_private_file(&directory.join(name)).ok()
        })();
        if file.is_none() {
            eprintln!("WARNING: File logging unavailable; using stderr.");
        } else if let Ok(entries) = std::fs::read_dir(directory) {
            let age = std::time::Duration::from_secs(retention_days.saturating_mul(86400));
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if ["numera-gen-mcp_", "numera-image-gen-mcp_"]
                    .iter()
                    .any(|prefix| name.starts_with(*prefix))
                    && name.ends_with(".log")
                    && let Ok(info) = std::fs::symlink_metadata(entry.path())
                    && info.is_file()
                    && info
                        .modified()
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|elapsed| elapsed > age)
                    && std::fs::remove_file(entry.path()).is_err()
                {
                    eprintln!("WARNING: Log retention cleanup failed.");
                }
            }
        }
        Self {
            file: Mutex::new(file),
            level: level_index(level),
            run_id,
        }
    }

    pub fn log(&self, level: &str, component: &str, message: &str, context: Value) {
        let Some((value, line)) = self.record(level, component, message, &context) else {
            return;
        };
        if let Ok(mut guard) = self.file.lock()
            && let Some(file) = guard.as_mut()
            && file.write_all(&line).and_then(|_| file.flush()).is_err()
        {
            *guard = None;
            eprintln!("WARNING: File logging failed.");
        }
        let stderr = std::io::stderr();
        if stderr.is_terminal() && std::env::var_os("NO_COLOR").is_none() {
            let pretty = format_tty_line(&value);
            let _ = std::io::stderr().write_all(pretty.as_bytes());
        } else {
            let _ = std::io::stderr().write_all(&line);
        }
    }

    /// Writes only to the private file log. Phase records must not reach stderr, where a
    /// bounded supervisor counts them as child output and would reset its idle deadline.
    pub fn file_only(&self, level: &str, component: &str, message: &str, context: Value) {
        let Some((_value, line)) = self.record(level, component, message, &context) else {
            return;
        };
        if let Ok(mut guard) = self.file.lock()
            && let Some(file) = guard.as_mut()
            && file.write_all(&line).and_then(|_| file.flush()).is_err()
        {
            *guard = None;
        }
    }

    fn record(
        &self,
        level: &str,
        component: &str,
        message: &str,
        context: &Value,
    ) -> Option<(Value, Vec<u8>)> {
        if level_index(level) < self.level {
            return None;
        }
        let mut data = redact(context, 0)
            .as_object()
            .cloned()
            .unwrap_or_else(Object::new);
        data.insert("run_id".into(), json!(self.run_id));
        data.insert("timestamp".into(), json!(crate::time_utc::rfc3339_millis()));
        data.insert("level".into(), json!(level));
        data.insert("component".into(), json!(component));
        data.insert("message".into(), redact(&json!(message), 0));
        let value = Value::Object(data);
        let mut line = serde_json::to_vec(&value).ok()?;
        line.push(b'\n');
        Some((value, line))
    }
}

/// Formats a redacted log entry with OmniRoute-style ANSI colors for interactive terminals.
pub fn format_tty_line(value: &Value) -> String {
    let ts_raw = value["timestamp"].as_str().unwrap_or("");
    let time = ts_raw
        .split('T')
        .nth(1)
        .map(|s| s.trim_end_matches('Z'))
        .unwrap_or(ts_raw);
    let level = value["level"].as_str().unwrap_or("INFO");
    let (lvl_color, lvl_label) = match level {
        "DEBUG" => ("\x1b[35m", "DEBUG"),
        "INFO" => ("\x1b[36m", "INFO "),
        "WARNING" => ("\x1b[33m", "WARN "),
        _ => ("\x1b[1;31m", "ERROR"),
    };
    let component = value["component"].as_str().unwrap_or("app");
    let message = value["message"].as_str().unwrap_or("");
    let mut extras = Vec::new();
    if let Some(obj) = value.as_object() {
        for (k, v) in obj {
            let key = k.as_str().unwrap_or("");
            if matches!(
                key,
                "timestamp" | "level" | "component" | "message" | "run_id"
            ) || key.is_empty()
            {
                continue;
            }
            let rendered = match v {
                Value::String(s) => s.as_str().unwrap_or("[REDACTED]").to_owned(),
                other => other.to_string(),
            };
            extras.push(format!("{key}={rendered}"));
        }
    }
    let meta = if extras.is_empty() {
        String::new()
    } else {
        format!(" \x1b[2m{}\x1b[0m", extras.join(" "))
    };
    format!(
        "\x1b[2m[{time}]\x1b[0m {lvl_color}{lvl_label}\x1b[0m \x1b[1;38;2;229;172;130m[{component}]\x1b[0m {message}{meta}\n"
    )
}

fn level_index(level: &str) -> usize {
    match level {
        "DEBUG" => 0,
        "INFO" => 1,
        "WARNING" => 2,
        _ => 3,
    }
}
