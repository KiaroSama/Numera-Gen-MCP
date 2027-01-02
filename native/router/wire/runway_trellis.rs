//! Trellis 2 has a distinct image-to-mesh contract from other Runway 3D models.
use super::{Input, Kind, Model, Operation, Result, invalid, json};

pub(super) fn is_model(model: &Model) -> bool {
    model.provider == "runway" && model.engine == "runway-3d" && model.id == "trellis_2"
}

pub(super) fn prepare(input: &Input<'_>) -> Result<Operation> {
    if input.request.mode != "image-to-3d"
        || input
            .request
            .prompt
            .as_deref()
            .is_some_and(|prompt| !prompt.trim().is_empty())
        || input
            .parameters
            .as_object()
            .is_none_or(|params| !params.is_empty())
    {
        return Err(invalid(
            "Trellis 2 requires image-to-3d without a prompt or custom controls.",
        ));
    }
    input.one(Kind::Image, &["image", "base", "reference"])?;
    Ok(Operation::new(
        "image_to_mesh",
        json!({"model":input.model.id,"imageUri":input.public(0)?}),
    ))
}
