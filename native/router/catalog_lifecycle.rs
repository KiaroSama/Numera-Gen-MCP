//! UTC date-only availability policy for direct OpenAI audio routes.
use super::Model;
use crate::error::{NumeraError, Result};

impl Model {
    // Date-only provider notices are enforced from the start of that UTC day.
    // Scope these dates to the exact direct OpenAI routes; never retire a similarly
    // named model hosted by a gateway or another provider.
    fn retired_on(&self, today: &str) -> bool {
        self.provider == "openai"
            && matches!(
                (self.engine.as_str(), self.id.as_str(), self.limits["sunset"].as_str()),
                ("openai-speech", "tts-1" | "tts-1-hd" | "gpt-4o-mini-tts", Some("2027-01-06"))
                    | ("openai-realtime", "gpt-realtime" | "gpt-realtime-mini", Some("2027-01-20"))
                    | ("openai-audio", "gpt-audio" | "gpt-audio-mini", Some("2027-01-20"))
            )
            && self.limits["sunset"].as_str().is_some_and(|date| today >= date)
    }

    fn availability_on(&self, today: &str) -> &'static str {
        if self.retired_on(today) {
            "unavailable"
        } else {
            self.contract_availability()
        }
    }

    pub fn availability(&self) -> &'static str {
        self.availability_on(&crate::time_utc::date_ymd())
    }

    fn require_lifecycle_on(&self, today: &str) -> Result<()> {
        if self.retired_on(today) {
            return Err(NumeraError::new(
                "manual_step",
                "This direct OpenAI audio route has reached its sunset date. Select an active model explicitly; no automatic substitution is made.",
            ));
        }
        Ok(())
    }

    pub fn require_lifecycle(&self) -> Result<()> {
        self.require_lifecycle_on(&crate::time_utc::date_ymd())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::router::catalog::get;
    use serde_json::json;

    #[test]
    fn direct_openai_speech_sunset_is_date_aware_and_provider_scoped() -> Result<()> {
        let cat = get()?;
        for id in ["tts-1", "tts-1-hd", "gpt-4o-mini-tts"] {
            let model = cat.model("openai", id)?;
            assert_eq!(model.availability_on("2027-01-05"), "api");
            assert!(model.require_lifecycle_on("2027-01-05").is_ok());
            assert_eq!(model.availability_on("2027-01-06"), "unavailable");
            assert!(model.require_lifecycle_on("2027-01-06").is_err());
            assert!(model.require_lifecycle_on("2027-01-07").is_err());
            assert!(
                model.note.as_deref().unwrap().contains("gpt-realtime-2.1-mini")
            );
        }
        let alternate = cat.model("openai", "gpt-audio-1.5")?;
        assert_eq!(alternate.availability_on("2027-01-06"), "api");
        let successor = cat.model("openai", "gpt-realtime-2.1-mini")?;
        assert_eq!(successor.availability_on("2027-01-20"), "api");
        assert_eq!(successor.engine, "openai-realtime");
        for id in ["gpt-realtime", "gpt-realtime-mini"] {
            let model = cat.model("openai", id)?;
            assert!(model.require_lifecycle_on("2027-01-19").is_ok());
            assert!(model.require_lifecycle_on("2027-01-20").is_err());
        }
        let third_party = Model {
            provider: "venice".into(),
            id: "tts-1".into(),
            name: "TTS".into(),
            modes: vec!["text-to-audio".into()],
            engine: "openai-speech".into(),
            limits: json!({"sunset":"2027-01-06"}),
            note: None,
        };
        assert_eq!(third_party.availability_on("2027-01-06"), "api");
        Ok(())
    }

    #[test]
    fn direct_chat_audio_lifecycle_is_distinct_from_speech() -> Result<()> {
        let cat = get()?;
        for id in ["gpt-4o-audio-preview", "gpt-4o-mini-audio-preview"] {
            let model = cat.model("openai", id)?;
            assert_eq!(model.availability_on("2027-01-01"), "unavailable");
            assert!(model.require("text-to-audio").is_err());
            assert!(model.note.as_deref().unwrap().contains("gpt-audio-1.5"));
        }
        for id in ["gpt-audio", "gpt-audio-mini"] {
            let model = cat.model("openai", id)?;
            assert_eq!(model.availability_on("2027-01-19"), "api");
            assert!(model.require_lifecycle_on("2027-01-19").is_ok());
            assert_eq!(model.availability_on("2027-01-20"), "unavailable");
            assert!(model.require_lifecycle_on("2027-01-20").is_err());
            let relay = Model {
                provider: "relay".into(),
                id: id.into(),
                name: id.into(),
                modes: vec!["text-to-audio".into()],
                engine: "openai-audio".into(),
                limits: json!({"sunset":"2027-01-20"}),
                note: None,
            };
            assert_eq!(relay.availability_on("2027-01-20"), "api");
        }
        let active = cat.model("openai", "gpt-audio-1.5")?;
        assert_eq!(active.availability_on("2027-01-20"), "api");
        assert_eq!(active.engine, "openai-audio");
        Ok(())
    }
}
