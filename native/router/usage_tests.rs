//! Branch coverage unit tests for `router::usage`.
use super::*;

#[test]
fn helpers_cover_every_clause() {
    assert_eq!(round6(f64::NAN), 0.0);
    assert_eq!(round6(f64::INFINITY), 0.0);
    assert_eq!(round6(-0.5), 0.0);
    assert_eq!(round6(0.1234567), 0.123457);

    assert_eq!(token_rates("gpt-image-1"), (5.0, 10.0, 40.0));
    assert_eq!(token_rates("gemini-2.5-flash"), (0.30, 0.30, 30.0));
    assert_eq!(token_rates("gemini-2.5-pro"), (1.25, 1.25, 30.0));
    assert_eq!(token_rates("other-model"), (5.0, 10.0, 40.0));

    let res_1536 = json!({ "resolution": "1536x1024" });
    for (model, params, expected) in [
        ("my-sol", json!({}), Some("openai_image_tier")),
        ("my-flare", res_1536, Some("openai_image_tier")),
        ("veo-3", json!({}), Some("video_per_second_est")),
        ("runway-turbo", json!({}), Some("video_per_second_est")),
        ("gen-4-alpha", json!({}), Some("video_per_second_est")),
        ("music-gen", json!({}), Some("audio_estimate")),
        ("eleven-sfx", json!({}), Some("audio_estimate")),
        ("tripo-v2", json!({}), Some("3d_estimate")),
        ("model-3d", json!({}), Some("3d_estimate")),
        ("nano-banana-pro", json!({}), Some("gemini_image_estimate")),
        ("gemini-pro", json!({}), None),
        ("flux/pro", json!({}), Some("flux_pro_estimate")),
        ("flux-pro", json!({}), Some("flux_pro_estimate")),
        ("flux-dev", json!({}), Some("flux_dev_estimate")),
        ("my-schnell", json!({}), Some("flux_schnell_estimate")),
    ] {
        assert_eq!(
            fallback_unit_usd(model, &params).map(|(_, s)| s),
            expected,
            "model={model}"
        );
    }

    assert_eq!(
        infer_provider("", "", "black-forest-labs/flux-2-pro"),
        "generic"
    );
    assert_eq!(
        infer_provider("replicate", "generator", "black-forest-labs/flux-2-pro"),
        "replicate"
    );
    assert_eq!(infer_provider("", "fal-queue", "fal-ai/flux"), "fal");
}
