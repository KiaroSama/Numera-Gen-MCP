use super::tests_prepare::{input_ref, prep, ref_item, req};
use crate::{compat::value::json as cjson, media::Kind, router::catalog};
use serde_json::json;

#[test]
fn bfl_klein_4b_direct_route_uses_exact_generation_and_edit_fields() {
    let row = catalog::get().unwrap().model("bfl", "flux-2-klein-4b").unwrap();
    assert_eq!(row.limits["max_references"], 4);
    assert!(row.limits.get("unit_usd").is_none());
    let conn = cjson!({"baseUrl":"https://api.bfl.ai/v1"});
    let request = req("text-to-image", Some("fixture"), json!({
        "width":1024,"height":768,"seed":42,"output_format":"webp","safety_tolerance":2
    }), vec![]);
    let op = prep(row,&request,&[],&conn).unwrap();
    assert_eq!(op.identity()["operation"], "flux-2-klein-4b");
    assert_eq!(op.identity()["multipart"], false);
    assert_eq!(op.data(), &json!({
        "prompt":"fixture","width":1024,"height":768,"seed":42,
        "output_format":"webp","safety_tolerance":2
    }));
    // Four separately encoded, valid synthetic 1px RGB PNGs.
    let reflist = [
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC",
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNg+M8AAAICAQB7CYF4AAAAAElFTkSuQmCC",
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgYPgPAAEDAQAIicLsAAAAAElFTkSuQmCC",
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4//8/AAX+Av4N70a4AAAAAElFTkSuQmCC",
    ].iter().map(|data| ref_item(Kind::Image, "reference", &format!("data:image/png;base64,{data}"))).collect::<Vec<_>>();
    let declared = reflist.iter().map(|_| input_ref(Kind::Image,"reference","https://fixture.example/source.png")).collect::<Vec<_>>();
    let edit = req("image-to-image", Some("fixture"), json!({"seed":9}), declared.clone());
    let op = prep(row,&edit,&reflist,&conn).unwrap();
    assert_eq!(op.identity()["operation"], "flux-2-klein-4b");
    for (i, item) in reflist.iter().enumerate() {
        let field = if i == 0 { "input_image".to_owned() } else { format!("input_image_{}",i+1) };
        assert_eq!(op.data()[field.as_str()], item.url.split_once(";base64,").unwrap().1);
    }
    assert!(op.data().get("images").is_none());
    for params in [
        json!({"width":63,"height":1024}),
        json!({"width":4096,"height":4096}),
        json!({"width":1024}),
        json!({"prompt_upsampling":true}),
        json!({"aspect_ratio":"1:1"}),
        json!({"n":2}),
        json!({"output_format":"gif"}),
        json!({"safety_tolerance":6}),
    ] {
        let req = req("text-to-image",Some("fixture"),params,vec![]);
        assert!(prep(row,&req,&[],&conn).is_err());
    }
    let mut masked = reflist[..2].to_vec();
    masked[1].role = "mask".into();
    let mut masked_declared = declared[..2].to_vec();
    masked_declared[1].role = "mask".into();
    assert!(prep(
        row,
        &req("image-to-image", Some("fixture"), json!({}), masked_declared),
        &masked,
        &conn,
    ).is_err());
    assert!(prep(
        row,
        &req("image-to-image", Some("fixture"), json!({}), vec![]),
        &[],
        &conn,
    ).is_err());
    let mut too_many = reflist.clone();
    too_many.push(reflist[0].clone());
    let mut too_many_declared = declared.clone();
    too_many_declared.push(declared[0].clone());
    let req = req("image-to-image",Some("fixture"),json!({}),too_many_declared);
    assert!(prep(row,&req,&too_many,&conn).is_err());
}

#[test]
fn bfl_klein_4b_submission_handle_keeps_pinned_provider_poll_origin() {
    let row = catalog::get().unwrap().model("bfl", "flux-2-klein-4b").unwrap();
    let base = "https://api.bfl.ai/v1";
    let response = json!({"id":"fixture-id","polling_url":"https://api.eu.bfl.ai/v1/get_result?id=fixture-id","cost":1.5});
    let outcome = super::replies::parse(row,base,crate::http::api::ApiResponse{
        status:200,bytes:serde_json::to_vec(&response).unwrap(),mime:"application/json".into(),request_id:None
    },1_000_000).unwrap();
    let super::Outcome::Pending(handle) = outcome else { panic!("expected BFL task handle") };
    assert_eq!(handle["id"],"fixture-id");
    assert_eq!(handle["engine"],"bfl-image");
    assert_eq!(handle["detail"]["origin"],"https://api.eu.bfl.ai");
    for url in ["https://evil.example/v1/get_result?id=fixture-id","https://api.bfl.ai/v1/get_result?id=wrong"] {
        let reply = json!({"id":"fixture-id","polling_url":url});
        assert!(super::replies::job(row,base,&reply).is_err());
    }
}
