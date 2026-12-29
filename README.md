<p align="center">
  <img src="docs/assets/logo-hero.png" alt="Numera Gen MCP circular logo" width="240" />
</p>

<h1 align="center">Numera Gen MCP</h1>

<p align="center"><strong>Pure-Rust AI media router, local studio, CLI, and MCP server for image, video, audio, and 3D generation.</strong></p>

<div align="center">

[![CI](https://img.shields.io/github/actions/workflow/status/KiaroSama/Numera-Gen-MCP/ci.yml?branch=main&label=CI&style=flat-square)](https://github.com/KiaroSama/Numera-Gen-MCP/actions/workflows/ci.yml)
[![coverage](https://img.shields.io/endpoint?url=https://kiarosama.github.io/Numera-Gen-MCP/badges/coverage.json&style=flat-square)](https://github.com/KiaroSama/Numera-Gen-MCP/actions/workflows/ci.yml)
[![Gitleaks](https://img.shields.io/github/actions/workflow/status/KiaroSama/Numera-Gen-MCP/gitleaks.yml?branch=main&label=Gitleaks&style=flat-square)](https://github.com/KiaroSama/Numera-Gen-MCP/actions/workflows/gitleaks.yml)
[![License GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-16a34a?style=flat-square)](LICENSE)
[![Release v2.9.0](https://img.shields.io/badge/release-v2.9.0-ea580c?style=flat-square)](https://github.com/KiaroSama/Numera-Gen-MCP/releases/tag/v2.9.0)
[![Rust 1.100.1](https://img.shields.io/badge/rust-1.100.1-8b5cf6?style=flat-square)](rust-toolchain.toml)
[![Platform Windows and Linux x64 and ARM64](https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%C2%B7%20x64%20%7C%20ARM64-0891b2?style=flat-square)](.github/workflows/ci.yml)
[![Single binary Numera-Gen](https://img.shields.io/badge/binary-Numera--Gen-dc2626?style=flat-square)](#installation-and-setup)
[![Documentation](https://img.shields.io/badge/docs-Markdown-4f46e5?style=flat-square)](docs/CONFIGURATION.md)
[![Repo size](https://img.shields.io/github/repo-size/KiaroSama/Numera-Gen-MCP?style=flat-square&color=ca8a04)](.)
[![Built with rmcp 3.17.0](https://img.shields.io/badge/built%20with-rmcp%203.17.0-be185d?style=flat-square)](Cargo.toml)
[![Media formats: PNG, JPEG, WebP and GIF images, MP4 video, WAV audio and GLB 3D](https://img.shields.io/badge/media%20formats-PNG%20JPEG%20WebP%20GIF%20%C2%B7%20MP4%20%C2%B7%20WAV%20%C2%B7%20GLB-65a30d?style=flat-square)](#media-formats-and-modes)
[![Image and video modes: text to image, image to image edit and mask, text to video, image to video, video to video and video to audio](https://img.shields.io/badge/image%20%26%20video%20modes-text%E2%86%92image%20%C2%B7%20image%E2%86%92image%20%28edit%2C%20mask%29%20%C2%B7%20text%E2%86%92video%20%C2%B7%20image%E2%86%92video%20%C2%B7%20video%E2%86%92video%20%C2%B7%20video%E2%86%92audio-3068b7?style=flat-square)](#media-formats-and-modes)
[![Audio and 3D modes: text to audio, audio to audio, video to audio, text to 3D, image to 3D and 3D to 3D](https://img.shields.io/badge/audio%20%26%203D%20modes-text%E2%86%92audio%20%C2%B7%20audio%E2%86%92audio%20%C2%B7%20video%E2%86%92audio%20%C2%B7%20text%E2%86%923D%20%C2%B7%20image%E2%86%923D%20%C2%B7%203D%E2%86%923D-475569?style=flat-square)](#media-formats-and-modes)
[![45 providers and 20 MCP tools](https://img.shields.io/badge/catalog-45%20providers%20%C2%B7%2020%20MCP%20tools-0f766e?style=flat-square)](#mcp-tools)
[![Support donations](https://img.shields.io/badge/Support-donations-d04a9a?style=flat-square)](#donate)

</div>

**Numera Gen** is a pure-Rust AI media-generation router, local web studio, JSON CLI, and MCP
server shipped as a single signed binary per platform (`bin/Numera-Gen.exe` on Windows,
`bin/Numera-Gen` on Linux). It connects your MCP hosts to explicitly selected image, video, audio,
and 3D providers without replacing your host chat model, retrying paid requests, uploading hidden
files, or falling back to a different model.

## What changed in 2.9.0

- **In-dropdown searchable pickers and faster Studio navigation:** Create's Connection and Model dropdowns now embed the search input inside the popover with keyboard navigation, clear/empty states, and submit blocking on zero matches. Static assets (`studio.css`, `studio.js`, `logo.png`) serve `ETag` / `Cache-Control` with `304 Not Modified`, Tokio runs 4 worker threads, and the connection monitor waits for two consecutive failures before showing an offline warning, stopping `"Connecting..."` flashes when switching providers.
- **Instant, reliable Google Flow (`gflow-cli v0.124.0`):** `config/router.json` accepts `auth.type == "none"` for `flow` (`engine: "gflow"`). `GET /providers/flow` reads a 60-second `gflow_cache` or fast pure-PATH lookup instead of running blocking `gflow` subprocesses on every click. Check status, Install, and Update run asynchronously with bounded timeouts, display the latest upstream release tag and button busy labels, and parse JSON output paths safely with symlink checks and magic-byte MIME sniffing.
- **Accurate provider wire contracts:** `fal` normalizes exact integral floats to JSON integers; Replicate splits `veo-3.1-fast` vs `veo-3.1` and updates `flux-kontext-pro`/`max`, `ideogram-4-5/4-6-precise-edit`, `restore-image`, `hunyuan-3d-3.6`, `kling-v3-motion-control`, and `kling-v4.5-preview`; Alibaba `qwen-speech` nests `text`/`voice`/`format`/`sample_rate`/`rate`/`bit_rate` inside `"input"` with `0.5..=2.0` speed and format-specific sample rates; direct Gemini Lyria supports inline refs and `output_format`; `PromptRule` hides the main prompt on `venice-upscale`; and `max_output_count` reflects per-model limits (`fireworks: 1`, `venice: 4`).
- **Stricter pricing, discovery, and Studio polish:** removed cross-provider `find_any` cost fallbacks and `.clamp(1, 16)` in `usage::estimate_cost`; hard budget caps now block unknown-cost models when enforcement is enabled; `/models` discovery classifies metadata first with `DiscoveryPage` truncation notices; custom HTTPS icons use `referrerpolicy="no-referrer"` and `data-fallback-src`; `strip_windows_unc` cleans output paths on creation; `#create-compose-form` uses `novalidate` for inline empty-prompt feedback; TTS routes show a voice-direction placeholder hint; and `docs/testing/route-coverage-report.json` tracks all **45 providers** and **1,669 routes**.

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
[Releases](https://github.com/KiaroSama/Numera-Gen-MCP/releases/tag/v2.9.0):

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

Version `2.9.0` exposes **20 tools** shared identically across Studio, CLI (`Numera-Gen call TOOL`),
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

## 45 provider profiles & creative handoffs

The packaged catalog (`native/router/catalog/providers.json`) covers image, video, audio,
soundtrack, and 3D routes without a chatbot catalog, preserving provider-specific limits (such as
Google Nano Banana up to `8K`, Venice up to `4K`, and local ComfyUI `Unlimited`). Connectable API,
keyless local, and encrypted browser-`Cookie` session routes include OpenAI, fal, NovelAI, Kling,
Higgsfield, DeepInfra, OpenRouter, Google Gemini/Vertex, Google Flow, Black Forest Labs, xAI,
Adobe Firefly, Hugging Face, PixAI, Venice, Uncensored.com, Civitai, Civitai.red, Lovart,
Midjourney · Niji, Meshy, Tripo, Ideogram, ElevenLabs, Stability AI, Replicate, Runway,
Surplus Intelligence, Meta Muse, Recraft, Luma, MiniMax · Hailuo, Suno, Udio, Topaz Labs,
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

Source builds pin **Rust 1.100.1** (`rust-toolchain.toml`):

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
