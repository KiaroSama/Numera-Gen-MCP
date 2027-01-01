# Provider Profiles and Limits

Numera Gen `3.1.0` ships **45 provider profiles** and **1,669 unique packaged model routes** across `native/router/catalog/`.
See [`docs/testing/route-coverage-report.json`](testing/route-coverage-report.json) for the generated
per-route breakdown (`1,606` API, `22` discovery-only `needs_contract`, `29` offline/retired,
`6` `gflow`, `3` cookie/web, `2` local workflow, `1` manual website).
34 profiles have an API or Flow route. Luma, MiniMax, Pika, Pollinations, Suno, Topaz and Vidu
are discovery-only profiles. A model with the same name on another provider has its own
contract and access rules. Check availability on the selected connection before submission.

## Replicate prediction inputs

For a model ID such as `minimax/speech-2.8-turbo`, consult its
[model schema](https://replicate.com/minimax/speech-2.8-turbo/api/schema).
Substitute the exact owner and model slug in that URL for each prediction. The catalog records
a supported subset of the schema. `limits.parameters` lists scalar controls and their types,
bounds and choices. `limits.bindings` assigns prompt and file roles to wire fields.
A trailing `[]` means the field stays an array even with one file. Source files must come
through the reference pipeline. Do not supply credentials or file fields as scalar parameters.

- Use `image-to-image` with a source and no prompt for [text removal](https://replicate.com/flux-kontext-apps/text-removal/api/schema)
  and [restoration](https://replicate.com/flux-kontext-apps/restore-image/api/schema).
- For [Ideogram Precise Edit](https://replicate.com/ideogram-ai/ideogram-4-6-precise-edit/api/schema)
  supply an image, a prompt and an optional mask. Mark guide images with the `reference` role.
  Use up to four guides, or three when a mask is present.
- Supply one image and one video for [Kling motion control](https://replicate.com/kwaivgi/kling-v3-motion-control/api/schema).
  Supply one image and one audio track for [HeyGen Avatar 6](https://replicate.com/heygen/avatar-6/api/schema).
- Use the script field for MiniMax speech. Numera sends `text` and accepts `audio_format`.
  For the Pruna video avatars, choose speech audio or `voice_script`.
- [MiniMax voice cloning](https://replicate.com/minimax/voice-cloning/api/schema) returns structured voice data.
  Recraft 20B SVG and Vectorize need vector output support. These three models remain
  discoverable while submission is disabled. Existing generated 2.9 declarations are recognized
  on load. The application leaves the original configuration file unchanged.
- A listed model or a successful read-only probe does not establish generation access.
  The offline dispatch matrix checks request preparation. Actual permissions, quotas, billing,
  model-specific cross-field constraints and downloadable results still depend on the service.

## Other media engines

Audio, music, image, and multi-modal wire engines: `gemini-speech` (wraps explicit `audio/pcm` or
`audio/l16` 24 kHz 16-bit LE mono PCM in a 44-byte RIFF `WAVE` header), `gemini-music` (Lyria on
Gemini API and Vertex AI), `vertex-imagen` (`:predict`), `openai-audio` (Chat Completions
`modalities: ["text","audio"]` for `gpt-audio-1.5` and companions; legacy `tts-1`, `tts-1-hd`, and
`gpt-4o-mini-tts` are flagged for OpenAI shutdown on `2027-01-06`), `together-speech`,
`qwen-speech` (DashScope nested `input` payload), `eleven-sfx`, `eleven-music`, Replicate
non-image prediction dispatch (`video`, `audio`, `3d`), and direct Google Developer API `veo`
(`:predictLongRunning`). Provider icon assets and attribution rules live in
[PROVIDER-ICONS.md](PROVIDER-ICONS.md).

## Studio model selection and audio inputs

Create lists enabled models for the selected connection and mode. A review checks the
provider contract before submission. Closing the review discards the pending tickets.
Changing the configuration invalidates earlier reviews. The HTTP request limit is
4 MiB including base64 overhead and repeated batch inputs.

- [Gemini speech](https://aistudio.google.com/docs/speech-generation?generate-content=true) accepts a single
  voice or two distinct speaker names with their own voices. On Gemini 3.8, use one turn per line, such as
  `Alex: Hello` followed on the next line by `Sam: Hi`. The adapter sends each turn
  separately with speaker metadata. Optional `speech_style` applies to all turns.
  Use blank lines between two-speaker scripts in a Studio batch.
- [Google Lyria](https://aistudio.google.com/docs/music-generation?generate-content=true#image-to-music)
  supports a prompt and 1–10 images in `image-to-audio` on `lyria-3.5` and
  `lyria-3-clip-preview`. Clip returns MP3. Use `audio-to-audio` on `lyria-4` for
  one instrumental audio reference. Signed multi-turn editing is outside this route.
- [Replicate Lyria 3.5](https://replicate.com/google/lyria-3.5/api/schema) maps image
  inputs to the prediction's `images` array. Existing connection declarations need
  the new mode enabled before it appears in Create.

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

### OmniRoute and 9Router image gateways

In Studio, choose **Connections → Add connection → Custom Provider**, select the
image gateway, enter its API base URL and key, and click **Discover image models**.
Only advertised image-generation models appear; select the exact models to enable
before saving. The key is used for a read-only catalog request and is not saved
until you explicitly save the connection. Changing the gateway, URL or key clears
the discovery selection. A gateway origin is normalized to `/v1`; an explicit
proxy prefix must end in `/v1`.

For managed custom connections, select `adapter: "omniroute"` or
`adapter: "9router"` in the `configure_connection` save preview, with
`provider: "custom"`, your gateway's API base URL, and explicitly selected
image-model IDs. Use your gateway's API key; upstream accounts are managed
by the gateway, not Numera. A gateway cannot be changed in place on an existing
connection. Legacy generic `openai-images` connections remain unchanged.

Discover image IDs from OmniRoute's [image catalog](https://github.com/cheaper-inference/OmniRoute/blob/release/v3.8.57/docs/reference/API_REFERENCE.md)
(`GET /v1/images/generations`) or [9Router's image catalog](https://github.com/decolua/9router/blob/master/skills/9router-image/SKILL.md)
(`GET /v1/models/image`), not from the unfiltered text catalog. For example,
9Router's documented Codex image aliases include `cx/gpt-5.6-sol-image`
when exposed by the connected gateway account. Do not infer these aliases from
arbitrary GPT chat IDs. Use `list_models` with `refresh: true` after setup to
refresh the gateway catalog and `check_route` for a read-only specialty catalog
check. A listed model is not proof of entitlement, generation success or price,
and an omitted OmniRoute specialty entry can still appear in its paginated
unified image catalog. The gateway handles the upstream image-generation
transport; Numera sends the selected image ID to `POST /v1/images/generations`.

## Route-specific limits

Capabilities belong to the exact `(provider, model)` route rather than a family label. For example,
Google Gemini and Vertex Nano Banana routes support `8K`, Venice Nano Banana caps at `4K`, and
ComfyUI shows `Unlimited` because your local graph owns the canvas dimensions.

## Free checks vs paid tests

Clicking **Test** on any model row or running `check_route` uses read-only metadata endpoints or
local route validation without spending generation credits. A live paid test still requires the
explicit single-use `test_id` and `confirm_cost: true`.
