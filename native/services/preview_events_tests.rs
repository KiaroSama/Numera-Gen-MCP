use super::*;

const PNG_1X1: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240, 31, 0,
    5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

#[test]
fn unsafe_frames_cross_job_links_and_expired_replay_are_rejected() {
    let hub = PreviewHub::new();
    assert!(hub.store_asset("a", PNG_1X1[..16].to_vec()).is_none());
    let mut oversized = PNG_1X1.to_vec();
    oversized[16..20].copy_from_slice(&100_000u32.to_be_bytes());
    assert!(hub.store_asset("a", oversized).is_none());
    let (asset, mime) = hub.store_asset("a", PNG_1X1.to_vec()).unwrap();
    let crossed = hub.publish(
        "b",
        "image",
        "running",
        None,
        Some((asset.clone(), mime)),
        "Frame",
        true,
        None,
    );
    assert!(crossed.preview_asset_id.is_none());
    assert!(!crossed.is_real_preview);
    let event = hub.publish(
        "a",
        "image",
        "running",
        None,
        Some((asset.clone(), mime)),
        "Frame",
        true,
        None,
    );
    assert!(event.is_real_preview);
    hub.state
        .lock()
        .unwrap()
        .assets
        .get_mut(&asset)
        .unwrap()
        .created_at = Instant::now() - ASSET_TTL;
    let replay = hub.events_after("a", 0);
    assert!(replay[0].preview_asset_id.is_none());
    assert!(replay[0].preview_mime.is_none());
    assert!(!replay[0].is_real_preview);
    assert!(hub.get_asset(&asset).is_none());
    let mut wrong_type = Vec::from([0, 0, 0, 1, 0, 0, 0, 1]);
    wrong_type.extend_from_slice(PNG_1X1);
    assert!(parse_comfy_binary_preview(&wrong_type).is_none());
}

#[test]
fn durable_reconciliation_preserves_frames_and_fences_late_updates() {
    let hub = PreviewHub::new();
    let asset = hub.store_asset("a", PNG_1X1.to_vec()).unwrap();
    let frame = hub.publish(
        "a",
        "image",
        "running",
        None,
        Some(asset.clone()),
        "Frame",
        true,
        None,
    );
    let unchanged = hub.publish_durable("a", "image", "running", "Still running.");
    assert_eq!(frame, unchanged);
    let terminal = hub.publish_durable("a", "image", "partial", "Partial output saved.");
    assert!(hub.get_asset(&asset.0).is_none());
    assert!(hub.store_asset("a", PNG_1X1.to_vec()).is_none());
    assert_eq!(
        terminal,
        hub.publish(
            "a",
            "image",
            "running",
            None,
            None,
            "Late provider frame.",
            false,
            None
        )
    );
    assert_eq!(
        terminal,
        hub.publish(
            "a",
            "image",
            "failed",
            None,
            None,
            "Stale worker failed.",
            false,
            None
        )
    );
    let recovered = hub.publish_durable("a", "image", "running", "Recovering original job.");
    assert!(recovered.seq > terminal.seq);
    assert_eq!(hub.events_after("a", 0), vec![recovered]);
    assert!(hub.store_asset("a", PNG_1X1.to_vec()).is_some());
}

#[test]
fn event_pages_survive_restart_eviction_and_bounded_feed_retention() {
    let hub = PreviewHub::new();
    let event = hub.publish(
        "restart", "video", "running", None, None, "Running", false, None,
    );
    let restarted = hub.event_page("restart", 900);
    assert!(restarted.cursor_reset);
    assert_eq!(restarted.latest_seq, event.seq);
    assert_eq!(restarted.events, vec![event]);
    for index in 0..MAX_JOB_FEEDS + 2 {
        hub.publish(
            &format!("job-{index}"),
            "image",
            "running",
            None,
            None,
            "Running",
            false,
            None,
        );
    }
    assert_eq!(hub.state.lock().unwrap().jobs.len(), MAX_JOB_FEEDS);
    assert!(hub.events_after("restart", 0).is_empty());
    let key = format!("job-{}", MAX_JOB_FEEDS + 1);
    hub.state
        .lock()
        .unwrap()
        .jobs
        .get_mut(&key)
        .unwrap()
        .touched_at = Instant::now() - JOB_FEED_TTL;
    assert!(hub.events_after(&key, 0).is_empty());
    assert!(hub.state.lock().unwrap().jobs.len() < MAX_JOB_FEEDS);
    let missing = hub.event_page("missing", 9);
    assert!(missing.cursor_reset);
    assert_eq!(missing.latest_seq, 0);
    assert!(missing.events.is_empty());
}

#[test]
fn preview_progress_is_validated_at_publish_and_credentials_are_not_echoed() {
    let hub = PreviewHub::new();
    let event = hub.publish(
        "a",
        "invalid",
        "running",
        Some(VerifiedProgress {
            current: 5.0,
            total: Some(4.0),
            unit: "steps".into(),
            source: "provider".into(),
        }),
        None,
        "https://provider.example/output?token=private",
        true,
        Some("password: private"),
    );
    assert!(event.progress.is_none());
    assert!(!event.is_real_preview);
    assert_eq!(event.modality, "generic");
    assert_eq!(event.label, "Provider status updated.");
    assert_eq!(
        event.terminal_reason.as_deref(),
        Some("Provider status updated.")
    );
}

#[test]
fn preview_hub_enforces_sequence_sanitization_and_isolation() {
    let hub = PreviewHub::new();
    let (asset_id, mime) = hub.store_asset("req-1", PNG_1X1.to_vec()).unwrap();
    assert_eq!(mime, "image/png");
    assert!(hub.get_asset(&asset_id).is_some());
    let e1 = hub.publish(
        "req-1",
        "image",
        "running",
        validate_progress(2.0, Some(4.0), "steps", "comfyui"),
        Some((asset_id.clone(), mime)),
        "Authorization: Bearer secret-token",
        true,
        None,
    );
    assert_eq!(e1.seq, 1);
    assert_eq!(e1.label, "Provider status updated.");
    assert_eq!(hub.events_after("req-2", 0).len(), 0);
    assert!(validate_progress(5.0, Some(4.0), "steps", "test").is_none());
    assert!(validate_progress(f64::NAN, None, "steps", "test").is_none());
    let e2 = hub.publish(
        "req-1",
        "image",
        "completed",
        None,
        None,
        "Final image ready.",
        false,
        None,
    );
    assert_eq!(e2.seq, 2);
    assert!(
        hub.get_asset(&asset_id).is_none(),
        "assets clear on terminal"
    );
    assert_eq!(hub.events_after("req-1", 1).len(), 1);
}

#[test]
fn parsers_reject_malformed_and_decode_valid_previews() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let valid_sse = json!({
        "type": "image_generation.partial_image",
        "partial_image_index": 1,
        "b64_json": STANDARD.encode(PNG_1X1),
    })
    .to_string();
    let (idx, bytes) = parse_openai_partial_image_sse(&valid_sse).unwrap();
    assert_eq!(idx, Some(1));
    assert_eq!(bytes, PNG_1X1);
    assert!(parse_openai_partial_image_sse(r#"{"type":"other"}"#).is_none());
    assert!(parse_openai_partial_image_sse("not json").is_none());

    let mut frame = Vec::from([0, 0, 0, 1, 0, 0, 0, 2]);
    frame.extend_from_slice(PNG_1X1);
    let (mime, payload) = parse_comfy_binary_preview(&frame).unwrap();
    assert_eq!(mime, "image/png");
    assert_eq!(payload, PNG_1X1);
    assert!(parse_comfy_binary_preview(&[0, 0, 0, 9, 0, 0, 0, 2, 1, 2, 3, 4]).is_none());
    assert_eq!(
        classify_modality("video-to-audio", "generate_media"),
        "audio"
    );
    assert_eq!(classify_modality("image-to-image", "edit_image"), "image");
    assert_eq!(
        classify_modality("text-to-video", "generate_media"),
        "video"
    );
    assert_eq!(classify_modality("text-to-3d", "generate_media"), "3d");
    assert_eq!(classify_modality("unknown", "generate_image"), "image");
    assert_eq!(classify_modality("unknown", "other"), "generic");

    // Exercise magic-byte sniffers, sanitization, and phase validation branches.
    assert_eq!(sniff_preview_mime(b"short"), None);
    assert_eq!(
        sniff_preview_mime(b"\xff\xd8\xff\xe0\x00\x10JFIF\x00\x01"),
        Some("image/jpeg")
    );
    assert_eq!(
        sniff_preview_mime(b"RIFF\x00\x00\x00\x00WEBP"),
        Some("image/webp")
    );
    assert_eq!(
        sniff_preview_mime(b"GIF89a\x01\x00\x01\x00\x00\x00"),
        Some("image/gif")
    );
    assert_eq!(
        sniff_preview_mime(b"RIFF\x00\x00\x00\x00WAVE"),
        Some("audio/wav")
    );
    assert_eq!(
        sniff_preview_mime(b"fLaC\x00\x00\x00\x22\x00\x00\x00\x00"),
        Some("audio/flac")
    );
    assert_eq!(
        sniff_preview_mime(b"OggS\x00\x02\x00\x00\x00\x00\x00\x00"),
        Some("audio/ogg")
    );
    assert_eq!(
        sniff_preview_mime(b"ID3\x03\x00\x00\x00\x00\x00\x00\x00\x00"),
        Some("audio/mpeg")
    );
    assert_eq!(
        sniff_preview_mime(b"\x00\x00\x00\x18ftypisom"),
        Some("video/mp4")
    );
    assert_eq!(
        sniff_preview_mime(b"glTF\x02\x00\x00\x00\x00\x00\x00\x00"),
        Some("model/gltf-binary")
    );
    assert_eq!(sniff_preview_mime(b"unknownbytes123"), None);

    assert_eq!(sanitize_label("   "), "Waiting for provider updates.");
    assert_eq!(sanitize_label("sk-123456"), "Provider status updated.");
    assert_eq!(sanitize_label("api_key=abc"), "Provider status updated.");
    for ph in [
        "queued",
        "submitting",
        "running",
        "finalizing",
        "completed",
        "partial",
        "failed",
        "cancelled",
        "outcome_unknown",
    ] {
        assert_eq!(validate_phase(ph), ph);
    }
    assert_eq!(validate_phase("bogus"), "running");
    assert!(validate_progress(-1.0, None, "s", "t").is_none());
    assert!(validate_progress(1.0, Some(0.0), "s", "t").is_none());
    assert!(validate_progress(1.0, None, "s", "t").is_some());
    assert!(
        PreviewHub::default()
            .store_asset("", PNG_1X1.to_vec())
            .is_none()
    );
    assert!(PreviewHub::default().store_asset("r1", vec![]).is_none());
    assert!(
        PreviewHub::default()
            .store_asset("r1", b"not-media-bytes!".to_vec())
            .is_none()
    );
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    rt.block_on(async {
        let hub = PreviewHub::new();
        let _rx = hub.subscribe();
        with_active_preview(hub.clone(), "tl-1".into(), "image", async {
            emit_active_phase("running", None, "Polling");
            emit_active_partial_image(PNG_1X1.to_vec(), "Frame 1");
        })
        .await;
        let snap = hub.snapshot("tl-1");
        assert_eq!(snap["events"].as_array().unwrap().len(), 2);
        hub.clear_job_assets("tl-1");
    });

    // Exercise ring eviction, partial_image_b64, invalid base64, non-media SSE, and short/JPEG ComfyUI frames.
    let hub = PreviewHub::new();
    for i in 0..(MAX_EVENTS_PER_JOB + 4) {
        hub.publish(
            "ring",
            "image",
            "running",
            None,
            None,
            &format!("step {i}"),
            false,
            None,
        );
    }
    assert_eq!(hub.events_after("ring", 0).len(), MAX_EVENTS_PER_JOB);
    let resp_sse = json!({
        "type": "response.image_generation_call.partial_image",
        "partial_image_b64": STANDARD.encode(PNG_1X1),
    })
    .to_string();
    assert!(parse_openai_partial_image_sse(&resp_sse).is_some());
    let bad_b64 = json!({
        "type": "image_generation.partial_image",
        "b64_json": "!!!not-base64!!!",
    })
    .to_string();
    assert!(parse_openai_partial_image_sse(&bad_b64).is_none());
    let non_media = json!({
        "type": "image_generation.partial_image",
        "b64_json": STANDARD.encode(b"plain text bytes!!"),
    })
    .to_string();
    assert!(parse_openai_partial_image_sse(&non_media).is_none());
    let missing_b64 = json!({"type": "image_generation.partial_image"}).to_string();
    assert!(parse_openai_partial_image_sse(&missing_b64).is_none());

    assert!(parse_comfy_binary_preview(&[0; 4]).is_none());
    let mut jpeg_frame = Vec::from([0, 0, 0, 1, 0, 0, 0, 1]);
    jpeg_frame.extend_from_slice(b"\xff\xd8\xff\xe0\x00\x10JFIF\x00\x01");
    assert_eq!(
        parse_comfy_binary_preview(&jpeg_frame).unwrap().0,
        "image/jpeg"
    );
    let mut bad_payload = Vec::from([0, 0, 0, 1, 0, 0, 0, 2]);
    bad_payload.extend_from_slice(b"RIFF\x00\x00\x00\x00WAVE");
    assert!(parse_comfy_binary_preview(&bad_payload).is_none());
    assert!(is_terminal_phase("partial"));
    assert!(is_terminal_phase("failed"));
    assert!(is_terminal_phase("cancelled"));
    assert!(is_terminal_phase("outcome_unknown"));
    assert!(!is_terminal_phase("running"));
}

#[test]
fn provider_preview_coverage_manifest_covers_every_catalog_route() {
    let cat = crate::router::catalog::get().expect("catalog loads");
    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../docs/testing/provider-preview-coverage.json"
    ))
    .expect("valid provider-preview-coverage.json");
    let rows = manifest["routes"].as_array().expect("routes array");
    assert_eq!(rows.len(), cat.all().count());
    let mut seen = std::collections::BTreeSet::new();
    for row in rows {
        let prov = row["provider"].as_str().expect("provider");
        let model = row["model"].as_str().expect("model");
        let status = row["support_status"].as_str().expect("support_status");
        assert!(
            matches!(
                status,
                "real_media" | "real_progress" | "status_only" | "unknown"
            ),
            "invalid support_status {status} for {prov}/{model}"
        );
        assert!(
            seen.insert((prov.to_owned(), model.to_owned())),
            "duplicate preview coverage row {prov}/{model}"
        );
    }
    for model in cat.all() {
        assert!(
            seen.contains(&(model.provider.clone(), model.id.clone())),
            "missing preview coverage row for {}/{}",
            model.provider,
            model.id
        );
    }
}

#[test]
fn preview_helpers_cover_mime_modality_sanitization_and_parsers() {
    assert_eq!(sniff_preview_mime(b"short"), None);
    assert_eq!(
        sniff_preview_mime(b"RIFF\0\0\0\0WAVEfmt "),
        Some("audio/wav")
    );
    assert_eq!(
        sniff_preview_mime(b"RIFF\0\0\0\0WEBPxxxx"),
        Some("image/webp")
    );
    assert_eq!(sniff_preview_mime(b"GIF87a\0\0\0\0\0\0"), Some("image/gif"));
    assert_eq!(sniff_preview_mime(b"GIF89a\0\0\0\0\0\0"), Some("image/gif"));
    assert_eq!(
        sniff_preview_mime(b"fLaC\0\0\0\0\0\0\0\0"),
        Some("audio/flac")
    );
    assert_eq!(
        sniff_preview_mime(b"OggS\0\0\0\0\0\0\0\0"),
        Some("audio/ogg")
    );
    assert_eq!(
        sniff_preview_mime(b"ID3\x03\0\0\0\0\0\0\0\0"),
        Some("audio/mpeg")
    );
    assert_eq!(
        sniff_preview_mime(&[0xff, 0xfb, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        Some("audio/mpeg")
    );
    assert_eq!(sniff_preview_mime(b"\0\0\0\x18ftypisom"), Some("video/mp4"));
    assert_eq!(
        sniff_preview_mime(b"glTF\x02\0\0\0\0\0\0\0"),
        Some("model/gltf-binary")
    );
    assert_eq!(sniff_preview_mime(b"0123456789ab"), None);

    assert_eq!(classify_modality("text-to-image", ""), "image");
    assert_eq!(classify_modality("image-to-video", ""), "video");
    assert_eq!(classify_modality("text-to-audio", ""), "audio");
    assert_eq!(classify_modality("text-to-3d", ""), "3d");
    assert_eq!(classify_modality("unknown", "generate_image"), "image");
    assert_eq!(classify_modality("unknown", "edit_image"), "image");
    assert_eq!(classify_modality("unknown", "other"), "generic");

    assert_eq!(sanitize_label("   \n\t "), "Waiting for provider updates.");
    assert_eq!(
        sanitize_label("Bearer secret-token"),
        "Provider status updated."
    );
    assert_eq!(
        sanitize_label("https://example.invalid/x"),
        "Provider status updated."
    );
    assert_eq!(
        sanitize_label("data:image/png;base64,AA=="),
        "Provider status updated."
    );
    assert_eq!(sanitize_label("Step\x07 2 of 4"), "Step 2 of 4");

    for (raw, expected) in [
        ("prepared", "queued"),
        ("queued", "queued"),
        ("submitting", "submitting"),
        ("running", "running"),
        ("finalizing", "finalizing"),
        ("completed", "completed"),
        ("partial", "partial"),
        ("failed", "failed"),
        ("cancelled", "cancelled"),
        ("outcome_unknown", "outcome_unknown"),
        ("mystery", "running"),
    ] {
        assert_eq!(validate_phase(raw), expected);
    }
    assert!(is_terminal_phase("completed"));
    assert!(is_terminal_phase("outcome_unknown"));
    assert!(!is_terminal_phase("running"));

    assert!(validate_progress(-1.0, Some(10.0), "steps", "fal").is_none());
    assert!(validate_progress(f64::NAN, None, "steps", "fal").is_none());
    assert!(validate_progress(11.0, Some(10.0), "steps", "fal").is_none());
    assert!(validate_progress(1.0, Some(0.0), "steps", "fal").is_none());
    assert_eq!(
        validate_progress(3.0, None, "steps", "provider")
            .unwrap()
            .total,
        None
    );

    assert!(parse_openai_partial_image_sse("not json").is_none());
    assert!(parse_openai_partial_image_sse(r#"{"type":"other"}"#).is_none());
    assert!(
        parse_openai_partial_image_sse(
            r#"{"type":"image_generation.partial_image","b64_json":"!!!"}"#
        )
        .is_none()
    );
    assert!(
        parse_openai_partial_image_sse(
            r#"{"type":"image_edit.partial_image","partial_image_b64":"MDAwMDAwMDAwMDAw"}"#
        )
        .is_none()
    );
    assert!(parse_comfy_binary_preview(&[0, 0, 0, 1]).is_none());
    assert!(parse_comfy_binary_preview(&[0, 0, 0, 2, 0, 0, 0, 1, 1, 2]).is_none());
    assert!(parse_comfy_binary_preview(&[0, 0, 0, 1, 0, 0, 0, 9, 1, 2]).is_none());
    let mut mismatch = vec![0, 0, 0, 1, 0, 0, 0, 1];
    mismatch.extend_from_slice(PNG_1X1);
    assert!(parse_comfy_binary_preview(&mismatch).is_none());
    let mut ok_png = vec![0, 0, 0, 1, 0, 0, 0, 2];
    ok_png.extend_from_slice(PNG_1X1);
    assert_eq!(parse_comfy_binary_preview(&ok_png).unwrap().0, "image/png");

    let hub = PreviewHub::new();
    assert!(hub.store_asset("", PNG_1X1.to_vec()).is_none());
    assert!(hub.store_asset("r1", vec![]).is_none());
    assert!(hub.store_asset("r1", b"0123456789ab".to_vec()).is_none());
    assert!(!has_active_preview());
    emit_active_phase("running", None, "no-op");
    emit_active_partial_image(PNG_1X1.to_vec(), "no-op");
    let first = hub.publish_durable("r1", "image", "running", "Started");
    let dup = hub.publish_durable("r1", "image", "running", "Dup");
    assert_eq!(first.seq, dup.seq);
    let done = hub.publish(
        "r1",
        "unknown",
        "completed",
        None,
        None,
        "Done",
        false,
        None,
    );
    assert_eq!(done.modality, "generic");
    let ignored = hub.publish("r1", "image", "running", None, None, "Late", false, None);
    assert_eq!(ignored.seq, done.seq);
    assert!(hub.event_page("missing", 0).events.is_empty());
    assert!(hub.snapshot("missing").is_object());
}
