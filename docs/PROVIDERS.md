# Provider Profiles and Limits

Numera Gen `2.9.0` ships **45 connectable provider profiles** and **1,669 unique packaged model routes** across `native/router/catalog/`.
See [`docs/testing/route-coverage-report.json`](testing/route-coverage-report.json) for the generated
per-route breakdown (`853` API, `786` discovery-only `needs_contract`, `19` offline/retired,
`6` `gflow`, `3` cookie/web, `2` local workflow).
Every card in Studio has a working auth route (API key, browser Cookie session, OAuth, or local
ComfyUI). There is no dead placeholder card and no chatbots catalog.

Audio, music, image, and multi-modal wire engines: `gemini-speech` (wraps explicit `audio/pcm` or
`audio/l16` 24 kHz 16-bit LE mono PCM in a 44-byte RIFF `WAVE` header), `gemini-music` (Lyria on
Gemini API and Vertex AI), `vertex-imagen` (`:predict`), `openai-audio` (Chat Completions
`modalities: ["text","audio"]` for `gpt-audio-1.5` and companions; legacy `tts-1`, `tts-1-hd`, and
`gpt-4o-mini-tts` are flagged for OpenAI shutdown on `2027-01-06`), `together-speech`,
`qwen-speech` (DashScope nested `input` payload), `eleven-sfx`, `eleven-music`, Replicate
non-image prediction dispatch (`video`, `audio`, `3d`), and direct Google Developer API `veo`
(`:predictLongRunning`). Provider icon assets and attribution rules live in
[PROVIDER-ICONS.md](PROVIDER-ICONS.md).

## Auth and availability modes

- **API Key (`api`):** documented HTTP endpoint using a Bearer token, `Key` token, or provider
  header (`x-goog-api-key`, `xi-api-key`, `x-key`, `Api-Key`, `X-API-Key`).
- **Cookie (`cookie`):** browser session `Cookie` header stored encrypted locally and redacted
  from all logs and receipts. Used for web-session workspaces (`Lovart`, `Midjourney · Niji`, `Udio`).
- **Official `civitai-red` API Key:** uses `CIVITAI_API_KEY` (`Authorization: Bearer`) and
  `$env:CIVITAI_BASE_URL = "https://civitai.red"` (no browser cookies).
- **Optional `gflow-cli` (`gflow`):** Google Flow connects via the optional `ffroliva/gflow-cli`
  submodule (`integrations/gflow-cli`) with `Numera-Gen gflow install|update|login|status`.
- **Local (`local_workflow`):** local ComfyUI API-format workflow server (`http://127.0.0.1:8188`)
  with **no artificial resolution cap** (limits come strictly from your GPU and workflow).
- **Keyless (`none`):** public free-tier routes such as Pollinations (`https://image.pollinations.ai`).

## Included providers (45)

| Group | Providers |
| --- | --- |
| Core & image studios | OpenAI, NovelAI, Black Forest Labs, Adobe Firefly, Ideogram, Recraft, PixAI, Meta Muse, xAI · Grok |
| Video studios | Kling AI, Runway, Luma Dream Machine, MiniMax · Hailuo, Pika, Vidu, Higgsfield, Google Flow |
| Gateways & open weights | fal, OpenRouter, **Relay Fast**, Surplus Intelligence, DeepInfra, Hugging Face, Replicate, Together AI, Fireworks AI, Nebius AI Studio, Pollinations, Venice, Uncensored.com |
| Google & Alibaba | Google Gemini, Google Cloud Vertex AI, Qwen · Wan (DashScope) |
| Community & local | Civitai, Civitai.red, Lovart, Midjourney · Niji, ComfyUI (unlimited local workflow) |
| Audio, music, upscale & 3D | ElevenLabs, Stability AI, Suno, Udio, Topaz Labs, Meshy, Tripo |

Need an unlisted OpenAI-compatible or Anthropic-compatible gateway? Add it from the **API Key
Compatible Providers** section on `/providers` with a custom HTTPS icon URL and `/models` import.

## Route-specific limits

Capabilities belong to the exact `(provider, model)` route rather than a family label. For example,
Google Gemini and Vertex Nano Banana routes support `8K`, Venice Nano Banana caps at `4K`, and
ComfyUI shows `Unlimited` because your local graph owns the canvas dimensions.

## Free checks vs paid tests

Clicking **Test** on any model row or running `check_route` uses read-only metadata endpoints or
local route validation without spending generation credits. A live paid test still requires the
explicit single-use `test_id` and `confirm_cost: true`.
