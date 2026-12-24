# Local Web Studio

`Numera-Gen studio` starts a loopback-only English workspace served directly by the native Rust
binary. It binds to `127.0.0.1` only, defaults to port **`22500`**, requires no Node runtime or CDN,
and makes zero outbound provider requests when pages load.

## Starting the studio

Using the launchers (recommended — prints the link and opens your browser automatically):

```pwsh
# Windows (after running Install-NumeraGenCommand.ps1)
numeragen
numeragen --port 21500
# or directly:
.\Run.ps1 --port 21500
```

```sh
# Linux
./run.sh
./run.sh --port 21500
```

Using the binary directly:

```text
Numera-Gen studio [--port PORT] [--open | --no-open | --no-browser] [--config ABSOLUTE_PATH]
```

If `--port` is omitted, Studio binds to **`22500`**. Pass `--port 0` to pick an ephemeral port in
automated tests. The command prints a one-time local entry URL to stdout and never writes that
session URL to file logs. Inactive sessions expire automatically.

## Security controls

- Loopback listener (`127.0.0.1`) with strict `Host` and `Origin` verification.
- Per-session random cookie plus a separate CSRF token on every state-changing `POST`.
- Explicit Content Security Policy (`script-src 'self'; connect-src 'self'; img-src 'self' https: data:`)
  with `form-action 'self'` and escaped server-rendered HTML (`maud`). Only the bundled local
  `studio.js` runs in the browser; inline `<script>` tags and `eval` are blocked.
- Bounded `multipart/form-data` uploads (`multer`) that reject unsafe filenames, mismatched MIME
  types, and oversized payloads before disk writes.
- Provider credentials and Cloudflare API tokens stay out of query strings, hidden form fields,
  logs, and browser history.
- Downloads verify SHA-256 against the saved job receipt before returning bytes.

## Workspace views

- **Create:** prompt input, typed image/mask/video/audio/3D uploads, explicit or `auto` mode
  selection, route-specific controls (such as camera/lens/lighting for studio models), and a
  separate review screen before submitting a job.
- **Models:** filterable view of all 32 packaged provider profiles and route-level limits (for
  example, Google `8K` vs Venice `4K`).
- **Connections & Cloudflare Relay:** add or edit named connections, proxy settings, default
  models, ComfyUI API workflows, and auto-deploy, bind a custom domain, switch domains in place,
  or connect a protected Cloudflare Worker relay (`/relay`) with nonce health checks.
- **Jobs and Library:** inspect receipts, recover existing handles without resubmitting paid POSTs,
  and view or download original validated files.
- **Storage:** preview and remove expired disposable scratch files inside `.runtime/temp` and
  `.runtime/cache` while protecting active receipts and saved outputs.
- **Handoffs:** plan and verify source-fidelity checks for the five creative consumer profiles.
- **Tools:** inspect schemas shared with MCP (`bridge`/`http`) and CLI (`Numera-Gen call TOOL`).

## Free checks vs real tests

Catalog browsing, planning, relay nonce probes, and route readiness checks (`check_route`) never
submit paid generation requests. Any real test requires clicking the separate single-use cost
confirmation (`confirm_test`), bound to one `request_id` and unchanged parameters.

## 2.3.0 Studio Workspace

Studio uses the **Blue & Purple** palette (v2.1 + logo tones, dark default with a light mode) and
a full-width `16px/1.55` layout with sticky sidebar, header, and right-hand preview panel.

- **Theme sweep & live status:** Dark↔Light toggles sweep directionally (`rtl` for Dark→Light,
  `ltr` for Light→Dark) with instant reduced-motion fallback. Polling `GET /ping` switches the
  header status pill to a pulsing amber `Connecting...` indicator if Studio stops.
- **Sidebar search & pinning:** filter navigation links live, collapse groups, and pin favorite
  routes to the top `Pinned` section (`localStorage`).
- **Overview (`/home`):** KPI cards (Connected Providers, Today's Spend, Saved Originals, Avg Cost
  / Output), connected routes strip, recent jobs, and recent verified outputs.
- **Providers Hub (`/providers` & `/providers/<id>`):** all 32 catalog profiles sorted A→Z with
  embedded brand SVG icons (`GET /provider-icon/<id>.svg`), true maximum resolution badges (such
  as **`8K`** for Google Gemini and Vertex), clickable detail pages, **`+ Add OpenAI Compatible`**
  and **`+ Add Anthropic Compatible`** modals (with public HTTPS `Icon URL`), and read-only
  **`Import from /models`** discovery.
- **Library, GIF Maker & zoom viewer (`/library`, `/library?tab=gif`):** full file path with
  one-click copy on detail views, a fullscreen magnifying-glass zoom/pan lightbox on images, and a
  pure-Rust animated GIF maker for multi-frame sequences and spritesheets.
- **Create (`/create`):** smart gateway-prefix model lookup, modality tabs, live estimated cost
  chip, and always-visible controls (including NovelAI V5 `effort` and Director controls, plus
  `8K` resolution presets).
- **Usage & Costs (`/usage`):** daily/monthly/total spend, average cost per output, configurable
  daily/monthly spending caps (soft warn or hard block), read-only provider balance checks
  (OpenRouter `/credits`, NovelAI Anlas), provider/model spend breakdowns, and recent costed
  receipts.
- **Jobs & Logs (`/jobs`, `/jobs?tab=logs`):** job list with provider icons and recorded costs,
  plus a redacted runtime log viewer with colored level pills.
