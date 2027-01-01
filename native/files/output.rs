use crate::compat::value::{Value, json};
use crate::{
    error::{NumeraError, Result},
    files::{
        images::{Image, inspect},
        paths::{output_directory, safe_relative},
    },
    jobs::{Receipt, Store},
};
use std::{fs, io::Read, path::Path};
use uuid::Uuid;

struct Temporary(std::path::PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub struct Publication<'a> {
    pub id: &'a str,
    pub index: u32,
    pub subdir: Option<&'a str>,
    pub prefix: Option<&'a str>,
    pub deviations: &'a [String],
    pub expected: Option<&'a Receipt>,
    pub stable: bool,
}

pub fn save(
    image: &Image,
    config: &Value,
    store: &mut Store,
    publication: Publication<'_>,
) -> Result<Value> {
    publish(
        &image.bytes,
        &image.sha256,
        &image.extension,
        json!({"mime_type":image.mime,"width":image.width,"height":image.height,"has_alpha":image.alpha}),
        config,
        store,
        publication,
    )
}

pub fn save_media(
    kind: crate::media::Kind,
    role: &str,
    bytes: &[u8],
    config: &Value,
    store: &mut Store,
    publication: Publication<'_>,
) -> Result<Value> {
    let verified = crate::media::inspect(
        kind,
        bytes,
        config["files"]["maxOutputBytes"]
            .as_u64()
            .unwrap_or(50 * 1024 * 1024) as usize,
        config["files"]["maxPixels"].as_u64().unwrap_or(64000000),
    )?;
    let hash = crate::compat::hash::sha256(bytes);
    let metadata = Value::from_serde(&serde_json::json!({"kind":kind.as_str(),"role":role,
        "mime_type":verified.mime,"format":verified.format,"media":verified.metadata}))?;
    publish(
        bytes,
        &hash,
        &verified.format,
        metadata,
        config,
        store,
        publication,
    )
}

fn publish(
    bytes: &[u8],
    hash: &str,
    extension: &str,
    metadata: Value,
    config: &Value,
    store: &mut Store,
    publication: Publication<'_>,
) -> Result<Value> {
    let Publication {
        id,
        index,
        subdir,
        prefix,
        deviations,
        expected,
        stable,
    } = publication;
    let error = || {
        NumeraError::new("output_file_error","Cannot save verified original; retained results can be recovered with get_job. Do not resubmit automatically.").stage("storage")
    };
    let root = Path::new(config["outputDir"].as_str().ok_or_else(error)?);
    let directory = output_directory(root, subdir)?;
    if let Some(prefix) = prefix {
        safe_relative(prefix)?;
        if prefix.contains(['/', '\\']) {
            return Err(NumeraError::new(
                "invalid_input",
                "Filename prefix cannot contain directories.",
            ));
        }
    }
    let filename = |output_id: &str| -> Result<String> {
        Ok(directory
            .join(format!(
                "{}{}-{}-{}.{}",
                prefix.map(|s| format!("{s}-")).unwrap_or_default(),
                id,
                index,
                output_id,
                extension
            ))
            .to_string_lossy()
            .into_owned())
    };
    let item = if stable {
        Some(store.publication(id, index, filename, expected)?)
    } else {
        None
    };
    let output_id = item
        .as_ref()
        .map(|item| item.output_id.clone())
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let target = std::path::PathBuf::from(match &item {
        Some(item) => item.target.as_ref().ok_or_else(error)?.clone(),
        None => filename(&output_id)?,
    });
    let parent = fs::canonicalize(target.parent().ok_or_else(error)?).map_err(|_| error())?;
    if parent != directory || !parent.starts_with(fs::canonicalize(root).map_err(|_| error())?) {
        return Err(NumeraError::new(
            "permission_denied",
            "Retained output target does not match the configured output directory.",
        ));
    }
    if item
        .as_ref()
        .is_some_and(|item| item.sha256.as_deref() != Some(hash))
    {
        return Err(NumeraError::new(
            "output_file_error",
            "Retained output hash does not match image bytes.",
        )
        .stage("storage"));
    }
    if item.as_ref().is_some_and(|item| item.phase == "committed") {
        return store.output(&output_id);
    }
    let temporary = Temporary(directory.join(format!(".{}-{}.tmp", output_id, Uuid::new_v4())));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary.0).map_err(|_| error())?;
    store
        .persistence
        .write(&mut file, bytes)
        .and_then(|_| store.persistence.sync(&file))
        .map_err(|_| error())?;
    drop(file);
    if stable && !store.owns(id, expected)? {
        return Err(NumeraError::new(
            "outcome_unknown",
            "Output writer lease changed before publication.",
        )
        .stage("storage"));
    }
    match store.persistence.link(&temporary.0, &target) {
        Ok(()) => {}
        Err(e) if stable && e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => return Err(error()),
    }
    store
        .persistence
        .unlink(&temporary.0)
        .map_err(|_| error())?;
    #[cfg(unix)]
    fs::File::open(&directory)
        .and_then(|f| f.sync_all())
        .map_err(|_| error())?;
    let resolved = fs::canonicalize(&target).map_err(|_| error())?;
    if !same_physical_path(&resolved, &target) || !resolved.starts_with(&parent) {
        return Err(NumeraError::new(
            "permission_denied",
            "Published image path changed during storage.",
        ));
    }
    let saved = read_bytes(&target, config).map_err(|_| error())?;
    if crate::compat::hash::sha256(&saved) != hash {
        return Err(
            NumeraError::new("output_file_error", "Saved image hash mismatch.").stage("storage"),
        );
    }
    if metadata.get("kind").is_none() {
        let verified = inspect(saved.clone(), config, None).map_err(|_| error())?;
        if metadata["width"] != verified.width
            || metadata["height"] != verified.height
            || metadata["mime_type"] != verified.mime.as_str()
            || metadata["has_alpha"] != verified.alpha
        {
            return Err(error());
        }
    }
    let mut output = json!({
        "output_id": output_id,
        "request_id": id,
        "path": target.to_str().ok_or_else(error)?,
    });
    for (key, value) in metadata.as_object().ok_or_else(error)? {
        output[key] = value.clone();
    }
    output["bytes"] = json!(saved.len());
    output["sha256"] = json!(hash);
    if stable {
        store
            .commit(id, index, &output, deviations, expected)
            .map_err(|_| error())?;
    } else {
        store.add_output(&output).map_err(|_| error())?;
    }
    Ok(output)
}

/// Strips Windows extended-length verbatim prefixes (`\\?\` / `\\?\UNC\`) for clean display and copying.
pub fn strip_windows_unc(text: &str) -> String {
    if let Some(unc) = text.strip_prefix("\\\\?\\UNC\\") {
        format!("\\\\{unc}")
    } else {
        text.strip_prefix("\\\\?\\").unwrap_or(text).to_owned()
    }
}

/// Normalizes the `"path"` field of an output record for display without mutating stored identity.
pub fn clean_output_record(mut output: Value) -> Value {
    if let Some(raw) = output["path"].as_str().map(str::to_owned) {
        output["path"] = json!(strip_windows_unc(&raw));
    }
    output
}

/// Strips Windows extended-length verbatim prefixes (`\\?\` / `\\?\UNC\`) on MCP JSON responses
/// without mutating canonical journal paths stored on disk.
pub fn clean_mcp_paths(value: &mut Value) {
    if let Some(raw) = value.get("path").and_then(Value::as_str).map(str::to_owned) {
        value["path"] = json!(strip_windows_unc(&raw));
    }
    if let Some(outputs) = value.get_mut("outputs").and_then(Value::as_array_mut) {
        for item in outputs.iter_mut() {
            if let Some(raw) = item.get("path").and_then(Value::as_str).map(str::to_owned) {
                item["path"] = json!(strip_windows_unc(&raw));
            }
        }
    }
    if let Some(jobs) = value.get_mut("jobs").and_then(Value::as_array_mut) {
        for job in jobs.iter_mut() {
            if let Some(outputs) = job.get_mut("outputs").and_then(Value::as_array_mut) {
                for item in outputs.iter_mut() {
                    if let Some(raw) = item.get("path").and_then(Value::as_str).map(str::to_owned) {
                        item["path"] = json!(strip_windows_unc(&raw));
                    }
                }
            }
        }
    }
}

fn same_physical_path(left: &Path, right: &Path) -> bool {
    #[cfg(windows)]
    {
        strip_windows_unc(&left.to_string_lossy()) == strip_windows_unc(&right.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        left == right
    }
}

fn read_image(path: &Path, config: &Value) -> Result<Image> {
    inspect(read_bytes(path, config)?, config, None)
}

fn read_bytes(path: &Path, config: &Value) -> Result<Vec<u8>> {
    let limit = config["files"]["maxOutputBytes"]
        .as_u64()
        .unwrap_or(50 * 1024 * 1024);
    let mut file = fs::File::open(path)
        .map_err(|_| NumeraError::new("output_file_error", "Owned output file is missing."))?;
    let metadata = file.metadata().map_err(|_| NumeraError::storage())?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(NumeraError::new(
            "output_file_error",
            "Owned output exceeds bounded regular-file limits.",
        ));
    }
    let mut bytes = Vec::new();
    Read::by_ref(&mut file)
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| NumeraError::storage())?;
    if bytes.len() as u64 > limit {
        return Err(NumeraError::new(
            "output_file_error",
            "Owned output exceeds byte bound.",
        ));
    }
    Ok(bytes)
}

pub fn owned_media(config: &Value, store: &Store, id: &str) -> Result<(Value, Vec<u8>)> {
    let output = store.output(id)?;
    owned_media_from_record(config, output)
}

fn resolve_owned_path(raw: &Path, root: &Path) -> Result<(std::path::PathBuf, std::path::PathBuf)> {
    if let Ok(path) = fs::canonicalize(raw) {
        if !path.starts_with(root) || !same_physical_path(raw, &path) {
            return Err(NumeraError::new(
                "permission_denied",
                "Owned output path changed or escapes its root.",
            ));
        }
        return Ok((raw.to_path_buf(), path));
    }
    // Heal legacy paths relocated into the current outputDir (for example after v1 -> v2 cutover).
    let text = raw.to_string_lossy();
    let lower = text.to_ascii_lowercase();
    let rel_tail = lower
        .rfind("\\outputs\\")
        .map(|i| &text[i + "\\outputs\\".len()..])
        .or_else(|| {
            lower
                .rfind("/outputs/")
                .map(|i| &text[i + "/outputs/".len()..])
        });
    if let Some(tail) = rel_tail {
        let mut candidate = root.to_path_buf();
        for part in tail.split(['/', '\\']) {
            if part.is_empty() || part == "." || part == ".." || part.contains(':') {
                return Err(NumeraError::new(
                    "output_file_error",
                    "Owned output file is missing.",
                ));
            }
            candidate.push(part);
        }
        if let Ok(resolved) = fs::canonicalize(&candidate)
            && resolved.starts_with(root)
            && same_physical_path(&candidate, &resolved)
        {
            return Ok((candidate, resolved));
        }
    }
    Err(NumeraError::new(
        "output_file_error",
        "Owned output file is missing.",
    ))
}

pub fn owned_media_from_record(config: &Value, output: Value) -> Result<(Value, Vec<u8>)> {
    let root = fs::canonicalize(
        config["outputDir"]
            .as_str()
            .ok_or_else(NumeraError::storage)?,
    )
    .map_err(|_| NumeraError::storage())?;
    let raw = Path::new(output["path"].as_str().ok_or_else(NumeraError::storage)?);
    let (_checked_raw, path) = resolve_owned_path(raw, &root)?;
    let bytes = read_bytes(&path, config)?;
    if output["sha256"].as_str() != Some(crate::compat::hash::sha256(&bytes).as_str()) {
        return Err(NumeraError::new(
            "output_file_error",
            "Owned output bytes changed after storage.",
        ));
    }
    let kind = match output.get("kind") {
        None => crate::media::Kind::Image,
        Some(value) => {
            serde_json::from_str(&value.to_string()).map_err(|_| NumeraError::storage())?
        }
    };
    let inspected = crate::media::inspect(
        kind,
        &bytes,
        config["files"]["maxOutputBytes"]
            .as_u64()
            .unwrap_or(50 * 1024 * 1024) as usize,
        config["files"]["maxPixels"].as_u64().unwrap_or(64000000),
    )?;
    if output["mime_type"].as_str() != Some(inspected.mime.as_str())
        || output["bytes"].as_u64() != Some(bytes.len() as u64)
    {
        return Err(NumeraError::new(
            "output_file_error",
            "Owned output metadata differs from its original.",
        ));
    }
    if let Some(format) = output.get("format")
        && format.as_str() != Some(inspected.format.as_str())
    {
        return Err(NumeraError::new(
            "output_file_error",
            "Owned media format changed.",
        ));
    }
    if let Some(metadata) = output.get("media")
        && metadata != &Value::from_serde(&inspected.metadata)?
    {
        return Err(NumeraError::new(
            "output_file_error",
            "Owned media metadata changed.",
        ));
    }
    Ok((output, bytes))
}

/// Deletes an owned output file (if present inside `outputDir`) and removes its SQLite row.
pub fn delete_owned_output(config: &Value, store: &Store, id: &str) -> Result<Value> {
    let output = store.output(id)?;
    let root = fs::canonicalize(
        config["outputDir"]
            .as_str()
            .ok_or_else(NumeraError::storage)?,
    )
    .map_err(|_| NumeraError::storage())?;
    let mut file_removed = false;
    let display_path = output["path"]
        .as_str()
        .map(strip_windows_unc)
        .unwrap_or_default();
    if let Some(raw_str) = output["path"].as_str() {
        let raw = Path::new(raw_str);
        if let Ok((_checked, resolved)) = resolve_owned_path(raw, &root)
            && resolved.is_file()
        {
            // A path can have been reused after the original was moved or replaced.
            // Require the recorded original bytes before removing the filesystem entry.
            let bytes = read_bytes(&resolved, config)?;
            if output["sha256"].as_str() != Some(crate::compat::hash::sha256(&bytes).as_str())
                || output["bytes"].as_u64() != Some(bytes.len() as u64)
            {
                return Err(NumeraError::new(
                    "output_file_error",
                    "Owned output bytes changed; the file and record were not removed.",
                ));
            }
            fs::remove_file(&resolved).map_err(|_| NumeraError::storage())?;
            file_removed = true;
        }
    }
    store.delete_output(id)?;
    Ok(json!({
        "output_id": id,
        "deleted": true,
        "file_removed": file_removed,
        "path": display_path,
    }))
}

pub fn owned(config: &Value, store: &Store, id: &str) -> Result<(Value, Image)> {
    let output = store.output(id)?;
    owned_from_record(config, output)
}

pub fn owned_from_record(config: &Value, output: Value) -> Result<(Value, Image)> {
    let root = fs::canonicalize(
        config["outputDir"]
            .as_str()
            .ok_or_else(NumeraError::storage)?,
    )
    .map_err(|_| NumeraError::storage())?;
    let raw = Path::new(output["path"].as_str().ok_or_else(NumeraError::storage)?);
    let (_checked_raw, path) = resolve_owned_path(raw, &root)?;
    let image = read_image(&path, config)?;
    if Some(image.sha256.as_str()) != output["sha256"].as_str() {
        return Err(NumeraError::new(
            "output_file_error",
            "Owned output bytes changed after storage.",
        ));
    }
    Ok((output, image))
}

#[cfg(test)]
mod v24_path_tests {
    use super::*;

    #[test]
    fn strip_windows_unc_cleans_verbatim_prefixes() {
        assert_eq!(
            strip_windows_unc(r"\\?\G:\Numera\outputs\a.png"),
            r"G:\Numera\outputs\a.png"
        );
        assert_eq!(
            strip_windows_unc(r"\\?\UNC\server\share\a.png"),
            r"\\server\share\a.png"
        );
        assert_eq!(strip_windows_unc("/tmp/out/a.png"), "/tmp/out/a.png");
        let rec = clean_output_record(json!({"path": r"\\?\G:\out\x.png", "output_id": "1"}));
        assert_eq!(rec["path"].as_str(), Some(r"G:\out\x.png"));
        let unchanged = clean_output_record(json!({"output_id": "2"}));
        assert!(unchanged.get("path").is_none());

        let mut single = json!({"path": r"\\?\G:\out\a.png"});
        clean_mcp_paths(&mut single);
        assert_eq!(single["path"], r"G:\out\a.png");

        let mut with_outputs = json!({
            "outputs": [
                {"path": r"\\?\G:\out\b.png"},
                {"path": r"\\?\UNC\srv\sh\c.png"},
                {"output_id": "no-path"}
            ]
        });
        clean_mcp_paths(&mut with_outputs);
        assert_eq!(with_outputs["outputs"][0]["path"], r"G:\out\b.png");
        assert_eq!(with_outputs["outputs"][1]["path"], r"\\srv\sh\c.png");
        assert!(with_outputs["outputs"][2].get("path").is_none());

        let mut with_jobs = json!({
            "jobs": [
                {"outputs": [{"path": r"\\?\G:\out\d.png"}]},
                {"status": "failed"}
            ]
        });
        clean_mcp_paths(&mut with_jobs);
        assert_eq!(with_jobs["jobs"][0]["outputs"][0]["path"], r"G:\out\d.png");
        assert_eq!(with_jobs["jobs"][1]["status"], "failed");
    }

    #[test]
    fn delete_owned_output_removes_file_and_record_and_handles_missing() {
        let dir = std::env::temp_dir().join(format!("numera-del-test-{}", Uuid::new_v4()));
        let out_dir = dir.join("outputs");
        fs::create_dir_all(&out_dir).unwrap();
        let mut store = Store::open(&dir).unwrap();
        let cfg = json!({"outputDir": out_dir.to_str().unwrap()});
        assert!(delete_owned_output(&cfg, &store, "missing-id").is_err());

        let file_path = out_dir.join("sample.png");
        fs::write(&file_path, b"tiny").unwrap();
        store
            .prepare(
                crate::jobs::Receipt::new(json!({
                    "request_id": "req-1",
                    "model": "gpt-image-2",
                    "connection": "oa",
                    "cost_usd": 0.04,
                    "cost_source": "stored",
                })),
                "req-1",
                "req-1",
            )
            .unwrap();
        let id1 = Uuid::new_v4().to_string();
        let rec1 = json!({
            "output_id": id1,
            "request_id": "req-1",
            "path": file_path.to_str().unwrap(),
            "mime_type": "image/png",
            "width": 1,
            "height": 1,
            "has_alpha": false,
            "bytes": 4,
            "sha256": crate::compat::hash::sha256(b"tiny"),
        });
        store.add_output(&rec1).unwrap();
        let enriched = store.list_outputs_enriched(0, 10).unwrap();
        assert_eq!(enriched.len(), 1);
        assert_eq!(enriched[0]["model"].as_str(), Some("gpt-image-2"));
        assert_eq!(enriched[0]["connection"].as_str(), Some("oa"));
        assert_eq!(enriched[0]["cost_usd"].as_f64(), Some(0.04));
        assert_eq!(enriched[0]["cost_source"].as_str(), Some("stored"));
        // A different file at the recorded path is not the owned original.
        // Same length deliberately isolates hash validation from a size check.
        fs::write(&file_path, b"swap").unwrap();
        assert_eq!(
            delete_owned_output(&cfg, &store, &id1).unwrap_err().code,
            "output_file_error"
        );
        assert_eq!(fs::read(&file_path).unwrap(), b"swap");
        assert_eq!(store.output(&id1).unwrap()["output_id"], id1);
        fs::write(&file_path, b"tiny").unwrap();
        let del1 = delete_owned_output(&cfg, &store, &id1).unwrap();
        assert_eq!(del1["deleted"], true);
        assert_eq!(del1["file_removed"], true);
        assert!(!file_path.exists());

        let id2 = Uuid::new_v4().to_string();
        let rec2 = json!({
            "output_id": id2,
            "request_id": "req-2",
            "path": out_dir.join("already-gone.png").to_str().unwrap(),
            "mime_type": "image/png",
            "width": 1,
            "height": 1,
            "has_alpha": false,
            "bytes": 4,
            "sha256": crate::compat::hash::sha256(b"tiny"),
        });
        store.add_output(&rec2).unwrap();
        let del2 = delete_owned_output(&cfg, &store, &id2).unwrap();
        assert_eq!(del2["deleted"], true);
        assert_eq!(del2["file_removed"], false);
        let _ = fs::remove_dir_all(&dir);
    }
}
