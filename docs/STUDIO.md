# Local Web Studio

`Numera-Gen studio` starts a loopback-only English workspace served directly by the native Rust
binary. It binds to `127.0.0.1` only, requires no Node runtime or CDN, and makes zero outbound
provider requests when pages load.

## Starting the studio

```text
Numera-Gen studio [--port PORT] [--config ABSOLUTE_PATH]
```

The command prints a one-time local entry URL to stdout and never writes that session URL to file
logs. Inactive sessions expire automatically.

## Security controls

- Loopback listener (`127.0.0.1`) with strict `Host` and `Origin` verification.
- Per-session random cookie plus a separate CSRF token on every state-changing `POST`.
- Explicit Content Security Policy with `form-action 'self'` and escaped server-rendered HTML
  (`maud`). No untrusted JavaScript runtime runs in the browser.
- Bounded `multipart/form-data` uploads (`multer`) that reject unsafe filenames, mismatched MIME
  types, and oversized payloads before disk writes.
- Provider credentials stay out of query strings, hidden form fields, logs, and browser history.
- Downloads verify SHA-256 against the saved job receipt before returning bytes.

## Workspace views

- **Compose:** prompt input, typed image/mask/video/audio/3D uploads, explicit or `auto` mode
  selection, route-specific controls (such as camera/lens/lighting for studio models), and a
  separate review screen before submitting a job.
- **Catalog:** filterable view of all 32 packaged provider profiles and route-level limits (for
  example, Google `8K` vs Venice `4K`).
- **Connections:** add or edit named connections, proxy settings, default models, and ComfyUI API
  workflows with optimistic revision checks.
- **Jobs and library:** inspect receipts, recover existing handles without resubmitting paid POSTs,
  and view or download original validated files.
- **Storage:** preview and remove expired disposable scratch files inside `.runtime/temp` and
  `.runtime/cache` while protecting active receipts and saved outputs.
- **Handoff:** plan and verify source-fidelity checks for the five creative consumer profiles.
- **Tools:** inspect schemas shared with MCP (`bridge`/`http`) and CLI (`Numera-Gen call TOOL`).

## Free checks vs real tests

Catalog browsing, planning, and route readiness checks (`check_route`) never submit paid
generation requests. Any real test requires clicking the separate single-use cost confirmation
(`confirm_test`), bound to one `request_id` and unchanged parameters.
