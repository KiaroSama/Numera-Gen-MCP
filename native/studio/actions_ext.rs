//! Extended Studio form handlers: GIF maker, compatible providers, and `/models` import.
use super::{
    Form, Html, Result, Studio,
    forms::url,
    invalid,
    shell::{frame, icon, string, tag},
};
use crate::{
    config::{managed, snapshot_credentials},
    router::import_models,
};
use maud::html;
use serde_json::{Value, json};
use std::collections::BTreeSet;

impl Studio {
    pub(super) async fn gif_create(&self, form: Form) -> Result<Html> {
        let mode = form.opt("gif_mode").unwrap_or("frames");
        let fps: u16 = form
            .opt("fps")
            .unwrap_or("8")
            .parse()
            .map_err(|_| invalid("FPS must be between 1 and 30."))?;
        let loop_count: u16 = form
            .opt("loop_count")
            .unwrap_or("0")
            .parse()
            .map_err(|_| invalid("Loop count must be between 0 and 65535."))?;
        let max_width: Option<u32> = match form.opt("max_width") {
            None => None,
            Some(raw) => Some(
                raw.parse()
                    .map_err(|_| invalid("Max width must be between 32 and 1024 px."))?,
            ),
        };
        let ids: Vec<String> = form
            .list("frame_id")
            .into_iter()
            .map(str::to_owned)
            .collect();
        if ids.is_empty() {
            return Err(invalid("Select at least one image in the GIF Maker."));
        }
        let spritesheet = if mode == "spritesheet" {
            let cols: u32 = form
                .opt("cols")
                .unwrap_or("2")
                .parse()
                .map_err(|_| invalid("Columns must be between 1 and 16."))?;
            let rows: u32 = form
                .opt("rows")
                .unwrap_or("2")
                .parse()
                .map_err(|_| invalid("Rows must be between 1 and 16."))?;
            Some((cols, rows))
        } else {
            None
        };
        let snapshot = self.app.current()?;
        let mut store = self
            .app
            .store
            .lock()
            .map_err(|_| crate::error::NumeraError::runtime())?;
        let out = crate::cli::gif::build_and_save(
            &snapshot.config.value,
            &mut store,
            &ids,
            spritesheet,
            fps,
            loop_count,
            max_width,
        )?;
        let out_id = string(&out, "output_id");
        let path = crate::files::output::strip_windows_unc(string(&out, "path"));
        Ok(frame(
            "library",
            "GIF created",
            html! {
                section.sheet {
                    div.between {
                        h2 { "Animated GIF saved to Library" }
                        (tag("verified"))
                    }
                    dl.facts {
                        dt { "Dimensions" } dd { (out["width"].as_u64().unwrap_or(0)) " × " (out["height"].as_u64().unwrap_or(0)) " px" }
                        dt { "Size" } dd { (out["bytes"].as_u64().unwrap_or(0)) " bytes" }
                        dt { "FPS / Loop" } dd { (fps) " fps · " (if loop_count == 0 { "infinite".to_owned() } else { format!("{loop_count} loops") }) }
                        @if !path.is_empty() {
                            dt { "Path" }
                            dd.path-row {
                                code.path-text { (path) }
                                button.btn.small.ghost.copy-btn type="button" data-copy=(path) { "Copy path" }
                            }
                        }
                    }
                    div.media {
                        button.zoom-trigger type="button" data-zoom-src=(url("original", &[("id", out_id)])) data-zoom-alt="Animated GIF" {
                            img src=(url("original", &[("id", out_id)])) alt="Created animated GIF";
                        }
                    }
                    div.actions {
                        a.btn.primary href=(url("library", &[("id", out_id)])) { "Open in Library" }
                        a.btn href="library?tab=gif" { (icon("image")) "Make another GIF" }
                    }
                }
            },
        ))
    }

    pub(super) async fn compatible_save(&self, form: Form) -> Result<Html> {
        let conn = form.required("connection")?.to_owned();
        let display_name = form.required("display_name")?.to_owned();
        let compatible_type = form
            .opt("compatible_type")
            .unwrap_or("openai-compatible")
            .to_owned();
        let adapter = form.opt("adapter").unwrap_or("openai-images").to_owned();
        let base_url = form.required("base_url")?.to_owned();
        let models_raw = form.required("models")?.to_owned();
        let prefix = form.opt("prefix").map(str::to_owned);
        let icon_url = form.opt("icon_url").map(str::to_owned);
        let models: Vec<Value> = models_raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| json!(s))
            .collect();
        if models.is_empty() {
            return Err(invalid("Enter at least one model identifier."));
        }
        let mut change = json!({
            "action": "save",
            "connection": conn,
            "provider": "custom",
            "adapter": adapter,
            "base_url": base_url,
            "display_name": display_name,
            "compatible_type": compatible_type,
            "models": models,
            "enabled": true,
        });
        if let Some(prefix) = prefix {
            change["prefix"] = json!(prefix);
        }
        if let Some(icon_url) = icon_url {
            managed::check_icon_url(&icon_url)?;
            change["icon_url"] = json!(icon_url);
        }
        let snapshot = self.app.current()?;
        if !managed::is_managed(&snapshot.config, &snapshot.runtime.root) {
            return Err(invalid(
                "Use the managed router to add compatible providers.",
            ));
        }
        let preview = managed::change(&snapshot.runtime.root, &change, None, None)?;
        let revision = preview["revision"]
            .as_str()
            .ok_or_else(|| invalid("Could not prepare review revision."))?;
        let review_args = json!({ "change": change, "revision": revision });
        self.review_page(
            "configure_connection",
            review_args,
            form.secret,
            html! {
                p { "Adds compatible provider " strong { (display_name) } " (" code { (conn) } ") pointing to " code { (base_url) } "." }
            },
        )
    }

    pub(super) async fn import_models_action(&self, form: Form) -> Result<Html> {
        let conn = form.required("connection")?;
        let back_provider = form.opt("back_provider").unwrap_or(conn);
        let snapshot = self.app.current()?;
        let connection = snapshot.config.value["connections"][conn].clone();
        if connection.is_null() {
            return Err(invalid("Connection not found."));
        }
        let pin = snapshot_credentials(&connection, &snapshot.env, &snapshot.runtime).await?;
        let page = import_models::fetch_models_page(&pin, &self.app.stop.child_token()).await?;
        let notice = page.truncated.then(|| {
            format!(
                "Discovery returned {} models across {} page(s) and stopped early: {}",
                page.models.len(),
                page.pages_fetched,
                page.reason.as_deref().unwrap_or("bounded limit reached")
            )
        });
        self.provider_detail_with_alert(
            back_provider,
            Some(&page.models),
            Some(conn),
            notice.as_deref(),
            page.truncated,
        )
        .await
    }

    pub(super) async fn import_models_save(&self, form: Form) -> Result<Html> {
        let conn = form.required("connection")?;
        let back_provider = form.opt("back_provider").unwrap_or(conn);
        let selected: Vec<String> = form
            .list("import_model")
            .into_iter()
            .map(str::to_owned)
            .collect();
        if selected.is_empty() {
            return Err(invalid("Select at least one model to import."));
        }
        let snapshot = self.app.current()?;
        if !managed::is_managed(&snapshot.config, &snapshot.runtime.root) {
            return Err(invalid("Use the managed router to save imported models."));
        }
        let existing = &snapshot.config.value["connections"][conn];
        if existing.is_null() {
            return Err(invalid("Connection not found."));
        }
        let mut merged: Vec<Value> = Vec::new();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for item in crate::error::array(&existing["configuredModels"]) {
            if let Some(id) = item["id"].as_str()
                && seen.insert(id.to_owned())
            {
                merged.push(json!(id));
            }
        }
        let mut added = 0usize;
        for id in selected {
            if seen.insert(id.clone()) {
                if merged.len() >= 1000 {
                    return Err(crate::error::NumeraError::new(
                        "invalid_input",
                        &format!(
                            "This connection can hold up to 1,000 models; the selected import would exceed 1,000 (currently {} configured).",
                            crate::error::array(&existing["configuredModels"]).len()
                        ),
                    ));
                }
                merged.push(json!(id));
                added += 1;
            }
        }
        let provider = existing["provider"].as_str().unwrap_or("custom");
        let base_url = existing["baseUrl"].as_str().unwrap_or("");
        let adapter = existing["adapter"].as_str().unwrap_or("openai-images");
        let mut change = json!({
            "action": "save",
            "connection": conn,
            "provider": provider,
            "adapter": adapter,
            "base_url": base_url,
            "models": merged,
            "enabled": existing["enabled"] == true,
        });
        for (src_key, dst_key) in [
            ("displayName", "display_name"),
            ("prefix", "prefix"),
            ("compatibleType", "compatible_type"),
            ("iconUrl", "icon_url"),
        ] {
            if let Some(v) = existing[src_key].as_str() {
                change[dst_key] = json!(v);
            }
        }
        let preview = managed::change(&snapshot.runtime.root, &change, None, None)?;
        let revision = preview["revision"]
            .as_str()
            .ok_or_else(|| invalid("Could not prepare review revision."))?;
        let review_args = json!({ "change": change, "revision": revision });
        self.review_page(
            "configure_connection",
            review_args,
            None,
            html! {
                p { "Imports " strong { (added) } " new model(s) into " code { (conn) } " (total " (merged.len()) " configured)." }
                a.btn.small href=(format!("{}providers/{back_provider}", super::current_base())) { "Back" }
            },
        )
    }

    pub(super) async fn delete_output_action(&self, form: Form) -> Result<Html> {
        let id = form.required("output_id")?;
        if uuid::Uuid::parse_str(id).is_err() {
            return Err(invalid("Invalid output identifier."));
        }
        let snapshot = self.app.current()?;
        let deleted = {
            let store = self
                .app
                .store
                .lock()
                .map_err(|_| crate::error::NumeraError::storage())?;
            crate::files::output::delete_owned_output(&snapshot.config.value, &store, id)?
        };
        let removed = deleted["file_removed"] == true;
        let msg = if removed {
            format!("Deleted output {id} and removed its file from outputs/.")
        } else {
            format!("Removed output record {id} from the library.")
        };
        let q = Form::default();
        self.library_with_notice(&q, Some(&msg)).await
    }

    pub(super) async fn test_model_action(&self, form: Form) -> Result<Html> {
        let provider_id = form.required("provider")?;
        let model_id = form.required("model")?;
        let start = std::time::Instant::now();
        let snapshot = self.app.current()?;
        let conn_name = snapshot.config.value["connections"]
            .as_object()
            .and_then(|map| {
                let matches_provider = |c: &crate::compat::value::Value| {
                    let inferred = super::icons::infer_provider_id(
                        c["provider"].as_str().unwrap_or(""),
                        c["adapter"].as_str().unwrap_or(""),
                        c["defaultModel"].as_str().unwrap_or(""),
                    );
                    c["enabled"] == true
                        && (c["provider"].as_str() == Some(provider_id)
                            || inferred == provider_id
                            || (provider_id == "fal" && c["adapter"] == "fal-queue"))
                };
                map.iter()
                    .find(|(_, c)| {
                        matches_provider(c)
                            && crate::error::array(&c["configuredModels"])
                                .iter()
                                .any(|m| m["id"].as_str() == Some(model_id))
                    })
                    .or_else(|| map.iter().find(|(_, c)| matches_provider(c)))
                    .map(|(k, _)| k.to_string())
            });
        let Some(conn) = conn_name else {
            let msg = format!(
                "No enabled connection found for {provider_id}. Add a connection first to test {model_id}."
            );
            return self
                .provider_detail_with_alert(provider_id, None, None, Some(&msg), true)
                .await;
        };
        let result = self
            .call(
                "check_route",
                json!({"connection": conn, "model": model_id}),
            )
            .await;
        let elapsed_ms = start.elapsed().as_millis();
        let (msg, is_warning) = match result {
            Ok(v) => {
                let status = v["probe"]["access"]
                    .as_str()
                    .or_else(|| v["status"].as_str())
                    .unwrap_or("unknown");
                let reason = v["probe"]["reason"].as_str().unwrap_or("");
                let warn = matches!(
                    status,
                    "failed" | "setup_required" | "blocked" | "unavailable"
                );
                let text = if reason.is_empty() {
                    format!(
                        "Route test for {model_id} via {conn}: {status} ({elapsed_ms} ms, no credits spent)."
                    )
                } else {
                    format!(
                        "Route test for {model_id} via {conn}: {status} — {reason} ({elapsed_ms} ms, no credits spent)."
                    )
                };
                (text, warn)
            }
            Err(e) => (
                format!(
                    "Route test for {model_id} via {conn} failed ({elapsed_ms} ms): {}",
                    e.message
                ),
                true,
            ),
        };
        self.provider_detail_with_alert(provider_id, None, None, Some(&msg), is_warning)
            .await
    }

    pub(super) async fn gflow_action(&self, mode: &str) -> Result<Html> {
        let snapshot = self.app.current()?;
        let root = &snapshot.runtime.root;
        let (msg, warn, st_opt) = match mode {
            "install" => {
                let res = crate::services::gflow::install_or_update(root, false).await;
                let ok = res.is_ok();
                let (m, w) = format_gflow_install(false, res);
                let st = if ok {
                    let s = crate::services::gflow::status(root, true).await;
                    self.store_gflow_status(s.clone());
                    Some(s)
                } else {
                    None
                };
                (m, w, st)
            }
            "update" => {
                let res = crate::services::gflow::install_or_update(root, true).await;
                let ok = res.is_ok();
                let (m, w) = format_gflow_install(true, res);
                let st = if ok {
                    let s = crate::services::gflow::status(root, true).await;
                    self.store_gflow_status(s.clone());
                    Some(s)
                } else {
                    None
                };
                (m, w, st)
            }
            _ => {
                let st = crate::services::gflow::status(root, true).await;
                self.store_gflow_status(st.clone());
                let (m, w) = format_gflow_status(&st);
                (m, w, Some(st))
            }
        };
        self.provider_detail_with_gflow("flow", None, None, Some(&msg), warn, st_opt.as_ref())
            .await
    }
}

fn format_gflow_install(update: bool, res: Result<Value>) -> (String, bool) {
    match res {
        Ok(v) if update => (
            format!(
                "Updated gflow-cli to {}.",
                v["version"].as_str().unwrap_or("latest")
            ),
            false,
        ),
        Ok(v) => (
            format!(
                "Installed gflow-cli {}. {}",
                v["version"].as_str().unwrap_or(""),
                v["next_step"].as_str().unwrap_or("")
            ),
            false,
        ),
        Err(e) => (e.message, true),
    }
}

fn format_gflow_status(st: &crate::services::gflow::Status) -> (String, bool) {
    let latest = st.latest_version.as_deref().unwrap_or("unknown");
    if st.installed {
        let note = if st.update_available {
            format!(
                "Update available ({} -> {latest}).",
                st.version.as_deref().unwrap_or("?")
            )
        } else {
            format!(
                "Up to date (installed {}, latest {latest}).",
                st.version.as_deref().unwrap_or("?")
            )
        };
        (note, st.update_available)
    } else {
        (
            format!("gflow-cli is not installed (latest release: v{latest}). Install is optional."),
            true,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{error::NumeraError, services::gflow::Status};

    #[test]
    fn gflow_format_helpers_cover_all_branches() {
        let (m, w) = format_gflow_install(
            false,
            Ok(json!({"version":"0.123.0","next_step":"Run login."})),
        );
        assert!(!w);
        assert!(m.contains("Installed gflow-cli 0.123.0"));
        let (m, w) = format_gflow_install(false, Err(NumeraError::new("setup_required", "no uv")));
        assert!(w);
        assert_eq!(m, "no uv");
        let (m, w) = format_gflow_install(true, Ok(json!({"version":"0.124.0"})));
        assert!(!w);
        assert!(m.contains("Updated gflow-cli to 0.124.0"));
        let (m, w) = format_gflow_install(true, Err(NumeraError::new("runtime_error", "fail")));
        assert!(w);
        assert_eq!(m, "fail");

        let base = Status {
            installed: true,
            binary_path: Some("gflow".into()),
            version: Some("0.120.0".into()),
            latest_version: Some("0.123.0".into()),
            update_available: true,
            authenticated: true,
            auth_detail: "ok".into(),
            credits: None,
            submodule_present: true,
            uv_available: true,
        };
        let (m, w) = format_gflow_status(&base);
        assert!(w);
        assert!(m.contains("Update available"));

        let up_to_date = Status {
            update_available: false,
            version: Some("0.123.0".into()),
            ..base.clone()
        };
        let (m, w) = format_gflow_status(&up_to_date);
        assert!(!w);
        assert!(m.contains("Up to date"));

        let absent = Status {
            installed: false,
            version: None,
            update_available: false,
            ..base
        };
        let (m, w) = format_gflow_status(&absent);
        assert!(w);
        assert!(m.contains("not installed"));
    }
}
