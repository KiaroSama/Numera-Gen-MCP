//! Per-model Replicate prediction request builders with strict reference-role validation.
use super::{Input, Operation, invalid};
use crate::{error::Result, media::Kind};
use serde_json::{Value, json};

pub(super) fn prepare_image(input: &Input<'_>) -> Result<Operation> {
    let id = input.model.id.as_str();
    let mut body = input.parameters.clone();

    if matches!(id, "prunaai/p-image-edit" | "prunaai/p-image-edit-lora") {
        body["prompt"] = json!(input.prompt()?);
        let images = input.images()?;
        if images.is_empty() || images.len() > 5 {
            return Err(invalid(
                "Pruna P-Image Edit requires 1 to 5 ordered source images.",
            ));
        }
        body["images"] = json!(images);
        return Ok(Operation::new(
            format!("models/{id}/predictions"),
            json!({"input": body}),
        ));
    }

    if matches!(
        id,
        "black-forest-labs/flux-kontext-pro" | "black-forest-labs/flux-kontext-max"
    ) {
        body["prompt"] = json!(input.prompt()?);
        if input.request.mode == "image-to-image" || !input.refs.is_empty() {
            let img = input.one(Kind::Image, &["image", "base", "reference"])?;
            body["input_image"] = json!(img.url);
        }
        return Ok(Operation::new(
            format!("models/{id}/predictions"),
            json!({"input": body}),
        ));
    }

    if matches!(
        id,
        "ideogram-ai/ideogram-4-5-precise-edit" | "ideogram-ai/ideogram-4-6-precise-edit"
    ) {
        body["prompt"] = json!(input.prompt()?);
        let mut base: Option<&str> = None;
        let mut mask: Option<&str> = None;
        for r in input.refs {
            if r.kind != Kind::Image {
                return Err(invalid("Ideogram Precise Edit accepts image inputs only."));
            }
            match r.role.as_str() {
                "image" | "base" | "reference" if base.is_none() => base = Some(&r.url),
                "mask" if mask.is_none() => mask = Some(&r.url),
                _ => {
                    return Err(invalid(
                        "Ideogram Precise Edit accepts one base image and an optional mask.",
                    ));
                }
            }
        }
        let img =
            base.ok_or_else(|| invalid("Ideogram Precise Edit requires a base source image."))?;
        body["image"] = json!(img);
        if let Some(m) = mask {
            body["mask"] = json!(m);
        }
        return Ok(Operation::new(
            format!("models/{id}/predictions"),
            json!({"input": body}),
        ));
    }

    if id == "flux-kontext-apps/restore-image" {
        if let Some(text) = input
            .request
            .prompt
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            body["prompt"] = json!(text);
        }
        let img = input.one(Kind::Image, &["image", "base", "reference"])?;
        body["input_image"] = json!(img.url);
        return Ok(Operation::new(
            format!("models/{id}/predictions"),
            json!({"input": body}),
        ));
    }

    if id == "flux-kontext-apps/text-removal" {
        body["prompt"] = json!(input.prompt()?);
        let img = input.one(Kind::Image, &["image", "base", "reference"])?;
        body["input_image"] = json!(img.url);
        return Ok(Operation::new(
            format!("models/{id}/predictions"),
            json!({"input": body}),
        ));
    }

    body["prompt"] = json!(input.prompt()?);
    if !input.refs.is_empty() {
        let images = input.images()?;
        if images.len() == 1 {
            body["image"] = json!(images[0]);
        } else {
            body["images"] = json!(images);
        }
    }
    Ok(Operation::new(
        format!("models/{id}/predictions"),
        json!({"input": body}),
    ))
}

pub(super) fn prepare_media(input: &Input<'_>) -> Result<Operation> {
    let id = input.model.id.as_str();
    let mut body = input.parameters.clone();

    if id == "tencent/hunyuan-3d-3.6" {
        let has_prompt = input
            .request
            .prompt
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());
        let has_image = !input.refs.is_empty();
        if has_prompt == has_image {
            return Err(invalid(
                "Hunyuan 3D 3.6 requires either a prompt or a single reference image, not both.",
            ));
        }
        if let Some(fc) = body["face_count"].as_u64()
            && !(40_000..=1_500_000).contains(&fc)
        {
            return Err(invalid(
                "Hunyuan 3D 3.6 face_count must be between 40,000 and 1,500,000.",
            ));
        }
        if let Some(gt) = body["generate_type"].as_str()
            && !matches!(gt, "Normal" | "LowPoly" | "Geometry" | "Sketch")
        {
            return Err(invalid(
                "Hunyuan 3D 3.6 generate_type must be Normal, LowPoly, Geometry, or Sketch.",
            ));
        }
        if has_prompt {
            body["prompt"] = json!(input.request.prompt.as_deref().unwrap_or(""));
        } else {
            let img = input.one(Kind::Image, &["image", "base", "reference"])?;
            body["image"] = json!(img.url);
        }
        return Ok(Operation::new(
            format!("models/{id}/predictions"),
            json!({"input": body}),
        ));
    }

    if id == "kwaivgi/kling-v3-motion-control" {
        if let Some(text) = input
            .request
            .prompt
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            body["prompt"] = json!(text);
        }
        let mut img: Option<&str> = None;
        let mut vid: Option<&str> = None;
        for r in input.refs {
            match r.kind {
                Kind::Image if img.is_none() => img = Some(&r.url),
                Kind::Video if vid.is_none() => vid = Some(&r.url),
                _ => {
                    return Err(invalid(
                        "Kling v3 Motion Control accepts one character image and one motion video.",
                    ));
                }
            }
        }
        let image_url =
            img.ok_or_else(|| invalid("Kling v3 Motion Control requires a character image."))?;
        let video_url = vid
            .ok_or_else(|| invalid("Kling v3 Motion Control requires a motion-reference video."))?;
        body["image"] = json!(image_url);
        body["video"] = json!(video_url);
        return Ok(Operation::new(
            format!("models/{id}/predictions"),
            json!({"input": body}),
        ));
    }

    if id == "kwaivgi/kling-v4.5-preview" {
        body["prompt"] = json!(input.prompt()?);
        let mut start: Option<&str> = None;
        let mut end: Option<&str> = None;
        for r in input.refs {
            if r.kind != Kind::Image {
                return Err(invalid("Kling v4.5 Preview accepts image keyframes only."));
            }
            match r.role.as_str() {
                "first_frame" | "image" | "base" if start.is_none() => start = Some(&r.url),
                "last_frame" if end.is_none() => end = Some(&r.url),
                _ => {
                    return Err(invalid(
                        "Kling v4.5 Preview accepts at most one start frame and one end frame.",
                    ));
                }
            }
        }
        if input.request.mode == "image-to-video" && start.is_none() {
            return Err(invalid(
                "Kling v4.5 Preview image-to-video requires a start frame.",
            ));
        }
        if end.is_some() && start.is_none() {
            return Err(invalid(
                "Kling v4.5 Preview last_frame requires a starting frame.",
            ));
        }
        if let Some(s) = start {
            body["start_image"] = json!(s);
        }
        if let Some(e) = end {
            body["end_image"] = json!(e);
        }
        return Ok(Operation::new(
            format!("models/{id}/predictions"),
            json!({"input": body}),
        ));
    }

    if id == "google/veo-3.1-fast" {
        body["prompt"] = json!(input.prompt()?);
        let mut first: Option<&str> = None;
        let mut last: Option<&str> = None;
        for r in input.refs {
            if r.kind != Kind::Image {
                return Err(invalid("Veo 3.1 Fast accepts image keyframe inputs only."));
            }
            match r.role.as_str() {
                "first_frame" | "image" | "base" if first.is_none() => first = Some(&r.url),
                "last_frame" if last.is_none() => last = Some(&r.url),
                "reference" => {
                    return Err(invalid(
                        "google/veo-3.1-fast does not support reference_images; use google/veo-3.1.",
                    ));
                }
                _ => {
                    return Err(invalid(
                        "Veo 3.1 Fast received duplicate or unsupported image frame roles.",
                    ));
                }
            }
        }
        if last.is_some() && first.is_none() {
            return Err(invalid(
                "Veo 3.1 Fast last_frame requires a starting frame.",
            ));
        }
        if let Some(f) = first {
            body["image"] = json!(f);
        }
        if let Some(l) = last {
            body["last_frame"] = json!(l);
        }
        return Ok(Operation::new(
            format!("models/{id}/predictions"),
            json!({"input": body}),
        ));
    }

    if id == "google/veo-3.1" {
        body["prompt"] = json!(input.prompt()?);
        let mut first: Option<&str> = None;
        let mut last: Option<&str> = None;
        let mut refs: Vec<Value> = Vec::new();
        for r in input.refs {
            if r.kind != Kind::Image {
                return Err(invalid(
                    "Veo 3.1 accepts image frame/reference inputs only.",
                ));
            }
            match r.role.as_str() {
                "first_frame" | "image" | "base" if first.is_none() => first = Some(&r.url),
                "last_frame" if last.is_none() => last = Some(&r.url),
                "reference" => refs.push(json!(r.url)),
                _ => {
                    return Err(invalid(
                        "Veo 3.1 received duplicate or unsupported image reference roles.",
                    ));
                }
            }
        }
        if last.is_some() && first.is_none() {
            return Err(invalid("Veo 3.1 last_frame requires a starting frame."));
        }
        if !refs.is_empty() {
            if refs.len() > 3 {
                return Err(invalid("Veo 3.1 accepts 1 to 3 reference_images."));
            }
            if last.is_some() {
                return Err(invalid(
                    "Veo 3.1 cannot combine last_frame with reference_images.",
                ));
            }
            if let Some(dur) = body["duration"].as_u64()
                && dur != 8
            {
                return Err(invalid(
                    "Veo 3.1 reference_images requires duration of 8 seconds.",
                ));
            }
            body["reference_images"] = json!(refs);
        }
        if let Some(f) = first {
            body["image"] = json!(f);
        }
        if let Some(l) = last {
            body["last_frame"] = json!(l);
        }
        return Ok(Operation::new(
            format!("models/{id}/predictions"),
            json!({"input": body}),
        ));
    }

    if id == "google/lyria-4" {
        body["prompt"] = json!(input.prompt()?);
        if input.refs.len() > 1 {
            return Err(invalid(
                "Lyria 4 accepts at most one instrumental audio reference.",
            ));
        }
        if let Some(r) = input.refs.first() {
            if r.kind != Kind::Audio {
                return Err(invalid("Lyria 4 reference input must be audio."));
            }
            body["audio"] = json!(r.url);
        }
        return Ok(Operation::new(
            format!("models/{id}/predictions"),
            json!({"input": body}),
        ));
    }

    if input.request.mode == "image-to-3d" {
        if let Some(text) = input.request.prompt.as_deref() {
            body["prompt"] = json!(text);
        }
    } else {
        body["prompt"] = json!(input.prompt()?);
    }
    if input.refs.len() > 1 {
        let kinds: Vec<Kind> = input.refs.iter().map(|r| r.kind).collect();
        if kinds.iter().all(|k| *k == Kind::Image) {
            body["images"] = json!(
                input
                    .refs
                    .iter()
                    .map(|r| r.url.as_str())
                    .collect::<Vec<_>>()
            );
        } else {
            return Err(invalid(
                "This Replicate route accepts at most one non-image reference input.",
            ));
        }
    } else if let Some(first) = input.refs.first() {
        match first.kind {
            Kind::Image => body["image"] = json!(first.url),
            Kind::Video => body["video"] = json!(first.url),
            Kind::Audio => body["audio"] = json!(first.url),
            Kind::Model3d => {
                return Err(invalid("Unsupported 3D reference input for Replicate."));
            }
        }
    }
    Ok(Operation::new(
        format!("models/{id}/predictions"),
        json!({"input": body}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{media::fal, router::catalog::Model, services::media_request::Request};

    fn mk(id: &str, mode: &str) -> Model {
        Model {
            provider: "replicate".into(),
            id: id.into(),
            name: id.into(),
            modes: vec![mode.into()],
            engine: "replicate".into(),
            limits: json!({}),
            note: None,
        }
    }

    fn req(id: &str, mode: &str, prompt: Option<&str>) -> Request {
        Request {
            request_id: None,
            connection: None,
            model: Some(id.into()),
            mode: mode.into(),
            prompt: prompt.map(str::to_owned),
            parameters: json!({}),
            references: vec![],
            wait: true,
            output_subdirectory: None,
            filename_prefix: None,
        }
    }

    fn r(kind: Kind, role: &str, url: &str) -> fal::Reference {
        fal::Reference {
            kind,
            role: role.into(),
            url: url.into(),
        }
    }

    #[test]
    fn replicate_v29_model_contracts() {
        let p_empty = json!({});
        let conn = crate::compat::value::Value::from_serde(&json!({})).unwrap();
        let img = r(Kind::Image, "image", "data:image/png;base64,AA==");
        let mask = r(Kind::Image, "mask", "data:image/png;base64,BB==");
        let vid = r(Kind::Video, "video", "data:video/mp4;base64,CC==");
        let end = r(Kind::Image, "end", "data:image/png;base64,DD==");

        // flux-kontext-pro uses input_image
        let m = mk("black-forest-labs/flux-kontext-pro", "image-to-image");
        let rq = req(&m.id, "image-to-image", Some("restyle"));
        let op = prepare_image(&Input {
            model: &m,
            request: &rq,
            parameters: &p_empty,
            refs: std::slice::from_ref(&img),
            connection: &conn,
        })
        .unwrap();
        assert_eq!(op.data()["input"]["input_image"], img.url);

        // ideogram precise edit requires base image + optional mask
        let m = mk("ideogram-ai/ideogram-4-5-precise-edit", "image-to-image");
        let rq = req(&m.id, "image-to-image", Some("fix sky"));
        let op = prepare_image(&Input {
            model: &m,
            request: &rq,
            parameters: &p_empty,
            refs: &[img.clone(), mask.clone()],
            connection: &conn,
        })
        .unwrap();
        assert_eq!(op.data()["input"]["image"], img.url);
        assert_eq!(op.data()["input"]["mask"], mask.url);
        assert!(
            prepare_image(&Input {
                model: &m,
                request: &rq,
                parameters: &p_empty,
                refs: std::slice::from_ref(&mask),
                connection: &conn,
            })
            .is_err()
        );

        // restore-image allows empty prompt
        let m = mk("flux-kontext-apps/restore-image", "image-to-image");
        let rq = req(&m.id, "image-to-image", None);
        assert!(
            prepare_image(&Input {
                model: &m,
                request: &rq,
                parameters: &p_empty,
                refs: std::slice::from_ref(&img),
                connection: &conn,
            })
            .is_ok()
        );

        // hunyuan-3d-3.6 prompt XOR image
        let m = mk("tencent/hunyuan-3d-3.6", "text-to-3d");
        let rq_both = req(&m.id, "text-to-3d", Some("chair"));
        assert!(
            prepare_media(&Input {
                model: &m,
                request: &rq_both,
                parameters: &p_empty,
                refs: std::slice::from_ref(&img),
                connection: &conn,
            })
            .is_err()
        );
        assert!(
            prepare_media(&Input {
                model: &m,
                request: &rq_both,
                parameters: &p_empty,
                refs: &[],
                connection: &conn,
            })
            .is_ok()
        );

        // kling-v3-motion-control requires 1 image + 1 video
        let m = mk("kwaivgi/kling-v3-motion-control", "video-to-video");
        let rq = req(&m.id, "video-to-video", None);
        assert!(
            prepare_media(&Input {
                model: &m,
                request: &rq,
                parameters: &p_empty,
                refs: &[img.clone(), vid.clone()],
                connection: &conn,
            })
            .is_ok()
        );
        assert!(
            prepare_media(&Input {
                model: &m,
                request: &rq,
                parameters: &p_empty,
                refs: std::slice::from_ref(&img),
                connection: &conn,
            })
            .is_err()
        );

        // kling-v4.5-preview rejects end_image without start_image
        let m = mk("kwaivgi/kling-v4.5-preview", "image-to-video");
        let rq = req(&m.id, "image-to-video", Some("pan"));
        assert!(
            prepare_media(&Input {
                model: &m,
                request: &rq,
                parameters: &p_empty,
                refs: std::slice::from_ref(&end),
                connection: &conn,
            })
            .is_err()
        );

        // veo-3.1-fast rejects reference images; veo-3.1 rejects refs + last_frame
        let mf = mk("google/veo-3.1-fast", "text-to-video");
        let rqf = req(&mf.id, "text-to-video", Some("wave"));
        let rref = r(Kind::Image, "reference", "data:image/png;base64,EE==");
        assert!(
            prepare_media(&Input {
                model: &mf,
                request: &rqf,
                parameters: &p_empty,
                refs: std::slice::from_ref(&rref),
                connection: &conn,
            })
            .is_err()
        );
        let mv = mk("google/veo-3.1", "image-to-video");
        let rqv = req(&mv.id, "image-to-video", Some("wave"));
        let p8 = json!({"duration": 8});
        assert!(
            prepare_media(&Input {
                model: &mv,
                request: &rqv,
                parameters: &p8,
                refs: &[rref, end],
                connection: &conn,
            })
            .is_err()
        );
    }
}
