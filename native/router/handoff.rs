//! Offline contracts for the five consumers. No file paths, prompts, uploads or generation.
use super::catalog::{invalid, opt, required};
use crate::{config::Config, error::Result, files::images::Image};
use serde_json::{Value, json};
use std::collections::HashSet;

pub const PROFILES: &[&str] = &[
    "comic-builder",
    "comic-colorizer",
    "revayat-comic",
    "revayat-novel",
    "revayat-scientific",
];

fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}

fn bounded(args: &Value, key: &str, low: u64, high: u64) -> Result<u64> {
    args[key]
        .as_u64()
        .filter(|n| (low..=high).contains(n))
        .ok_or_else(|| invalid("Choose a whole value within this profile's limits."))
}

fn slots(config: &Config, args: &Value) -> Result<Option<usize>> {
    let Some(name) = opt(args, "connection")? else {
        if args.get("model").is_some() {
            return Err(invalid("Select a connection for this model."));
        }
        return Ok(None);
    };
    let (_, c) = config.select(Some(name))?;
    let model = opt(args, "model")?
        .or_else(|| c["defaultModel"].as_str())
        .ok_or_else(|| invalid("Select an image model."))?;
    let declaration = &c["modelOverrides"][model];
    let route = if c["adapter"] == "generator" {
        let row = crate::services::provider::lookup(&c, model)?;
        if !row.modes.iter().any(|mode| mode == "image-to-image") {
            return Ok(Some(0));
        }
        row.limits["max_references"].as_u64()
    } else {
        declaration["maxReferences"]
            .as_u64()
            .or_else(|| c["edit"]["maxReferences"].as_u64())
    };
    let local = config.value["files"]["maxReferences"]
        .as_u64()
        .unwrap_or(14);
    Ok(route.map(|n| n.min(local).min(50) as usize))
}

fn distinct(items: &[Value], patches: bool) -> Result<usize> {
    let mut ids = HashSet::new();
    if items.len() > 256 {
        return Err(invalid("Use at most 256 reference bindings."));
    }
    for item in items {
        let hash = required(item, "sha256")?;
        let id = if patches { required(item, "id")? } else { "" };
        if !digest(hash) || id.len() > 200 || id.contains(['\\', '/', '\0']) {
            return Err(invalid(
                "Supply an opaque reference ID and a SHA-256 digest.",
            ));
        }
        ids.insert((id, hash.to_ascii_lowercase()));
    }
    Ok(ids.len())
}

fn list<'a>(args: &'a Value, key: &str) -> Result<&'a [Value]> {
    match args.get(key) {
        Some(Value::Array(rows)) => Ok(rows),
        None => Ok(&[]),
        _ => Err(invalid("Supply an ordered reference list.")),
    }
}

fn scientific(args: &Value) -> Result<Value> {
    let dpi = if args.get("dpi").is_some() {
        bounded(args, "dpi", 72, 2400)?
    } else {
        300
    };
    let mut seen = HashSet::new();
    let mut crops = vec![];
    let figures = list(args, "figures")?;
    if figures.len() > 256 {
        return Err(invalid("Review up to 256 figures at a time."));
    }
    for f in figures {
        let id = required(f, "figure_id")?;
        if id.len() > 96
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
            || !seen.insert(id)
        {
            return Err(invalid("Use a unique, safe identifier for each figure."));
        }
        let page = bounded(f, "pdf_page", 1, 1_000_000)?;
        let point = |key: &str| {
            f[key]
                .as_f64()
                .filter(|v| (0.0..=1e6).contains(v))
                .ok_or_else(|| invalid("Use nonnegative displayed PDF points."))
        };
        let (x0, y0, x1, y1) = (point("x0")?, point("y0")?, point("x1")?, point("y1")?);
        let w = ((x1 - x0) * dpi as f64 / 72.0).ceil();
        let h = ((y1 - y0) * dpi as f64 / 72.0).ceil();
        if w < 1. || h < 1. || w * h > 50_000_000. {
            return Err(invalid(
                "Check the crop corners and 50 million pixel ceiling.",
            ));
        }
        crops.push(json!({"figure_id":id,"pdf_page":page,"x0":x0,"y0":y0,"x1":x1,"y1":y1,"minimum_pixels":[w as u64,h as u64]}));
    }
    Ok(
        json!({"action":"extract_original","generation_allowed":false,"minimum_dpi":dpi,"unit":"displayed PDF points",
        "header":"figure_id,pdf_page,x0,y0,x1,y1","crops":crops,
        "review":"Keep the source streams, scale bars, labels and orientation. Review the consumer's placement and density checks."}),
    )
}

pub fn plan(config: &Config, args: &Value) -> Result<Value> {
    let profile = required(args, "profile")?;
    if args.get("pixel_check").is_some() && !matches!(profile, "revayat-novel" | "comic-colorizer")
    {
        return Err(invalid("This profile does not define a local pixel check."));
    }
    let mut result = match profile {
        "revayat-scientific" => scientific(args)?,
        "comic-builder" | "comic-colorizer" => {
            let patches = profile == "comic-colorizer";
            let bound = slots(config, args)?.map(|n| if patches { n } else { n.min(5) });
            let inputs = list(args, "references")?;
            let unique = distinct(inputs, patches)?;
            let needed = unique + usize::from(patches);
            let status = match bound {
                None if needed > 0 => "check_capacity",
                Some(limit) if needed > limit && patches => "blocked",
                Some(limit) if needed > limit => "review_panel_split",
                _ => "prepare",
            };
            json!({"action":status,"capacity":bound,"source_slot_reserved":patches,"distinct_references":unique,
                "required_slots":needed,"bindings":inputs.len(),"preserve_binding_order":true,
                "max_pixels":if patches{33_554_432}else{48_000_000},"max_bytes":134217728,
                "review":if patches{"Put the canonical page first. Keep label rasters local. Verify the composite changes no protected pixels."}
                else{"Keep each role and crop. Split only when panel geometry permits. Bind the original, dimensions and ordered digests to the attempt."}})
        }
        "revayat-comic" => {
            let variant = opt(args, "variant")?.unwrap_or("clean");
            if !matches!(variant, "clean" | "lettered") {
                return Err(invalid("Choose a clean or lettered crop."));
            }
            let count = bounded(args, "zones", 0, 4)?;
            let mut cells = vec![];
            if count > 1 {
                let edge = bounded(args, "sheet_size", 8, 16384)?;
                if edge % 2 != 0 {
                    return Err(invalid("Use a square sheet with an even edge length."));
                }
                let half = (edge - 4) / 2;
                for index in 0..count {
                    cells.push(json!({"index":index,"x":(index%2)*(half+4),"y":(index/2)*(half+4),"width":half,"height":half}));
                }
            }
            json!({"action":if count==0{"keep_source"}else{"edit_crop"},"cells":cells,"context_pixels":[120,240],"feather_pixels":[4,6],
                "variant":variant,"target_language":(variant=="lettered").then_some("Persian"),
                "import":if variant=="lettered"{"typeset --external-dir"}else{"clean --external-dir"},
                "review":"Send only the approved crop. Match frames locally and paste only inside the approved mask."})
        }
        "revayat-novel" => {
            let block = opt(args, "block_id")?;
            let asset = opt(args, "asset_id")?;
            if block.is_some() != asset.is_some() {
                return Err(invalid(
                    "Bind both a block and an asset for a single placement.",
                ));
            }
            json!({"action":if block.is_some(){"review_placement"}else{"keep_source"},"block_id":block,"asset_id":asset,
                "max_pixels":16_000_000,"cumulative_max_bytes":134217728,"format":"PNG",
                "review":"Keep the original asset. Verify the flattened derivative against its binary grayscale approval mask and review the exact placement."})
        }
        _ => return Err(invalid("Choose an installed consumer profile.")),
    };
    if let Some(files) = args.get("pixel_check") {
        result["pixel_check"] = check_files(config, files)?;
    }
    result["profile"] = json!(profile);
    result["submitted"] = json!(false);
    result["approved"] = json!(false);
    Ok(result)
}

/// Compare verified originals without re-encoding them or treating a soft alpha plane as authorization.
fn compare(source: &Image, edited: &Image, mask: &Image) -> Result<Value> {
    if [source, edited, mask]
        .iter()
        .any(|i| i.width != source.width || i.height != source.height)
        || u64::from(source.width) * u64::from(source.height) > 16_000_000
        || edited.mime != "image/png"
        || mask.mime != "image/png"
    {
        return Err(invalid(
            "Keep the same native dimensions. Supply a PNG derivative and a grayscale PNG mask.",
        ));
    }
    let decode = |i: &Image| {
        image::load_from_memory(&i.bytes).map_err(|_| invalid("Cannot decode a supplied original."))
    };
    let mask_hash = &mask.sha256;
    let alpha = decode(mask)?;
    let mask = alpha
        .as_luma8()
        .ok_or_else(|| invalid("Use an eight-bit grayscale mask."))?;
    let a = decode(source)?.into_rgba8();
    let b = decode(edited)?.into_rgba8();
    let (mut changed, mut protected) = (0u64, 0u64);
    for ((before, after), m) in a.pixels().zip(b.pixels()).zip(mask.pixels()) {
        match m[0] {
            0 => protected += u64::from(before != after),
            255 => changed += u64::from(before != after),
            _ => {
                return Err(invalid(
                    "Use only 0 for protected pixels and 255 for editable pixels.",
                ));
            }
        }
    }
    Ok(
        json!({"editable_changes":changed,"protected_changes":protected,"pixel_check_passed":protected==0&&changed>0,
        "source_sha256":source.sha256,"edited_sha256":edited.sha256,"mask_sha256":mask_hash}),
    )
}

/// Users choose three local files inside the configured input roots. The tool returns counts and digests only.
pub fn check_files(config: &Config, files: &Value) -> Result<Value> {
    use crate::files::{images, paths};
    use std::path::PathBuf;
    let roots = crate::error::array(&config.value["files"]["allowedInputRoots"])
        .iter()
        .filter_map(|p| p.as_str().map(PathBuf::from))
        .collect::<Vec<_>>();
    let limit = config.value["files"]["maxInputBytes"]
        .as_u64()
        .unwrap_or(25 * 1024 * 1024)
        .min(134_217_728) as usize;
    let mut remaining = config.value["files"]["maxAggregateBytes"]
        .as_u64()
        .unwrap_or(100 * 1024 * 1024) as usize;
    let mut read = |name| {
        let raw = paths::input(required(files, name)?, &roots, limit.min(remaining))?;
        remaining = remaining.saturating_sub(raw.len());
        images::inspect(raw, &config.value, Some(limit))
    };
    let source = read("source")?;
    let edited = read("edited")?;
    let mask = read("mask")?;
    compare(&source, &edited, &mask)
}

#[cfg(test)]
mod branch_tests {
    use super::*;

    #[test]
    fn handoff_helpers_cover_every_clause() {
        let good_sha = "a".repeat(64);
        assert!(digest(&good_sha));
        assert!(!digest("abc"));
        assert!(!digest(&"g".repeat(64)));

        assert_eq!(bounded(&json!({"n":5}), "n", 1, 10).unwrap(), 5);
        assert!(bounded(&json!({"n":0}), "n", 1, 10).is_err());
        assert!(bounded(&json!({"n":11}), "n", 1, 10).is_err());
        assert!(bounded(&json!({"n":"5"}), "n", 1, 10).is_err());

        assert_eq!(
            distinct(&[json!({"sha256":good_sha,"id":"p1"})], true).unwrap(),
            1
        );
        assert!(distinct(&vec![json!({"sha256":good_sha}); 257], false).is_err());
        assert!(distinct(&[json!({"sha256":"bad"})], false).is_err());
        assert!(distinct(&[json!({"sha256":good_sha,"id":"a/b"})], true).is_err());
        assert!(distinct(&[json!({"sha256":good_sha,"id":"a\\b"})], true).is_err());
        assert!(distinct(&[json!({"sha256":good_sha,"id":"a\0b"})], true).is_err());
        assert!(distinct(&[json!({"sha256":good_sha,"id":"x".repeat(201)})], true).is_err());

        assert!(
            scientific(&json!({"dpi":150,"figures":[{"figure_id":"f1","pdf_page":1,"x0":0,"y0":0,"x1":100,"y1":100}]}))
                .is_ok()
        );
        assert!(scientific(&json!({"figures":[]})).is_ok());
        assert!(
            scientific(&json!({"figures":vec![json!({"figure_id":"f","pdf_page":1,"x0":0,"y0":0,"x1":10,"y1":10}); 257]}))
                .is_err()
        );
        assert!(
            scientific(&json!({"figures":[{"figure_id":"bad id!","pdf_page":1,"x0":0,"y0":0,"x1":10,"y1":10}]}))
                .is_err()
        );
        assert!(
            scientific(&json!({"figures":[{"figure_id":"f".repeat(97),"pdf_page":1,"x0":0,"y0":0,"x1":10,"y1":10}]}))
                .is_err()
        );
        assert!(
            scientific(&json!({"figures":[{"figure_id":"f1","pdf_page":1,"x0":0,"y0":0,"x1":10,"y1":10},{"figure_id":"f1","pdf_page":1,"x0":0,"y0":0,"x1":10,"y1":10}]}))
                .is_err()
        );
        assert!(
            scientific(
                &json!({"figures":[{"figure_id":"f1","pdf_page":1,"x0":-1,"y0":0,"x1":10,"y1":10}]})
            )
            .is_err()
        );
        assert!(
            scientific(
                &json!({"figures":[{"figure_id":"f1","pdf_page":1,"x0":10,"y0":0,"x1":5,"y1":10}]})
            )
            .is_err()
        );
        assert!(
            scientific(&json!({"dpi":2400,"figures":[{"figure_id":"f1","pdf_page":1,"x0":0,"y0":0,"x1":1000,"y1":1000}]}))
                .is_err()
        );

        let tmp = std::env::temp_dir().join(format!("numera-handoff-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        crate::config::managed::initialize(&tmp).unwrap();
        let cfg = crate::config::load_config(&[], &std::collections::HashMap::new(), &tmp).unwrap();
        assert!(plan(&cfg, &json!({"profile":"revayat-comic","pixel_check":{}})).is_err());
        assert!(plan(&cfg, &json!({"profile":"comic-colorizer","model":"x"})).is_err());
        assert!(plan(&cfg, &json!({"profile":"revayat-comic","variant":"bad"})).is_err());
        assert!(
            plan(
                &cfg,
                &json!({"profile":"revayat-comic","variant":"clean","zones":2,"edge_pixels":3})
            )
            .is_err()
        );
        assert!(plan(&cfg, &json!({"profile":"revayat-novel","block_id":"b1"})).is_err());
        assert!(plan(&cfg, &json!({"profile":"revayat-novel","asset_id":"a1"})).is_err());
        assert!(
            plan(
                &cfg,
                &json!({"profile":"revayat-novel","block_id":"b1","asset_id":"a1"})
            )
            .is_ok()
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
