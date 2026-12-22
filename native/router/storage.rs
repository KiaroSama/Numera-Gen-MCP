//! Clean only disposable files created by this router. Never descend into another directory.
use crate::{
    error::{NumeraError, Result},
    runtime_paths::RuntimePaths,
};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use uuid::Uuid;

pub fn managed_path(rt: &RuntimePaths, kind: &str, id: Uuid) -> Result<PathBuf> {
    let dir = match kind {
        "test" | "preview" => &rt.cache,
        "upload" => &rt.temp,
        _ => return Err(NumeraError::runtime()),
    };
    let path = dir.join(format!("numera-{kind}-{id}.tmp"));
    rt.verify(&path)?;
    if dir.canonicalize().map_err(|_| NumeraError::storage())? != *dir {
        return Err(NumeraError::storage());
    }
    Ok(path)
}

fn disposable(name: &str) -> Option<(&'static str, Uuid, u64)> {
    let stem = name.strip_suffix(".tmp")?.strip_prefix("numera-")?;
    let (kind, id) = stem.split_once('-')?;
    let uuid = Uuid::parse_str(id).ok()?;
    if uuid.to_string() != id {
        return None;
    }
    match kind {
        "test" => Some(("test", uuid, 900)),
        "preview" => Some(("preview", uuid, 86400)),
        "upload" => Some(("upload", uuid, 86400)),
        _ => None,
    }
}

fn old_file(file: &Path, seconds: u64, now: SystemTime) -> Option<u64> {
    let meta = fs::symlink_metadata(file).ok()?;
    if !meta.is_file()
        || meta.is_symlink()
        || now.duration_since(meta.modified().ok()?).ok()? < Duration::from_secs(seconds)
    {
        return None;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return None;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return None;
        }
    }
    Some(meta.len())
}

pub fn clean(rt: &RuntimePaths, apply: bool) -> Result<Value> {
    let now = SystemTime::now();
    let (mut considered, mut bytes, mut removed, mut busy) = (0, 0u64, 0, 0);
    let mut limited = false;
    for dir in [&rt.cache, &rt.temp] {
        rt.verify(dir)?;
        if dir.canonicalize().map_err(|_| NumeraError::storage())? != *dir {
            return Err(NumeraError::storage());
        }
        for (n, entry) in fs::read_dir(dir)
            .map_err(|_| NumeraError::storage())?
            .enumerate()
        {
            if n >= 4096 {
                limited = true;
                break;
            }
            let entry = entry.map_err(|_| NumeraError::storage())?;
            let Some((kind, id, age)) = entry.file_name().to_str().and_then(disposable) else {
                continue;
            };
            let path = entry.path();
            let Some(size) = old_file(&path, age, now) else {
                continue;
            };
            if path != managed_path(rt, kind, id)? {
                continue;
            }
            considered += 1;
            bytes = bytes.saturating_add(size);
            if apply {
                let Ok(file) = fs::File::open(&path) else {
                    busy += 1;
                    continue;
                };
                if file.try_lock().is_err() || old_file(&path, age, now) != Some(size) {
                    busy += 1;
                    continue;
                }
                if fs::remove_file(&path).is_ok() {
                    removed += 1;
                } else {
                    busy += 1;
                }
            }
        }
    }
    Ok(
        json!({"dry_run":!apply,"eligible_files":considered,"eligible_bytes":bytes,"removed":removed,"busy":busy,"limited":limited,
        "test_expiry_seconds":900,"cache_expiry_seconds":86400}),
    )
}

pub fn auto(rt: &RuntimePaths) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let threshold = NEXT.load(Ordering::Acquire);
    if threshold <= now
        && NEXT
            .compare_exchange(
                threshold,
                now.saturating_add(3600),
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    {
        let _ = clean(rt, true);
    }
}
