//! Refresh the exact prior catalog-generated Gen4 Turbo declaration in memory.
use crate::{compat::value::Value, error::Result, router::catalog};
use serde_json::json;

pub(super) fn refresh(connection: &mut Value) -> Result<()> {
    if connection["adapter"] != "generator" || connection["provider"] != "runway" {
        return Ok(());
    }
    let Some(entry) = connection
        .get_mut("modelOverrides")
        .and_then(|map| map.get_mut("gen4_turbo"))
    else {
        return Ok(());
    };
    if entry["evidence"] == "https://docs.dev.runwayml.com/"
        && entry.get("falContract").is_none()
        && entry["modes"].to_serde()? == json!(["text-to-video", "image-to-video"])
        && entry["outputTypes"].to_serde()? == json!(["video"])
    {
        let row = catalog::get()?.model("runway", "gen4_turbo")?;
        entry["modes"] = Value::from_serde(&json!(row.modes))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::managed;
    use serde_json::json;

    fn connection() -> Value {
        Value::from_serde(&json!({
            "provider":"runway","adapter":"generator",
            "baseUrl":"https://api.dev.runwayml.com/v1","auth":{"type":"bearer"},
            "configuredModels":[{"id":"gen4_turbo"},{"id":"gen4.5"}],
            "modelOverrides":{
                "gen4_turbo":{"evidence":"https://docs.dev.runwayml.com/",
                    "modes":["text-to-video","image-to-video"],"outputTypes":["video"],
                    "defaults":{"duration":5}},
                "gen4.5":{"evidence":"https://docs.dev.runwayml.com/",
                    "modes":["text-to-video","image-to-video"],"outputTypes":["video"]}
            }
        }))
        .unwrap()
    }

    #[test]
    fn generated_gen4_turbo_declaration_refreshes_idempotently() {
        let mut c = connection();
        assert!(managed::validate_provider(&c).is_err());
        let mut expected = c.clone();
        expected["modelOverrides"]["gen4_turbo"]["modes"] =
            Value::from_serde(&json!(["image-to-video"])).unwrap();
        refresh(&mut c).unwrap();
        assert_eq!(c, expected);
        assert!(managed::validate_provider(&c).is_ok());
        refresh(&mut c).unwrap();
        assert_eq!(c, expected);
    }

    #[test]
    fn cross_validation_refreshes_generated_but_rejects_manual_text_only() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut c = connection();
        c["auth"]["secretEnv"] = Value::from_serde(&json!("RUNWAY_TEST_FIXTURE")).unwrap();
        let mut cfg = Value::from_serde(&json!({
            "connections":{"runway":c.to_serde().unwrap()},
            "defaultConnection":"runway",
            "outputDir":root.join("output"),
            "stateDir":root.join("state"),
            "logging":{"directory":root.join("log")}
        }))
        .unwrap();
        let mut manual = cfg.clone();
        manual["connections"]["runway"]["modelOverrides"]["gen4_turbo"]["modes"] =
            Value::from_serde(&json!(["text-to-video"])).unwrap();
        assert!(crate::config::validate::cross_validate(&mut manual, None).is_err());
        crate::config::validate::cross_validate(&mut cfg, None).unwrap();
        let entry = &cfg["connections"]["runway"]["modelOverrides"]["gen4_turbo"];
        assert_eq!(entry["modes"].to_serde().unwrap(), json!(["image-to-video"]));
        assert_eq!(entry["defaults"]["duration"], 5);
    }

    #[test]
    fn non_generated_or_already_narrowed_declarations_are_untouched() {
        let mut cases = vec![];
        for (key, value) in [
            ("evidence", json!("https://example.invalid")),
            ("modes", json!(["image-to-video"])),
            ("modes", json!(["image-to-video", "text-to-video"])),
            ("modes", json!(["text-to-video"])),
            ("outputTypes", json!(["image"])),
            ("falContract", json!({})),
        ] {
            let mut c = connection();
            c["modelOverrides"]["gen4_turbo"][key] = Value::from_serde(&value).unwrap();
            cases.push(c);
        }
        for (key, value) in [("provider", "replicate"), ("adapter", "openai-images")] {
            let mut c = connection();
            c[key] = Value::from_serde(&json!(value)).unwrap();
            cases.push(c);
        }
        let mut missing = connection();
        missing["modelOverrides"] = Value::from_serde(&json!({})).unwrap();
        cases.push(missing);
        for mut c in cases {
            let before = c.clone();
            refresh(&mut c).unwrap();
            assert_eq!(c, before);
        }
    }
}
