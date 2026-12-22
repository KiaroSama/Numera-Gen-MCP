use super::{Fixture, edit};
use numera_gen_mcp::{
    compat::value::Value as Compat,
    config::{self, managed},
    logging::Logger,
    mcp::application::Application,
    router::{self, catalog, handoff, plan, probe, storage},
    runtime_paths::{RuntimePaths, command_path},
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    path::Path,
    sync::Arc,
    time::{Duration, SystemTime},
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

fn app(f: &Fixture, env: HashMap<String, String>) -> Application {
    let rt = RuntimePaths::new(&f.0).unwrap();
    let config = config::load_config(&[], &env, &f.0).unwrap();
    Application::new(
        config,
        None,
        Arc::new(Logger::new(&f.0.join("test-log"), "INFO")),
        rt,
        env,
        CancellationToken::new(),
    )
    .unwrap()
}
fn fixture() -> Fixture {
    let f = Fixture::new();
    managed::initialize(&f.0).unwrap();
    edit(&f.0,json!({"action":"save","connection":"art","provider":"google","models":["gemini-nano-banana-3"],"default":true})).unwrap();
    edit(&f.0,json!({"action":"save","connection":"motion","provider":"kling","models":["kling-4.5-preview"]})).unwrap();
    f
}

fn raw(v: Value) -> Compat {
    Compat::from_serde(&v).unwrap()
}

#[test]
fn native_values_preserve_integers_and_fractions_across_js() {
    let input = Compat::parse(r#"{"number":3,"sub":[1.5,-3,0,-0],"s":"یک","id":"0003"}"#).unwrap();
    let actual = router::typed(&input).unwrap();
    assert_eq!(actual["number"].as_u64(), Some(3));
    assert_eq!(actual["sub"][1].as_i64(), Some(-3));
    assert_eq!(actual["sub"][0], 1.5);
    assert_eq!(actual["s"], "یک");
    assert_eq!(actual["id"], "0003");
    assert!(actual["sub"][3].as_f64().unwrap().is_sign_negative());
}

#[tokio::test]
async fn shared_commands_plan_configure_and_check_without_a_network_call() {
    let f = fixture();
    let app = app(&f, HashMap::new());
    let stop = CancellationToken::new();
    let request = |name, v| app.call(name, raw(v), &stop);
    let list = request("router_catalog", json!({"provider":"kling","limit":1}))
        .await
        .unwrap();
    assert_eq!(list["next_offset"], 1);
    assert_eq!(list["models"][0]["id"], "kling-4.5-preview");
    assert!(
        request("router_catalog", json!({"credential":"hidden"}))
            .await
            .is_err()
    );
    let plan = request(
        "plan_generation",
        json!({"connection":"motion","prompt":"ویدیو بساز","parameters":{"duration":3}}),
    )
    .await
    .unwrap();
    assert_eq!(plan["mode"], "text-to-video");
    assert!(plan["warnings"].as_array().unwrap().is_empty());
    let plan = request(
        "plan_generation",
        json!({"provider":"fal","model":"flux/dev","prompt":"One pen."}),
    )
    .await
    .unwrap();
    assert_eq!(plan["fal_endpoint"], "fal-ai/flux/dev");
    let list = request("list_connections", json!({})).await.unwrap();
    assert_eq!(list["connections"].as_array().unwrap().len(), 2);
    let cap = request(
        "get_model_capabilities",
        json!({"connection":"motion","model":"kling-4.5-preview"}),
    )
    .await
    .unwrap();
    assert_eq!(cap["limits"]["min_duration"], 3);
    assert_eq!(cap["evidence"]["generation_verified"], false);
    let models = request("list_models", json!({"connection":"motion","refresh":true}))
        .await
        .unwrap();
    assert_eq!(models["models"][0]["id"], "kling-4.5-preview");
    let access = request("check_route", json!({"connection":"motion"}))
        .await
        .unwrap();
    assert_eq!(access["probe"]["access"], "setup_required");
    assert!(access.get("test").is_none());
    assert!(
        request(
            "check_route",
            json!({"connection":"motion","model":"missing"})
        )
        .await
        .is_err()
    );
    let dry = request("cleanup_storage", json!({})).await.unwrap();
    assert_eq!(dry["dry_run"], true);
    assert_eq!(
        request("plan_handoff", json!({"profile":"revayat-novel"}))
            .await
            .unwrap()["action"],
        "keep_source"
    );
    let change = json!({"action":"disable","connection":"art"});
    let proposal = request("configure_connection", json!({"change":change}))
        .await
        .unwrap();
    assert_eq!(proposal["saved"], false);
    let revision = proposal["revision"].as_str().unwrap();
    assert!(
        request(
            "configure_connection",
            json!({"change":change,"revision":"expired"})
        )
        .await
        .is_err()
    );
    let saved = request(
        "configure_connection",
        json!({"change":change,"revision":revision}),
    )
    .await
    .unwrap();
    assert_eq!(saved["saved"], true);
    assert!(
        request(
            "confirm_test",
            json!({"test_id":Uuid::new_v4(),"confirm_cost":false})
        )
        .await
        .is_err()
    );
    assert!(
        request(
            "confirm_test",
            json!({"test_id":Uuid::new_v4(),"confirm_cost":true})
        )
        .await
        .is_err()
    );
}

#[tokio::test]
async fn offline_cost_ticket_is_a_single_short_bound_request() {
    let f = fixture();
    let env = HashMap::from([("NUMERA_KLING_API_KEY".into(), Uuid::new_v4().to_string())]);
    let app = app(&f, env);
    let generation = app.current().unwrap();
    let stop = CancellationToken::new();
    let args = json!({"connection":"motion"});
    let result = probe::check(&generation, &args, &stop).await.unwrap();
    assert_eq!(result["probe"]["access"], "unknown");
    assert_eq!(result["submissions"], 0);
    assert_eq!(result["test"]["request"]["parameters"]["duration"], 3);
    assert_eq!(
        result["test"]["request"]["parameters"]["resolution"],
        "480p"
    );
    let id = &result["test"]["test_id"];
    let mut confirmation = json!({"test_id":id,"confirm_cost":false});
    assert!(probe::consume(&generation, &confirmation).is_err());
    confirmation["confirm_cost"] = json!(true);
    assert!(
        probe::consume(
            &generation,
            &json!({"test_id":id,"confirm_cost":true,"prompt":"change"})
        )
        .is_err()
    );
    let (request, identity) = probe::consume(&generation, &confirmation).unwrap();
    assert_eq!(request["request_id"].as_str(), id.as_str());
    assert_eq!(identity.len(), 64);
    assert!(probe::consume(&generation, &confirmation).is_err());
    assert!(
        app.call("get_job", raw(json!({"request_id":id})), &stop)
            .await
            .is_err()
    );
    let result = probe::check(&generation, &args, &stop).await.unwrap();
    let id = result["test"]["test_id"].as_str().unwrap();
    let path =
        storage::managed_path(&generation.runtime, "test", Uuid::parse_str(id).unwrap()).unwrap();
    let mut ticket: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    ticket["created"] = json!(0);
    fs::write(path, ticket.to_string()).unwrap();
    assert!(probe::consume(&generation, &json!({"test_id":id,"confirm_cost":true})).is_err());
}

fn old(path: &Path) {
    let file = fs::File::create(path).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(100000))
        .unwrap();
}

#[test]
fn only_expired_owned_scratch_files_are_removed() {
    let f = Fixture::new();
    let rt = RuntimePaths::new(&f.0).unwrap();
    assert!(storage::managed_path(&rt, "outputs", Uuid::new_v4()).is_err());
    let fresh = storage::managed_path(&rt, "test", Uuid::new_v4()).unwrap();
    fs::write(&fresh, b"current").unwrap();
    let other = rt.cache.join("numera-preview-mine.tmp");
    old(&other);
    let wrong = rt.temp.join(format!("numera-test-{}.tmp", Uuid::new_v4()));
    old(&wrong);
    let nested = rt.temp.join("private");
    fs::create_dir(&nested).unwrap();
    let nested_file = nested.join(format!("numera-upload-{}.tmp", Uuid::new_v4()));
    old(&nested_file);
    for kind in ["test", "upload", "preview"] {
        old(&storage::managed_path(&rt, kind, Uuid::new_v4()).unwrap());
    }
    let result = storage::clean(&rt, false).unwrap();
    assert_eq!(result["eligible_files"], 3);
    assert_eq!(result["removed"], 0);
    assert_eq!(storage::clean(&rt, true).unwrap()["removed"], 3);
    assert_eq!(storage::clean(&rt, true).unwrap()["removed"], 0);
    for file in [&fresh, &other, &wrong, &nested_file] {
        assert!(file.is_file());
    }
}

#[test]
fn automatic_and_explicit_modes_preserve_input_types() {
    for (args, mode) in [
        (json!({"prompt":"A mesh of a tree"}), "text-to-3d"),
        (json!({"prompt":"سه‌بعدی"}), "text-to-3d"),
        (json!({"prompt":"An image"}), "text-to-image"),
        (json!({"prompt":"صدا بساز"}), "text-to-audio"),
        (
            json!({"prompt":"A video","references":[{"kind":"image"}]}),
            "image-to-video",
        ),
        (
            json!({"prompt":"A video","references":[{"kind":"audio"}]}),
            "audio-to-video",
        ),
        (
            json!({"prompt":"A video","references":[{"kind":"image"},{"kind":"video"}]}),
            "video-to-video",
        ),
        (
            json!({"output":"3d","references":[{"kind":"3d"}]}),
            "3d-to-3d",
        ),
        (
            json!({"output":"video","parameters":{"draft_id":"v"}}),
            "video-to-video",
        ),
        (
            json!({"output":"video","parameters":{"firstFrameMediaId":"v"}}),
            "image-to-video",
        ),
        (
            json!({"mode":"text-to-audio","prompt":"An image"}),
            "text-to-audio",
        ),
    ] {
        assert_eq!(plan::propose_mode(&args, None).unwrap(), mode);
    }
    for args in [
        json!({"mode":"other"}),
        json!({"output":"other"}),
        json!({"references":{}}),
        json!({"references":[{"kind":"3d"}]}),
    ] {
        assert!(plan::propose_mode(&args, None).is_err());
    }
    let cat = catalog::get().unwrap();
    let kling = cat.model("kling", "kling-4.5-preview").unwrap();
    let google = cat.model("google", "gemini-nano-banana-3").unwrap();
    let openai = cat.model("openai", "gpt-image-2.6-flare").unwrap();
    for v in [
        json!({"duration":2}),
        json!({"duration":46}),
        json!({"resolution":"8K"}),
        json!({"aspect_ratio":"0:0"}),
        json!({"duration":"x"}),
    ] {
        assert!(plan::check_dimensions(kling, &v).is_err());
    }
    for v in [
        json!({"size":"123x456"}),
        json!({"size":"4096x4096"}),
        json!({"width":100}),
        json!({"width":1024,"height":1024,"size":"1024x1024"}),
        json!({"size":"1x0"}),
    ] {
        assert!(plan::check_dimensions(openai, &v).is_err());
    }
    assert!(plan::check_dimensions(openai, &json!({"size":"1024x640"})).is_ok());
    assert!(plan::check_dimensions(google, &json!({"resolution":"8K"})).is_ok());
}

#[test]
fn five_profile_handoffs_respect_page_and_media_limits() {
    let f = fixture();
    let config = config::load_config(&[], &HashMap::new(), &f.0).unwrap();
    let run = |args| handoff::plan(&config, &args);
    let refs = (0..6)
        .map(|n| json!({"sha256":format!("{n:064x}"),"id":format!("patch-{n}")}))
        .collect::<Vec<_>>();
    let mut args = json!({"profile":"comic-builder","connection":"art","references":refs});
    let page = run(args.clone()).unwrap();
    assert_eq!(page["action"], "review_panel_split");
    assert_eq!(page["capacity"], 5);
    args["profile"] = json!("comic-colorizer");
    args["references"]
        .as_array_mut()
        .unwrap()
        .push(refs[0].clone());
    let patch = run(args.clone()).unwrap();
    assert_eq!(patch["required_slots"], 7);
    assert_eq!(patch["bindings"], 7);
    assert_eq!(patch["action"], "prepare");
    args["connection"] = json!("motion");
    assert_eq!(run(args).unwrap()["action"], "blocked");
    let crop =
        run(json!({"profile":"revayat-comic","variant":"lettered","zones":4,"sheet_size":1024}))
            .unwrap();
    assert_eq!(
        crop["cells"][3],
        json!({"index":3,"x":514,"y":514,"width":510,"height":510})
    );
    assert_eq!(crop["target_language"], "Persian");
    let blank = run(json!({"profile":"revayat-comic","zones":0})).unwrap();
    assert_eq!(blank["action"], "keep_source");
    assert!(blank["target_language"].is_null());
    let placement =
        run(json!({"profile":"revayat-novel","block_id":"b2","asset_id":"figure"})).unwrap();
    assert_eq!(placement["action"], "review_placement");
    let figure = json!({"figure_id":"a","pdf_page":1,"x0":25,"y0":40,"x1":97,"y1":184});
    let science = run(json!({"profile":"revayat-scientific","figures":[figure]})).unwrap();
    assert_eq!(science["generation_allowed"], false);
    assert_eq!(science["crops"][0]["minimum_pixels"], json!([300, 600]));
    for invalid in [
        json!({"profile":"unknown"}),
        json!({"profile":"revayat-scientific","dpi":71}),
        json!({"profile":"revayat-scientific","figures":[figure,figure]}),
        json!({"profile":"revayat-scientific","figures":[{"figure_id":"a","pdf_page":0}]}),
        json!({"profile":"comic-builder","references":[{"sha256":"x"}]}),
        json!({"profile":"comic-colorizer","references":[{"sha256":"a".repeat(64),"id":"../p"}]}),
        json!({"profile":"revayat-comic","zones":2,"sheet_size":9}),
        json!({"profile":"revayat-comic","zones":1,"variant":"both"}),
        json!({"profile":"revayat-novel","block_id":"p"}),
    ] {
        assert!(run(invalid).is_err());
    }
}

#[test]
fn local_png_check_detects_changes_to_protected_pixels() {
    let f = fixture();
    let config = config::load_config(&[], &HashMap::new(), &f.0).unwrap();
    let dir = command_path(&f.0).join("data/active/inputs");
    fs::create_dir_all(&dir).unwrap();
    let (source, edited, mask) = (
        dir.join("source.png"),
        dir.join("edited.png"),
        dir.join("mask.png"),
    );
    let write = |dest: &Path, pixels: &[u8]| {
        image::save_buffer(dest, pixels, 2, 1, image::ColorType::L8).unwrap()
    };
    write(&source, &[50, 100]);
    write(&edited, &[50, 200]);
    write(&mask, &[0, 255]);
    let args = json!({"profile":"revayat-novel","block_id":"b","asset_id":"a","pixel_check":{"source":source,"edited":edited,"mask":mask}});
    let check = || handoff::plan(&config, &args);
    assert_eq!(check().unwrap()["pixel_check"]["pixel_check_passed"], true);
    write(&edited, &[100, 200]);
    assert_eq!(check().unwrap()["pixel_check"]["protected_changes"], 1);
    write(&mask, &[1, 255]);
    assert!(check().is_err());
}
