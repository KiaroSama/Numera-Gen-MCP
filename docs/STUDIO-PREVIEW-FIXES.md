# Studio live preview fixes and verification

Follow-up PR: [#55](https://github.com/KiaroSama/Numera-Gen-MCP/pull/55), branch
`fix/studio-live-preview-lifecycle`, based on `f73d06703ec3b5a8e966d4cebc48a3eb1f0d42ed`.
PR #54 is already merged. The frontend remains the existing Next.js App Router, React and strict
TypeScript workspace at `native/studio/web`; Rust owns provider submission, credentials and jobs.
Pure Rust, a single executable and a Node-free runtime are not mandatory architectural constraints.

The first version of this PR fixed only a subset of the known problems. The follow-up implements
the outstanding code paths below instead of leaving implementation instructions as the deliverable.
Source implementation and execution evidence are separate: a source change is not proof of a
successful hosted qualification or a paid provider run.

## Implemented behavior

| Area | Result | Primary source |
| --- | --- | --- |
| Durable admission | Studio waits for the existing submission transaction to persist an intent. A task-local acknowledgement adds no second reservation, POST or retry. Preflight failures return an error instead of a phantom accepted job. The approved configuration is pinned. | `native/services/admission.rs`, `native/studio/api_create_jobs.rs` |
| Batch approval | Validate every ticket under one lock before consuming any. Report admitted request IDs and failures explicitly if execution admission partially succeeds. Duplicate submissions continue through existing durable request identity checks. | `native/studio/api_create.rs` |
| Terminal states and cancellation | Completed, partial, failed, cancelled and unknown outcomes follow persisted receipts. Cancellation stops local waiting without claiming provider cancellation or a billing refund. Reconciliation holds the store lock while publishing to avoid stale observations winning a race. | `native/studio/api_jobs.rs` |
| Events and reconnect | Sequence IDs belong to real events. Durable snapshots have no synthetic sequence. JSON reports cursor resets; bounded SSE includes a durable snapshot. EOF falls back to read-only polling. The client validates request identity, event shape, progress and MIME, aborts reads, times out stalled GETs and cleans up on navigation. | `native/services/preview_events.rs`, `native/studio/web/src/lib/api.ts` |
| Bounded previews | Bound event history, total feeds, feed age, asset age and per-job/global bytes. Inspect actual media bytes and pixel limits; enforce ownership and matching MIME. Strip expired asset references from replay. Late provider updates cannot reopen a terminal feed; durable recovery can. | `native/services/preview_events.rs` |
| OpenAI native previews | Negotiate documented raster streaming only for a verified direct destination/model/endpoint and an active Studio context. Generation, multipart edits and Responses use their respective event contracts. Incremental partial images never become final receipt outputs. Preserve explicit caller settings and background behavior. | `native/adapters/preview.rs`, `native/http/sse.rs`, `native/router/wire/transport.rs` |
| ComfyUI native previews | Open a bounded read-only WebSocket before the single prompt submission. Match the session and prompt, validate real node step counters and PNG/JPEG binary frames, close on cancellation/terminal state/deadline, and keep history authoritative for final output. Unsupported upgrades retain history polling. | `native/services/comfy_preview.rs` |
| Honest provider coverage | Schema 2 covers the full catalog and each mode. Only claims with exact source revisions, runtime wiring and fixtures retain support classification. Unknown models still get honest local status and decorative waiting effects. Queue position and provider logs never become percentages. | `docs/testing/provider-preview-coverage.json`, `docs/testing/PREVIEW-EVIDENCE.md` |
| Job recovery and outputs | Restore recent active jobs with read-only store calls. Share job/media rendering across Create, Jobs and Library. Render every output using its own MIME, including partial results. Keep errors and manual receipt/provider refresh visible. Prevent duplicate clicks and do not replay an ambiguous paid submission. | `native/studio/web/src/components/JobPreview.tsx` |
| Media lifecycle | Use original Three.js GPU waiting effects, reduced-motion/static fallback, hidden/offscreen suspension, final media download and preview-only retry. The bounded GLB loader rejects external resources, limits geometry/textures and disposes resources. Actual audio waveforms are decoded on user request and expose seek controls. | `native/studio/web/src/components/MediaPreview.tsx`, `GlbViewer.tsx`, `GpuPlaceholder.tsx` |
| Build and browser gates | Pin pnpm, preserve a frozen lock, make the export reproducible and compare it with the committed archive without overwriting that archive first. Add unit and Chromium production-export tests. Native qualification also runs a separate browser smoke against its actual Rust binary and CSP. | `native/studio/web/package.json`, `.github/workflows/studio-client.yml`, `.github/workflows/ci.yml` |

Local image-to-GIF remains available through the existing Library GIF Maker. It is a synchronous local
conversion with its own result contract, so the generic provider-job planner routes that use case
to GIF Maker before approval instead of promising a nonexistent persisted asynchronous job.

## Regression evidence

The added Rust fixtures exercise incremental SSE with one-byte chunks, named image-edit events,
final/partial separation, exact capability gating, real local WebSocket upgrade and correlation,
invalid media, feed bounds and eviction, terminal races, atomic batch validation and durable admission.
The admission HTTP fixture holds the mock provider's final response while asserting that acceptance
already has a stored receipt, and checks that reuse of the same request identity makes one POST.

Frontend tests exercise identity and runtime schema validation, sequence recovery, terminal snapshots,
bounded EOF fallback, stalled/aborted subscriptions, mixed output MIME, external-resource GLB rejection
and bounded media reads. Browser fixtures serve the packed production export under the production
script policy and use only synthetic local media and local API responses. They are not paid-provider
or real-account tests. The separate native suite requires `NUMERA_STUDIO_BINARY`; absence is an error,
not a skipped passing test.

The follow-up was checked locally with the frozen pnpm install, TypeScript, Oxlint, Oxfmt,
all 9 unit tests, the production Next build, a second deterministic archive verification,
and all 6 Chromium browser tests. The browser cases include successful silent-WAV decoding
and seeking, and a self-contained triangle GLB with working wireframe controls. Rust formatting
and diff whitespace checks passed. Rust compilation, native tests, Clippy, coverage and the
real-Rust browser smoke remain subject to hosted qualification of the final PR commit.

## Verification commands

In `native/studio/web`, run these existing package scripts with the pinned package manager:

1. `pnpm install --frozen-lockfile`
2. `pnpm run fmt:check`
3. `pnpm run typecheck`
4. `pnpm run lint`
5. `pnpm run test`
6. `pnpm run build:verify`
7. `pnpm exec playwright install chromium`
8. `pnpm run test:e2e`

When intentionally updating frontend source, `pnpm run build` regenerates `native/studio/web_bundle.zip`;
review and commit that archive with its sources, then run `build:verify` against a second clean export.
`PLAYWRIGHT_CHROMIUM_EXECUTABLE` may point to an installed Chromium for local tests. CI installs the
browser version selected by the locked Playwright release.

Native compilation and qualification follow the repository's existing hosted workflow. Dispatch
`CI` / `ci.yml` on **this branch** with `operation=qualify`. The workflow retains all native targets,
strict Clippy/format checks, full suite discovery, SDK execution and the unchanged coverage floors.
Its Linux x64 job checks frontend parity and runs `test:e2e:native` with the just-built executable.
It does not enable signing or publication on this branch.

For an authenticated GitHub CLI, the exact dispatch is:

`gh workflow run ci.yml --repo KiaroSama/Numera-Gen-MCP --ref fix/studio-live-preview-lifecycle --field operation=qualify`

Use `gh pr checks 55 --repo KiaroSama/Numera-Gen-MCP` for automatic PR checks and inspect the
manually dispatched qualification run separately. Confirm the run's source SHA matches the final PR
head. An older successful run on `main` does not qualify these changes. Keep the PR in draft until
the final required checks have actually passed.

## Provider and deployment limits

- Capability classification is conditional on the recorded endpoint, mode and transport. It does not
  mean every account, gateway or remote provider was exercised. Unverified routes are `unknown`.
- No paid provider requests are required for the regression suites. Do not add a paid replay to
  repair a preview connection, response timeout, cancellation or incomplete final output.
- The current Next static export is retained as a working deployment choice. No second frontend,
  independent job store, browser provider credential or competing submission path is introduced.
- See `docs/testing/PREVIEW-EVIDENCE.md` for pinned primary sources and
  `docs/licenses/THIRD-PARTY-NOTICES.md` for dependency and original-effect attribution.
