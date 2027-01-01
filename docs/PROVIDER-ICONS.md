# Provider Brand Icons

Numera Gen MCP embeds **51 offline brand assets** covering all **46 catalog providers**, **Cloudflare Relay**, the neutral **generic** fallback icon, and dedicated Dark/Light theme pairs for **Luma**, **Runway**, and **Midjourney**. The Luma Agents profile shares Luma’s existing brand marks but retains a distinct serving-provider ID.

Every asset is listed with its source URL, source classification (`official` or `documented_alternative`), retrieval date, license/trademark notice, theme compatibility, MIME type, and SHA-256 checksum in [`native/studio/provider_icons/manifest.json`](../native/studio/provider_icons/manifest.json).

## Key Fixes in v2.9.0

- **Tri-state `icon_url` & broken-icon fallback**: `native/jobs/store.rs` distinguishes omitted (`None`, preserve) from explicit `null` (`Some(None)`, clear), and custom HTTPS icons emit `referrerpolicy="no-referrer"` with a CSP-safe `data-fallback-src` to local `generic.svg`.
- **Neutral fallback icon (`generic.svg`)**: Unknown or deleted connections never fall back to the OpenAI logo. `canonical_id()` returns `"generic"` for unknown IDs.
- **Serving provider vs model developer**: `native/router/brand.rs` resolves the serving gateway from persisted receipt metadata, connection `provider`, API `baseUrl` host, and unique legacy `upstream_job.engine` values. A model such as `black-forest-labs/flux-2-pro` routed through Replicate, OpenRouter, fal, Venice, or Relay Fast always shows the serving provider's icon.
- **Historical receipts and custom icons**: New receipts persist `provider` and validated `icon_url` values so Dashboard, Providers, Connections, Create, Library, Jobs, Usage, and Balances preserve the original icon even after a connection is edited or deleted.
- **Midjourney dark/light contrast fix**: Replaced the conflicting inner `fill="#f8fafc"` SVG override with crisp paired `midjourney-dark.svg` (`#f8fafc` on dark surfaces) and `midjourney-light.svg` (`#18181b` on light surfaces), eliminating the invisible sailboat mark in Dark mode.
- **Strict HTTP delivery and cache invalidation**: `/provider-icon/<filename>` matches exact embedded filenames and extensions (for example, `/provider-icon/openai.png` returns `404 Not Found`), emits `ETag`, and renders `?v=<8-hex-sha256>` cache-busting query strings.
- **No destructive inversion**: Original brand colors, transparency, and proportions are preserved across `24px` (`sm`), `40px` (`md`), and `56px` (`lg`) tiles without `filter: invert()` or grayscale CSS filters.

## Specifically Verified Brands

- **Relay Fast**: Official `relay-fast.svg` mark from `https://relay.fast/relay-fast-mark.svg?v=relay-fast-20260707`.
- **Midjourney · Niji**: Paired `midjourney-dark.svg` and `midjourney-light.svg` from `@lobehub/icons` (MIT License; documented alternative because `midjourney.com` blocks automated fetches with HTTP `403`).
- **Cloudflare Relay**: `cloudflare.svg` from OmniRoute's MIT-licensed icon set (documented alternative).
- **Google Gemini**: Official `gemini_sparkle_4g_512` PNG mark resized cleanly to `128×128`.
- **Google Flow**: Official `flow_icon_512` PNG mark resized cleanly to `128×128`.
- **Google Cloud Vertex AI**: Official `vertexai_96dp` product mark.
- **Civitai vs Civitai.red**: Official distinct blue (`civitai.png`) and red (`civitai-red.png`) icons from `civitai/civitai`.

## Verification

- Automated tests in `native/studio/icons_tests.rs` and `native/router/brand.rs` verify all 46 catalog providers, 17 aliases, `manifest.json` SHA-256 checksums, SVG safety, PNG signatures, strict extension rejection, custom `iconUrl` validation, and serving-provider precedence.
- Known limitation: `fal.png`, `meta.png`, `minimax.png`, `pollinations.png`, and `runway-{dark,light}.png` come from official `32×32` PNG favicons; they remain sharp at `24px` and `40px` and slightly soft when scaled to `56px`.
