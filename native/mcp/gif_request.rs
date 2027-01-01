//! Validate the local GIF branch before opening any owned output.
use crate::{
    compat::value::Value,
    error::{NumeraError, Result},
    media::{Kind, gif},
    services::media_request::Request,
};
use serde_json::Value as Json;

pub(super) struct GifRequest {
    pub ids: Vec<String>,
    pub sheet: Option<(u32, u32)>,
    pub fps: u16,
    pub loop_count: u16,
    pub max_width: Option<u32>,
}

fn invalid(message: &str) -> NumeraError {
    NumeraError::new("invalid_input", message)
}

fn bounded(params: &Json, key: &str, min: u64, max: u64) -> Result<Option<u64>> {
    params
        .get(key)
        .map(|value| {
            value
                .as_u64()
                .filter(|n| (min..=max).contains(n))
                .ok_or_else(|| invalid(&format!("GIF {key} must be an integer in {min}..={max}.")))
        })
        .transpose()
}

pub(super) fn parse(raw: Value) -> Result<GifRequest> {
    // Use the full public media schema, including its 50-reference limit.
    let request = Request::parse_with_limits(raw, true)?;
    let params = &request.parameters;
    let cols = bounded(params, "columns", 1, 16)?.map(|v| v as u32);
    let rows = bounded(params, "rows", 1, 16)?.map(|v| v as u32);
    let sheet = match (cols, rows) {
        (Some(c), Some(r)) if (2..=gif::MAX_FRAMES as u32).contains(&(c * r)) => Some((c, r)),
        (None, None) => None,
        _ => return Err(invalid("Specify a valid GIF spritesheet grid.")),
    };
    let fps =
        bounded(params, "fps", 1, gif::MAX_FPS as u64)?.map_or(gif::DEFAULT_FPS, |v| v as u16);
    let loop_count = bounded(params, "loop_count", 0, u16::MAX as u64)?.unwrap_or(0) as u16;
    let max_width = bounded(params, "max_width", 32, gif::MAX_DIMENSION as u64)?
        .map(|v| v as u32);
    let ids = request
        .references
        .into_iter()
        .map(|reference| {
            if reference.kind != Kind::Image {
                return Err(invalid("GIF references must be owned image outputs."));
            }
            reference
                .output_id
                .ok_or_else(|| invalid("GIF references must be owned image outputs."))
        })
        .collect::<Result<Vec<_>>>()?;
    if (sheet.is_some() && ids.len() != 1)
        || (sheet.is_none() && !(2..=gif::MAX_FRAMES).contains(&ids.len()))
    {
        return Err(invalid(
            "Select one spritesheet or at least two ordered image outputs.",
        ));
    }
    Ok(GifRequest {
        ids,
        sheet,
        fps,
        loop_count,
        max_width,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn valid_ordered_frames_and_spritesheets_keep_controls() {
        let first = json!({"kind":"image","role":"frame","output_id":"123e4567-e89b-12d3-a456-426614174000"});
        let second = json!({"kind":"image","role":"frame","output_id":"123e4567-e89b-12d3-a456-426614174001"});
        let frames = parse(
            Value::from_serde(&json!({"mode":"image-to-gif","references":[first.clone(),second],"parameters":{"fps":30,"loop_count":65535,"max_width":1024}})).unwrap(),
        )
        .unwrap();
        assert_eq!(frames.ids[0], first["output_id"].as_str().unwrap());
        assert_eq!(frames.ids[1], "123e4567-e89b-12d3-a456-426614174001");
        assert_eq!(frames.sheet, None);
        assert_eq!(frames.fps, 30);
        assert_eq!(frames.loop_count, 65535);
        assert_eq!(frames.max_width, Some(1024));
        let sheet = parse(
            Value::from_serde(&json!({"mode":"image-to-gif","references":[first],"parameters":{"columns":2,"rows":2}})).unwrap(),
        )
        .unwrap();
        assert_eq!(sheet.sheet, Some((2, 2)));
        assert_eq!(sheet.fps, gif::DEFAULT_FPS);
        assert_eq!(sheet.loop_count, 0);
    }
}
