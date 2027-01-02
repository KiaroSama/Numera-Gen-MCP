//! Exact FLUX Outpainting contract; source bytes have already passed media inspection.
use super::{Input, Operation, data, invalid};
use crate::{error::Result, media::Kind, router::catalog::Model};
use serde_json::{Value, json};

pub(crate) fn is_bfl_outpainting(model: &Model) -> bool {
    model.provider == "bfl" && model.engine == "bfl-image" && model.id == "flux-outpainting"
}

fn canvas(parameters: &Value) -> Result<(i64, i64)> {
    let dimension = |key: &str| {
        parameters[key]
            .as_i64()
            .filter(|n| (64..=32768).contains(n))
            .ok_or_else(|| invalid("Enter width and height as whole pixels, at least 64 each."))
    };
    let (w, h) = (dimension("width")?, dimension("height")?);
    if w * h > 4_194_304 {
        return Err(invalid("The FLUX Outpainting canvas is limited to 4,194,304 pixels."));
    }
    Ok((w, h))
}

/// Validate actual inspected source dimensions, not preflight placeholder bytes.
pub(crate) fn validate_placement(parameters: &Value, source_w: u64, source_h: u64) -> Result<()> {
    let (w, h) = canvas(parameters)?;
    let crop = parameters["auto_crop"].as_bool().unwrap_or(false);
    let check_axis = |canvas: i64, source: u64, key: &str| {
        let source = i64::try_from(source)
            .map_err(|_| invalid("The inspected source dimensions are invalid."))?;
        if source <= 0 {
            return Err(invalid("The inspected source dimensions are invalid."));
        }
        let offset = parameters[key]
            .as_i64()
            .unwrap_or_else(|| (canvas - source) / 2);
        let end = offset
            .checked_add(source)
            .ok_or_else(|| invalid("The source placement is invalid."))?;
        if (!crop && (offset < 0 || end > canvas || source > canvas))
            || (crop && (end <= 0 || offset >= canvas))
        {
            return Err(invalid(
                "Place the source inside the canvas or enable cropping for a partial overlap.",
            ));
        }
        Ok(())
    };
    check_axis(w, source_w, "reference_offset_x")?;
    check_axis(h, source_h, "reference_offset_y")
}

pub(super) fn prepare(input: &Input<'_>) -> Result<Operation> {
    let base = input.connection["baseUrl"]
        .as_str()
        .and_then(|s| s.trim_end_matches('/').strip_suffix("/v1"))
        .ok_or_else(|| invalid("Use a direct BFL API connection."))?;
    super::tasks::bfl_base(base)?;
    canvas(input.parameters)?;
    let source = input.one(Kind::Image, &["image", "base", "reference"])?;
    if !source.url.starts_with("data:image/") {
        return Err(invalid("FLUX Outpainting requires an encoded source image."));
    }
    let mut body = input.parameters.clone();
    body["input_image"] = json!(data(&source.url)?);
    if let Some(prompt) = input
        .request
        .prompt
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        body["prompt"] = json!(prompt);
    }
    Ok(Operation::new("flux-tools/outpainting-v1", body))
}
