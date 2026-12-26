# Provider Brand Icons

Embedded authentic brand icons for all 45 Numera Gen MCP catalog providers plus Cloudflare Relay (`GET /provider-icon/<id>.<ext>`).

- Official favicons, PNG marks, and SVGs for 44 of 45 providers were fetched from the providers' own sites or official source repositories (including `civitai/civitai` for `civitai-red.png`, `Comfy-Org/ComfyUI_frontend` for `comfyui.png`, `relay-fast.svg`, `vidu.svg`, `fireworks.svg`, `huggingface.svg`, `openai.svg`, and theme-paired `luma-{dark,light}.png` / `runway-{dark,light}.png`).
- `midjourney.svg` retains the authentic sailboat mark from `@lobehub/icons` (MIT License) because automated download from `midjourney.com` returns HTTP `403`.
- `cloudflare.svg` is copied from OmniRoute's `public/providers/` icon set (MIT License).
- All raster icons are optimized PNGs (max `128×128` RGBA) preserving original brand colors with zero destructive monochrome inversion; all SVGs contain zero scripts or external references. Trademarks belong to their respective owners.
