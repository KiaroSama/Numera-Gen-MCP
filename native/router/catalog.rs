//! Packaged provider evidence and model-level limits. No credentials or network access.
use crate::error::{NumeraError, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::OnceLock,
};

#[path = "catalog_lifecycle.rs"]
mod lifecycle;

pub const CHECKED: &str = "2026-12-27";

#[derive(Debug, Clone)]
pub struct ProviderSummary {
    pub model_count: usize,
    pub outputs: BTreeSet<String>,
    pub max_tier: Option<String>,
    pub has_api: bool,
    pub has_local: bool,
    pub has_cookie: bool,
}

/// Rank resolution/size strings so badges always display the true maximum tier (e.g. 8K over 1K).
pub fn resolution_rank(tier: &str) -> u32 {
    let t = tier.trim().to_ascii_lowercase();
    if t.contains("8k") || t.contains("4320") {
        8000
    } else if t.contains("4k") || t.contains("2160") {
        4000
    } else if t.contains("3.5k") {
        3500
    } else if t.contains("2.5k") {
        2500
    } else if t.contains("2k") || t.contains("1440") || t.contains("2048") {
        2000
    } else if t.contains("1.5k") || t.contains("1536") {
        1500
    } else if t.contains("1080") || t == "fhd" {
        1080
    } else if t.contains("1k") || t.contains("1024") {
        1024
    } else if t.contains("768") {
        768
    } else if t.contains("720") || t == "hd" {
        720
    } else if t.contains("540") {
        540
    } else if t.contains("512") {
        512
    } else if t.contains("480") {
        480
    } else if t.contains("360") {
        360
    } else if let Some(mp) = t.strip_suffix("mp").and_then(|s| s.parse::<f64>().ok()) {
        (mp * 600.0) as u32
    } else if let Some(mult) = t.strip_suffix('x').and_then(|s| s.parse::<u32>().ok()) {
        mult * 100
    } else if let Some((w, h)) = t.split_once('x') {
        w.parse::<u32>()
            .ok()
            .zip(h.parse::<u32>().ok())
            .map_or(0, |(a, b)| a.max(b))
    } else {
        t.trim_end_matches("px").parse::<u32>().unwrap_or(0)
    }
}

fn best_model_tier(model: &Model) -> Option<String> {
    if model.provider == "comfyui" {
        return None;
    }
    let mut best: Option<(u32, String)> = None;
    let mut consider = |s: &str| {
        if s.eq_ignore_ascii_case("auto") || s.trim().is_empty() {
            return;
        }
        let rank = resolution_rank(s);
        if rank > 0 && best.as_ref().is_none_or(|(r, _)| rank > *r) {
            best = Some((rank, s.to_owned()));
        }
    };
    if let Some(arr) = model.limits["resolutions"].as_array() {
        for v in arr.iter().filter_map(Value::as_str) {
            consider(v);
        }
    }
    if let Some(arr) = model.limits["sizes"].as_array() {
        for v in arr.iter().filter_map(Value::as_str) {
            consider(v);
        }
    }
    if let Some(side) = model.limits["max_side"].as_u64() {
        consider(&format!("{side}px"));
    }
    best.map(|(_, s)| s)
}

#[derive(Deserialize, Serialize, Debug)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub docs: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credential: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub probe: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Deserialize, Serialize, Debug)]
pub struct Model {
    #[serde(default)]
    pub provider: String,
    pub id: String,
    pub name: String,
    pub modes: Vec<String>,
    pub engine: String,
    pub limits: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Fail-closed capability registry mapping every active wire engine to its supported modes.
pub fn engine_supports_mode(engine: &str, mode: &str) -> bool {
    let is_img = matches!(mode, "text-to-image" | "image-to-image");
    let is_vid = matches!(mode, "text-to-video" | "image-to-video" | "video-to-video");
    let is_aud = matches!(mode, "text-to-audio" | "audio-to-audio");
    let is_3d = matches!(mode, "text-to-3d" | "image-to-3d");
    match engine {
        "openai-image" | "relay-image" | "ideogram" | "surplus-image" | "meta-image"
        | "grok-image" | "openrouter-image" | "gemini-image" | "bfl-image" | "firefly-image"
        | "pixai-image" | "novel-image" | "novel-tool" => is_img,
        "deep-image" | "uncensored-image" | "hf-image" | "civitai" | "venice-image"
        | "vertex-imagen" => mode == "text-to-image",
        "venice-edit" | "venice-upscale" => mode == "image-to-image",
        "replicate" => {
            is_img
                || is_vid
                || is_aud
                || is_3d
                || matches!(mode, "audio-to-video" | "image-to-audio")
        }
        "kling" | "veo" | "grok-video" | "relay-video" | "surplus-video" | "runway"
        | "firefly-video" => {
            matches!(mode, "text-to-video" | "image-to-video")
        }
        "venice-video" => {
            matches!(mode, "text-to-video" | "image-to-video" | "video-to-video")
        }
        "higgsfield" | "meta-video" | "bfl-video" | "openrouter-video" => matches!(
            mode,
            "text-to-video" | "image-to-video" | "video-to-video" | "audio-to-video"
        ),
        "fal-queue" | "fal-schema" => true,
        "kling-draft" | "grok-edit" => mode == "video-to-video",
        "pixai-video" => mode == "image-to-video",
        "deep-video" => matches!(mode, "text-to-video" | "image-to-video"),
        "gemini-music" => is_aud || mode == "image-to-audio",
        "openai-speech" | "relay-speech" | "openai-audio" | "gemini-speech" | "together-speech"
        | "qwen-speech" | "eleven-sfx" | "eleven-music" | "venice-speech" | "surplus-speech"
        | "grok-speech" | "deep-speech" | "eleven" | "stable-audio" | "venice-music"
        | "surplus-music" => mode == "text-to-audio",
        "meshy" | "tripo" => is_3d,
        "gflow" => is_img || matches!(mode, "text-to-video" | "image-to-video"),
        "comfy" | "cookie" => true,
        eng if super::wire::legacy_ext::handles(eng) => {
            super::wire::legacy_ext::supports_mode(eng, mode)
        }
        eng if super::wire::contracts_ext::handles(eng) => {
            super::wire::contracts_ext::supports_mode(eng, mode)
        }
        eng if super::wire::realtime_ws::handles(eng) => {
            super::wire::realtime_ws::supports_mode(eng, mode)
        }
        _ => false,
    }
}

impl Model {
    fn contract_availability(&self) -> &'static str {
        match self.engine.as_str() {
            "catalog" => "needs_contract",
            "offline" => "unavailable",
            "cookie" => "cookie",
            "gflow" => "gflow",
            "manual" => "website",
            "comfy" => "local_workflow",
            eng if self.modes.iter().any(|m| engine_supports_mode(eng, m)) => "api",
            _ => "needs_contract",
        }
    }

    pub fn require(&self, mode: &str) -> Result<()> {
        self.require_lifecycle()?;
        if !matches!(
            self.contract_availability(),
            "api" | "cookie" | "local_workflow" | "gflow"
        ) {
            return Err(NumeraError::new(
                "manual_step",
                "Open the provider instructions. This route has no active submission contract.",
            ));
        }
        if !self.modes.iter().any(|m| m == mode) || !engine_supports_mode(&self.engine, mode) {
            return Err(invalid(
                "This route does not accept the requested input and output types.",
            ));
        }
        Ok(())
    }

    pub fn info(&self) -> Value {
        let mut value = json!(self);
        value["availability"] = self.availability().into();
        value
    }

    pub fn outputs(&self) -> Vec<&str> {
        let mut outputs = Vec::new();
        for mode in &self.modes {
            if let Some((_, out)) = mode.split_once("-to-")
                && !outputs.contains(&out)
            {
                outputs.push(out);
            }
        }
        outputs
    }
}

pub fn invalid(message: &str) -> NumeraError {
    NumeraError::new("invalid_input", message)
}

pub struct Catalog {
    pub providers: Vec<Provider>,
    models: BTreeMap<String, BTreeMap<String, Model>>,
    summaries: HashMap<String, ProviderSummary>,
    by_exact_id: HashMap<String, (String, String)>,
    by_tail_lower: HashMap<String, (String, String)>,
    search_keys: Vec<(String, String, String)>,
}

impl Catalog {
    fn load() -> Result<Self> {
        let broken = || {
            NumeraError::new(
                "invalid_configuration",
                "The installed model catalog is invalid.",
            )
        };
        let mut providers: Vec<Provider> =
            serde_json::from_str(include_str!("catalog/providers.json")).map_err(|_| broken())?;
        // Always sort providers strictly alphabetically by display name.
        providers.sort_by(|a, b| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        });
        let mut models = BTreeMap::new();
        for provider in &providers {
            if provider.id.is_empty()
                || models
                    .insert(provider.id.clone(), BTreeMap::new())
                    .is_some()
            {
                return Err(broken());
            }
        }
        for (prefix, source) in [
            ("", include_str!("catalog/studio.jsonl")),
            ("", include_str!("catalog/studio_extended.jsonl")),
            ("fal", include_str!("catalog/fal.jsonl")),
            ("venice", include_str!("catalog/venice.jsonl")),
            ("openrouter", include_str!("catalog/openrouter.jsonl")),
        ] {
            for line in source.lines() {
                if line.trim().is_empty() {
                    continue;
                }
                let mut row: Model = serde_json::from_str(line).map_err(|_| broken())?;
                if !prefix.is_empty() {
                    row.provider = prefix.into();
                }
                let group = models.get_mut(&row.provider).ok_or_else(broken)?;
                if row.id.is_empty()
                    || row.modes.is_empty()
                    || group.insert(row.id.clone(), row).is_some()
                {
                    return Err(broken());
                }
            }
        }
        // Precompute O(1) lookup indices and true max-resolution ProviderSummaries once at startup.
        let mut summaries = HashMap::with_capacity(providers.len());
        let mut by_exact_id = HashMap::with_capacity(1600);
        let mut by_tail_lower = HashMap::with_capacity(1600);
        let mut search_keys = Vec::with_capacity(1600);
        for provider in &providers {
            let mut outputs = BTreeSet::new();
            let mut best_tier: Option<(u32, String)> = None;
            let mut has_api = false;
            let mut has_local = false;
            let mut has_cookie = false;
            let mut count = 0usize;
            if let Some(group) = models.get(&provider.id) {
                for model in group.values() {
                    count += 1;
                    search_keys.push((
                        provider.id.clone(),
                        model.id.clone(),
                        format!(
                            "{} {} {}",
                            provider.id,
                            model.id.to_ascii_lowercase(),
                            model.name.to_ascii_lowercase()
                        ),
                    ));
                    for out in model.outputs() {
                        outputs.insert(out.to_owned());
                    }
                    match model.availability() {
                        "api" => has_api = true,
                        "cookie" => has_cookie = true,
                        "local_workflow" => has_local = true,
                        _ => {}
                    }
                    if let Some(tier) = best_model_tier(model) {
                        let rank = resolution_rank(&tier);
                        if best_tier.as_ref().is_none_or(|(r, _)| rank > *r) {
                            best_tier = Some((rank, tier));
                        }
                    }
                    let key_pair = (provider.id.clone(), model.id.clone());
                    by_exact_id
                        .entry(model.id.clone())
                        .or_insert_with(|| key_pair.clone());
                    let low = model.id.to_ascii_lowercase();
                    by_tail_lower
                        .entry(low.clone())
                        .or_insert_with(|| key_pair.clone());
                    if let Some((_, tail)) = low.rsplit_once('/') {
                        by_tail_lower
                            .entry(tail.to_owned())
                            .or_insert_with(|| key_pair);
                    }
                }
            }
            summaries.insert(
                provider.id.clone(),
                ProviderSummary {
                    model_count: count,
                    outputs,
                    max_tier: best_tier.map(|(_, s)| s),
                    has_api,
                    has_local,
                    has_cookie,
                },
            );
        }
        Ok(Self {
            providers,
            models,
            summaries,
            by_exact_id,
            by_tail_lower,
            search_keys,
        })
    }

    pub fn summary(&self, id: &str) -> Option<&ProviderSummary> {
        self.summaries.get(id)
    }

    /// O(1) lookup by exact ID, stripped gateway prefix, or tail slug.
    pub fn find_any(&self, model_id: &str) -> Option<&Model> {
        let trimmed = model_id.trim();
        if let Some((p, m)) = self.by_exact_id.get(trimmed) {
            return self.models.get(p).and_then(|g| g.get(m));
        }
        let low = trimmed.to_ascii_lowercase();
        let stripped = low.split_once('/').map_or(low.as_str(), |(_, r)| r);
        let tail = low.rsplit_once('/').map_or(low.as_str(), |(_, r)| r);
        for candidate in [low.as_str(), stripped, tail] {
            if let Some((p, m)) = self.by_tail_lower.get(candidate) {
                return self.models.get(p).and_then(|g| g.get(m));
            }
        }
        None
    }

    pub fn provider(&self, id: &str) -> Result<&Provider> {
        self.providers
            .iter()
            .find(|item| item.id == id)
            .ok_or_else(|| invalid("Select a provider from the catalog."))
    }

    pub fn model(&self, provider: &str, id: &str) -> Result<&Model> {
        self.models
            .get(provider)
            .and_then(|group| group.get(id))
            .ok_or_else(|| invalid("Choose a model listed for this provider."))
    }

    pub fn all(&self) -> impl Iterator<Item = &Model> {
        self.models.values().flat_map(|group| group.values())
    }

    pub fn group(&self, provider: &str) -> impl Iterator<Item = &Model> {
        self.models
            .get(provider)
            .into_iter()
            .flat_map(|group| group.values())
    }

    pub fn list(&self, args: &Value) -> Result<Value> {
        let provider = opt(args, "provider")?;
        let mode = opt(args, "mode")?;
        let model = opt(args, "model")?;
        let query = opt(args, "query")?.unwrap_or_default().to_lowercase();
        let available_only = args
            .get("available_only")
            .map(|v| {
                v.as_bool()
                    .ok_or_else(|| invalid("available_only must be a boolean."))
            })
            .transpose()?
            .unwrap_or(false);
        let sort = opt(args, "sort")?.unwrap_or("provider_asc");
        let offset = page(args, "offset", 0, 0, 100_000)?;
        let limit = page(args, "limit", 25, 1, 100)?;
        if let Some(id) = provider {
            self.provider(id)?;
        }
        let mut matched: Vec<&Model> = self
            .search_keys
            .iter()
            .filter(|(p, id, key)| {
                provider.is_none_or(|want| want == p)
                    && model.is_none_or(|want| want == id)
                    && (query.is_empty() || key.contains(&query))
            })
            .filter_map(|(p, id, _)| self.models.get(p).and_then(|g| g.get(id)))
            .filter(|m| {
                mode.is_none_or(|kind| m.modes.iter().any(|v| v == kind))
                    && (!available_only
                        || match mode {
                            Some(kind) => m.require(kind).is_ok(),
                            None => m.modes.iter().any(|kind| m.require(kind).is_ok()),
                        })
            })
            .collect();
        match sort {
            "name_asc" => matched.sort_by(|a, b| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
                    .then_with(|| a.provider.cmp(&b.provider))
                    .then_with(|| a.id.cmp(&b.id))
            }),
            "name_desc" => matched.sort_by(|a, b| {
                b.name
                    .to_ascii_lowercase()
                    .cmp(&a.name.to_ascii_lowercase())
                    .then_with(|| a.provider.cmp(&b.provider))
                    .then_with(|| a.id.cmp(&b.id))
            }),
            "price_asc" => matched.sort_by(|a, b| {
                let pa = a.limits["unit_usd"].as_f64().unwrap_or(f64::MAX);
                let pb = b.limits["unit_usd"].as_f64().unwrap_or(f64::MAX);
                pa.total_cmp(&pb).then_with(|| {
                    a.name
                        .to_ascii_lowercase()
                        .cmp(&b.name.to_ascii_lowercase())
                })
            }),
            "price_desc" => matched.sort_by(|a, b| {
                let pa = a.limits["unit_usd"].as_f64().unwrap_or(-1.0);
                let pb = b.limits["unit_usd"].as_f64().unwrap_or(-1.0);
                pb.total_cmp(&pa).then_with(|| {
                    a.name
                        .to_ascii_lowercase()
                        .cmp(&b.name.to_ascii_lowercase())
                })
            }),
            "resolution_desc" => matched.sort_by(|a, b| {
                let ra = best_model_tier(a).map_or(0, |t| resolution_rank(&t));
                let rb = best_model_tier(b).map_or(0, |t| resolution_rank(&t));
                rb.cmp(&ra).then_with(|| {
                    a.name
                        .to_ascii_lowercase()
                        .cmp(&b.name.to_ascii_lowercase())
                })
            }),
            "modes_desc" => matched.sort_by(|a, b| {
                b.modes.len().cmp(&a.modes.len()).then_with(|| {
                    a.name
                        .to_ascii_lowercase()
                        .cmp(&b.name.to_ascii_lowercase())
                })
            }),
            _ => matched.sort_by(|a, b| {
                a.provider
                    .cmp(&b.provider)
                    .then_with(|| {
                        a.name
                            .to_ascii_lowercase()
                            .cmp(&b.name.to_ascii_lowercase())
                    })
                    .then_with(|| a.id.cmp(&b.id))
            }),
        }
        let count = matched.len();
        let rows: Vec<Value> = matched
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(Model::info)
            .collect();
        let providers = self
            .providers
            .iter()
            .filter(|p| provider.is_none_or(|id| p.id == id))
            .map(|p| {
                let mut row = json!(p);
                row["model_count"] = json!(self.models.get(&p.id).map_or(0, BTreeMap::len));
                row
            })
            .collect::<Vec<_>>();
        Ok(
            json!({"checked":CHECKED,"catalog_scope":"packaged","providers":providers,"models":rows,"total":count,
            "next_offset":(offset+limit<count).then_some(offset+limit),"generation_verified":false}),
        )
    }
}

pub fn opt<'a>(args: &'a Value, field: &str) -> Result<Option<&'a str>> {
    args.get(field)
        .map(|v| {
            v.as_str()
                .filter(|s| !s.trim().is_empty() && s.len() <= 512)
                .ok_or_else(|| invalid("Expected a nonempty string up to 512 bytes."))
        })
        .transpose()
}

pub fn required<'a>(args: &'a Value, field: &str) -> Result<&'a str> {
    opt(args, field)?.ok_or_else(|| invalid("A required field is missing."))
}

fn page(args: &Value, key: &str, default: usize, min: usize, max: usize) -> Result<usize> {
    let Some(value) = args.get(key) else {
        return Ok(default);
    };
    value
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| invalid("Check the catalog page size and offset."))
}

pub fn get() -> Result<&'static Catalog> {
    static CATALOG: OnceLock<Result<Catalog>> = OnceLock::new();
    CATALOG
        .get_or_init(Catalog::load)
        .as_ref()
        .map_err(Clone::clone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_cross_provider_resolution_inheritance() -> Result<()> {
        let catalog = get()?;
        let ids = [
            ("google", "gemini-nano-banana-3", "8K"),
            ("openrouter", "google/gemini-nano-banana-3", "8K"),
            ("venice", "nano-banana-3", "4K"),
            ("venice", "nano-banana-3-edit", "4K"),
        ];
        for (p, id, max) in ids {
            let item = catalog.model(p, id)?;
            assert_eq!(
                item.limits["resolutions"]
                    .as_array()
                    .unwrap()
                    .last()
                    .unwrap(),
                max
            );
        }
        assert!(catalog.model("google", "nano-banana-3").is_err());
        Ok(())
    }

    #[test]
    fn search_is_bounded_and_manual_entries_cannot_submit() -> Result<()> {
        let cat = get()?;
        assert!(cat.all().count() > 1_000);
        assert!(cat.providers.len() >= 30);
        let page = cat.list(&json!({"query":"banana","limit":2}))?;
        assert_eq!(page["next_offset"], 2);
        assert_eq!(page["models"].as_array().unwrap().len(), 2);
        let page=cat.list(&json!({"provider":"venice","mode":"image-to-image","offset":3,"available_only":true,"limit":100}))?;
        assert_eq!(page["models"][0]["provider"], "venice");
        assert!(page["next_offset"].is_null());
        for args in [
            json!({"limit":0}),
            json!({"offset":-1}),
            json!({"available_only":2}),
            json!({"provider":"unknown"}),
            json!({"model":1}),
        ] {
            assert!(cat.list(&args).is_err());
        }
        assert_eq!(cat.model("lovart", "studio")?.availability(), "cookie");
        assert!(cat.model("meta", "muse-3d")?.require("text-to-3d").is_err());
        assert!(
            cat.model("openai", "sora-2")?
                .require("text-to-video")
                .is_err()
        );
        assert!(
            cat.model("kling", "kling-4.5-preview")?
                .require("image-to-image")
                .is_err()
        );
        for item in cat.all() {
            let provider = cat.provider(&item.provider)?;
            assert!(provider.docs.starts_with("https://"));
            if item.availability() == "api" {
                assert!(
                    provider
                        .base
                        .as_deref()
                        .is_some_and(|s| s.starts_with("https://"))
                );
                for mode in &item.modes {
                    assert!(
                        crate::config::media::MODES.contains(&mode.as_str()),
                        "{mode} {}",
                        item.id
                    );
                    item.require(mode)?;
                }
            }
        }
        Ok(())
    }

    #[test]
    fn available_only_requires_the_selected_mode() -> Result<()> {
        let mut cat = Catalog::load()?;
        let id = "gemini-nano-banana-3";
        let item = cat.models.get_mut("google").unwrap().get_mut(id).unwrap();
        item.modes.push("text-to-video".to_owned());
        assert_eq!(item.availability(), "api");
        let visible = cat.list(&json!({
            "provider": "google", "model": id, "mode": "text-to-video"
        }))?;
        assert_eq!(visible["total"], 1);
        let available = cat.list(&json!({
            "provider": "google", "model": id, "mode": "text-to-video",
            "available_only": true
        }))?;
        assert_eq!(available["total"], 0);
        let image = cat.list(&json!({
            "provider": "google", "model": id, "mode": "text-to-image",
            "available_only": true
        }))?;
        assert_eq!(image["total"], 1);
        Ok(())
    }

    #[test]
    fn route_report_matches_runtime_dispositions() -> Result<()> {
        let cat = get()?;
        let report: Value = serde_json::from_str(include_str!(
            "../../docs/testing/route-coverage-report.json"
        ))
        .expect("valid route coverage report");
        let rows = report["routes"].as_array().expect("route rows");
        assert_eq!(rows.len(), cat.all().count());
        assert_eq!(report["route_count"], json!(rows.len()));
        assert_eq!(report["provider_count"], json!(cat.providers.len()));
        let mut seen = BTreeSet::new();
        let mut totals = BTreeMap::<&str, usize>::new();
        let mut per_provider = BTreeMap::<(&str, &str), usize>::new();
        for row in rows {
            let provider = row["provider"].as_str().expect("provider ID");
            let id = row["id"].as_str().expect("model ID");
            assert!(
                seen.insert((provider, id)),
                "duplicate route {provider}/{id}"
            );
            let model = cat.model(provider, id)?;
            let disposition = match model.contract_availability() {
                "unavailable" => "offline",
                other => other,
            };
            assert_eq!(row["disposition"], disposition, "{provider}/{id}");
            *totals.entry(disposition).or_default() += 1;
            *per_provider.entry((provider, disposition)).or_default() += 1;
        }
        assert_eq!(report["summary"], json!(totals));
        for provider in &cat.providers {
            let id = provider.id.as_str();
            let summary = &report["providers"][id];
            assert_eq!(summary["total"], json!(cat.group(id).count()));
            for status in [
                "api",
                "needs_contract",
                "offline",
                "cookie",
                "gflow",
                "website",
                "local_workflow",
            ] {
                let expected = per_provider.get(&(id, status)).copied().unwrap_or(0);
                assert_eq!(summary[status], json!(expected), "{id}/{status}");
            }
        }
        Ok(())
    }

    #[test]
    fn providers_sorted_alphabetically_with_true_max_tier_and_fast_lookup() -> Result<()> {
        let cat = get()?;
        let names: Vec<String> = cat
            .providers
            .iter()
            .map(|p| p.name.to_ascii_lowercase())
            .collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted, "providers must be strictly sorted A-Z");
        assert!(resolution_rank("8K") > resolution_rank("4K"));
        assert!(resolution_rank("4K") > resolution_rank("2K"));
        assert!(resolution_rank("2K") > resolution_rank("1K"));
        assert_eq!(
            cat.summary("google").and_then(|s| s.max_tier.as_deref()),
            Some("8K")
        );
        assert_eq!(
            cat.summary("vertex").and_then(|s| s.max_tier.as_deref()),
            Some("8K")
        );
        assert_eq!(
            cat.summary("venice")
                .and_then(|s| s.max_tier.as_deref())
                .map(resolution_rank),
            Some(4000)
        );
        assert!(cat.find_any("openai/gpt-image-2").is_some());
        assert!(cat.find_any("gpt-image-2").is_some());
        assert!(cat.find_any("nonexistent-model-xyz").is_none());
        assert_eq!(cat.providers.len(), 45);
        assert!(cat.provider("custom").is_err());
        assert_eq!(
            cat.summary("comfyui").and_then(|s| s.max_tier.as_deref()),
            None
        );
        for m in cat.all() {
            if m.provider == "meta" && m.id == "muse-3d" {
                continue;
            }
            assert_ne!(
                m.availability(),
                "website",
                "dead website route: {}/{}",
                m.provider,
                m.id
            );
        }
        for sort in [
            "provider_asc",
            "name_asc",
            "name_desc",
            "price_asc",
            "price_desc",
            "resolution_desc",
            "modes_desc",
        ] {
            let res = cat.list(&json!({"limit": 10, "sort": sort}))?;
            assert_eq!(res["models"].as_array().unwrap().len(), 10, "sort={sort}");
        }
        Ok(())
    }
}
