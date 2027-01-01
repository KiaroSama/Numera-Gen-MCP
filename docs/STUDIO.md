# Local Web Studio

`Numera-Gen studio` serves a loopback-only English workspace straight from the native Rust binary.
It binds to `127.0.0.1` only (default port **`22500`**), needs no Node runtime or CDN, and makes
zero outbound provider requests when pages load.

## Starting the studio

```pwsh
# Windows (after running Install-NumeraGenCommand.ps1)
numeragen
numeragen --no-browser
numeragen --port 21500
```

```sh
# Linux
./run.sh --no-browser
```

Direct binary command:

```text
Numera-Gen studio [--port PORT] [--open | --no-open | --no-browser] [--config ABSOLUTE_PATH]
```

Always pass `--no-browser` when you want Studio to print its one-time entry URL without opening a
system browser window.

## Security controls

- Loopback listener (`127.0.0.1`) with strict `Host` and `Origin` checks.
- Random per-session cookie plus a CSRF token on every state-changing `POST` and `DELETE`.
  Job detail `GET` is read-only; use the protected `POST api/jobs/{id}/refresh` to check a provider.
  Writes reject conflicting security headers and require the exact requested loopback origin.
- Content Security Policy (`script-src 'self'; connect-src 'self'; img-src 'self' https: data: blob:; media-src 'self' blob:`)
  with `form-action 'self'`. The frontend is a static-exported Next.js 16 + React 19 + TypeScript
  app (`native/studio/web/`), linted with Oxlint (`@cloudflare/oxlint-config`) and formatted with
  Oxfmt, packed deterministically into `native/studio/web_bundle.zip` with externalized `defer`
  scripts and embedded straight into `bin/Numera-Gen.exe`.
- Theme toggle and action controls are `<button>` or `<form><button>` elements with no link hover
  previews or underlines.
- Saved provider keys and browser session Cookies stay encrypted locally and are redacted from
  logs, receipts, and tool responses.
- Downloads verify SHA-256 against the saved job receipt before serving bytes.

## `3.0.0` Next.js workspace and live generation previews

The follow-up in [PR #55](https://github.com/KiaroSama/Numera-Gen-MCP/pull/55) keeps this workspace and
adds receipt-based recovery after navigation, all partial/final output slots, per-output MIME routing,
bounded GPU/media lifetimes, and honest provider-specific previews. Approval is acknowledged only
after a durable job exists; cancellation remains a request until the receipt confirms its result.
Use **Reload receipt** for a local read and **Check provider** for an explicit upstream status check.
An interrupted submission is reconciled by its existing request ID, never automatically submitted
again. The synchronous local GIF Maker stays in Library.

Native OpenAI image and ComfyUI preview support is conditional on documented endpoints and transports.
Other routes show clearly labeled decorative feedback unless the coverage evidence confirms a real
preview contract. See [the implementation and verification record](STUDIO-PREVIEW-FIXES.md) and
[pinned provider evidence](testing/PREVIEW-EVIDENCE.md). A coverage row is not a live-account test.

- **Embedded Next.js 16 + TypeScript UI:** runs straight out of `web_bundle.zip` inside the signed
  Rust binary with zero Node.js runtime dependency, `ETag` + `304 Not Modified` caching on
  `_next/static/` chunks, Dark/Light theme cookies, collapsible sidebar rail, and a pinned
  bottom-left `Numera Gen` / `v3.1.0` footer in the expanded sidebar. Pin frequently used pages
  above the navigation groups. The compact preference and pins use local storage when available.
  Mobile and desktop keep independent filters and closed groups during a session. Escape closes
  the mobile menu and returns focus to its button.
- **Models and Create:** Use opens a matching enabled connection and carries the mode, tab and
  model ID into Create. If that ID is unavailable, select a replacement explicitly. Search spans
  the available catalog pages for the selected provider and mode. Use arrows and Enter to pick,
  or Escape to cancel. An empty result cannot submit the surrounding form. Multiline negative
  prompts appear for models advertising a supported string parameter. Split batches containing
  more than 20 non-empty lines before review.
- **Typography:** Studio loads Inter for the interface, Instrument Sans for headings, Vazirmatn
  for Persian text and JetBrains Mono for code from the embedded font stylesheet. Prompt fields
  use automatic text direction and scale with the browser's default font size.
- **In-Create modal, batch mode, and live previews:** clicking **Generate** opens an in-Create
  summary dialog showing destination, model, inputs, and cost estimate with a single-click
  **Send request** button (no approval checkbox). Batch mode accepts up to 20 prompt lines. Live
  generation stages subscribe to `GET /api/jobs/<id>/events` (SSE with polling fallback) and
  render ephemeral preview frames (`GET /api/previews/<uuid>`), Three.js GLB 3D previews with
  wireframe toggle, and user-initiated bounded Web Audio decoding with actual waveforms and seek controls.
- **Searchable comboboxes and primary Google Flow panel:** Create and Connections render provider
  icons inside searchable popovers. `GET /api/providers/flow` reads cached `gflow-cli` status and
  exposes Check status/update, Install/Update, and allowlisted browser **Sign in with gflow-cli**.
- **Providers Hub & icon system (`/providers` & `/providers/<id>`):** all 45 connectable providers
  sorted A–Z with manifest-tracked icons ([PROVIDER-ICONS.md](PROVIDER-ICONS.md)), paired
  `midjourney-dark.svg` / `midjourney-light.svg` marks, a neutral `generic.svg` fallback,
  strict filename/extension serving with `ETag` and `?v=<sha8>`, and `native/router/brand.rs`
  serving-provider badges across all views and historical receipts. ComfyUI displays `Unlimited`.
  OpenAI-compatible and Anthropic-compatible gateways live in their own quick-add modal.
- **Add Connection & Web Cookie guide (`/setup`):** new connections check all available executable
  models by default (`Select all` / `Clear all` with a live count; cap raised from `100` to
  `1,000`), show separated endpoint headers and 2-column model cards, and include an inline
  **How to get the session Cookie** guide for cookie-authenticated workspaces.
- **Error recovery & navigation:** error views replace the single dead-end link with `Go back`,
  `Connections`, `Providers`, and `Jobs & Logs` actions.
- **Available Models (`/providers/<id>`):** live inline search box, one-click model ID copy,
  modality badges, a safe non-billing **Test** button on every row, and **Use model** / **Connect**.
- **Model Catalog (`/models`):** aligned filter toolbar with 7 sort modes (`Provider (A–Z)`,
  `Name (A–Z)`, `Name (Z–A)`, `Price (Low → High)`, `Price (High → Low)`, `Max Resolution`,
  `Most Modes`), preserved across pagination.
- **Usage & Costs (`/usage`):** time-range pills (`24h`, `7 Days`, `30 Days`, `90 Days`, `All Time`)
  plus custom UTC `From`/`To` dates, provider and model filters, `CSV`/`JSON` export, daily spend
  bar chart, granular per-model and per-provider breakdowns (`Requests`, `Outputs`, `Avg`, `Total`,
  `Share %`), spending caps, read-only balances, and recent costed requests.
- **Library & GIF Maker (`/library`, `/library?tab=gif`):** clean copyable file paths with Windows
  `\\?\` prefixes stripped, **Model**, **Connection**, and **Cost** metadata on tiles and detail
  views, a confirmed **Delete file** button that removes the file inside `outputDir` and its SQLite
  row, fullscreen zoom/pan viewer, and pure-Rust animated GIF creation.
- **Create, Relay, Jobs & Logs, Handoffs, Storage, Tools:** unified over the same 20 MCP tools.
