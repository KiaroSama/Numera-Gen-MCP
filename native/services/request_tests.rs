use super::*;
use crate::compat::value::json as cjson;

#[test]
fn validate_source_covers_all_types_and_errors() {
    assert!(validate_source(&cjson!("not-object")).is_err());
    assert!(validate_source(&cjson!({"type":"path"})).is_err());
    assert!(validate_source(&cjson!({"type":123,"path":"a.png"})).is_err());
    assert!(validate_source(&cjson!({"type":"unknown","path":"a.png"})).is_err());
    assert!(validate_source(&cjson!({"type":"path","path":123})).is_err());

    // output_id variants: nil, max, valid v4, wrong length, invalid uuid, bad version/variant.
    assert!(
        validate_source(
            &cjson!({"type":"output_id","output_id":"00000000-0000-0000-0000-000000000000"})
        )
        .is_ok()
    );
    assert!(
        validate_source(
            &cjson!({"type":"output_id","output_id":"ffffffff-ffff-ffff-ffff-ffffffffffff"})
        )
        .is_ok()
    );
    assert!(
        validate_source(
            &cjson!({"type":"output_id","output_id":"11111111-1111-4111-8111-111111111111"})
        )
        .is_ok()
    );
    assert!(validate_source(&cjson!({"type":"output_id","output_id":"short"})).is_err());
    assert!(
        validate_source(
            &cjson!({"type":"output_id","output_id":"zzzzzzzz-zzzz-zzzz-zzzz-zzzzzzzzzzzz"})
        )
        .is_err()
    );
    assert!(
        validate_source(
            &cjson!({"type":"output_id","output_id":"11111111-1111-9111-8111-111111111111"})
        )
        .is_err()
    );
    assert!(
        validate_source(
            &cjson!({"type":"output_id","output_id":"11111111-1111-4111-0111-111111111111"})
        )
        .is_err()
    );

    // path, url, data_url.
    assert!(validate_source(&cjson!({"type":"path","path":""})).is_err());
    assert!(validate_source(&cjson!({"type":"path","path":"ref.png"})).is_ok());
    assert!(validate_source(&cjson!({"type":"url","url":"not a url"})).is_err());
    assert!(validate_source(&cjson!({"type":"url","url":"https://example.test/ref.png"})).is_ok());
    assert!(
        validate_source(&cjson!({"type":"data_url","data_url":"data:image/png;base64,AA=="}))
            .is_ok()
    );
}

#[test]
fn parse_covers_remaining_optional_fields_and_mask_validation() {
    assert!(
        parse(cjson!({
            "prompt": "ok",
            "connection": "conn-a",
            "size": "1024x1024",
            "aspect_ratio": "16:9",
            "image_size": "1K",
            "quality": "high",
            "background": "transparent",
            "negative_prompt": "blur",
            "output_subdirectory": "sub",
            "filename_prefix": "img",
            "frame_count": 4,
            "frame_duration_ms": 120,
            "mask": {"type": "url", "url": "https://example.test/mask.png"},
            "reference_images": [{"type": "path", "path": "ref.png"}]
        }))
        .is_ok()
    );
    assert!(parse(cjson!({"prompt":"ok","connection":123})).is_err());
    assert!(parse(cjson!({"prompt":"ok","size":123})).is_err());
    assert!(parse(cjson!({"prompt":"ok","background":false})).is_err());
    assert!(parse(cjson!({"prompt":"ok","target_language":"a".repeat(101)})).is_err());
    assert!(parse(cjson!({"prompt":"ok","mask":{"type":"url","url":"bad"}})).is_err());
    assert!(parse(cjson!({"prompt":"ok","reference_images":[{"type":"path","path":""}]})).is_err());
    assert!(
        parse(cjson!({"prompt":"ok","edit_region":{"x":0,"y":0,"width":10,"height":0}})).is_err()
    );
    assert!(parse(cjson!({"prompt":"ok","edit_region":"bad"})).is_err());
    assert!(parse(cjson!({"prompt":"ok","seed":9007199254740992.0})).is_err());
}
