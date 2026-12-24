//! CLI entry for `Numera-Gen gif` (build animated GIFs from owned Library images or spritesheets).
use crate::{
    compat::value::Value as Compat,
    config,
    error::{NumeraError, Result},
    files::{
        images::inspect,
        output::{self, Publication},
    },
    jobs::Store,
    media::gif,
};
use serde_json::json;
use std::{collections::HashMap, path::Path};
use uuid::Uuid;

pub fn build_and_save(
    config: &Compat,
    store: &mut Store,
    output_ids: &[String],
    spritesheet: Option<(u32, u32)>,
    fps: u16,
    loop_count: u16,
    max_width: Option<u32>,
) -> Result<serde_json::Value> {
    let max_bytes = config["files"]["maxOutputBytes"]
        .as_u64()
        .unwrap_or(50 * 1024 * 1024) as usize;
    let gif_bytes = if let Some((cols, rows)) = spritesheet {
        let id = output_ids
            .first()
            .ok_or_else(|| NumeraError::new("invalid_input", "Select one spritesheet image."))?;
        let (_, bytes) = output::owned_media(config, store, id)?;
        gif::encode_from_spritesheet(&bytes, cols, rows, fps, loop_count, max_width, max_bytes)?
    } else {
        let mut frames = Vec::with_capacity(output_ids.len());
        for id in output_ids {
            let (_, bytes) = output::owned_media(config, store, id)?;
            frames.push(bytes);
        }
        gif::encode_from_frames(&frames, fps, loop_count, max_width, max_bytes)?
    };
    let req_id = Uuid::new_v4().to_string();
    let verified = inspect(gif_bytes, config, None)?;
    let saved = output::save(
        &verified,
        config,
        store,
        Publication {
            id: &req_id,
            index: 0,
            subdir: Some("gifs"),
            prefix: Some("gif"),
            deviations: &[],
            expected: None,
            stable: false,
        },
    )?;
    let out_id = saved["output_id"].as_str().unwrap_or("");
    let path = saved["path"].as_str().unwrap_or("");
    Ok(json!({
        "request_id": req_id,
        "output_id": out_id,
        "path": path,
        "mime_type": "image/gif",
        "width": verified.width,
        "height": verified.height,
        "bytes": verified.bytes.len(),
        "sha256": verified.sha256,
        "fps": fps,
        "loop_count": loop_count,
    }))
}

pub fn run(args: &[String], root: &Path, env: &HashMap<String, String>) -> Result<String> {
    let mut outputs: Vec<String> = Vec::new();
    let mut cols: Option<u32> = None;
    let mut rows: Option<u32> = None;
    let mut fps: u16 = gif::DEFAULT_FPS;
    let mut loop_count: u16 = 0;
    let mut max_width: Option<u32> = None;
    let mut passthrough = Vec::new();
    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--outputs" | "--spritesheet" => {
                idx += 1;
                let raw = args.get(idx).ok_or_else(|| {
                    NumeraError::new(
                        "invalid_input",
                        "Missing value for --outputs/--spritesheet.",
                    )
                })?;
                for part in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    Uuid::parse_str(part).map_err(|_| {
                        NumeraError::new("invalid_input", "Output IDs must be valid UUIDs.")
                    })?;
                    outputs.push(part.to_owned());
                }
            }
            "--cols" => {
                idx += 1;
                cols =
                    Some(args.get(idx).and_then(|s| s.parse().ok()).ok_or_else(|| {
                        NumeraError::new("invalid_input", "--cols must be 1..=16.")
                    })?);
            }
            "--rows" => {
                idx += 1;
                rows =
                    Some(args.get(idx).and_then(|s| s.parse().ok()).ok_or_else(|| {
                        NumeraError::new("invalid_input", "--rows must be 1..=16.")
                    })?);
            }
            "--fps" => {
                idx += 1;
                fps = args
                    .get(idx)
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(|| NumeraError::new("invalid_input", "--fps must be 1..=30."))?;
            }
            "--loop" => {
                idx += 1;
                loop_count = args.get(idx).and_then(|s| s.parse().ok()).ok_or_else(|| {
                    NumeraError::new("invalid_input", "--loop must be 0..=65535.")
                })?;
            }
            "--width" => {
                idx += 1;
                max_width = Some(args.get(idx).and_then(|s| s.parse().ok()).ok_or_else(|| {
                    NumeraError::new("invalid_input", "--width must be 32..=1024.")
                })?);
            }
            "--config" => {
                passthrough.push(args[idx].clone());
                idx += 1;
                if let Some(v) = args.get(idx) {
                    passthrough.push(v.clone());
                }
            }
            other if other.starts_with("--config=") => passthrough.push(other.to_owned()),
            other => {
                return Err(NumeraError::new(
                    "invalid_input",
                    &format!("Unknown gif flag: {other}"),
                ));
            }
        }
        idx += 1;
    }
    let sheet = match (cols, rows) {
        (Some(c), Some(r)) => Some((c, r)),
        (None, None) => None,
        _ => {
            return Err(NumeraError::new(
                "invalid_input",
                "Specify both --cols and --rows for spritesheet mode.",
            ));
        }
    };
    let config = config::load_config(&passthrough, env, root)?;
    let state_dir = config.value["stateDir"]
        .as_str()
        .ok_or_else(NumeraError::runtime)?;
    let mut store = Store::open(Path::new(state_dir))?;
    let res = build_and_save(
        &config.value,
        &mut store,
        &outputs,
        sheet,
        fps,
        loop_count,
        max_width,
    )?;
    serde_json::to_string_pretty(&res).map_err(|_| NumeraError::runtime())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gif_cli_parses_and_rejects_invalid_flags() {
        let root = std::env::temp_dir();
        let env = HashMap::new();
        assert!(run(&["--outputs".into()], &root, &env).is_err());
        assert!(run(&["--spritesheet".into()], &root, &env).is_err());
        assert!(run(&["--outputs".into(), "bad-id".into()], &root, &env).is_err());
        assert!(run(&["--cols".into()], &root, &env).is_err());
        assert!(run(&["--rows".into()], &root, &env).is_err());
        assert!(run(&["--cols".into(), "0".into()], &root, &env).is_err());
        assert!(run(&["--rows".into(), "2".into()], &root, &env).is_err());
        assert!(run(&["--cols".into(), "2".into()], &root, &env).is_err());
        assert!(run(&["--fps".into(), "abc".into()], &root, &env).is_err());
        assert!(run(&["--loop".into(), "abc".into()], &root, &env).is_err());
        assert!(run(&["--width".into(), "abc".into()], &root, &env).is_err());
        assert!(run(&["--unknown".into()], &root, &env).is_err());
        assert!(
            run(
                &[
                    "--cols".into(),
                    "2".into(),
                    "--rows".into(),
                    "2".into(),
                    "--config=/nonexistent-numera-gif.json".into()
                ],
                &root,
                &env
            )
            .is_err()
        );
        assert!(
            run(
                &["--config".into(), "/nonexistent-numera-gif.json".into()],
                &root,
                &env
            )
            .is_err()
        );
    }
}
