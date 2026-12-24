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

## `2.4.0` OmniRoute-parity workspace

- **Sidebar & bottom-left version footer:** collapsible navigation groups, live search, pinned
  routes, and a pinned bottom-left footer showing `Numera Gen` and the `v2.4.0` version pill.
- **Providers Hub (`/providers` & `/providers/<id>`):** all 44 connectable providers sorted A–Z
  with authentic brand SVGs on soft theme-aware containers (no black boxes; monochrome marks invert
  automatically in dark mode), `N Connected` / `No connections` pills, auth-mode chips (`API Key`,
  `Cookie`, `OAuth`, `Local`), and a `Cookie` category filter. ComfyUI displays `Unlimited`.
  OpenAI-compatible and Anthropic-compatible gateways live in their own quick-add modal.
- **Add Connection & Web Cookie guide (`/setup`):** separated endpoint header, 2-column model cards
  with distinct display names and monospace IDs, and an inline step-by-step **How to get the session
  Cookie** guide for `Google Flow`, `Civitai.red`, `Lovart`, `Midjourney · Niji`, and `Udio`.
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
