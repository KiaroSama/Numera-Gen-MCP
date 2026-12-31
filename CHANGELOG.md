# Changelog

## 3.0.0 — 2026-12-31

- **Merged PRs `#55`–`#60` into `main`:** combined durable live preview lifecycle (`#55`), Create plan validation & atomic batch ticket checks (`#56`, `#60`), ledger-based Usage date-range totals & CSV export (`#57`), model pagination, keyboard combobox & responsive layout (`#58`), and full Library pagination with receipt metadata (`#59`).
- **Restored `v2.9.0` visual identity & controls:** OmniRoute Blue & Purple dark/light palette, readable font scale (`15px` body, `16px` prompt, `26px` h1), explicit `cursor: pointer` on every clickable control, `220ms` directional `startViewTransition` dark↔light theme sweep, and GPU-composited Lightbox mouse-wheel zoom & pointer drag pan.
- **Official REST contracts (+75 promoted routes):** recovered all 14 legacy routes, migrated Pollinations to `gen.pollinations.ai`, and wired documented contracts for Luma, MiniMax, Topaz Labs, Vidu, Pika (`api.dev.pika.art`), Alibaba DashScope/Qwen, DeepInfra (`Bria/*`, `ACE-Step`), ElevenLabs Voice Design, Ideogram v2, Vertex Imagen Edit, and OpenRouter Audio with offline tests (`native/router/wire/legacy_ext.rs`).
- **Performance & completeness:** lifted the silent 5,000-receipt Usage cap (`list_receipts_for_usage_page` + >5,000-row test), cached rewritten `/__NUMERA_BASE__` assets per session prefix in `native/studio/web_assets.rs`, added 5s TTL + in-flight dedup client read cache in `api.ts`, and hardened WebGL2/1 context-loss recovery with CPU fallback.
- **Security & quality:** replaced `UsageView` CSV anchor with Blob download, fixed `"1 model"` singularization, converted `tests/preview.test.mjs` to strict TypeScript `tests/preview.test.ts`, and synced all plugin manifests, skills, and docs to `3.0.0`.

## 2.9.1 — 2026-12-29

### Added
- Embedded Next.js 16 + React 19 + strict TypeScript + Tailwind CSS v4 + Three.js Studio (`native/studio/web/`), linted with Oxlint (`@cloudflare/oxlint-config`) and formatted with Oxfmt, packed deterministically into `native/studio/web_bundle.zip` inside `bin/Numera-Gen.exe` (zero Node.js runtime dependency).
- Task-local `PreviewHub` (`native/services/preview_events.rs`) serving bounded, sanitized SSE/polling job events (`GET /api/jobs/<id>/events`) and ephemeral magic-byte-verified preview frames (`GET /api/previews/<uuid>`), wired into `fal`/Replicate polling, ComfyUI status, and OpenAI SSE partial images.
- `docs/testing/provider-preview-coverage.json` covering all `1,669` packaged catalog routes (served at `GET /api/preview-coverage`) with completeness tests.
- In-Create single-click send modal (no approval checkbox), batch generation (up to 20 prompts), modality-specific modes with bounded reference/mask uploads and multi-speaker TTS rows, Three.js GLB viewer with wireframe toggle, and user-initiated Web Audio `AnalyserNode` waveform canvas.
- Fast `gflow-cli` release check (`native/services/gflow_release.rs`) with 5-minute TTL + ETag caching and allowlisted browser sign-in (`chrome|edge|firefox|chromium`).
- Static SVG validator (`native/media/svg.rs`), Ogg/Opus RFC 7845 checks, and Gemini multi-speaker TTS / Lyria 4 `thought_signature` / Alibaba `opus` support (`native/router/wire/audio_ext.rs`).

### Changed
- Merged PRs `#46`–`#54` into `main` and deleted all merged branches locally and remotely.
- Bumped Rust toolchain to `1.101.0` and updated `rmcp` (`3.17.1`), `hyper-util` (`0.1.23`), `reqwest` (`0.13.6`), `tokio` (`1.55.1`), `thiserror` (`2.0.27`), and `tower-http` (`0.7.1`); removed unused `multer` and moved `maud` to `[dev-dependencies]`.
- Tight-cropped `docs/assets/logo-hero.png`, `docs/assets/logo.png`, and 7-size `docs/assets/logo.ico`; set README hero logo width to `280`.
- Added `OnceLock`-cached static provider metadata in `native/studio/api_providers.rs`, synced all 15 multi-harness plugin manifests and skills to `2.9.1`, and refreshed `docs/testing/tooling-assertion-review.json`.

### Fixed
- `api_connections_save` now maps `upsert`/`delete` cleanly, auto-populates default executable models when omitted, and runs 2-step `managed::change` review-then-commit.
- `api_handoff` and Studio Handoff view now pass the required `profile` parameter for all five consumer profiles.
- `api_library_delete` now reuses `output::delete_owned_output` so both the SQLite row and the disk file under `outputDir` are deleted cleanly.
- Fixed lightbox zoom/pan sizing and pointer capture, unclipped `"Provider default"` selects, and combobox provider icons across Create and Connections.

## 2.9.0 — 2026-12-29

### Added
- In-dropdown searchable Combobox pickers (`native/studio/client/pickers.ts`) for Create's Connection and Model selectors with keyboard navigation, empty/clear states, and zero-match submit blocking.
- Self-contained `native/studio/client/interactions.ts` extracted from `studio.ts` so every Studio TypeScript module stays well below the 800-line ceiling.
- `ETag` and `Cache-Control: private, max-age=3600, immutable` headers with `304 Not Modified` responses for `studio.css`, `studio.js`, and `logo.png`.
- Non-blocking `gflow_cache` (60s TTL + background warm-up), pure-PATH `find_on_path`, bounded subprocess timeouts, `Latest release` / `Update status` display, and `data-busy-label` feedback for Google Flow (`gflow-cli v0.124.0`).
- `fal` exact-integer float normalization (`native/services/media_request.rs`), `PromptRule` (`venice-upscale` hides main prompt), `max_output_count` (`fireworks: 1`, `venice: 4`), `DiscoveryPage` truncation metadata, and generated `docs/testing/route-coverage-report.json` (`45` providers, `1,669` routes).

### Changed
- Tokio worker threads increased to `4`; `initConnectionMonitor` tolerates page unloads and waits for 2 consecutive failures before flagging offline, stopping false `"Connecting..."` flashes during provider clicks.
- Managed `config/router.json` accepts `auth.type == "none"` strictly for `flow` (`engine: "gflow"`).
- Replicate builders split `veo-3.1-fast` vs `veo-3.1` and cover `flux-kontext-pro`/`max`, `ideogram-4-5/4-6-precise-edit`, `restore-image`, `hunyuan-3d-3.6`, `kling-v3-motion-control`, and `kling-v4.5-preview` frame ordering.
- Alibaba `qwen-speech` nests `text`, `voice`, `format`, `sample_rate`, `rate` (`0.5..=2.0`), and `bit_rate` inside `"input"` with `opus` sample-rate validation; direct Gemini Lyria supports inline refs and `output_format`.
- `usage::estimate_cost` drops `.clamp(1, 16)`, `lookup_catalog_model_for` removes cross-provider `find_any` fallback, and hard budget caps block unknown-cost models when enforced.
- `native/files/output.rs` strips Windows `\\?\` prefixes on creation; `native/jobs/store.rs` preserves tri-state `icon_url`; custom HTTPS icons add `referrerpolicy="no-referrer"` and `data-fallback-src`.
- `#create-compose-form` uses `novalidate` for inline empty-prompt feedback, TTS routes display a voice-direction placeholder, and `.github/actions/native-bootstrap/action.yml` excludes `!target/llvm-cov-target/**` from Cargo cache archives.
- Updated `async-compression` (`0.4.56`), `bitflags` (`2.13.3`), `compression-codecs` (`0.4.51`), and `pxfm` (`0.2.5`).

## 2.8.0 — 2026-12-28

### Added
- Modality-aware Create workspace with dedicated Speech / TTS controls (30 Gemini prebuilt voices, OpenAI voices, language selector including `fa-IR`, speed, audio format, and delivery instructions), hiding image dimensions, masks, and uploads on pure text-to-audio routes.
- Searchable Connection (displaying serving provider names) and Model dropdowns in Create across all configured models.
- Paginated `/models` discovery (`pageSize=1000`, `nextPageToken`, `cursor`) with live search and explicit hidden-model count in Import from `/models`.
- Per-model Replicate prediction request builders (`native/router/wire/replicate.rs`) preserving ordered `images` (`prunaai/p-image-edit*`), `input_image` (`flux-kontext-apps/{text-removal,restore-image}`), `prompt` XOR `image` (`tencent/hunyuan-3d-3.6`), `start_image`/`end_image` (`kwaivgi/kling-v4.5-preview`), and Veo 3.1 frame/reference roles.
- Provider-scoped catalog cost lookup (`lookup_catalog_model_for`) and multi-output scaling (`n`, `num_images`, `variants`, `batchSize`, `n_samples`, `num_outputs`) in `usage::estimate_cost`.

### Changed
- Raised the effective per-connection model cap consistently to `1,000` across `config.schema.json`, `native/config/media.rs`, `native/studio/forms.rs`, and `native/studio/actions_ext.rs` with explicit overflow errors.
- Updated `gflow-cli` integration wording and alias validation to `0.124.0`, retiring silent `veo-3.1-fast` remapping in favor of explicit `veo-lite`, validating `image-to-video` frame roles and max 2 frames offline, and draining child stdout/stderr pipes to EOF while retaining at most `1 MiB`.
- Updated Create layout width (`clamp(360px, 31vw, 520px)`), compact rail scrolling/floating tooltips, independent mobile navigation drawer (`<=820px`), `fieldset`/`legend` pill groups, `4K` preview cap, `rem` root scaling, button contrast, reduced-motion coverage, `.conn-title` alignment, and base-prefixed error page links.
- Refactored `native/studio/client/studio.ts` cleanly below 800 lines while passing `oxfmt`, `tsc --noEmit`, `oxlint` (232 rules), and bundle checks.

### Fixed
- Eliminated duplicate `name="p.*"` fields in `native/studio/compose_controls.rs` using strict single-emission tracking verified across every catalog model.
- Fixed `deep-image` path (`openai/images/generations`), Fireworks `n > 1` rejection, Ideogram `4.0` edit rejection and `4.6` quality enum (`very_low|low|medium|high`) plus mask/reference/size rules, direct Gemini Lyria rejection of `seed`/`negative_prompt`, Together required voice validation, and Qwen `SpeechSynthesizer` routing with explicit voice checks on `cosyvoice-v3.5-*`.
- Preserved immutable historical receipt `provider` (including `"generic"`) and explicit `icon_url` (including `null`) across Usage reports and Studio badges.
- Updated Setup to explain local session auth for Google Flow (`gflow-cli`) and show an honest notice instead of a broken submit trap on discovery-only providers.
- Fixed inline empty-prompt validation in Create and aligned packaged route counts (`1,669` routes across `43` providers) across documentation.

## 2.7.0 — 2026-12-27

### Added
- Embedded four local variable WOFF2 fonts (`Inter`, `Vazirmatn`, `Instrument Sans`, `JetBrains Mono`) in `native/studio/font.css` with separate SIL OFL 1.1 notices and SHA-256 provenance under `docs/licenses/fonts/`.
- Collapsible desktop sidebar (`240px` expanded, `64px` collapsed) with `localStorage` persistence, hover/focus tooltips, `60px` sticky header, `360px` Create controls column, `dir="auto"` prompts and negative prompts, and coarse-pointer `44px`/`16px` input sizing.
- Neutral `generic.svg` fallback icon, paired `midjourney-dark.svg` / `midjourney-light.svg` SVGs, machine-readable `native/studio/provider_icons/manifest.json` (51 assets), `docs/PROVIDER-ICONS.md`, strict filename/extension icon serving with `ETag` and `?v=<sha8>` cache busting.
- `native/router/brand.rs` serving-provider resolver persisting `provider` and validated `icon_url` on receipts and distinguishing the serving gateway from the upstream model developer across Dashboard, Providers, Connections, Create, Library, Jobs, Usage, and Balances.
- `Select all` / `Clear all` controls with live selected count in Studio connection setup, plus a `Go back` / `Connections` / `Providers` / `Jobs & Logs` error recovery view.
- `vertex-imagen` (`:predict`), Replicate non-image prediction dispatch (`video`, `audio`, `3d`), strict `gflow-cli 0.123.0` model/aspect/duration/resolution validation with `i2i`/`i2v` RAII reference temp files, and `native/router/wire/tests_catalog_matrix.rs`.

### Changed
- New connections now check all available executable models by default, and the per-connection model cap is raised from `100` to `1,000`.
- `catalog.rs` now uses an explicit fail-closed `engine_supports_mode` registry instead of defaulting unknown engines to `"api"`.
- `qwen-speech` now sends Alibaba Model Studio's nested `input` payload and parses `output.audio.url` / base64 without forwarding credentials.
- `ideogram` maps version slugs through an explicit endpoint allowlist instead of hardcoding `ideogram-4-6`.
- Retired direct Google Developer API Imagen/Veo rows, Vertex Veo 2.0/3.0 rows, and deprecated Together serverless FLUX rows are marked `"offline"` with shutdown notes; Qwen realtime/omni, Suno gateway, specialized Replicate multi-input, DeepInfra `Bria/*` edit, and `luma/photon-flash-1` rows are corrected.
- `audio_ext.rs` wraps raw PCM in WAV only for explicit `audio/pcm` or `audio/l16` MIME types and rejects unencoded non-audio bytes.
- Hardened `gflow` subprocess execution with concurrent bounded pipe draining, `CancellationToken` checks, pre-read output size limits, and redacted error text.

### Fixed
- Fixed invisible Midjourney mark in Dark mode (`midjourney.svg` inner `fill="#f8fafc"` conflict).
- Fixed unknown providers falling back to the OpenAI logo in `icons::canonical_id` and `router::usage::infer_provider`.
- Fixed new connection setup rejecting default submissions with `invalid_configuration` (`Choose between 1 and 100 models`).

## 2.6.0 - 2026-12-27

- Expanded the packaged model catalog from `1,167` to **`1,664` unique `(provider, id)` routes** across 20 providers (`studio_extended.jsonl` + `openrouter.jsonl`), keeping every catalog file below 800 lines with zero duplicates.
- Added `native/router/wire/audio_ext.rs` with `gemini-speech` (44-byte RIFF `WAVE` header wrapping Gemini's 24 kHz 16-bit LE mono PCM), `gemini-music` (Lyria on Gemini API and Vertex AI), `openai-audio` (Chat Completions `modalities: ["text","audio"]` for `gpt-audio-1.5`, `gpt-audio`, `gpt-audio-mini`, `gpt-4o-audio-preview`, `gpt-4o-mini-audio-preview`), `together-speech`, `qwen-speech`, `eleven-sfx`, and `eleven-music`, plus direct Google Developer API `veo` (`:predictLongRunning`). Marked legacy OpenAI `tts-1`, `tts-1-hd`, and `gpt-4o-mini-tts` with their `2027-01-06` shutdown note.
- Installed and verified `gflow-cli` `0.123.0` via `uv` and wired `engine == "gflow"` end-to-end (`wire/mod.rs`, `router/plan.rs`, `services/gflow.rs`, `services/provider.rs`) using explicit argv, bounded timeouts, temp-file cleanup, and `setup_required`/`auth_required` error mapping.
- Updated the README hero with tightly cropped `docs/assets/logo-hero.png` above `<h1 align="center">Numera Gen MCP</h1>` (matching `Numera-Downloader` while leaving signed `docs/assets/logo.png` untouched).
- Added crisp white rounded tiles in Dark mode for true transparent dark-glyph provider icons (`Midjourney`, `Pika`, `fal`, `Qwen`, `DeepInfra`, `Udio`), disabled the destructive `invert(1)` filter on Midjourney, and added dark slate tiles in Light mode for `Pollinations` and `Surplus`.
- Fixed flexbox overflow on `.provider-card`, `.provider-card-head`, `.provider-card-id`, `.modelhead`, `.table-wrap td`, `.facts dd`, `.endpoint-row`, and `.tile-meta`.
- Precomputed lowercase catalog search keys and reused `list_outputs_enriched` paths in Library rendering to avoid per-tile SQLite locks.
- Closed all `v2.5.0` QA findings (`V25-001`–`V25-008`): preserved `/provider-icon/*` immutable `Cache-Control`, enforced `[hidden] { display: none !important; }`, removed duplicate sidebar CSS rules and tightened `1280×800` fit, shortened theme sweep from `520ms` to `220ms`, added nested `effective`/`route`/`requested_model` receipt metadata fallback and UNC prefix stripping in `/jobs`, mapped `unknown` route checks to `configured`, added clickable `/handoff` profile tabs, and rendered literal `Unlimited` on ComfyUI setup.

## 2.5.0 - 2026-12-26

- Embedded authentic official icons for all 45 catalog providers plus Cloudflare Relay (203.5 KiB total), with theme-paired Dark/Light assets for Luma and Runway and zero destructive monochrome filtering on colored marks. (Midjourney keeps the MIT `@lobehub/icons` sailboat vector because `midjourney.com` returns HTTP 403 to automated downloads.)
- Added **Relay Fast (`relay-fast`)** as provider #45 with 45 verified media models (16 image, 22 video, 7 speech), keepalive whitespace and HTTP-200 JSON error handling, and raw audio response parsing.
- Switched `civitai-red` from web cookies to official `CIVITAI_API_KEY` (`Authorization: Bearer`) and `CIVITAI_BASE_URL=https://civitai.red` with 5 real ecosystem models (`flux2/klein`, `flux1/dev`, `sdxl/base`, `pony/v6`, `illustrious/v1`), plus added pure-Markdown `skills/civitai-gen/`.
- Added `ffroliva/gflow-cli` as an optional Git submodule at `integrations/gflow-cli` with `Numera-Gen gflow status|install|update|login|models` and Studio controls on `/providers/flow`.
- Fixed Studio entry-link lockout (`Sec-Purpose: prefetch`/`HEAD` guard, `localhost` support, same-session link reuse, styled HTML 403 recovery page, and OSC-8 Ctrl+Click links in TTY output without bare root URL trap).
- Enlarged sidebar logo to `54×54`, added **Help & Support** (`/help`) with clickable GitHub repository link and 8 Donate wallet Copy buttons, added `>= 2` char live **Search providers** filtering, fixed `1:1` lightbox zoom, added MCP snippets on `/tools` and **Test** on `/models`, fixed sidebar clipping at `1280×800`, preserved redacted setup error details, and fixed all 36 findings from the 60-minute `v2.4.0` QA audit.
- Merged Dependabot PR #45 (`actions/setup-node` `6.5.0 -> 7.2.0`) and removed its remote branch.

## 2.4.0 - 2026-12-24

- Redesigned Studio for full OmniRoute v3.8.56 parity: bottom-left `v2.4.0` sidebar footer,
  `<button id="theme-toggle">` with zero link hover preview, clean `Endpoint:` and 2-column model
  cards, aligned 7-option Model Catalog sorting, and inline search/copy/non-billing **Test**
  controls on every provider model row.
- Removed the dead `Custom provider` card and `"API ready"` label; removed ComfyUI’s artificial
  resolution cap (`Unlimited`); replaced hardcoded dark icon boxes with soft theme-aware tinted
  tiles and dark-mode monochrome inversion across 44 authentic provider SVGs.
- Added encrypted `cookie` auth (`Cookie` header, prefix-normalized, zeroized on drop) for
  `Google Flow`, `Civitai.red`, `Lovart`, `Midjourney · Niji`, and `Udio`, plus 13 new media
  providers (`Recraft`, `Luma`, `MiniMax · Hailuo`, `Suno`, `Udio`, `Topaz Labs`, `Together AI`,
  `Fireworks AI`, `Nebius`, `Pollinations`, `Qwen · Wan`, `Pika`, `Vidu`).
- Added Usage & Costs time-range filters (`24h`, `7d`, `30d`, `90d`, `All`, `Custom`), daily spend
  chart, granular per-model/per-provider averages and share bars, and `CSV`/`JSON` export.
- Stripped Windows `\\?\` prefixes from every output path, joined model/connection/cost metadata
  onto Library tiles and detail views, and added confirmed `delete_output` removal.
- Eliminated tracked `.js` bundles: `build.rs` generates `$OUT_DIR/studio.js` from strict
  TypeScript (`studio.ts`) with no Node requirement; ported Spec Kit section replacement into
  Rust (`numera-task markdown-sections`).
- Added `workflow-lint.yml` (`actionlint` + `zizmor`) and expanded `dependabot.yml` to cover
  `/tooling` and `/native/studio/client`.
- Applied 3 safe Cargo patch updates (`pxfm 0.2.3`, `zune-core 0.5.6`, `zune-jpeg 0.5.19`).

## 2.3.0 - 2026-12-24

- Restored the **Blue & Purple** Studio theme (dark default + clean light mode), raised base text
  to `16px/1.55`, expanded `main` to full fluid width (`overflow-x: clip`), made the left rail,
  header, and right preview sticky during scroll, and removed `Loopback only` and `Local · Private`.
- Added strict TypeScript client interactions (`native/studio/client/studio.ts`, compiled to
  `native/studio/studio.js` via Node native type stripping, checked in CI by
  `.github/workflows/studio-client.yml` with `tsc`, `oxlint`, and `oxfmt`):
  - `godverify.com`-style directional dark↔light sweep (`rtl` Dark→Light, `ltr` Light→Dark).
  - Sidebar search, collapsible groups, and `localStorage`-persisted pinned routes.
  - Live `GET /ping` monitor flipping the header pill to pulsing amber `Connecting...`.
  - Fullscreen magnifying-glass zoom/pan `<dialog>` lightbox in Library and Create.
  - One-click Copy Path button on Library detail views.
  - Compatible provider modal and `/models` import media filter toggle.
- Rebuilt **Providers Hub (`/providers`)** and added **`/providers/<id>`** detail pages: strict
  alphabetical (A→Z) sorting, precomputed `ProviderSummary` fixing `Google Gemini` / `Vertex` to
  show true max resolution **`8K`** instead of `1K`, `+ Add OpenAI Compatible` and
  `+ Add Anthropic Compatible` dialogs with public HTTPS `Icon URL` validation, and read-only
  **`Import from /models`** discovery.
- Added pure-Rust animated **GIF Maker** (`native/media/gif.rs`, `Numera-Gen gif` CLI,
  `generate_media` `mode: "image-to-gif"`, and Studio `/library?tab=gif`) supporting multi-frame
  sequences and spritesheets with zero new crates.
- Updated catalog routes to **106 rows** (NovelAI V5 `effort`/Director controls, PixAI `tsubaki-inpaint`,
  BFL FLUX 3.1/Tools, Venice `venice-multi-edit`/`venice-bg-remove`, Niji 8, Anima LoRA) and
  added O(1) catalog lookup indices plus single-canonicalization Library rendering.
- Added `--no-browser` as an OmniRoute-compatible alias for `--no-open` in `Numera-Gen studio`,
  `Run.ps1`, and `run.sh`, and passed `usage`/`gif` subcommands straight through the launchers.
- Removed obsolete `docs/9ROUTER.md`, `examples/9router-current.json`, and
  `examples/simple-responses.env.example` (inlined the contract test fixture), scrubbed active
  docs to `2.3.0`, and preserved exact 20 unified MCP tools.

## 2.2.0 - 2026-12-23

- Redesigned Studio UI to match OmniRoute's Editions Obsidian + Copper design system (dark default
  plus cookie-backed light mode, zero `<script>` tags), adding grouped sidebar navigation,
  **Overview (`/home`)**, **Providers Hub (`/providers`)**, and **Usage & Costs (`/usage`)**.
- Embedded 33 standalone XML-validated provider brand SVG icons (`native/studio/provider_icons/` +
  `GET /provider-icon/<id>.svg`) across all Studio views, including Cloudflare Relay.
- Overhauled `Create` with smart gateway-prefix catalog lookup, modality tabs, live cost estimate
  chip, and always-visible controls (Aspect Ratio pills, Resolution/Size presets, custom W×H,
  Quality, Output Format, Output Count, Background, Seed, Negative Prompt, Video/Audio/3D/Sampling).
- Implemented **Usage, Costs, Provider Balances & Spending Caps** (`native/router/usage.rs`,
  `Numera-Gen usage`, Studio `/usage`, MCP `plan_generation` cost fields, `health_check`
  `include_usage`/`include_balance`, and `configure_connection` `set_budget`), supporting
  OpenRouter `usage.cost`, OpenAI/Gemini token pricing, baseline estimates, daily/monthly totals,
  average cost per output, read-only balances (OpenRouter `/credits`, NovelAI Anlas), and
  optional hard cap enforcement.
- Added OmniRoute-style colored ANSI TTY logging on interactive `stderr` (keeping `.log` files and
  non-TTY streams strict JSON-lines), colored startup summary line (preserving bare URL on line 1),
  and Studio `/jobs?tab=logs` viewer.
- Fixed relocated `outputs/` receipt loading via `resolve_owned_path` (strict root confinement,
  traversal rejection, SHA-256 verification preserved) and graceful missing-file cards in Library.
- Restored the pre-v2 media formats, image & video modes, and audio & 3D modes badges in
  `README.md` (16 flat-square badges total) and locked them in `tooling/tests/brand_contracts.rs`.
- Bumped all 15 plugin manifests, Hermes metadata, `Cargo.toml`, `tooling/Cargo.toml`, and docs to
  `2.2.0`.

## 2.1.0 - 2026-12-23

- Added `Install-NumeraGenCommand.ps1`, `Run.ps1`, and `run.sh` launchers registering the
  `numeragen` command (default Studio port **`22500`**, custom `--port N`, prints the one-time
  local link and auto-opens the default browser; `--no-open` disables browser launch).
- Added **Cloudflare Relay** across Studio UI (`/relay`), CLI (`Numera-Gen cloudflare-relay deploy | set-domain | check`),
  and MCP (`configure_connection` actions `deploy_cloudflare_relay`, `update_cloudflare_relay_domain`,
  and `check_cloudflare_relay`), mirroring OmniRoute's hardened Worker relay (`x-relay-auth`, nonce
  health probe, inline SSRF guard, raw multipart Service Worker upload) **plus custom domain
  auto-binding (`PUT /accounts/{account_id}/workers/domains` with automatic `GET /zones` lookup or
  explicit `zone_id`) and in-place domain switching**, fixing OmniRoute's `workers.dev`-only
  limitation. API tokens are never saved or logged.
- Extended `schemas/config.schema.json`, `native/config/validate.rs`,
  `native/config/credentials.rs`, and `native/http/api.rs` for `proxy.type = "cloudflare-relay"`
  with `secretEnv`, `secretFile`, and `secretDpapiFile` support.
- Updated dependencies: `thiserror` `2.0.21` -> `2.0.24`, `uuid` `1.29.3` -> `1.30.0`.
- Bumped all 15 plugin manifests, `.hermes-plugin/plugin.yaml`, and `skills/numera-gen/SKILL.md` to
  `2.1.0`.
- Removed `THIRD_PARTY_NOTICES.md` from the repository and `v2.1.0` distribution packages
  (historical `0.2.0` bootstrap verification remains intact).
- Rewrote `README.md` and refreshed `docs/STUDIO.md`, `docs/LINUX.md`, `docs/WINDOWS-WSL.md`, and
  `docs/CONFIGURATION.md` for `2.1.0`.

## 2.0.0 - 2026-12-23

Version 2.0.0 turns Numera Gen MCP into a pure-Rust media-generation router, loopback web studio,
JSON CLI, and MCP server unified in one binary (`bin/Numera-Gen.exe` on Windows, `bin/Numera-Gen`
on Linux).

### Media router and parity surfaces

- Added 32 packaged provider profiles (`native/router/catalog/`) covering image, video, audio,
  soundtrack, and 3D generation without a chatbot catalog (including NovelAI V5, fal, Kling 4.5
  Preview, Higgsfield Cinema Studio 4.0, OpenAI, Surplus Intelligence, DeepInfra, OpenRouter,
  Meta Muse, ComfyUI, Google Gemini/Vertex, Hugging Face, PixAI Tsubaki.3, Venice, Uncensored.com,
  Civitai, Adobe Firefly, Black Forest Labs, xAI/Grok, Meshy, Tripo, Ideogram, ElevenLabs,
  Stability AI, Replicate, Runway, and manual dispositions for Flow, Civitai.red, Lovart, and Niji).
- Preserved route-specific resolution limits (for example, Google Nano Banana up to `8K` vs Venice
  up to `4K`) and separated free read-only probes (`check_route`) from single-use cost-confirmed
  tests (`confirm_test`).
- Added loopback-only English web studio (`Numera-Gen studio`) rendered server-side in Rust (`maud`
  + `multer`) with one-time session URLs, Host/Origin/CSRF checks, CSP `form-action`, bounded
  multipart uploads, inline errors, camera/lighting controls, and SHA-256-verified downloads.
- Added `Numera-Gen call TOOL` for CLI/MCP parity across all **20 tools** (adding
  `router_catalog`, `plan_generation`, `configure_connection`, `check_route`, `confirm_test`,
  `cleanup_storage`, and `plan_handoff`), plus bounded automatic scratch cleanup.
- Ported two OmniRoute MIT units (`fal` endpoint normalization and proxy family detection) with
  full third-party notices preserved alongside `GPL-3.0-or-later`.
- Added managed versioned configuration (`config/router.json`) replacing the editable `.env` model
  files while preserving legacy import paths.

### Integrations, security, and delivery

- Added five offline consumer handoff profiles (`comic-builder`, `comic-colorizer`,
  `revayat-comic`, `revayat-novel`, `revayat-scientific`) with binary grayscale pixel-diff checks.
- Added optional ComfyUI custom node (`integrations/comfyui/`) invoking `Numera-Gen call TOOL`
  without a shell, preserving tensor batches, and blocking recursive routing into ComfyUI.
- Expanded optional skill manifests to match multi-harness layouts (`.claude-plugin`,
  `.cursor-plugin`, `.codex-plugin`, `.agents/plugins/marketplace.json`, `.antigravity-plugin`,
  `.copilot-plugin`, `.github/plugin/marketplace.json`, `.devin-plugin`, `.kimi-plugin`,
  `.muse-plugin`, `gemini-extension.json`, and `plugin.json`).
- Fixed Windows ACL pointer handling in `native/devtools/private_files_windows.rs` (typed
  `AccessAllowedAce` + `ptr::addr_of_mut!`), removed unused `sha2` from `tooling/Cargo.toml`, and
  verified single-pass connection selection optimization (`native/config/route.rs`, 28.74% faster
  on synthetic benchmark).
- Enabled non-skipped Gitleaks push scans, GitHub Pages live coverage badge deployment
  (`badges/coverage.json`), and build provenance attestation on signed release archives.
- Upgraded pinned dependencies (`rmcp 3.17.0`, `hyper 1.13.1`, `hyper-util 0.1.22`,
  `rusqlite 0.44.0`, `tokio 1.55.0`, `zip 9.10.1`, `url 2.5.9`, `uuid 1.29.3`, `regex 1.13.2`,
  `serde 1.0.230`, `serde_json 1.0.157`, `jiff 1.1.1`, `icu_collator 2.4.1`, `icu_locale 2.4.1`,
  `ryu-js 1.0.4`, `libc 0.2.192`, `maud 0.28.0`, `multer 3.1.0`, `symphonia 0.6.1`).

## 1.0.0 - 2026-11-21

Version 1.0.0 hardens network, credential, storage and parser boundaries, cuts runtime dependencies,
and expands MCP and media support across all four native targets (Windows x64/ARM64, Linux x64/ARM64).

### Security and isolation

- `js_json::parse()` enforces a 16384-level nesting ceiling, and `serde_json` no longer enables
  `unbounded_depth`, bounding deeply nested JSON payloads while keeping iterative 8192-deep parity.
- Asset fetching blocks IPv4-compatible, NAT64 (`64:ff9b::/96`, `64:ff9b:1::/48`), 6to4 (`2002::/16`),
  RFC 5737/7535/9637 documentation, site-local (`fec0::/10`), and discard (`100::/64`) ranges,
  rejects HTTPS-to-HTTP downgrades and percent-encoded path traversal in `assetAllowances` and
  `operation_url`, pins all validated DNS addresses with `.resolve_to_addrs()`, and honors the
  configured download timeout.
- `provider_options` now merges through a shared allowlist check so callers cannot overwrite
  `store: false`, `provider.allow_fallbacks: false`, `tools`, `tool_choice`, `responseModalities`,
  `imageConfig`, `model`, `input`, `prompt`, or `input_references`.
- `PinnedConnection` resolves `proxy.secretEnv` fail-closed from the injected `EnvironmentSource`,
  zeroizes header and proxy secrets on drop, and stops reading `std::env::var` in `http::api`.
- Structured log redaction now scrubs `Key <token>`, `Basic <token>`, `x-api-key` /
  `x-goog-api-key` / `authorization` / `proxy-authorization` header values, and `data:*;base64,...`
  payloads. Windows directories, logs, config writes and SQLite files use owner-only protected DACLs.
- MCP stdio transport reclaims dropped in-flight argument payloads on `CancelledNotification` and
  post-completion so large base64 requests do not stay pinned in memory.

### Reliability and performance

- Active generation and media slots use an RAII `ActiveGuard` and release with the exact `Receipt`
  on every exit path. Wait loops terminate cleanly on `outcome_unknown` and error growth instead of
  spinning.
- SQLite `Store::update()` enforces `changed == 1` with `AND lease > ?`, `save_continuation()`
  runs inside a fenced `BEGIN IMMEDIATE` transaction, `migration::open()` enables
  `PRAGMA foreign_keys = ON` and re-checks schema columns inside the write transaction, and a partial
  index `requests_reserved` accelerates admission checks.
- `generate_image` and `edit_image` on `fal-queue` validate through the editing request contract and
  reject untranslated fields (`mask_mode`, `preserve_subject`, `preserve_style`).
- SSE streaming uses an O(N) scan cursor, enforces strict UTF-8 decoding, keeps the last non-empty
  `event:` header, preserves Gemini `promptFeedback` and `usageMetadata`, and handles case-insensitive
  MIME types and empty-body `HEAD`/`204`/`205` responses.
- `health_check` skips `GET /models` on direct `fal-queue` endpoints and reports the compile-time
  `rustc` version from `build.rs`. `fal::outputs()` accepts `"model_urls": null`, and
  `gateway_cancel()` requires a non-null `"error"` message before treating 404 as not found.
- HTTP clients are pooled across requests (keyed by proxy configuration), polling uses exponential
  backoff (`250ms..2000ms`), schema validation compiles once via `OnceLock`, and `ConfigReload`
  prunes unused snapshots after reloads.
- Runtime UTC formatting and SHA-256 hashing now use `jiff 1.0.1` (UTC offset only) and
  `ring::digest::SHA256`, removing `chrono` and direct `sha2` from runtime library dependencies.

### Features

- Added `list_jobs` (13th MCP tool) returning paginated redacted job summaries without exposing
  prompts or credentials, plus `wait: false` async handling for `openai-responses` and
  `gemini-interactions` (preserving `store: false`).
- Added MCP `notifications/progress` emission during long-running polling when the client supplies
  a `progressToken`.
- Added built-in `fal-ai/mmaudio-v2` support for `video-to-audio` and `video-to-video` (11 media
  modes total).
- Expanded media inspection: muxed MP4 (`vide` + optional `soun` `mp4a`/`Opus` tracks),
  `WAV WAVE_FORMAT_EXTENSIBLE` (`0xFFFE` PCM/IEEE-float GUIDs), safe Khronos `GLB` material/texture
  extensions, and header-only AVC/HEVC NAL units.
- Added opt-in `modelOverrides.<id>.falContract` so users can register custom `fal.ai` endpoints
  with strict parameter allowlists without weakening built-in endpoint contracts.

## 0.5.0 - 2026-11-18

One `.env` can now configure two providers. Beside the main `API_ENDPOINT`/`API_KEY`/`MODEL_n_*`
section, an optional fal section uses `FAL_API_ENDPOINT`, `FAL_API_KEY` and `FAL_MODEL_n_*` (same
fields as `MODEL_n_*`) and becomes a second connection named `fal` with fal's `Key` authentication and
queue adapter. Either section may be empty, not both; with fal alone, `fal` is the default connection.
`EDIT_*` and `ORCHESTRATION_MODEL` stay main-section settings. `.env.example` now carries both
sections, and `fal.env.example` is removed: its eleven endpoints live on as `FAL_MODEL_1..11_*`.

A tool call without `connection` is routed to the connection that lists the requested model ID, for
`generate_image`, `edit_image`, `generate_media` and `get_model_capabilities`. An ID listed on both
connections, or on neither when two are configured, is refused with `invalid_input` before any
request is stored or sent. An explicit `connection` and every single-connection setup behave as
before. Older files that set `PROFILE=fal` on the main keys still load as connection `default`;
combining `PROFILE=fal` with `FAL_*` keys is rejected.

Upgrade note: jobs created while fal was configured through the old single-section layout are stored
under connection `default`. After switching to the merged file they no longer match that connection, so
`get_job` refuses to poll them instead of resubmitting. Finish or collect those jobs first, or point
`NUMERA_CONFIG` at the old file while recovering them.

Media waiters keep the credentials they submitted with for every status poll, a recovered original
clears only its own earlier download error, and a Hunyuan3D `usdz` sidecar no longer discards the
verified GLB. Source builds now pin Rust 1.100.0.

## 0.4.0 - 2026-11-16

macOS support is removed. Hosted macOS runners kept failing on capacity, so releases, CI,
signing and setup docs now cover Windows and Linux on x64 and ARM64 only (four native targets plus
coverage). The macOS runtime signer and Mach-O signature checks are gone; historical macOS evidence
and the 0.2.0/0.3.0 macOS archives stay untouched. `docs/LINUX-MACOS.md` is now `docs/LINUX.md`.

Windows MSVC builds embed the approved logo as the executable's own icon (`docs/assets/logo.ico`,
seven PNG sizes from the logo, compiled into a `.res` by `build.rs` without extra dependencies).
Linux distributes a bare executable in an archive, which has no file-icon slot; it gains the logo
icon only once an AppImage/deb package exists. Manual CI jobs now post a pending
commit status when they start, so every qualification job shows beside its exact commit.
Dependencies move to RMCP 3.10.0, rusqlite 0.42.0 (bundled SQLite 3.54.1) and ZIP 9.5.1; the RMCP
`LICENSE` bytes are unchanged and the notices record the new crate checksum and source revision.

`generate_image` and `edit_image` now route through the typed fal media path when the selected
connection uses the `fal-queue` adapter, so the fal profile works through the legacy image tools
instead of only through `generate_media`. Arguments the fal endpoints do not take (`size`,
`quality`, `background`, `aspect_ratio`, `mask`, `edit_region`, `upscale`, `target_language`,
`frame_count`, `frame_duration_ms`) reject before submission and point at `provider_options`;
`image_size`, `output_format`, `seed`, `negative_prompt`, `count` and `provider_options` map onto
endpoint parameters. References keep their existing `output_id`, `path`, `url` and `data_url` forms.
Hunyuan3D returns OBJ and FBX variants beside its GLB. Those variants previously failed the GLB-only
structural validator and downgraded an otherwise complete receipt to partial, so only GLB is decoded
and non-GLB variants are recorded without conversion.
A 4xx on the submission itself is now recorded as terminal, which releases the admission
reservation instead of holding it for the life of the connection. A 4xx while an upstream handle
exists is only a failed read of a live, possibly paid job, so it stays recoverable through `get_job`
and keeps its reservation.
The `--logo` argument writes the embedded PNG to standard output. Referencing only its length let
the linker discard roughly one megabyte of image data, so the bytes are now genuinely retained;
verified present in the built Windows binaries.
The image request schema listed `svg` as an accepted `output_format` although no route decodes SVG
and the request validator rejects it, so a client could pass schema validation and then fail after
a paid request. The enum now matches the validator. README and compatibility claims about image
formats were corrected to match the accepted set.
This section also covers the unreleased GIF output acceptance committed before it: animated GIF
bytes, MIME and extension pass the media guards while multi-frame APNG and animated WebP still
reject, `frame_count` and `frame_duration_ms` reach only routes that declare them, and an `.env`
numbered slot with neither id nor name is treated as a template placeholder rather than a model.
That earlier commit also added `gif` to the config schema's model-default enum, which the immutable
oracle contradicts: `tests/fixtures/oracle/*/config.json` carries a case named
`invalid-compact-invalid_format` asserting a `gif` model default rejects as `invalid_configuration`,
and the frozen ledger binds the same expectation to `config_acceptance.rs` and `js_schema.rs`. Those
fixtures are hash-bound to baseline `fc7da25` through `provenance.json`, and `fixtures.rs` permits
only checkout path relocation, so the oracle was not edited. The config-level enum entry was removed
again and gif is accepted only as a per-request `output_format`, which no frozen case or ledger
assertion constrains; `request.rs` is unchanged from that commit. The `js_schema.rs` case that
asserted a `gif` model default rejects was restored to its original form, reversing an earlier
attempt in this section that widened it instead.
A submission-phase 4xx and a 4xx on an existing handle are covered by `comfy_same_store_acceptance`,
which reads the reservation column directly: the first must release it, the second must retain it.
`docs/testing/current-assertion-review.json` and `tooling-assertion-review.json` were refreshed for
the four assertion sources that changed bytes, each moving from `reviewed_source_continuity` to
`reviewed_authorized_adaptation` with a rationale naming the additive control, because the previous
rationale claimed a namespace-only change that is no longer true. No oracle, ledger claim, case
aggregate or scenario count changed.
The waited 64-original media acceptance case now has its own 25s call budget inside its unchanged
35s scenario bound: durably finalizing 64 originals measured 5.5–9.5s locally, so the shared 10s
call budget flaked on the slower ARM64 Windows runner. No production code or assertion changed.
This candidate is not qualified until its own CI run and signing pass. The 0.3.0 record below
describes `7601b53` only.

## 0.3.0 - 2026-11-14

The current source adopts Numera Gen MCP and `numera-gen-mcp`, adds explicit per-model media kinds
and transformation modes, and authors fal queue orchestration for image, video, audio and 3D outputs.
The ten legacy image tools remain alongside `generate_media` and `get_media_output_info`.
All 51 original first-party Python/JavaScript/PowerShell executables are replaced by Rust;
their hashes, scenario maps and immutable expected data remain available. Native protection,
identity/custody maintenance and synthetic DPAPI fixtures replace active PowerShell callers. A small
standard-library Rust bootstrap owns substantive preparation logic; native libraries and fixed OS
commands remain permitted, with only a documented minimal pre-Rust seed.

Manual qualification runs six-target native tests, release builds, production coverage and the
execution collector on the exact selected commit. Source preparation and protected signing are
separate operations. GLB validation decodes each index accessor once and checks its maximum against
each primitive's vertex count. LLVM reporting retains the 300-second wall / 180-second output-idle
budget and unchanged coverage floors.
The current PR requires its own successful CI; earlier qualification failures are
recorded in [test results](docs/TEST-RESULTS.md). Source-authored corrections keep leaf SDK children
within outer POSIX harness containment, reject stale evidence after checkout HEAD changes, and add
read-only qualification of an exact 51-file retirement successor without deleting originals.
Current manifests select RMCP3.9.0, UUID1.29.2, flate2 1.1.11 and ZIP9.5.0. Successful hosted
[preparation42711139081](https://github.com/KiaroSama/Numera-Gen-MCP/actions/runs/42711139081)
on `370422d` returned a candidate lockfile and Rust formatting patch only, without compilation, tests
or signing inputs. Assertion parity, six-target runtime/package verification and genuine signatures
remain required for any later edit.
Reinstalling identical bytes no longer stages a redundant rollback copy of every member. Staging
flushes and virus-scans each file it writes, which dominated the Windows ARM update; a published
member already holds the previous bytes, so an identical member needs no `old-*` snapshot. Rollback
restores only members that actually changed. Verification, locking, replacement and rollback
semantics are unchanged.
Release `0.3.0` was qualified at `7601b53` by run43571048279/attempt1: all eight jobs succeeded,
with all 470 cases and 50 suites across seven contexts and 85.06165536697456% regions /
80.50018804061678% branches, above the 85/80 floors. Protected main-only signing run43592102769/
attempt1 then passed all six native targets and the signed collector using the same binaries and the
existing signer (`31ccb588…`, certificate `657dd786…`). Published archives are not notarized and
carry no public OS trust. [Verification and trust limits](docs/releases/0.3.0.md) record the archive
digests, the host practical checks and the boundaries of those results.

At the owner's request, current first-party code now uses GPL-3.0-or-later, with the complete GPLv3
text unchanged and third-party/historical grants retained. Both package minimums and the README
label now match the existing Rust1.99.1 toolchain. The refreshed installation guide targets the
actual0.3.0 archive/executable and keeps historical0.2.0 instructions separate. No old signed
archive is relabeled or repacked; 0.2.0 remains published exactly as signed.

## Native 0.2.0 - 2026-10-26

Rust replaces the production runtime while preserving ten tools, provider wire contracts, private
configuration and durable SQLite receipts/original image bytes. Six published Windows/Linux/macOS
x64/ARM64 archives need no Node, Python, Rust compiler or launcher. Direct `bridge`, optional authenticated
loopback HTTP on configurable port1969, a native menu and separate optional `numera-dev` are included.
Native Windows/macOS signatures are independently required during activation; Windows child exit codes
retain all32 bits. Comfy orchestration stays in the service layer, separate from pure wire mapping.

Exact `f253557` / run `40244894089`, attempt2, passed all sixteen jobs, all470 frozen cases/50 suites
and85.7791% region/83.3426% branch coverage. All six genuine publisher-signature positive/negative,
signed maintenance and extracted SDK checks passed. Original CI archives were published without
rebuilding/repacking; the downloaded Windows x64 Release passed pinned signatures and ten-tool readiness.
[Verification and trust limits](docs/releases/0.2.0.md) distinguish self-signed identity from public OS
trust/notarization, and actual owner-host cutover from CI/isolated readiness. Old runtime/data remain
until the owner switches the entry and verifies the real native connection.

## Historical TypeScript changes - 2026-10-05

Authoritative upstream failures/cancellation now close lifecycle capacity through fenced transitions.
Empty orphan allocations release unused journal reservations without deleting uncertain receipts.
Targeted cancellation distinguishes backend dispatch from confirmed terminal status; retained originals
and storage recovery remain independent. MCP client/server update together to2.3.1.
Real two-host stdio acceptance covers terminal states and restarts. Concurrent initial WAL setup handles
bounded database lock contention, and explicit original-job recovery can publish completed images after
local wait cancellation without another generation request.

Use the stable native TypeScript7 compiler for typecheck/build alongside the official TypeScript6
API compatibility package for type-aware ESLint. Explicit compiler paths avoid executable collisions;
normal dependency resolution and existing verification gates remain enforced.

Recovery changes passed hosted Windows/Linux/macOS validation on320f903. Renewable
writer fencing and a bounded private result journal preserve received originals for storage recovery
without paid resubmission. Output index/receipt relationships commit together, with stable publication
hash reconciliation. Directory creation handles verified competing directories safely. Scalar JSON
editing rejects excess references instead of dropping them. Persisted aspect/tier evidence drives the
same original-dimension checks in normal and recovered completion. Capability discovery exposes
sourced Flash/Pro/GPT Image limits separately from route safety ceilings and account availability.

## Previous changes - 2026-10-03

Simple private endpoint/key/model-list configuration with friendly display names, portable defaults
and adjacent-file discovery. Existing advanced settings remain supported. Linux/macOS setup docs,
macOS CI matrix and new POSIX permission/symlink/process-group assertions. Larger README logo.
Correlated tool start/completion/failure logs, immutable event/run metadata and safe diagnostic timing.
Selectable arbitrary API prefix, generic Images default and optional compact Responses profile with
separate orchestration model. Per-model output format/size/quality defaults and public root template.
Three consistent model slots with inactive placeholders and nullable provider-default settings.
Neutral public paths and setup instructions for Codex, Kiro, Cursor, Hermes, OpenCode and other MCP
clients. One authorized real Images generation verified; no all-model/editing/GUI claim.
Env configuration and validated save-without-restart model updates, with immutable active-job
snapshots and endpoint/account-bound recovery. Explicit in-image translation and rectangular native
mask editing reuse the existing edit tool; original bytes and native dimensions remain unchanged.

Explicit model-based upscale through existing reference editing, with larger-size input validation
and honest output deviations; no local resizing or automatic provider fallback.

Large Base64 image validation no longer overflows the runtime stack; byte limits and strict alphabet/
padding validation remain enforced. Native4K output was verified on one authorized gateway/model call.

Model capability discovery now separates built-in ratio suggestions, documented native dimension
presets and actual route acceptance; unknown models/custom sizes remain explicitly unknown.

## 0.1.0 - 2026-10-02

Initial local stdio image orchestration implementation with named connections, protocol-specific
adapters, capability evidence, persistent request receipts, validated owned outputs and bounded
previews. Includes PowerShell/client examples, offline contracts and packaging verification.
No npm publication or live-provider/GUI/GPU verification claimed.

Agent-visible watermark removal guidance uses the existing edit prompt and selected native mask region.
