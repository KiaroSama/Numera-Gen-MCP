# Provider preview evidence, 2026-12-30

The coverage manifest is a conditional capability inventory, not a claim that 1,669 models were executed. Schema 2 enumerates each model's modes and transport, rejects missing/duplicate modes in CI, and records exact upstream revisions for every supported claim. Unverified routes have no fabricated revision or fixture.

## Pinned primary sources

| Contract | Upstream source | Implementation and fixtures |
| --- | --- | --- |
| OpenAI Images generation and edit SSE | [openai-node images.ts, 096a624208e32de2225483617753695bb11c5768](https://github.com/openai/openai-node/blob/096a624208e32de2225483617753695bb11c5768/src/resources/images.ts) | `native/adapters/preview.rs`, `native/router/wire/transport.rs`, `native/http/sse.rs`, `native/http/sse_preview_tests.rs`, `preview-fixtures/openai.json` |
| OpenAI Responses partial image tool | [openai-node responses.ts, 5e49c0fbe88aad708d3f4cd553f251e486207461](https://github.com/openai/openai-node/blob/5e49c0fbe88aad708d3f4cd553f251e486207461/src/resources/responses/responses.ts) | Legacy Responses adapter negotiation at `native/services/submission.rs`; same incremental SSE fixture suite |
| ComfyUI session, binary protocol and prompt/history | [server.py, 3e5ff5a1de4ba9e0718c35464f28e4093ae1f0c7](https://github.com/Comfy-Org/ComfyUI/blob/3e5ff5a1de4ba9e0718c35464f28e4093ae1f0c7/server.py), [protocol.py](https://github.com/Comfy-Org/ComfyUI/blob/3e5ff5a1de4ba9e0718c35464f28e4093ae1f0c7/protocol.py), [progress.py](https://github.com/Comfy-Org/ComfyUI/blob/3e5ff5a1de4ba9e0718c35464f28e4093ae1f0c7/comfy_execution/progress.py) | `native/services/comfy_preview.rs`, `native/services/comfy_preview_tests.rs`, `preview-fixtures/comfy.json` |
| fal queue status, not completion percentages | [fal-js queue.ts, 1a7dc9b6947fbc5eb543e725d80974b43ae89afa](https://github.com/fal-ai/fal-js/blob/1a7dc9b6947fbc5eb543e725d80974b43ae89afa/libs/client/src/queue.ts) | `native/media/fal.rs`, `native/services/media_jobs.rs`, `tests/rust/media_fal_contracts.rs` |

Additional official contracts consulted: [OpenAI image generation](https://developers.openai.com/api/docs/guides/image-generation), [ComfyUI server events](https://docs.comfy.org/development/comfyui-server/comms_messages), and [ComfyUI Cloud API](https://docs.comfy.org/development/cloud/api-reference). Cloud can broadcast messages without honoring clientId, so it does not inherit the native server's untagged binary preview contract.

## Runtime boundaries

- OpenAI auto-negotiation runs only in an active Studio preview context, for known GPT Image models, exact `https://api.openai.com/v1/images/generations`, `/images/edits` or `/responses`, raster output, and a synchronous wait. It preserves explicitly supplied streaming settings and never infers gateway support. GIF/SVG and background Responses remain excluded. Both legacy adapters and the current generator transport retain their existing single paid submission.
- Native Images completed events do not require a gateway's `[DONE]` sentinel. Edits use `image_edit.partial_image` and `image_edit.completed`; Responses uses its own tool event and final response. Previews are decoded during network chunk reception, excluded from receipt outputs, and tested with named events as well as JSON type fields.
- ComfyUI opens a read-only upgrade before the prompt POST with a unique clientId. The consumer requires a matching server session and prompt, validates step counters, bounds message sizes/lifetime, and handles legacy and metadata-tagged PNG/JPEG binary previews. Terminal socket notifications trigger history verification, not completed receipts. Cancellation, terminal job events or deadlines close the socket. Unsupported proxy upgrades fall back to the existing history poll; there is no direct network bypass.
- fal emits queue/running state after validating request identity. Its queue position and free-text logs never become percent-complete or image frames.
- All other modes are `unknown` until an exact native event contract, runtime path and fixture are present. This includes previously assumed Replicate/Runway/Meshy/Tripo progress, generic gateway media, and brands that merely return final files. Local lifecycle state and clearly labeled decorative animation remain available.

Fixtures contain a synthetic 1x1 PNG and handcrafted protocol-shaped messages. They have no credentials, upstream generated media, paid responses, copied SDK implementation or live-provider result claim. Hosted CI must run the tests on the final commit; source inspection alone is not runtime verification.
