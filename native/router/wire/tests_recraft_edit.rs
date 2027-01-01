use super::tests_prepare::{input_ref, png_data, prep, ref_item, req};
use crate::{compat::value::json as cjson, media::Kind, router::catalog};
use serde_json::json;

#[test]
fn recraft_v3_and_v4_transform_use_one_json_source_and_explicit_strength() {
    let conn = cjson!({"baseUrl":"https://external.api.recraft.ai/v1"});
    let image = ref_item(Kind::Image, "base", &png_data());
    let refs = [input_ref(Kind::Image, "base", "https://fixture.example/source.png")];
    for id in ["recraftv3", "recraftv4"] {
        let row = catalog::get().unwrap().model("recraft", id).unwrap();
        let valid = req("image-to-image", Some("fixture"), json!({
            "strength":0.4,"seed":7,"output_format":"webp","n":2
        }), refs.to_vec());
        let op = prep(row, &valid, std::slice::from_ref(&image), &conn).unwrap();
        assert_eq!(op.identity()["operation"], "images/imageToImage");
        assert_eq!(op.identity()["multipart"], false);
        assert_eq!(op.data(), &json!({
            "model":id,"prompt":"fixture","image_url":image.url,
            "strength":0.4,"random_seed":7,"image_format":"webp","n":2
        }));
        for bad in [
            json!({}),json!({"strength":-0.1}),json!({"strength":1.1}),
            json!({"strength":"0.4"}),json!({"strength":0.4,"n":7}),
            json!({"strength":0.4,"size":"1024x1024"}),
            json!({"strength":0.4,"quality":"high"}),
            json!({"strength":0.4,"output_format":"jpeg"})
        ] {
            let request = req("image-to-image", Some("fixture"), bad, refs.to_vec());
            assert!(prep(row,&request,std::slice::from_ref(&image),&conn).is_err());
        }
        let request = req("image-to-image", Some("fixture"), json!({"strength":0.4}), vec![refs[0].clone(),refs[0].clone()]);
        assert!(prep(row,&request,&[image.clone(),image.clone()],&conn).is_err());
        let request = req("text-to-image", Some("fixture"), json!({"strength":0.4}), vec![]);
        assert!(prep(row,&request,&[],&conn).is_err());
    }
}
