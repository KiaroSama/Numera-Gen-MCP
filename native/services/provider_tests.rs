use super::*;
use crate::services::media_request::Reference as InputRef;
use serde_json::json as sjson;

#[test]
fn lookup_and_preflight_validate_generator_models() {
    let conn = json!({
        "adapter": "generator",
        "provider": "openai",
        "configuredModels": [{"id": "gpt-image-2"}]
    });
    let row = lookup(&conn, "gpt-image-2").unwrap();
    assert!(lookup(&conn, "missing").is_err());
    let non_gen = json!({"adapter":"fal-queue","configuredModels":[{"id":"gpt-image-2"}]});
    assert!(lookup(&non_gen, "gpt-image-2").is_err());

    let req = Request {
        request_id: Some("r1".into()),
        connection: None,
        model: Some("gpt-image-2".into()),
        mode: "text-to-image".into(),
        prompt: Some("cat".into()),
        parameters: sjson!({}),
        references: vec![],
        wait: true,
        output_subdirectory: None,
        filename_prefix: None,
    };
    assert!(
        preflight(
            &conn,
            row,
            &req,
            &sjson!({}),
            &json!({"files":{"maxReferences":4}})
        )
        .is_ok()
    );

    let too_many = Request {
        references: vec![InputRef {
            kind: Kind::Image,
            role: "image".into(),
            path: None,
            output_id: None,
            url: Some("https://example.com/a.png".into()),
            data_url: None,
        }],
        ..req
    };
    assert!(
        preflight(
            &conn,
            row,
            &too_many,
            &sjson!({}),
            &json!({"files":{"maxReferences":0}})
        )
        .is_err()
    );
}

#[test]
fn geometry_checks_mask_kling_adobe_director_and_durations() {
    let info = |kind: Kind, mime: &str, meta: serde_json::Value| Inspected {
        kind,
        mime: mime.into(),
        format: "png".into(),
        metadata: meta,
    };
    let mk_model = |provider: &str, id: &str, engine: &str| Model {
        provider: provider.into(),
        id: id.into(),
        name: id.into(),
        modes: vec!["image-to-video".into()],
        engine: engine.into(),
        limits: sjson!({}),
        note: None,
    };

    // Mask dimension & MIME check
    let mut g = Geometry::default();
    let om = mk_model("openai", "gpt-image-2", "openai-image");
    g.check(
        &om,
        &info(Kind::Image, "image/png", sjson!({"width":512,"height":512})),
        "image",
        100,
    )
    .unwrap();
    assert!(
        g.check(
            &om,
            &info(
                Kind::Image,
                "image/jpeg",
                sjson!({"width":512,"height":512})
            ),
            "mask",
            100
        )
        .is_err()
    );
    assert!(
        g.check(
            &om,
            &info(Kind::Image, "image/png", sjson!({"width":256,"height":256})),
            "mask",
            100
        )
        .is_err()
    );
    g.check(
        &om,
        &info(Kind::Image, "image/png", sjson!({"width":512,"height":512})),
        "mask",
        100,
    )
    .unwrap();

    // Kling size / ratio
    let mut g = Geometry::default();
    let kl = mk_model("kling", "kling-4.5-preview", "kling");
    assert!(
        g.check(
            &kl,
            &info(Kind::Image, "image/png", sjson!({"width":200,"height":200})),
            "image",
            100
        )
        .is_err()
    );
    g.check(
        &kl,
        &info(Kind::Image, "image/png", sjson!({"width":600,"height":600})),
        "image",
        100,
    )
    .unwrap();

    // Adobe 10MB cap
    let mut g = Geometry::default();
    let ad = mk_model("adobe", "ff", "firefly-image");
    assert!(
        g.check(
            &ad,
            &info(Kind::Image, "image/png", sjson!({"width":512,"height":512})),
            "image",
            11 * 1024 * 1024
        )
        .is_err()
    );

    // Director exact dimensions
    let mut g = Geometry::default();
    let nai = mk_model("novelai", "nai", "novel-image");
    assert!(
        g.check(
            &nai,
            &info(Kind::Image, "image/png", sjson!({"width":512,"height":512})),
            "director",
            100
        )
        .is_err()
    );
    g.check(
        &nai,
        &info(
            Kind::Image,
            "image/png",
            sjson!({"width":1024,"height":1536}),
        ),
        "director",
        100,
    )
    .unwrap();

    // Higgsfield video/audio duration caps
    let mut g = Geometry::default();
    let hf = mk_model("higgsfield", "hf", "higgsfield");
    assert!(
        g.check(
            &hf,
            &info(Kind::Video, "video/mp4", sjson!({"duration_ms":35000})),
            "video",
            100
        )
        .is_err()
    );
    let mut g = Geometry::default();
    g.check(
        &hf,
        &info(Kind::Video, "video/mp4", sjson!({"duration_ms":5000})),
        "video",
        100,
    )
    .unwrap();
    g.check(
        &hf,
        &info(Kind::Audio, "audio/wav", sjson!({"duration_ms":10000})),
        "audio",
        100,
    )
    .unwrap();

    // Meta Muse minimum 4s
    let mut g = Geometry::default();
    let mv = mk_model("meta", "muse", "meta-video");
    assert!(
        g.check(
            &mv,
            &info(Kind::Video, "video/mp4", sjson!({"duration_ms":2000})),
            "video",
            100
        )
        .is_err()
    );
    g.check(
        &mv,
        &info(Kind::Video, "video/mp4", sjson!({"duration_ms":5000})),
        "video",
        100,
    )
    .unwrap();
}

#[cfg(unix)]
#[test]
fn flow_nano3_mock_child_checks_exact_thinking_flag_and_omission() {
    use std::os::unix::fs::PermissionsExt;

    let dir = std::env::temp_dir().join(format!("numera-flow-thinking-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let _guard = TempDirGuard(dir.clone());
    let script = dir.join("mock-gflow");
    // Fail unless the precise requested option occurs once; omit must have no flag.
    std::fs::write(
        &script,
        r#"#!/bin/sh
[ "$1" = image ] || exit 10
mode="$2"
expected="$3"
shift 3
level=omitted
seen=0
refs=0
while [ "$#" -gt 0 ]; do
  case "$1" in
    --thinking-level) shift; level="$1"; seen=$((seen+1));;
    --model) shift; [ "$1" = nano3 ] || exit 11;;
    --ref) shift; [ -f "$1" ] || exit 12; refs=$((refs+1));;
    --out) shift; out="$1";;
  esac
  shift
done
[ "$level" = "$expected" ] || exit 13
if [ "$expected" = omitted ]; then
  [ "$seen" -eq 0 ] || exit 14
else
  [ "$seen" -eq 1 ] || exit 15
fi
case "$mode" in
  t2i) [ "$refs" -eq 0 ] || exit 16;;
  i2i) [ "$refs" -eq 1 ] || exit 17;;
  *) exit 18;;
esac
printf '\211\120\116\107\015\012\032\012\000\000\000\015\111\110\104\122\000\000\000\001\000\000\000\001\010\004\000\000\000\265\034\014\002\000\000\000\013\111\104\101\124\170\332\143\144\370\017\000\001\005\001\001\047\030\343\146\000\000\000\000\111\105\116\104\256\102\140\202' > "$out/result.png"
echo '{}'
"#,
    )
    .unwrap();
    let mut perms = std::fs::metadata(&script).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&script, perms).unwrap();
    let token = CancellationToken::new();
    let png_ref = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=".to_owned();
    for mode in ["text-to-image", "image-to-image"] {
        let refs = if mode == "image-to-image" {
            vec![png_ref.clone()]
        } else {
            vec![]
        };
        for level in [None, Some("low"), Some("medium"), Some("high")] {
            let value = level.map(|v| sjson!(v));
            let thinking =
                super::super::gflow::thinking_level("nano-banana-3", mode, value.as_ref()).unwrap();
            let artifact = run_gflow_artifact_with_thinking(
                script.to_str(),
                "nano-banana-3",
                mode,
                Some(level.unwrap_or("omitted")),
                Some("1:1"),
                None,
                Some("1K"),
                &refs,
                &token,
                thinking,
            )
            .unwrap();
            assert_eq!(artifact.kind, Kind::Image);
            assert_eq!(artifact.url, png_ref);
        }
    }
    assert_eq!(
        run_gflow_artifact_with_thinking(
            script.to_str(),
            "nano-banana-2",
            "text-to-image",
            Some("low"),
            None,
            None,
            None,
            &[],
            &token,
            Some(super::super::gflow::ThinkingLevel::Low),
        )
        .unwrap_err()
        .code,
        "invalid_input"
    );
}

#[test]
fn run_gflow_artifact_validates_prompt_and_missing_bin() {
    let tok = CancellationToken::new();
    assert_eq!(
        run_gflow_artifact(
            None,
            "nano-banana-2",
            "text-to-image",
            None,
            None,
            None,
            None,
            &[],
            &tok,
        )
        .unwrap_err()
        .code,
        "invalid_input"
    );
    assert_eq!(
        run_gflow_artifact(
            None,
            "nano-banana-2",
            "text-to-image",
            Some("cat"),
            None,
            None,
            None,
            &[],
            &tok,
        )
        .unwrap_err()
        .code,
        "setup_required"
    );
    assert_eq!(
        run_gflow_artifact(
            None,
            "veo-lite",
            "text-to-video",
            Some("cat"),
            None,
            None,
            None,
            &[],
            &tok,
        )
        .unwrap_err()
        .code,
        "setup_required"
    );
    assert_eq!(
        run_gflow_artifact(
            None,
            "nano-banana-2",
            "image-to-image",
            Some("cat"),
            None,
            None,
            None,
            &["https://example.invalid/not-data.png".to_owned()],
            &tok,
        )
        .unwrap_err()
        .code,
        "invalid_input"
    );
    assert_eq!(
        run_gflow_artifact(
            None,
            "nano-banana-2",
            "image-to-image",
            Some("cat"),
            None,
            None,
            None,
            &["data:text/plain;base64,aGk=".to_owned()],
            &tok,
        )
        .unwrap_err()
        .code,
        "invalid_input"
    );
}

#[cfg(unix)]
#[test]
fn run_gflow_artifact_reads_output_and_reports_missing_file() {
    use std::os::unix::fs::PermissionsExt;
    let tok = CancellationToken::new();
    let dir = std::env::temp_dir().join(format!("numera-prov-gflow-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let make = |name: &str, body: &str| {
        let p = dir.join(name);
        std::fs::write(&p, body).unwrap();
        let mut perms = std::fs::metadata(&p).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&p, perms).unwrap();
        p.to_string_lossy().into_owned()
    };
    let writer = make(
        "gflow-write",
        "#!/bin/sh\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = \"--out-file\" ]; then shift; printf '\\000\\000\\000\\030ftypmp42' > \"$1\"; fi\n  if [ \"$1\" = \"--out\" ]; then shift; mkdir -p \"$1\"; printf '\\211PNG\\r\\n\\032\\n' > \"$1/out_0.png\"; fi\n  shift\ndone\necho '{}'\n",
    );
    let art = run_gflow_artifact(
        Some(&writer),
        "nano-banana-2",
        "text-to-image",
        Some("cat"),
        Some("16:9"),
        None,
        None,
        &[],
        &tok,
    )
    .unwrap();
    assert_eq!(art.kind, Kind::Image);
    assert!(art.url.starts_with("data:image/png;base64,"));
    let png_ref = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=".to_owned();
    let edited = run_gflow_artifact(
        Some(&writer),
        "nano-banana-2",
        "image-to-image",
        Some("edit"),
        Some("1:1"),
        None,
        None,
        &[png_ref],
        &tok,
    )
    .unwrap();
    assert_eq!(edited.kind, Kind::Image);
    let vid = run_gflow_artifact(
        Some(&writer),
        "veo-lite",
        "text-to-video",
        Some("cat"),
        None,
        None,
        None,
        &[],
        &tok,
    )
    .unwrap();
    assert_eq!(vid.kind, Kind::Video);
    assert!(vid.url.starts_with("data:video/mp4;base64,"));
    let bad_bytes = make(
        "gflow-bad",
        "#!/bin/sh\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = \"--out\" ]; then shift; mkdir -p \"$1\"; printf 'ok' > \"$1/out_0.png\"; fi\n  shift\ndone\necho '{}'\n",
    );
    assert_eq!(
        run_gflow_artifact(
            Some(&bad_bytes),
            "nano-banana-2",
            "text-to-image",
            Some("cat"),
            None,
            None,
            None,
            &[],
            &tok,
        )
        .unwrap_err()
        .code,
        "invalid_response"
    );
    let json_stdout = make(
        "gflow-json",
        "#!/bin/sh\nout=''\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = \"--out\" ]; then shift; out=\"$1\"; mkdir -p \"$out\"; printf '\\211PNG\\r\\n\\032\\n' > \"$out/out_0.png\"; fi\n  shift\ndone\nprintf '{\"path\":\"%s/out_0.png\"}\\n' \"$out\"\n",
    );
    let from_json = run_gflow_artifact(
        Some(&json_stdout),
        "nano-banana-2",
        "text-to-image",
        Some("cat"),
        None,
        None,
        None,
        &[],
        &tok,
    )
    .unwrap();
    assert_eq!(from_json.kind, Kind::Image);
    let noop = make("gflow-noop", "#!/bin/sh\necho '{}'\n");
    assert_eq!(
        run_gflow_artifact(
            Some(&noop),
            "nano-banana-2",
            "text-to-image",
            Some("cat"),
            None,
            None,
            None,
            &[],
            &tok,
        )
        .unwrap_err()
        .code,
        "invalid_response"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn gflow_mime_sniff_and_dir_containment() {
    assert_eq!(
        sniff_gflow_mime(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a], false).unwrap(),
        "image/png"
    );
    assert_eq!(
        sniff_gflow_mime(&[0xFF, 0xD8, 0xFF, 0xE0], false).unwrap(),
        "image/jpeg"
    );
    assert_eq!(
        sniff_gflow_mime(b"RIFF\x00\x00\x00\x00WEBP", false).unwrap(),
        "image/webp"
    );
    assert_eq!(
        sniff_gflow_mime(b"\x00\x00\x00\x18ftypmp42", true).unwrap(),
        "video/mp4"
    );
    assert_eq!(
        sniff_gflow_mime(&[0x1A, 0x45, 0xDF, 0xA3, 0x00, 0x00], true).unwrap(),
        "video/webm"
    );
    assert!(sniff_gflow_mime(b"hi", false).is_err());
    assert_eq!(
        sniff_gflow_mime(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a], true).unwrap(),
        "image/png"
    );
    assert!(sniff_gflow_mime(b"not-media", false).is_err());
    let dir = std::env::temp_dir().join(format!("numera-gflow-cont-{}", uuid::Uuid::new_v4()));
    let outside =
        std::env::temp_dir().join(format!("numera-gflow-out-{}.png", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let inside = dir.join("ok.png");
    std::fs::write(&inside, b"ok").unwrap();
    std::fs::write(&outside, b"no").unwrap();
    assert!(validate_inside_dir(&dir, &inside).is_ok());
    assert!(validate_inside_dir(&dir, &outside).is_err());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(&outside);
}
