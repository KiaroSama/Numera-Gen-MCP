---
name: numera-gen
description: Route, plan, check, generate, or edit still images, animated GIFs, videos, audio, soundtracks, or 3D meshes through Numera Gen 2.5 (MCP, CLI, local web studio, or optional ComfyUI node) across 45 connectable provider profiles with five creative handoff contracts and duplicate-free job recovery.
---
# Numera Gen 2.5 workflow

Use the installed `Numera-Gen` server's actual tool schemas. Version **2.9.1** exposes **20 tools**
shared across MCP (`bridge` / `http`), CLI (`Numera-Gen call TOOL`), and the loopback web studio
(`Numera-Gen studio`):

- **Router and planning (7):** `router_catalog`, `plan_generation`, `configure_connection`,
  `check_route`, `confirm_test`, `cleanup_storage`, `plan_handoff`
- **Discovery and readiness (4):** `health_check`, `list_connections`, `list_models`,
  `get_model_capabilities`
- **Generation, editing, and recovery (9):** `generate_image`, `edit_image`, `generate_media`,
  `get_media_output_info`, `get_job`, `cancel_job`, `list_jobs`, `list_outputs`, `get_output_info`

Historical releases expose fewer tools (`1.0.0`: 13; `0.3.0` to `0.5.0`: 12; `0.2.0`: 10). The
server runs without this optional skill. Loading these instructions grants no provider, filesystem,
or cost permission.

## Standard workflow

1. **Discover without billing:** call `router_catalog` (filter by `provider`, `mode`, `query`, or
   `available_only`), `list_connections`, `list_models`, and `get_model_capabilities`. Separate
   configured `outputTypes` and `modes`, packaged catalog entries, API forwarding, website-only
   features, and account entitlement. Each provider keeps its own sourced limits (for example,
   Google Nano Banana supports up to `8K`, while Venice Nano Banana caps at `4K`).
2. **Plan before spending:** call `plan_generation` with the intended prompt, optional typed
   references/masks, and explicit or `auto` mode. Verify the resolved mode, exact destination,
   required input roles, reference ceiling, price uncertainty, and user authorization for cost and
   inputs. Never drop a mask or reference silently, and never switch accounts or billable routes
   implicitly.
3. **Check access safely:** call `check_route` for free read-only probes (`models`, `key`, `pricing`,
   `object_info`, `user/subscription`, `account`, or `size`). A real paid probe requires the
   returned single-use `test_id` passed explicitly to `confirm_test` with `confirm_cost: true`.
4. **Submit once with a stable `request_id`:**
   - Still images and animated GIFs: call `generate_image` or `edit_image` with explicit native
     settings and typed `reference_images` (`output_id`, `path`, `url`, or `data_url`).
   - Video, audio, video-to-audio, and 3D: call `generate_media` with the exact `model`, `mode`,
     endpoint `parameters`, and typed `references` (`kind`, `role`, one source).
   - Long-running operations emit MCP `notifications/progress` when a `progressToken` is supplied.
     `openai-responses` and `gemini-interactions` accept `wait: false` while keeping `store: false`.
   - Unsupported modes, formats, references, or mask forwarding refuse before network transfer.
5. **Recover without duplicating charges:** after a timeout, disconnect, `running`, or
   `outcome_unknown` receipt, call `list_jobs` or `get_job` with `refresh: false` first, then
   refresh only the existing owned job. An unknown outcome never authorizes a fresh `request_id`,
   paid fallback, or provider switch. `cancel_job` separates stopping local waiting from upstream
   cancellation or refund.
6. **Verify original bytes:** call `get_output_info` (images/GIFs) or `get_media_output_info`
   (video/audio/3D). Report actual MIME, byte count, SHA-256, and measured metadata. Originals are
   saved byte-for-byte without resizing or re-encoding. Structural checks do not prove artistic
   quality, smooth animation, or playback rendering.

## Surface parity

- **Human web studio:** `Numera-Gen studio` opens a loopback-only English workspace with a one-time
  session URL, Host/Origin/CSRF checks, CSP `form-action`, bounded multipart uploads, camera/lighting
  controls for studio models (such as Higgsfield Cinema Studio 4.0 and Kling 4.5 Preview), and
  SHA-256-verified downloads. It makes zero outbound requests on page load.
- **CLI JSON:** `Numera-Gen call TOOL` reads a UTF-8 JSON object from stdin and writes the same
  structured result as MCP.
- **MCP:** `Numera-Gen bridge` (stdio) or `Numera-Gen http` (loopback Streamable HTTP).
- **Storage hygiene:** `cleanup_storage` previews and removes only expired disposable scratch files
  inside `.runtime/temp` and `.runtime/cache`, leaving outputs, active receipts, and recovery files
  untouched.

## Five creative handoff profiles (`plan_handoff`)

Use `plan_handoff` to check source fidelity before any downstream import (zero generation or file
mutation performed by the planner):

- `comic-builder`: reserves reference slots (capped at 5), keeps binding order, checks pixel/byte
  budgets (`48 MP` / `128 MiB`).
- `comic-colorizer`: reserves slot 1 for the canonical page, keeps label rasters local, enforces
  `33.5 MP` / `128 MiB`, supports local binary-mask `pixel_check`.
- `revayat-comic`: prepares `clean` or `lettered` (`Persian`) crops across 0–4 zones with even
  sheet geometry, context pixels (`120–240`), and feathering (`4–6`).
- `revayat-novel`: binds `block_id` and `asset_id` for PNG placements (`16 MP` / `128 MiB`) and
  optional local binary grayscale `pixel_check` (`0` = protected, `255` = editable).
- `revayat-scientific`: extracts original PDF figure coordinates in displayed points with minimum
  pixel bounds (`72–2400 DPI`, `50 MP` cap); generation is disabled for extracted originals.

## Animated GIF and image-specific edits

- OpenAI animated GIFs (`output_format: "gif"` on `generate_image` / `edit_image`): optional
  `frame_count` (`2–16`), `frame_duration_ms` (`20–2000`), `size` (`"auto"` or `WIDTHxHEIGHT`
  divisible by 16). Do not combine with streaming, partial images, masks, or `output_compression`.
  If an upstream returns PNG instead, Numera preserves the original bytes, marks `partial`, and
  records the format deviation.
- Local region edits (`edit_region: {x, y, width, height}`), in-image translation
  (`target_language`), and model-based upscaling (`upscale: true`) require verified native support
  on the chosen route before submission.

## Optional ComfyUI integration

`integrations/comfyui/` provides a small Python custom node for ComfyUI that invokes the local
`Numera-Gen call TOOL` binary (`shell=False`, stdin JSON), preserves every tensor item in `[B,H,W,C]`
batches separately, maps masks using inverted alpha, validates owned output paths, and blocks
recursive routing back into a `comfyui` connection or `workflow` model.

## Supported media modes and formats

All 11 modes (`text-to-image`, `image-to-image`, `text-to-video`, `image-to-video`,
`video-to-video`, `text-to-audio`, `image-to-audio`, `audio-to-audio`, `video-to-audio`, `text-to-3d`, `image-to-3d`,
`3d-to-3d`) plus route-specific `audio-to-video` and `video-to-image` entries are modeled across 32
provider profiles (including NovelAI V5, fal, Kling 4.5 Preview, Higgsfield Cinema Studio 4.0,
OpenAI, Surplus Intelligence, DeepInfra, OpenRouter, Meta Muse, ComfyUI, Google Gemini/Vertex,
Hugging Face, PixAI Tsubaki.3, Venice, Uncensored.com, Civitai, Adobe Firefly, Black Forest Labs,
xAI/Grok, Meshy, Tripo, Ideogram, ElevenLabs, Stability AI, Replicate, Runway, and manual-only
dispositions for Google Flow, Civitai.red, Lovart, and Midjourney/Niji).

Validated formats: PNG, JPEG, WebP, single-frame and animated `GIF87a`/`GIF89a`, WAV (PCM, IEEE-float,
`WAVE_FORMAT_EXTENSIBLE`), non-fragmented MP4 (visual plus optional `mp4a` AAC or `Opus` audio),
and self-contained GLB 2.0 meshes. Keep credentials out of tool arguments and never equate catalog
listings or free probes with live generation or GPU readiness.
