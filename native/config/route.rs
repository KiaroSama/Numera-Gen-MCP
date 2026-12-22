//! Connection selection by requested model when a tool call omits `connection`.
//!
//! An explicit connection always wins. With one enabled connection behaviour is unchanged. With
//! several, a model id configured on exactly one connection selects it; ambiguous or unknown ids
//! fail before any persistence, credential snapshot or network I/O so no paid request can reach the
//! wrong provider.
use super::Config;
use crate::compat::value::Value;
use crate::error::{NumeraError, Result};

impl Config {
    pub fn select_for_model(
        &self,
        name: Option<&str>,
        model: Option<&Value>,
    ) -> Result<(String, Value)> {
        if name.is_some() {
            return self.select(name);
        }
        let Some(model) = model.filter(|m| m.is_string()) else {
            return self.select(None);
        };
        let mut count = 0;
        let mut owner = None;
        if let Some(connections) = self.value["connections"].as_object() {
            for (id, connection) in connections {
                if connection["enabled"] != true {
                    continue;
                }
                let Some(id) = id.as_str() else { continue };
                count += 1;
                if connection["configuredModels"]
                    .as_array()
                    .is_some_and(|models| models.iter().any(|m| m["id"] == *model))
                    && owner.replace(id).is_some()
                {
                    return Err(NumeraError::new(
                        "invalid_input",
                        "Model id is configured on more than one connection; pass connection.",
                    ));
                }
            }
        }
        if count < 2 {
            return self.select(None);
        }
        match owner {
            Some(id) => self.select(Some(id)),
            None => Err(NumeraError::new(
                "invalid_input",
                "Model is not configured on any connection; pass connection or check the id.",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Config;
    use crate::compat::value::{Value, json};
    use std::path::PathBuf;

    fn config(connections: Value, default: &str) -> Config {
        Config {
            value: json!({"defaultConnection":default, "connections":connections}),
            file: PathBuf::new(),
            root: PathBuf::new(),
        }
    }

    fn connection(models: &[&str]) -> Value {
        json!({"enabled":true, "configuredModels":models.iter().map(|m| json!({"id":m,"name":m})).collect::<Vec<_>>()})
    }

    fn two() -> Config {
        config(
            json!({"default":connection(&["main/a", "shared"]), "fal":connection(&["fal-ai/x", "shared"])}),
            "default",
        )
    }

    fn pick(config: &Config, name: Option<&str>, model: Option<&str>) -> Result<String, String> {
        let model = model.map(|m| json!(m));
        config
            .select_for_model(name, model.as_ref())
            .map(|(id, _)| id)
            .map_err(|e| e.message)
    }

    #[test]
    fn decision_table_rows() {
        let c = two();
        assert_eq!(pick(&c, Some("fal"), Some("main/a")).unwrap(), "fal");
        assert_eq!(pick(&c, None, None).unwrap(), "default");
        assert_eq!(pick(&c, None, Some("fal-ai/x")).unwrap(), "fal");
        assert_eq!(pick(&c, None, Some("main/a")).unwrap(), "default");
        assert!(
            pick(&c, None, Some("shared"))
                .unwrap_err()
                .contains("more than one")
        );
        assert!(
            pick(&c, None, Some("unknown"))
                .unwrap_err()
                .contains("not configured")
        );
    }

    #[test]
    fn single_connection_keeps_previous_behaviour() {
        let c = config(json!({"default":connection(&["main/a"])}), "default");
        assert_eq!(pick(&c, None, Some("unlisted/model")).unwrap(), "default");
        let fal_only = config(json!({"fal":connection(&["fal-ai/x"])}), "fal");
        assert_eq!(pick(&fal_only, None, Some("fal-ai/x")).unwrap(), "fal");
    }

    #[test]
    fn disabled_connection_never_routes() {
        let mut fal = connection(&["fal-ai/x"]);
        fal["enabled"] = json!(false);
        let c = config(
            json!({"default":connection(&["main/a"]), "fal":fal}),
            "default",
        );
        assert_eq!(pick(&c, None, Some("fal-ai/x")).unwrap(), "default");
    }
}
