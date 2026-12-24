# Provider Profiles and Limits

Numera Gen `2.4.0` ships **44 connectable provider profiles** in `native/router/catalog/providers.json`.
Every card in Studio has a working auth route (API key, browser Cookie session, OAuth, or local
ComfyUI). There is no dead placeholder card and no chatbots catalog.

## Auth and availability modes

- **API Key (`api`):** documented HTTP endpoint using a Bearer token, `Key` token, or provider
  header (`x-goog-api-key`, `xi-api-key`, `x-key`, `Api-Key`, `X-API-Key`).
- **Cookie (`cookie`):** browser session `Cookie` header stored encrypted locally and redacted
  from all logs and receipts. Used for web-session workspaces (`Google Flow`, `Civitai.red`,
  `Lovart`, `Midjourney · Niji`, `Udio`).
- **Local (`local_workflow`):** local ComfyUI API-format workflow server (`http://127.0.0.1:8188`)
  with **no artificial resolution cap** (limits come strictly from your GPU and workflow).
- **Keyless (`none`):** public free-tier routes such as Pollinations (`https://image.pollinations.ai`).

## Included providers (44)

| Group | Providers |
| --- | --- |
| Core & image studios | OpenAI, NovelAI, Black Forest Labs, Adobe Firefly, Ideogram, Recraft, PixAI, Meta Muse, xAI · Grok |
| Video studios | Kling AI, Runway, Luma Dream Machine, MiniMax · Hailuo, Pika, Vidu, Higgsfield, Google Flow |
| Gateways & open weights | fal, OpenRouter, Surplus Intelligence, DeepInfra, Hugging Face, Replicate, Together AI, Fireworks AI, Nebius AI Studio, Pollinations, Venice, Uncensored.com |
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
