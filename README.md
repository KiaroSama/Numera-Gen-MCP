<p align="center">
  <img src="docs/assets/logo-hero.png" alt="Numera Gen MCP circular logo" width="280" />
</p>

<h1 align="center">Numera Gen MCP</h1>

<p align="center"><strong>Signed single-binary AI media router, embedded Next.js studio, CLI, and MCP server for image, video, audio, and 3D generation.</strong></p>

<div align="center">

[![CI](https://img.shields.io/github/actions/workflow/status/KiaroSama/Numera-Gen-MCP/ci.yml?branch=main&label=CI&style=flat-square)](https://github.com/KiaroSama/Numera-Gen-MCP/actions/workflows/ci.yml)
[![coverage](https://img.shields.io/endpoint?url=https://kiarosama.github.io/Numera-Gen-MCP/badges/coverage.json&style=flat-square)](https://github.com/KiaroSama/Numera-Gen-MCP/actions/workflows/ci.yml)
[![Gitleaks](https://img.shields.io/github/actions/workflow/status/KiaroSama/Numera-Gen-MCP/gitleaks.yml?branch=main&label=Gitleaks&style=flat-square)](https://github.com/KiaroSama/Numera-Gen-MCP/actions/workflows/gitleaks.yml)
[![License GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-16a34a?style=flat-square)](LICENSE)
[![Release v3.1.0](https://img.shields.io/badge/release-v3.1.0-ea580c?style=flat-square)](https://github.com/KiaroSama/Numera-Gen-MCP/releases/tag/v3.1.0)
[![Rust 1.101.0](https://img.shields.io/badge/rust-1.101.0-8b5cf6?style=flat-square)](rust-toolchain.toml)
[![Platform Windows and Linux x64 and ARM64](https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%C2%B7%20x64%20%7C%20ARM64-0891b2?style=flat-square)](.github/workflows/ci.yml)
[![Single binary Numera-Gen](https://img.shields.io/badge/binary-Numera--Gen-dc2626?style=flat-square)](#installation-and-setup)
[![Documentation](https://img.shields.io/badge/docs-Markdown-4f46e5?style=flat-square)](docs/CONFIGURATION.md)
[![Repo size](https://img.shields.io/github/repo-size/KiaroSama/Numera-Gen-MCP?style=flat-square&color=ca8a04)](.)
[![Built with rmcp 3.17.1](https://img.shields.io/badge/built%20with-rmcp%203.17.1-be185d?style=flat-square)](Cargo.toml)
[![Media formats: PNG, JPEG, WebP and GIF images, MP4 video, WAV audio and GLB 3D](https://img.shields.io/badge/media%20formats-PNG%20JPEG%20WebP%20GIF%20%C2%B7%20MP4%20%C2%B7%20WAV%20%C2%B7%20GLB-65a30d?style=flat-square)](#media-formats-and-modes)
[![Modes: image, video, audio and 3D](https://img.shields.io/badge/modes-image%20%C2%B7%20video%20%C2%B7%20audio%20%C2%B7%203D-3068b7?style=flat-square)](#media-formats-and-modes)
[![gflow-cli v0.125.0](https://img.shields.io/badge/gflow--cli-v0.125.0-475569?style=flat-square)](integrations/gflow-cli)
[![46 providers and 20 MCP tools](https://img.shields.io/badge/catalog-46%20providers%20%C2%B7%2020%20MCP%20tools-0f766e?style=flat-square)](#mcp-tools)
[![Support donations](https://img.shields.io/badge/Support-donations-d04a9a?style=flat-square)](#donate)

</div>

**Numera Gen** is a Rust AI media-generation router, embedded Next.js web studio, JSON CLI, and
MCP server shipped as a single signed binary per platform (`bin/Numera-Gen.exe` on Windows,
`bin/Numera-Gen` on Linux) with zero Node.js runtime dependency. It connects your MCP hosts to
explicitly selected image, video, audio, and 3D providers without replacing your host chat model,
retrying paid requests, uploading hidden files, or falling back to a different model.

## What changed in 3.1.0

- **681 newly wired provider routes (`api`: `925 → 1,606`, `needs_contract`: `713 → 22`):** added OpenAPI 3.1.0 queue contracts for 506 `fal.ai` endpoints (8 HTTP 404 endpoints reclassified offline), 89 Runway Dev REST routes (`image`, `video`, `upscale`, `video_to_hdr`, `audio`, `3d`), 32 Venice routes (31 `video-to-video` + `elevenlabs-voice-changer`), 8 Tripo v3 image routes, 7 Suno async music routes, 7 Replicate verified schemas, 6 MiniMax H3 routes, 6 DeepInfra `Bria/video_*` routes, 2 Qwen HappyWan routes, Google `gemini-omni-1.2-flash` Interactions API video, Meta `muse-image-1.0`, and 16 Realtime WebSocket audio routes (`openai-realtime`, `gemini-live`, `qwen-realtime`).
- **Updated `gflow-cli` submodule to `v0.125.0`:** added the `gflow-cli v0.125.0` README badge (keeping 16 total badges) and reclassified retired `flow/veo-3.1-quality` and `flow/imagen-4` routes offline.
- **Studio UI polish:** defined missing `--bg-elev` and `--shadow` CSS tokens (opaque Create Connection combobox popover in dark and light themes), switched Lightbox mouse-wheel zoom to a non-passive listener (zero console warnings), and added `Escape` plus backdrop close behavior to the Library detail modal.

## What changed in 3.0.0

- **Unified Studio (`#55`–`#60`):** durable admission & `PreviewHub` SSE/polling with OpenAI streaming and ComfyUI WebSocket support, atomic batch validation, full Library pagination, ledger-based Usage date-range totals & CSV export (no 5,000-receipt truncation), and keyboard-accessible model search.
- **Restored `v2.9.0` visual design:** OmniRoute Blue & Purple dark/light palette, larger readable typography (`15px` body, `16px` prompt, `26px` headings), hand cursor on clickable controls, `220ms` directional dark↔light theme sweep, and GPU-composited Lightbox mouse-wheel zoom & drag pan.
- **Official provider contracts:** restored all 14 legacy routes, migrated Pollinations to `gen.pollinations.ai`, and wired 75 verified official REST routes across Luma, MiniMax, Topaz Labs, Vidu, Pika (`api.dev.pika.art`), Alibaba DashScope/Qwen, DeepInfra (`Bria/*`, `ACE-Step`), ElevenLabs Voice Design, Ideogram v2, Vertex Imagen Edit, and OpenRouter Audio.
- **Faster backend & frontend:** cached rewritten static assets + ETags in memory, added client GET dedup/TTL caching with mutation invalidation, and hardened WebGL context-loss recovery with CPU fallback.

Full release history lives in [CHANGELOG.md](CHANGELOG.md).

## Media formats and modes

| Modality | Output formats | Supported modes |
|---|---|---|
| Image | `PNG`, `JPEG`, `WebP`, `GIF` | `text→image`, `image→image` (edit, mask) |
| Video | `MP4` | `text→video`, `image→video`, `video→video`, `video→audio` |
| Audio | `WAV` (plus `MP3`/`FLAC` where supported) | `text→audio`, `audio→audio`, `video→audio` |
| 3D | `GLB` | `text→3D`, `image→3D`, `3D→3D` |

## Quick start (Studio)

### Windows (PowerShell 7+)

Register the `numeragen` command once in your PowerShell 7 profile:

```pwsh
pwsh -NoProfile -File .\Install-NumeraGenCommand.ps1
```

Open a new PowerShell 7 terminal and launch Studio:

```pwsh
# Default port 22500 (prints link + opens browser automatically)
numeragen

# Custom port
numeragen --port 21500
```

You can also run the launcher directly without installing the profile alias:

```pwsh
.\Run.ps1
.\Run.ps1 --port 21500
```

### Linux (POSIX shell)

```sh
# Default port 22500 (prints link + opens browser automatically)
./run.sh

# Custom port
./run.sh --port 21500
```

Pass `--no-browser` (or `--no-open`) when running headless or in SSH sessions. See [docs/STUDIO.md](docs/STUDIO.md) for
security controls and workspace tabs.

## Installation and setup

Download the matching signed archive and `.sha256` sidecar from
[Releases](https://github.com/KiaroSama/Numera-Gen-MCP/releases/tag/v3.1.0):

| Platform | Architecture | Binary |
| --- | --- | --- |
| Windows | x86_64 (`x86_64-pc-windows-msvc`) | `bin/Numera-Gen.exe` |
| Windows | ARM64 (`aarch64-pc-windows-msvc`) | `bin/Numera-Gen.exe` |
| Linux | x86_64 (`x86_64-unknown-linux-gnu`) | `bin/Numera-Gen` |
| Linux | ARM64 (`aarch64-unknown-linux-gnu`) | `bin/Numera-Gen` |

Verify the `.sha256` checksum before extracting. No Node, Python, or Rust runtime is required to
run the binary (only the optional ComfyUI custom node uses Python).

### Configuration (`config/router.json`)

Managed configuration lives at `<installation-root>/config/router.json`, with encrypted secrets
under `config/credentials/`:

- **Windows:** CurrentUser DPAPI hex files (`secretDpapiFile`).
- **Linux:** Owner-only `0600` private files (`secretFile`).
- Environment variables (`secretEnv`) are also supported for headless deployments.

Legacy `.env` files remain readable for migration, while `config/router.json` is the primary
format. See [docs/CONFIGURATION.md](docs/CONFIGURATION.md) for full schema details.

### Verify readiness

```pwsh
.\bin\Numera-Gen.exe --version
.\bin\Numera-Gen.exe readiness --config "C:\path\to\Numera Gen MCP\config\router.json"
```

## Cloudflare Relay

Route provider traffic through your own Cloudflare Worker without storing the Cloudflare API token:

- **Studio UI:** Open **Connections -> Cloudflare Relay** to auto-deploy a new Worker (optionally
  binding your own **Custom domain** and optional **Zone ID**), connect an existing URL or bare
  custom hostname, switch a configured relay's domain in place (**Change domain**), or run a nonce
  health probe.
- **CLI:**
  ```pwsh
  $env:CLOUDFLARE_API_TOKEN = "..."
  numeragen cloudflare-relay deploy --connection default --account-id <ACCOUNT_ID> --worker-name numera-gen-relay --custom-domain relay.example.com
  numeragen cloudflare-relay set-domain --connection default --domain relay.example.com
  numeragen cloudflare-relay check --connection default --config "C:\path\to\config\router.json"
  ```
- **MCP:** Call `configure_connection` with `action: "deploy_cloudflare_relay"` (optional
  `custom_domain` and `zone_id`; reads `CLOUDFLARE_API_TOKEN` from the server environment),
  `action: "update_cloudflare_relay_domain"` (`relay_url` or `custom_domain`), or
  `action: "check_cloudflare_relay"`.

The generated Worker uses classic Service Worker syntax (`body_part: "index.js"`), checks
`x-relay-auth` in constant time, answers `GET` probes carrying `x-numera-relay-check` with `204`
(or `401`), strips `host`, `x-relay-*`, and `cf-*` headers, and blocks private, loopback, link-local,
CGNAT, and `.internal` hostnames.

## Connecting MCP hosts

All five supported hosts point to the single binary with `args: ["bridge"]` and `NUMERA_CONFIG` set
to your absolute `config/router.json` path:

- **Claude Code:** `/plugin install numera-gen --marketplace KiaroSama/Numera-Gen-MCP`, or register `mcpServers["Numera-Gen-mcp"]` (`type: "stdio"`).
- **Codex:** `[mcp_servers.Numera-Gen-mcp]` in `~/.codex/config.toml`.
- **Antigravity:** `mcpServers["Numera-Gen-mcp"]` in `~/.gemini/config/mcp_config.json`.
- **OpenCode:** `mcp.servers["Numera-Gen-mcp"]` (`type: "local"`).
- **Hermes:** `mcp_servers["Numera-Gen-mcp"]` in `config.yaml`.

See [docs/CLAUDE.md](docs/CLAUDE.md), [docs/CODEX.md](docs/CODEX.md),
[docs/WINDOWS-WSL.md](docs/WINDOWS-WSL.md), and [docs/LINUX.md](docs/LINUX.md).

Optional loopback Streamable HTTP transport (`127.0.0.1:1969/mcp`) runs with `numeragen http` and
requires a local Bearer token. See [docs/HTTP.md](docs/HTTP.md).

## MCP tools

Version `3.0.0` exposes **20 tools** shared identically across Studio, CLI (`Numera-Gen call TOOL`),
and MCP (`bridge`/`http`):

- **Catalog & routing:** `router_catalog`, `plan_generation`, `configure_connection`, `check_route`,
  `confirm_test`, `cleanup_storage`, `plan_handoff`
- **Discovery & health:** `health_check`, `list_connections`, `list_models`,
  `get_model_capabilities`
- **Generation & editing:** `generate_image`, `edit_image`, `generate_media`, `get_media_output_info`
- **Jobs & outputs:** `get_job`, `cancel_job`, `list_jobs`, `list_outputs`, `get_output_info`

Every paid request binds a caller-supplied `request_id`, persists intent to SQLite before POSTing,
and never retries ambiguous upstream submissions. Read-only `check_route` probes never trigger
billing.

## 46 provider profiles & creative handoffs

The packaged catalog (`native/router/catalog/providers.json`) covers image, video, audio,
soundtrack, and 3D routes without a chatbot catalog, preserving provider-specific limits (such as
Google Nano Banana up to `8K`, Venice up to `4K`, and local ComfyUI `Unlimited`). Connectable API,
keyless local, and encrypted browser-`Cookie` session routes include OpenAI, fal, NovelAI, Kling,
Higgsfield, DeepInfra, OpenRouter, Google Gemini/Vertex, Google Flow, Black Forest Labs, xAI,
Adobe Firefly, Hugging Face, PixAI, Venice, Uncensored.com, Civitai, Civitai.red, Lovart,
Midjourney · Niji, Meshy, Tripo, Ideogram, ElevenLabs, Stability AI, Replicate, Runway,
Surplus Intelligence, Meta Muse, Recraft, Luma Dream Machine, Luma Agents, MiniMax · Hailuo, Suno, Udio, Topaz Labs,
Together AI, Fireworks AI, Nebius, Pollinations, Qwen · Wan, Pika, Vidu, and local ComfyUI.
OpenAI- and Anthropic-compatible custom gateways remain available through the compatible-gateway modal.

Five offline creative handoff profiles are built in for `comic-builder`, `comic-colorizer`,
`revayat-comic`, `revayat-novel`, and `revayat-scientific`. An optional ComfyUI custom node lives
in [`integrations/comfyui/`](integrations/comfyui/README.md).

## CLI reference

```text
Numera-Gen studio [--port PORT] [--open | --no-open | --no-browser] [--config ABSOLUTE_PATH]
Numera-Gen bridge [--config ABSOLUTE_PATH]
Numera-Gen http [--config ABSOLUTE_PATH]
Numera-Gen call TOOL [--config ABSOLUTE_PATH]
Numera-Gen readiness [--config ABSOLUTE_PATH] [--connection NAME]
Numera-Gen gif --outputs ID1,ID2 | --spritesheet ID --cols C --rows R [--fps 8] [--loop 0] [--width PX] [--config ABSOLUTE_PATH]
Numera-Gen cloudflare-relay deploy --connection ID --account-id ID [--worker-name NAME] [--custom-domain HOST] [--zone-id ID] [--token-env VAR]
Numera-Gen cloudflare-relay set-domain --connection ID --domain HOST_OR_URL [--config ABSOLUTE_PATH]
Numera-Gen cloudflare-relay check --connection ID [--config ABSOLUTE_PATH]
Numera-Gen menu | register | setup | protect-secret | identity | bounded
Numera-Gen --version | --logo | --help
```

## Security, signing, and CI

- **Signed releases:** every release archive is signed with the project publisher key
  (`docs/signing/publisher.json`, self-signed trust; not public OS trust). Verify SHA-256 sidecars
  after downloading.
- **Automated checks:** hosted GitHub Actions qualifies all four 64-bit targets, enforces `>= 85%`
  region and `>= 80%` branch coverage, runs all four native signing jobs, verifies extracted signed
  execution, and runs non-skipped `Gitleaks` plus `CodeQL`. Local pre-push checks run `Snyk`,
  `Semgrep`, `cargo fmt`, and `cargo clippy -D warnings`.
- **Logs & privacy:** structured UTC JSON logs write to stderr/files only; API keys, tokens,
  prompts, and private paths are redacted. Report security issues via [SECURITY.md](SECURITY.md).

## Building from source

Source builds pin **Rust 1.101.0** (`rust-toolchain.toml`):

```pwsh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release --bin Numera-Gen
```

## Author

Maintained by [KiaroSama](https://github.com/KiaroSama) (`Kiaro.Sama.Dev@gmail.com`).

## License

Numera Gen is licensed under **GPL-3.0-or-later**,
either version 3 of the License, or (at your option) any later version.
See [LICENSE](LICENSE).

## Donate

If this project helps you, donations are appreciated.

| Currency              | Network | Address                                            |
| --------------------- | ------- | -------------------------------------------------- |
| Bitcoin (BTC)         | Bitcoin | `bc1qmth5m03pu5hujw5xw5jmywam3jj3sqwqupesdt`       |
| USDT, BNB, USDC, etc. | BEP20   | `0x0Bd0BA443a8B9cf15922bf7f0Bb0a4b495fD06Ef`       |
| USDT, TRX, USDC, etc. | TRC20   | `TWBA3xFTqgZAeAYMxqo85xWnzvty3DcAhw`               |
| Ethereum (ETH)        | ERC20   | `0x0Bd0BA443a8B9cf15922bf7f0Bb0a4b495fD06Ef`       |
| TON                   | TON     | `UQCN8Umo_OfOWqImZetQsrNStPcmLkMAKajFyiCOhso23NDb` |
| Litecoin (LTC)        | LTC     | `ltc1qntqnnrunadurnw4cshv3qgspywrueyyeyngwuy`      |
| Solana (SOL)          | Solana  | `7B2wkczUjmkDhETwQuknBL8sUsbuV7nErxc317TmQuwR`     |
| Polygon (POL)         | Polygon | `0x0Bd0BA443a8B9cf15922bf7f0Bb0a4b495fD06Ef`       |
