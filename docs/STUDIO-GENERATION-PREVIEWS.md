# Unified media generation previews — implementation specification

> **Implementation status:** PR #54 introduced the Next.js 16 + React 19 + strict TypeScript + Tailwind CSS v4 + Three.js workspace at `native/studio/web`. Follow-up [PR #55](https://github.com/KiaroSama/Numera-Gen-MCP/pull/55) adds durable admission, receipt reconciliation, bounded and inspected preview media, explicit OpenAI streaming negotiation, correlated ComfyUI WebSockets, reusable output rendering and production browser regression suites. The static export remains the current deployment choice, with externalized scripts under `script-src 'self'`. These source changes require qualification on their exact final commit; they are not a claim that a new signed release has shipped.
>
> The schema 2 provider inventory covers **1,671 model rows / 2,127 model-mode contracts**. Its supported classifications are conditional on exact endpoints, transports, source revisions and fixtures. Unknown routes are explicitly unknown. This is not evidence that every catalog model or account has been called successfully. See [implementation and verification](STUDIO-PREVIEW-FIXES.md) and [provider evidence](testing/PREVIEW-EVIDENCE.md).

## Goal
Implement a cohesive ChatGPT/Google Flow-inspired generation experience for every supported Numera media route, with real provider previews preferred over decorative effects. Use the existing hybrid architecture: Next.js App Router with React and strict TypeScript for the frontend, and the Rust backend for routing, job persistence, credentials, MCP/CLI and billing safeguards. Pure Rust, a single executable, and a Node-free runtime are no longer mandatory constraints. Node.js and compatible frontend/server-side TypeScript dependencies are permitted. Preserve local-first operation, cost approval and durable exactly-once submission intent. The Next.js migration is already merged; extend that workspace instead of recreating the legacy Rust-rendered UI or adding a second frontend.

## Reference implementations
Verify current repository URLs, exact commit, LICENSE/SPDX and dependency notices before importing any code. If a reference is unavailable or incompatible with GPL-3.0-or-later, implement an original equivalent; do not copy proprietary source. Use the referenced Next.js/React components and packages directly where license-compatible, maintained, and compatible with the chosen frontend stack. Do not reimplement them in Rust solely to avoid JavaScript. Pin dependency versions and retain the relevant notices.

| Component | Reference |
|---|---|
| Image pixel/mosaic reveal, WebGL | https://github.com/Jakubantalik/img-fx |
| OpenAI real partial images | https://github.com/openai/openai-imagegen-demo |
| Image reveal visual reference | https://uiarc.dev/components/image-reveal (paid; no copying without license) |
| Particle image reveal | https://pixelui.dev/components/ai-image-reveal |
| Video async job UX | https://github.com/fal-ai-community/video-generator-demo |
| Multi-job gallery | https://github.com/two-71/studio |
| Cinematic transitions | https://github.com/vmyazin/scene-assembly |
| Audio orb/waveform/player | https://github.com/elevenlabs/ui |
| Real audio waveform | https://github.com/katspaugh/wavesurfer.js |
| Voice generation UX | https://github.com/Pr1ncep5/echonic |
| 3D particles | https://github.com/chrismaldona2/tsl-morphing-particles |
| Mesh dissolve | https://github.com/three-js-dev/Dissolve-Demo |
| 3D studio | https://github.com/huangserva/3DCellForge |
| 3D rendering | https://github.com/mrdoob/three.js |
| React 3D reference | https://github.com/pmndrs/react-three-fiber |
| GLB viewer alternative | https://github.com/google/model-viewer |
| General loaders | https://github.com/GriffinJohnston/ldrs |
| Motion | https://github.com/motiondivision/motion |
| Audio spectra | https://developer.mozilla.org/en-US/docs/Web/API/AnalyserNode |

## Provider-native preview research and adapters
The following are research targets, NOT assertions that every route supports previews. Read the exact provider endpoint contract and official examples/SDK source. Prefer the provider's official SDK, event schemas and example implementations. Reuse compatible TypeScript SDKs on the server where appropriate, or extend the existing Rust adapter where it already owns the request. Keep a single authoritative submission path per route; do not duplicate provider orchestration in Next.js. Never expose credentials or provider SDK secret keys to browser code. Never use private endpoints, scrape consumer UI, fabricate percent, or enable undocumented streaming switches. Use the existing selected connection/account and pinned destination. Check preview functionality per model, mode, endpoint and transport (including gateways), not per brand alone.

| Provider / family | Official repository or documentation | Verify and implement only when supported |
|---|---|---|
| OpenAI | https://github.com/openai/openai-imagegen-demo ; https://github.com/openai/openai-node ; https://platform.openai.com/docs/guides/image-generation | Image API partial_images and Responses image_generation_call.partial_image events; distinguish final payload; check edits, background and stream compatibility |
| fal | https://github.com/fal-ai/fal-js ; https://github.com/fal-ai-community/video-generator-demo ; https://docs.fal.ai/ | Queue status/position/logs, documented streaming model output; queue logs are not frames |
| Replicate | https://github.com/replicate/replicate-javascript ; https://replicate.com/docs/topics/predictions/streaming | Prediction status, output updates, supported SSE URLs, partial media only when contract guarantees it |
| Gemini / Vertex / Veo / Lyria | https://github.com/googleapis/js-genai ; https://github.com/google-gemini/cookbook ; https://ai.google.dev/gemini-api/docs/video | Streamed media parts where supported; long-running operation state otherwise; no invented Veo frames |
| Google Flow | https://github.com/KiaroSama/Numera-Gen-MCP/blob/main/native/services/gflow.rs | Audit actual pinned gflow upstream release and documented JSON events; use only documented CLI progress/output; no browser scraping |
| ComfyUI | https://github.com/Comfy-Org/ComfyUI ; https://github.com/Comfy-Org/ComfyUI_frontend | WebSocket progress, executing, binary preview protocol, prompt ID matching and history finalization; no cross-job preview |
| ElevenLabs | https://github.com/elevenlabs/elevenlabs-js ; https://github.com/elevenlabs/ui ; https://elevenlabs.io/docs | Documented audio streaming, format-specific decoding, voice conversion and sound/music capability verification |
| Meshy | https://docs.meshy.ai/ | Task progress, preview/thumbnail fields and model URLs only if documented for endpoint |
| Tripo | https://github.com/VAST-AI-Research/tripo-python ; https://platform.tripo3d.ai/docs | Task polling, genuine percentage and intermediate assets only as documented |
| Runway | https://github.com/runwayml/sdk-node ; https://docs.dev.runwayml.com/ | Task status/progress if supplied; final video only unless API exposes partial media |
| BFL | https://docs.bfl.ai/ | Polling status and result URLs; do not assume previews |
| xAI | https://github.com/xai-org/xai-sdk-python ; https://docs.x.ai/ | Image/video async status and actual media events where supported |
| OpenRouter | https://openrouter.ai/docs | Image output content and stream support per model/route; gateway capabilities explicit |
| Hugging Face | https://github.com/huggingface/huggingface.js ; https://huggingface.co/docs/inference-providers/ | Model/provider-dependent stream and media support |
| Alibaba Qwen/Wan | https://github.com/aliyun/dashscope-sdk-python ; https://www.alibabacloud.com/help/en/model-studio/ | Async task progress, audio chunks where documented |
| Stability AI | https://platform.stability.ai/docs/api-reference | Polling and documented result events |
| Luma | https://github.com/lumalabs/lumaai-node ; https://docs.lumalabs.ai/ | Generation status and available assets |
| MiniMax/Hailuo | https://platform.minimax.io/docs | Documented audio streaming and video job status |
| Kling | https://klingai.com/ | Verify official developer console API contract; task state and supported output/draft assets only |
| Adobe Firefly | https://developer.adobe.com/firefly-services/docs/firefly-api/ | Async status and documented results |
| Ideogram | https://developer.ideogram.ai/ | Result contract; no presumed partials |
| Recraft | https://www.recraft.ai/docs | Result and documented status |
| Together | https://github.com/togethercomputer/together-python ; https://docs.together.ai/ | Endpoint-specific status/streams |
| Fireworks | https://docs.fireworks.ai/ | Endpoint-specific async status/streams |
| DeepInfra | https://deepinfra.com/docs | Endpoint-specific status/streams |
| Nebius | https://docs.tokenfactory.nebius.com/ | Endpoint-specific status/streams |
| Venice | https://docs.venice.ai/ | Endpoint-specific status/streams |
| Pollinations | https://github.com/pollinations/pollinations ; https://enter.pollinations.ai/ | Documented output types and streams |
| Pika, Vidu, Higgsfield, NovelAI, PixAI, Civitai, Civitai.red, Lovart, Midjourney/Niji, Suno, Udio, Topaz Labs, Meta Muse, Surplus Intelligence, Uncensored.com | Resolve from catalog provider official links and pinned adapter contracts | Audit every one separately; unsupported/undocumented preview means decorative only; do not adopt unofficial endpoints |
| Compatible gateways / OmniRoute | https://github.com/cheaper-inference/OmniRoute | Preserve exact wire contract and model-specific capability, never inherit upstream capability automatically |

Enumerate all current catalog entries from native/router/catalog/providers.json and routes; generate docs/testing/provider-preview-coverage.json with provider/model/mode/transport, source URL, pinned revision, verified event schema, fixture path, support status (real_media, real_progress, status_only, unknown), and reason. Fail CI if a route is missing classification. Unknown is allowed but never presented as supported. No paid requests in tests.

## Target Next.js frontend architecture
- Integrate with the planned Next.js App Router migration. Inspect the latest main and any migration branch before coding; reuse the chosen workspace and component conventions instead of creating a duplicate frontend. If no workspace exists yet, coordinate a minimal scaffold in this PR (suggested `frontend/`, not a fixed requirement).
- Stack: strict TypeScript, React, Next.js App Router, Tailwind CSS, shadcn/ui, Motion, React Three Fiber/Three.js and compatible audio visualization libraries. Choose mutually compatible pinned versions; use the existing theme tokens and dark/light design.
- Keep server components for initial authenticated reads and client components for generation state, event subscriptions, media controls, Canvas/WebGL and browser-only APIs. Lazy-load heavy media renderers with SSR disabled where required. Use error boundaries, cleanup and accessibility. Avoid loading 3D/audio engines on unrelated pages.
- Proposed reusable components: `GenerationStage`, `ImageGenerationPreview`, `VideoGenerationPreview`, `AudioGenerationPreview`, `Model3DGenerationPreview`, `ProviderPreviewRenderer`, `JobStatus`, and a shared `useJobEvents` hook. Implement actual visual effects from the references, not merely generic spinners. Separate cosmetic waiting effects from verified media/progress.
- Define versioned Rust-to-TypeScript contracts for job snapshots, events, preview assets and final outputs; generate/share types from the authoritative schema and validate untrusted data at runtime. Use same-origin Next.js route handlers or a reverse proxy to the existing authenticated Rust service; use SSE or bounded polling, abort on disconnect, disable caching for private live state and preserve streaming/backpressure. Avoid a second provider submission or independent job store in the frontend.
- Keep API keys, provider credentials, paid submissions, cancellation, cost checks and final media verification within trusted server-side boundaries. Server-side TypeScript is allowed where justified; preserve Rust MCP/CLI parity and the durable authoritative job state. No NEXT_PUBLIC_* secrets, browser provider keys, or arbitrary cross-origin proxy.
- Next.js standalone Node deployment or a compatible packaged local service is allowed. Do not force static export, a Rust-only UI, or a single executable; choose the deployment that supports the required live streaming and route handlers. Document startup/shutdown, loopback binding, authentication, ports, packaging and migration/rollback from legacy Studio.
- Use official Next.js and React documentation: https://nextjs.org/docs/app ; https://react.dev/ ; https://ui.shadcn.com/docs ; https://motion.dev/docs/react ; https://r3f.docs.pmnd.rs/ ; https://threejs.org/docs/ . Check dependencies and official provider examples before implementation.

## Architecture
- Inspect the current Next.js migration/workspace and native/services/{progress,generation,media,media_jobs,media_wire,provider,comfy,polling,finalization,media_finalization}.rs, native/adapters/{openai,images,gemini,openrouter}.rs, native/jobs/{store,lifecycle,journal}.rs, native/studio/{actions,gallery,compose,mod,shell}.rs and client/{studio,interactions,pickers}.ts, build_studio_js.rs. Existing MCP ProgressReporter increments phase counters; these are NOT percentages.
- Introduce bounded, typed per-request preview events: monotonically increasing sequence, modality, phase, optional verified progress with explicit unit/total/source, optional safe local asset handle, timestamp, terminal reason. Do not persist credentials, raw upstream logs, media bytes in receipts, or signed URLs. Separate final verified original from ephemeral preview.
- Publish from existing worker/stream/poll path, never submit again for preview. No extra paid generation or provider refresh from browser. Respect stream/background incompatibilities and existing wait/cancel/recovery semantics. If enabling streaming changes provider contract, explicitly negotiate capability and preserve final extraction and durable intent.
- Provide same-origin authenticated read-only status and event endpoint (SSE or bounded local polling). Initial snapshot uses get_job refresh:false. Use existing strict Host/Origin/cookie controls; no credential exposure, no direct privileged browser connections to providers, no runtime CDN dependency. Validate event request binding and sequence, bounded replay/backpressure, TTL, max per-job/global memory and dimensions, content signature, sanitized labels, SSRF protection. Store preview assets separately, serve opaque IDs only, no arbitrary proxy URL. Dispose on terminal/timeout/restart. Reconnect without duplicate submission; no cross-job mixing. Do not expose partials as final library outputs.
- After approval redirect/navigate to a live job view once durable intent exists; detach long waiting only via existing lifecycle controls, not unsafe fire-and-forget. Keep approval review and discard behavior, idempotent request IDs and ambiguous outcome warnings. No automatic retries or extra charges. Support concurrent jobs, reload, cancellation, partial success and errors. Keep manual check as fallback. Refresh terminal state and render verified existing output once. Use same-origin read-only status polling with backoff/visibility pause if SSE unavailable.
- Next.js Studio Create shows current active request, not arbitrary previous output. Keep gallery/receipt views consistent. Use actual output modality (video-to-audio => audio; edit/mask => image). Maintain multiple output slots.

## Visual design
Shared dark/light theme tokens, consistent layout, aspect ratio from requested media metadata when available, accessible live status, reduced motion, static fallback, no layout jump. Label decorative animation separately from real preview. Never interpolate fake progress or show arbitrary stock media as output.
1. Images: GPU-friendly pixel mosaic/grain and soft light sweep during wait; real partial image replaces placeholder with crossfade, final image resolves cleanly; image edits preserve reference as explicitly labeled input, mask overlay separate. Do not infer image contents.
2. Video: cinematic filmstrip and subtle sweep, real preview frames/poster only when supplied, preserve sequence/time metadata; final native player with controls, no forced autoplay. Text-to-video, image-to-video, video-to-video; video-to-audio uses audio renderer. Input frame clearly labeled.
3. Audio: ElevenLabs-inspired orb/waveform, distinct music/speech/sound effects/voice conversion styles. Decorative pulse is not actual waveform. For supported streams buffer and decode validated chunks with user-initiated playback, real waveform/spectrum from decoded audio, no autoplay. Final WAV/MP3/FLAC player with waveform, seek and duration; handle unsupported codecs.
4. 3D: original GPU particle cloud rotating, wireframe/dissolve only once real geometry exists; preview actual mesh where supported. GLB viewer (React Three Fiber + Three.js, with Drei helpers where appropriate, or model-viewer after license review), orbit/pan/zoom, texture/wireframe, safe bounded parsing, no remote external resources, dispose GPU buffers and contexts, static thumbnail fallback. Do not imply generated mesh before it exists.
5. General: LDRS-inspired small loaders only when no specialized state; queued/submitting/running/finalizing/completed/partial/failed/cancelled/outcome_unknown distinct. Verified provider percent only; otherwise indeterminate. Show source labels and stale connection state.

## Performance, security, logging
Prefer GPU compositor transforms/opacity, WebGL2/WebGPU only when feature-detected, cap DPR and frame rate, pause offscreen/hidden tabs, release object URLs and render resources, avoid unnecessary work on CPU. No mandatory GPU. Next.js/Node runtime is permitted when needed; document supported packaging and startup, with offline/local operation for UI assets. Use a production-compatible strict CSP with nonces or hashes as appropriate for Next.js hydration; no unsafe-eval, unsafe HTML injection, or runtime CDN dependency. Bundle and pin assets/dependencies with license notices; no dynamically fetched executable code. Keep structured UTC timestamp, INFO/WARNING/ERROR/DEBUG and sanitized meaningful messages through existing logging system; no tokens, prompts, private paths, signed URLs, or raw media. Rate-limit repetitive diagnostics. Preview failure never aborts a successful generation.

## Acceptance and tests
- Unit tests for mode classification, each state, typed provider event parsing, out-of-order events, terminal races, malformed data, unknown total, range validation, cancellation, ownership, size/TTL caps and final hash verification. Fixture-only tests per verified provider route, including OpenAI partial images, fal queue status, ComfyUI binary preview, audio chunks, 3D progress where supported.
- Integration: approve once, duplicate form/reconnect does not charge, discard no request, no outbound on page load, status polling only reads persisted job, restart recovery, cancel/unknown/partial/final states, multiple jobs, CSP, malicious preview URL, cross-job isolation and final library exclusion.
- Browser tests for all four modalities, real vs decorative labels, reduced motion, dark/light, responsive layout, no WebGL, GPU cleanup, media error and focus. Compare screenshots to design references. Test Windows/Linux x64/ARM64 through existing CI. Do not change CI thresholds or skip tests.
- Run cargo fmt --all --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace; cargo build --release --bin Numera-Gen. In the Next.js workspace run pnpm install --frozen-lockfile, pnpm typecheck, pnpm lint, pnpm fmt:check, pnpm test, pnpm build and the Playwright end-to-end suite (define missing scripts). Verify production Next.js startup, hydration, streaming, reverse proxy and local-only access. If the legacy Studio is retained, keep its existing native/studio/client checks and test the Rust-generated JS. Keep existing coverage floors.
- Deliver code, fixtures, coverage manifest, architecture documentation, third-party notices, screenshots, and exact verification results. No claims of provider support or passing checks without evidence. Keep PR draft until full implementation and verification.
