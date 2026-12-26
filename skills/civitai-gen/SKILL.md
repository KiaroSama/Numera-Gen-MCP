---
name: civitai-gen
description: Generate images on Civitai and Civitai.red using the official Civitai orchestration API key (`CIVITAI_API_KEY`) and `$env:CIVITAI_BASE_URL = "https://civitai.red"` through Numera Gen MCP's native Rust engine (no browser cookies, no JS/MJS scripts).
license: MIT
metadata:
  author: Numera Gen MCP (adapted from civitai/civitai-gen-skill)
  version: "2.5.0"
  homepage: https://github.com/civitai/civitai-gen-skill
---

# civitai-gen (Native Numera Gen Integration)

Use Civitai and **Civitai.red** via the official API token (`Authorization: Bearer <CIVITAI_API_KEY>`) — **never browser cookies**.

## Setup

1. Create an official API key in your Civitai account settings (`https://civitai.com/user/account`).
2. Set the environment variables before running Numera Gen MCP:

```powershell
$env:CIVITAI_API_KEY = "<your-civitai-api-key>"
$env:CIVITAI_BASE_URL = "https://civitai.red"
```

3. In Numera Gen Studio, open **Providers -> Civitai.red -> Add Connection** (or use `Numera-Gen` MCP tools `configure_connection`, `plan_generation`, `check_route`, and `generate_image`).

## Supported Ecosystems

See [`docs/engines.md`](docs/engines.md) for ecosystem selection and compatible LoRAs:

- `flux2/klein` (default)
- `flux1/dev`
- `sdxl/base`
- `pony/v6`
- `illustrious/v1`

## Model Discovery

Search checkpoints, LoRAs, and AIR URNs with the official Civitai MCP server:
`https://mcp.civitai.com/mcp`

## Official References

- Developer docs: <https://developer.civitai.com/orchestration/guide/>
- Official CLI: <https://github.com/civitai/cli>
- Official MCP Server: <https://github.com/civitai/civitai-mcp-server>
- Upstream skill (MIT): <https://github.com/civitai/civitai-gen-skill>
