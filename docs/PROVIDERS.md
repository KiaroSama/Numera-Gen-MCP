# Provider Profiles and Limits

Numera Gen 2.0 ships **32 packaged provider profiles** in `native/router/catalog/providers.json`.
It focuses strictly on media generation and editing (image, video, audio, soundtrack, and 3D) and
excludes chatbot catalogs.

## Dispositions

Every catalog entry declares its availability so unsupported or website-only features cannot
trigger speculative requests:

- **`api`:** documented HTTP route wired through a native Rust adapter.
- **`local_workflow`:** local ComfyUI API-format workflow (`http://127.0.0.1:8188`).
- **`needs_contract`:** discovered model ID without a pinned submission contract yet.
- **`website`:** website-only feature; shows a manual link and blocks automated submission.
- **`unavailable`:** offline or retired route.

## Included providers

| Group | Providers |
| --- | --- |
| Core & direct studios | OpenAI, NovelAI (including V5, Director Tools, multi-character, and Anlas limits), fal, Kling AI (including Kling 4.5 Preview), Higgsfield (including Cinema Studio 4.0), Black Forest Labs, Adobe Firefly, Ideogram, Runway, xAI / Grok, Meta Muse |
| Gateways & multi-model | OpenRouter, Surplus Intelligence, DeepInfra, Hugging Face, Replicate, Venice, Uncensored.com |
| Google | Google Gemini, Google Cloud Vertex AI, Google Flow (manual) |
| Anime, community & local | PixAI (including Tsubaki.3), Civitai, Civitai.red (manual), Midjourney / Niji (manual), ComfyUI (local workflow) |
| Audio & 3D specialists | ElevenLabs, Stability AI, Meshy, Tripo |
| Extensible | Custom provider (user-configured origin, adapter, proxy, and model declarations) |

## Route-specific limits

Capabilities and resolution caps belong to the exact `(provider, model)` route rather than a
shared model-family label. For example:

- Google Gemini / Vertex Nano Banana routes allow up to `8K`.
- Venice Nano Banana routes cap at `4K`.

When a request asks for an unsupported resolution, mode, mask, or reference count, the planner
refuses before network transfer and never drops inputs or switches providers silently.

## Free probes vs paid tests

`check_route` uses only read-only metadata endpoints (`models`, `key`, `pricing`, `object_info`,
`user/subscription`, `account`, or `size`). Providers without a safe read-only probe report
`access unknown` without sending a generation request. A live paid test requires the explicit
single-use `test_id` returned by the planner and `confirm_cost: true`.

## Custom providers and proxies

Add custom connections via `Numera-Gen studio`, `configure_connection`, or `config/router.json`.
Each connection pins its own origin, credential reference (DPAPI file, secret file, or explicit env
reference), and optional per-connection proxy settings. Existing paid jobs remain bound to the
connection identity that submitted them.
