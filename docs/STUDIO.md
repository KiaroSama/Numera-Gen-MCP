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
Numera-Gen studio [--port PORT] [--open | --no-open] [--config ABSOLUTE_PATH]
```

If `--port` is omitted, Studio binds to **`22500`**. Pass `--port 0` to pick an ephemeral port in
automated tests. The command prints a one-time local entry URL to stdout and never writes that
session URL to file logs. Inactive sessions expire automatically.

## Security controls

- Loopback listener (`127.0.0.1`) with strict `Host` and `Origin` verification.
- Per-session random cookie plus a separate CSRF token on every state-changing `POST`.
- Explicit Content Security Policy with `form-action 'self'` and escaped server-rendered HTML
  (`maud`). No untrusted JavaScript runtime runs in the browser.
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
