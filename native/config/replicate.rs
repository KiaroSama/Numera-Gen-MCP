//! Refresh exact catalog-generated 2.9 declarations in memory. Keep user settings intact.
use crate::{
    compat::value::Value,
    error::Result,
    router::catalog::{self, Model},
};
use serde_json::json;

pub(super) fn legacy(row: &Model, declaration: &Value) -> Result<bool> {
    let Some(modes) = row.limits["legacy_modes"].as_array() else {
        return Ok(false);
    };
    let Some((_, output)) = modes
        .first()
        .and_then(|v| v.as_str())
        .and_then(|s| s.split_once("-to-"))
    else {
        return Ok(false);
    };
    Ok(
        declaration["evidence"] == "https://replicate.com/docs/reference/http"
            && declaration.get("falContract").is_none()
            && declaration["modes"].to_serde()? == row.limits["legacy_modes"]
            && declaration["outputTypes"].to_serde()? == json!([output]),
    )
}

pub(super) fn refresh(connection: &mut Value) -> Result<()> {
    if connection["adapter"] != "generator" || connection["provider"] != "replicate" {
        return Ok(());
    }
    let Some(map) = connection["modelOverrides"].as_object_mut() else {
        return Ok(());
    };
    let cat = catalog::get()?;
    for (name, entry) in map.iter_mut() {
        if let Some(id) = name.as_str()
            && let Ok(row) = cat.model("replicate", id)
            && row.engine == "replicate"
            && legacy(row, entry)?
        {
            entry["modes"] = Value::from_serde(&json!(row.modes))?;
            entry["outputTypes"] = Value::from_serde(&json!(row.outputs()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_legacy_modes_refresh_without_mutating_local_overrides() {
        let id = "heygen/avatar-6";
        let mut c = Value::from_serde(&json!({"provider":"replicate","adapter":"generator",
            "modelOverrides":{(id):{"evidence":"https://replicate.com/docs/reference/http",
            "modes":["text-to-image"],"outputTypes":["image"],"defaults":{"fast":true}}}}))
        .unwrap();
        let mut custom = c.clone();
        custom["modelOverrides"][id]["evidence"] =
            Value::from_serde(&json!("https://example.invalid")).unwrap();
        refresh(&mut custom).unwrap();
        assert_eq!(custom["modelOverrides"][id]["outputTypes"][0], "image");
        refresh(&mut c).unwrap();
        refresh(&mut c).unwrap();
        let row = &c["modelOverrides"][id];
        assert_eq!(row["modes"][0], "image-to-video");
        assert_eq!(row["outputTypes"][0], "video");
        assert!(row["defaults"]["fast"] == true);
    }
}
