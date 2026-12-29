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
- Random per-session cookie plus a CSRF token on every state-changing `POST`.
- Content Security Policy (`script-src 'self'; connect-src 'self'; img-src 'self' https: data:`)
  with `form-action 'self'` and escaped `maud` HTML. The client script is compiled from strict
  TypeScript (`native/studio/client/studio.ts`) directly into the binary at build time — zero
  tracked `.js` files live in the repository.
- Theme toggle and action controls are `<button>` or `<form><button>` elements with no link hover
  previews or underlines.
- Saved provider keys and browser session Cookies stay encrypted locally and are redacted from
  logs, receipts, and tool responses.
- Downloads verify SHA-256 against the saved job receipt before serving bytes.

## `2.9.0` OmniRoute-parity workspace

- **Typography, layout & collapsible rail:** four local variable WOFF2 fonts (`Inter`,
  `Vazirmatn`, `Instrument Sans`, and `JetBrains Mono`) load offline from `native/studio/font.css`
  (notices under `docs/licenses/fonts/`). The desktop sidebar (`#rail-toggle`) collapses between
  `240px` and `64px` with `localStorage` persistence and hover/focus tooltips, paired with a `60px`
  sticky header, a `clamp(360px, 31vw, 520px)` Create controls column, `dir="auto"` prompt inputs,
  and a pinned bottom-left `Numera Gen` / `v2.9.0` footer. Static assets (`studio.css`,
  `studio.js`, `logo.png`) send `ETag` and `Cache-Control: private, max-age=3600, immutable` with
  `304 Not Modified` support so provider switching stays immediate.
- **In-dropdown searchable pickers & Google Flow (`gflow-cli v0.124.0`):** Create embeds search
  inputs inside the Connection and Model dropdowns. Typing filters the list and blocks submission
  while the current selection is absent. Use the arrow keys and Enter or click a result to apply it.
  Escape cancels the search and returns focus to the picker. Without JavaScript, both native selects
  remain usable. The mobile and desktop menus remember separate filters and expanded groups while
  resizing the same page. Collapsing the desktop rail temporarily shows every group.
  `GET /providers/flow` reads a 60-second background cache
  without blocking Tokio workers; Check status, Install, and Update run asynchronously with bounded
  timeouts and report the latest release tag and busy button labels.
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
