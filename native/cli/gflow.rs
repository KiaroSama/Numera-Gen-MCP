//! CLI handler for optional `gflow-cli` Google Flow integration.
use crate::{
    error::{NumeraError, Result},
    services::gflow,
};
use serde_json::{Value, json};
use std::path::Path;

pub async fn run(args: &[String], root: &Path) -> Result<String> {
    let sub = args.first().map(String::as_str).unwrap_or("status");
    let value: Value = match sub {
        "status" => {
            let check_latest = args
                .iter()
                .any(|a| a == "--check-update" || a == "--latest");
            serde_json::to_value(gflow::status(root, check_latest).await)
                .map_err(|_| NumeraError::runtime())?
        }
        "install" => gflow::install_or_update(root, false).await?,
        "update" => gflow::install_or_update(root, true).await?,
        "login" => gflow::run_login()?,
        "models" => json!({
            "provider": "flow",
            "upstream": gflow::REPO_URL,
            "models": [
                "nano-banana-2",
                "nano-banana-2-lite",
                "nano-banana-3",
                "veo-lite",
                "veo-3.1-low-priority",
                "omni-1.2-flash"
            ]
        }),
        _ => {
            return Err(NumeraError::new(
                "invalid_input",
                "Use: Numera-Gen gflow status|install|update|login|models [--check-update]",
            ));
        }
    };
    serde_json::to_string_pretty(&value).map_err(|_| NumeraError::runtime())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cli_gflow_models_status_and_invalid() {
        let dir = std::env::temp_dir().join(format!("numera-cli-gflow-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let models = run(&["models".to_owned()], &dir).await.unwrap();
        assert!(models.contains("nano-banana-2"));
        assert!(models.contains("omni-1.2-flash"));
        assert!(models.contains("veo-lite"));
        assert!(models.contains("ffroliva/gflow-cli"));
        let status = run(&["status".to_owned()], &dir).await.unwrap();
        assert!(status.contains("\"submodule_present\""));
        assert!(run(&["unknown".to_owned()], &dir).await.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
