# Provider Brand Icons

Embedded local brand icons for all 45 Numera Gen MCP catalog providers plus Cloudflare Relay and the neutral `generic.svg` fallback (`GET /provider-icon/<filename>` with strict extension matching, `ETag`, and `?v=<sha8>` cache busting).

Total assets: **51** — every asset's exact filename, byte count, MIME type, SHA-256 checksum, theme compatibility, license, and source URL is recorded in [`manifest.json`](manifest.json) and documented in [`docs/PROVIDER-ICONS.md`](../../../docs/PROVIDER-ICONS.md).

- Theme-paired assets: `midjourney-dark.svg` (`#f8fafc`) / `midjourney-light.svg` (`#18181b`), `luma-{dark,light}.png`, `runway-{dark,light}.png`.
- Neutral fallback: `generic.svg` (replaces the old OpenAI fallback for unknown or deleted custom gateways).
- `midjourney*.svg`: sailboat mark from `@lobehub/icons` (MIT License).
- `cloudflare.svg`: icon from OmniRoute `public/providers/` (MIT License).
- Zero external scripts, event handlers, or remote SVG references. Trademarks belong to their respective owners.
