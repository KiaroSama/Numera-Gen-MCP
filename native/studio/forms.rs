//! One parser for bounded, same-origin form submissions. Never persist form bodies.
use super::{Result, invalid, same};
use crate::devtools::private_files::Secret;
use base64::{Engine, engine::general_purpose::STANDARD};
use http_body_util::{BodyExt, Limited};
use hyper::{Request, body::Incoming, header};
use multer::{Constraints, Multipart, SizeLimit};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const FORM_LIMIT: usize = 1024 * 1024;
const MAX_POST: usize = 64 * 1024 * 1024;
pub const MAX_MODELS_PER_FORM: usize = 1000;

#[derive(Default)]
pub struct Form {
    pub fields: BTreeMap<String, String>,
    pub files: Vec<Value>,
    pub secret: Option<Secret>,
    pub chosen: Vec<String>,
    pub multi: Vec<(String, String)>,
}

fn bad() -> crate::error::NumeraError {
    invalid("Check the form fields and file sizes. A form can include up to 64 MiB in total.")
}
impl Form {
    fn push(&mut self, key: &str, value: String) -> Result<()> {
        if key.len() > 128
            || key.is_empty()
            || self.fields.len() >= 150
            || value.len() > FORM_LIMIT
            || value.contains('\0')
        {
            return Err(invalid(&format!(
                "Form field \"{key}\" is missing, too large, or exceeds the allowed field count."
            )));
        }
        if key == "key" {
            if self.secret.is_some() {
                return Err(invalid("Submit only one credential field per request."));
            }
            if !value.is_empty() {
                self.secret = Some(Secret(value.into_bytes()));
            }
        } else if key == "chosen" {
            if self.chosen.len() >= MAX_MODELS_PER_FORM || value.len() > 300 {
                return Err(invalid(
                    "Select up to 1,000 models (each ID up to 300 characters).",
                ));
            }
            self.chosen.push(value);
        } else if key == "import_model" {
            if self
                .multi
                .iter()
                .filter(|(k, _)| k == "import_model")
                .count()
                >= MAX_MODELS_PER_FORM
                || value.len() > 300
            {
                return Err(invalid(
                    "Import up to 1,000 models at a time (each ID up to 300 characters).",
                ));
            }
            self.multi.push((key.to_owned(), value));
        } else if key == "frame_id" {
            if self.multi.iter().filter(|(k, _)| k == "frame_id").count() >= 200
                || value.len() > 300
            {
                return Err(invalid("Select up to 200 frames for GIF export."));
            }
            self.multi.push((key.to_owned(), value));
        } else if self.fields.insert(key.to_owned(), value).is_some() {
            return Err(invalid(&format!(
                "Duplicate form field \"{key}\" was submitted. Reload Create and try again."
            )));
        }
        Ok(())
    }

    pub fn query(text: &str) -> Result<Self> {
        if text.len() > FORM_LIMIT {
            return Err(bad());
        }
        let mut result = Self::default();
        for (k, v) in url::form_urlencoded::parse(text.as_bytes()) {
            result.push(&k, v.into_owned())?;
        }
        Ok(result)
    }

    pub async fn read(req: Request<Incoming>, csrf: &str) -> Result<Self> {
        let mime = req
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|s| s.to_str().ok())
            .ok_or_else(bad)?
            .to_owned();
        if mime.split(';').next() == Some("application/x-www-form-urlencoded") {
            let bytes = Limited::new(req.into_body(), FORM_LIMIT)
                .collect()
                .await
                .map_err(|_| bad())?
                .to_bytes();
            return Self::query(std::str::from_utf8(&bytes).map_err(|_| bad())?);
        }
        let boundary = multer::parse_boundary(&mime).map_err(|_| bad())?;
        let limit = SizeLimit::new()
            .whole_stream(MAX_POST as u64)
            .per_field(32 * 1024 * 1024);
        let stream = Limited::new(req.into_body(), MAX_POST).into_data_stream();
        let mut parts =
            Multipart::with_constraints(stream, boundary, Constraints::new().size_limit(limit));
        let mut form = Self::default();
        let mut text_bytes = 0;
        while let Some(field) = parts.next_field().await.map_err(|_| bad())? {
            let name = field.name().ok_or_else(bad)?.to_string();
            if field.index() == 0 && name != "csrf"
                || field.index() > 0 && !same(form.get("csrf"), csrf)
            {
                return Err(bad());
            }
            if field.file_name().is_some() {
                if field.file_name() == Some("") {
                    continue;
                }
                if form.files.len() >= 50 {
                    return Err(bad());
                }
                let mime = field
                    .content_type()
                    .ok_or_else(bad)?
                    .essence_str()
                    .to_owned();
                let bytes = field.bytes().await.map_err(|_| bad())?;
                if bytes.is_empty() {
                    return Err(invalid("An uploaded file is empty."));
                }
                if name == "graph_file" {
                    if bytes.len() > FORM_LIMIT {
                        return Err(bad());
                    }
                    form.push(
                        "graph_file",
                        String::from_utf8(bytes.to_vec()).map_err(|_| bad())?,
                    )?;
                } else {
                    let (mime, kind) = match mime.as_str() {
                        "image/png" | "image/jpeg" | "image/webp" | "image/gif" => {
                            (mime.as_str(), "image")
                        }
                        "video/mp4" => ("video/mp4", "video"),
                        "audio/wav" | "audio/x-wav" => ("audio/wav", "audio"),
                        "audio/flac" | "audio/x-flac" => ("audio/flac", "audio"),
                        "audio/mpeg" => ("audio/mpeg", "audio"),
                        "model/gltf-binary" => (mime.as_str(), "3d"),
                        "application/octet-stream" if bytes.starts_with(b"glTF") => {
                            ("model/gltf-binary", "3d")
                        }
                        _ => {
                            return Err(invalid(
                                "Choose a supported original image, MP4, WAV, FLAC, MP3 or GLB file.",
                            ));
                        }
                    };
                    let role = match name.as_str() {
                        "sources" => {
                            if kind == "3d" {
                                "mesh"
                            } else {
                                kind
                            }
                        }
                        "mask" if kind == "image" => "mask",
                        "first_frame" | "last_frame" | "reference" if kind == "image" => &name,
                        _ => {
                            return Err(invalid(
                                "The file type does not match its reference role.",
                            ));
                        }
                    };
                    form.files.push(json!({"kind":kind,"role":role,"data_url":format!("data:{mime};base64,{}",STANDARD.encode(bytes))}));
                }
            } else {
                let mut bytes = Vec::new();
                let mut field = field;
                while let Some(chunk) = field.chunk().await.map_err(|_| bad())? {
                    text_bytes += chunk.len();
                    if text_bytes > FORM_LIMIT {
                        return Err(bad());
                    }
                    bytes.extend_from_slice(&chunk);
                }
                form.push(&name, String::from_utf8(bytes).map_err(|_| bad())?)?;
            }
        }
        Ok(form)
    }

    pub fn get(&self, key: &str) -> &str {
        self.fields.get(key).map_or("", String::as_str)
    }
    pub fn list(&self, key: &str) -> Vec<&str> {
        self.multi
            .iter()
            .filter(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .collect()
    }
    pub fn opt(&self, key: &str) -> Option<&str> {
        let field = self.get(key).trim();
        (!field.is_empty()).then_some(field)
    }
    pub fn required(&self, key: &str) -> Result<&str> {
        self.opt(key)
            .ok_or_else(|| invalid("Fill in the required fields."))
    }
    pub fn parse(&self, key: &str, empty: Value) -> Result<Value> {
        let Some(text) = self.opt(key) else {
            return Ok(empty);
        };
        serde_json::from_str(text)
            .map_err(|_| invalid("Check the JSON syntax. Use double quotes for names and text."))
    }
    pub fn offset(&self) -> Result<usize> {
        self.opt("offset")
            .unwrap_or("0")
            .parse::<usize>()
            .ok()
            .filter(|o| *o <= 100000)
            .ok_or_else(bad)
    }
}

pub fn url(page: &str, items: &[(&str, &str)]) -> String {
    let query = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(items.iter().filter(|(_, v)| !v.is_empty()).copied())
        .finish();
    if query.is_empty() {
        page.to_owned()
    } else {
        format!("{page}?{query}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_and_accessors_decode_and_validate_bounds() {
        let q = Form::query("").unwrap();
        assert_eq!(q.get("missing"), "");
        assert_eq!(q.opt("missing"), None);
        assert!(q.required("missing").is_err());
        assert_eq!(q.offset().unwrap(), 0);
        assert_eq!(q.parse("missing", json!({"d":1})).unwrap(), json!({"d":1}));

        let q = Form::query("provider=openai&query=hello+world%21&offset=20&chosen=a&chosen=b&key=sec123&args=%7B%22x%22%3A2%7D").unwrap();
        assert_eq!(q.get("provider"), "openai");
        assert_eq!(q.opt("query"), Some("hello world!"));
        assert_eq!(q.required("provider").unwrap(), "openai");
        assert_eq!(q.offset().unwrap(), 20);
        assert_eq!(q.chosen, vec!["a", "b"]);
        assert!(q.secret.is_some());
        assert_eq!(q.parse("args", json!({})).unwrap(), json!({"x": 2}));

        assert!(Form::query("key=a&key=b").is_err());
        assert!(Form::query("=empty").is_err());
        assert!(Form::query(&format!("{}=v", "a".repeat(129))).is_err());
        assert!(Form::query("offset=abc").unwrap().offset().is_err());
        assert!(Form::query("offset=-1").unwrap().offset().is_err());
        assert!(
            Form::query("args=not-json")
                .unwrap()
                .parse("args", json!({}))
                .is_err()
        );
        assert!(Form::query("a=x%00y").is_err());

        let many = (0..151)
            .map(|i| format!("k{i}=v"))
            .collect::<Vec<_>>()
            .join("&");
        assert!(Form::query(&many).is_err());

        assert_eq!(
            url("models", &[("provider", "openai"), ("query", "a b&c")]),
            "models?provider=openai&query=a+b%26c"
        );
    }

    #[test]
    fn model_selection_cap_allows_1000_and_rejects_1001() {
        let make = |n: usize| {
            (0..n)
                .map(|i| format!("chosen=m{i}"))
                .collect::<Vec<_>>()
                .join("&")
        };
        assert_eq!(Form::query(&make(100)).unwrap().chosen.len(), 100);
        assert_eq!(Form::query(&make(101)).unwrap().chosen.len(), 101);
        assert_eq!(Form::query(&make(1000)).unwrap().chosen.len(), 1000);
        assert!(Form::query(&make(1001)).is_err());
    }
}
