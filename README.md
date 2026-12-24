# Numera Gen

<div align="center">

<img src="docs/assets/logo.png" alt="Numera Gen logo" width="240" />

[![CI](https://img.shields.io/github/actions/workflow/status/KiaroSama/Numera-Gen-MCP/ci.yml?branch=main&label=CI&style=flat-square)](https://github.com/KiaroSama/Numera-Gen-MCP/actions/workflows/ci.yml)
[![coverage](https://img.shields.io/endpoint?url=https://kiarosama.github.io/Numera-Gen-MCP/badges/coverage.json&style=flat-square)](https://github.com/KiaroSama/Numera-Gen-MCP/actions/workflows/ci.yml)
[![Gitleaks](https://img.shields.io/github/actions/workflow/status/KiaroSama/Numera-Gen-MCP/gitleaks.yml?branch=main&label=Gitleaks&style=flat-square)](https://github.com/KiaroSama/Numera-Gen-MCP/actions/workflows/gitleaks.yml)
[![License GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-16a34a?style=flat-square)](LICENSE)
[![Release v2.3.0](https://img.shields.io/badge/release-v2.3.0-ea580c?style=flat-square)](https://github.com/KiaroSama/Numera-Gen-MCP/releases/tag/v2.3.0)
[![Rust 1.100.1](https://img.shields.io/badge/rust-1.100.1-8b5cf6?style=flat-square)](rust-toolchain.toml)
[![Platform Windows and Linux x64 and ARM64](https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%C2%B7%20x64%20%7C%20ARM64-0891b2?style=flat-square)](.github/workflows/ci.yml)
[![Single binary Numera-Gen](https://img.shields.io/badge/binary-Numera--Gen-dc2626?style=flat-square)](#installation-and-setup)
[![Documentation](https://img.shields.io/badge/docs-Markdown-4f46e5?style=flat-square)](docs/CONFIGURATION.md)
[![Repo size](https://img.shields.io/github/repo-size/KiaroSama/Numera-Gen-MCP?style=flat-square&color=ca8a04)](.)
[![Built with rmcp 3.17.0](https://img.shields.io/badge/built%20with-rmcp%203.17.0-be185d?style=flat-square)](Cargo.toml)
[![Media formats: PNG, JPEG, WebP and GIF images, MP4 video, WAV audio and GLB 3D](https://img.shields.io/badge/media%20formats-PNG%20JPEG%20WebP%20GIF%20%C2%B7%20MP4%20%C2%B7%20WAV%20%C2%B7%20GLB-65a30d?style=flat-square)](#media-formats-and-modes)
[![Image and video modes: text to image, image to image edit and mask, text to video, image to video, video to video and video to audio](https://img.shields.io/badge/image%20%26%20video%20modes-text%E2%86%92image%20%C2%B7%20image%E2%86%92image%20%28edit%2C%20mask%29%20%C2%B7%20text%E2%86%92video%20%C2%B7%20image%E2%86%92video%20%C2%B7%20video%E2%86%92video%20%C2%B7%20video%E2%86%92audio-3068b7?style=flat-square)](#media-formats-and-modes)
[![Audio and 3D modes: text to audio, audio to audio, video to audio, text to 3D, image to 3D and 3D to 3D](https://img.shields.io/badge/audio%20%26%203D%20modes-text%E2%86%92audio%20%C2%B7%20audio%E2%86%92audio%20%C2%B7%20video%E2%86%92audio%20%C2%B7%20text%E2%86%923D%20%C2%B7%20image%E2%86%923D%20%C2%B7%203D%E2%86%923D-475569?style=flat-square)](#media-formats-and-modes)
[![32 providers and 20 MCP tools](https://img.shields.io/badge/catalog-32%20providers%20%C2%B7%2020%20MCP%20tools-0f766e?style=flat-square)](#mcp-tools)
[![Support donations](https://img.shields.io/badge/Support-donations-d04a9a?style=flat-square)](#donate)

</div>

**Numera Gen** is a pure-Rust AI media-generation router, local web studio, JSON CLI, and MCP
server shipped as a single signed binary per platform (`bin/Numera-Gen.exe` on Windows,
`bin/Numera-Gen` on Linux). It connects your MCP hosts to explicitly selected image, video, audio,
and 3D providers without replacing your host chat model, retrying paid requests, uploading hidden
files, or falling back to a different model.

## What changed in 2.3.0

- **Blue & Purple Studio UI with full-width layout:** restored the v2.1 + logo Blue & Purple
  palette (dark default plus clean light mode), raised base typography to `16px/1.55`, widened
  workspace pages across ultrawide screens, and kept the left rail, header, and right preview
  sticky while scrolling. Removed redundant `Loopback only` and `Local · Private` badges.
- **Directional theme sweep & live connection indicator:** clicking the Light/Dark toggle runs a
  `godverify.com`-style directional sweep (`rtl` Dark→Light, `ltr` Light→Dark) with instant
  reduced-motion fallback. Polling `GET /ping` flips the header pill to a pulsing amber
  `Connecting...` badge whenever the launcher disconnects.
- **OmniRoute-style Providers Hub & compatible gateways:** sorted all 32 catalog providers
  alphabetically (A→Z) and fixed the `Google Gemini` / `Vertex` resolution badge bug so they show
  **`8K`** instead of `1K`. Cards open `/providers/<id>` detail pages with connections, access
  checks, models, and read-only **`Import from /models`** discovery. Added
  `+ Add OpenAI Compatible` and `+ Add Anthropic Compatible` dialogs supporting custom HTTPS
  `Icon URL` validation.
- **Sidebar search, pinning, Library paths & fullscreen zoom:** added live sidebar filtering,
  collapsible groups, `localStorage`-persisted pinned items, selectable full file paths with
  one-click copy in Library details, and a fullscreen magnifying-glass zoom/pan lightbox.
- **Pure-Rust Animated GIF Maker & expanded provider modes:** added local GIF89a encoding for
  multi-frame sequences and spritesheets across Studio (`/library?tab=gif`), CLI
  (`Numera-Gen gif`), and MCP (`generate_media` `mode: "image-to-gif"`). Updated catalog routes
  for NovelAI V5, PixAI, BFL FLUX 3.1, Venice, Niji 8, and Anima LoRA (106 rows total).
- **Strict TypeScript client & catalog speedups:** moved Studio interactions into strict
  TypeScript (`native/studio/client/studio.ts`, compiled with Node native type stripping and
  checked in CI via `tsc`, `oxlint`, and `oxfmt`), precomputed O(1) catalog indices and
  `ProviderSummary` tiers, and canonicalized `outputDir` once per Library page render.

## What changed in 2.2.0

- **OmniRoute Editions Studio redesign (Obsidian + Copper + Light theme):** rebuilt Studio with a
  grouped sidebar, **Overview (`/home`)** dashboard with live KPI cards, **Providers Hub
  (`/providers`)** covering all 32 catalog profiles with category filters and search, and a zero-JS
  dark/light theme toggle cookie.
- **33 embedded provider brand SVG icons:** added crisp vector marks for all 32 catalog providers
  plus Cloudflare Relay served from `GET /provider-icon/<id>.svg` and rendered across Providers,
  Models, Create, Connections, Setup, Jobs, Usage, and Relay.
- **Full `Create` composer controls:** smart gateway-prefix model matching (`openai/`, `cx/`,
  `deepinfra/`, `google/`, `antigravity/`, `bfl/`, `fal-ai/`) plus always-visible Aspect Ratio pill
  radios, Resolution/Size presets (`1024x1024`–`4K` + custom W×H), Quality, Output Format, Output
  Count, Background, Seed, Negative Prompt, Video/Audio/3D/Sampling controls, and a live estimated
  cost chip before submission.
- **Usage, Costs, Provider Balances & Spending Caps (`/usage`, `Numera-Gen usage`):** tracks
  estimated cost before generation, actual cost after generation (OpenRouter direct `usage.cost`,
  OpenAI/Gemini `usage` token pricing, catalog/baseline fallback), average cost per output, daily
  and monthly totals, read-only balances (OpenRouter `/credits`, NovelAI Anlas), and configurable
  daily/monthly spending caps with optional hard enforcement. Extended `plan_generation`,
  `health_check`, and `configure_connection` (`set_budget`) while preserving exactly 20 MCP tools.
- **Colored TTY logs & Library relocation recovery:** interactive `stderr` logs render ANSI
  colors matching OmniRoute (JSON-lines preserved in `.log` files and non-TTY streams);
  `/jobs?tab=logs` displays colored runtime log entries; `resolve_owned_path` safely heals
  relocated `outputs/` paths while preserving SHA-256 and strict root confinement.
- **Restored media format & mode badges:** returned the pre-v2 media format, image & video modes,
  and audio & 3D modes badges to the README and locked them in contract tests.

## Media formats and modes

| Modality | Output formats | Supported modes |
|---|---|---|
| Image | `PNG`, `JPEG`, `WebP`, `GIF` | `text→image`, `image→image` (edit, mask) |
| Video | `MP4` | `text→video`, `image→video`, `video→video`, `video→audio` |
| Audio | `WAV` (plus `MP3`/`FLAC` where supported) | `text→audio`, `audio→audio`, `video→audio` |
| 3D | `GLB` | `text→3D`, `image→3D`, `3D→3D` |

## What changed in 2.1.0

- **One-command launchers (`numeragen`):** `Install-NumeraGenCommand.ps1`, `Run.ps1`, and `run.sh`
  start the local Studio on default port **`22500`** (override with `--port N`), print the one-time
  loopback URL, and open your default browser automatically.
- **Cloudflare Relay (with Custom Domain support):** deploy a protected Cloudflare Worker proxy relay
  straight from an API token to either your own custom domain (`relay.example.com`, auto-attached
  via Cloudflare Custom Domains — fixing OmniRoute's `workers.dev`-only limitation) or a
  `workers.dev` endpoint, and switch domains anytime without re-entering the secret. The Worker
  enforces random `x-relay-auth` secrets, nonce health probes, and an inline SSRF guard. Your
  Cloudflare API token is never saved or logged.
- **Updated dependencies & clean repo:** bumped `thiserror` to `2.0.24` and `uuid` to `1.30.0`,
  aligned all 15 plugin manifests and Hermes metadata to `2.1.0`, and removed stale v1 references.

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
[Releases](https://github.com/KiaroSama/Numera-Gen-MCP/releases/tag/v2.3.0):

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

Version `2.3.0` exposes **20 tools** shared identically across Studio, CLI (`Numera-Gen call TOOL`),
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

## 32 provider profiles & creative handoffs

The packaged catalog (`native/router/catalog/providers.json`) covers image, video, audio,
soundtrack, and 3D routes without a chatbot catalog, preserving provider-specific limits (such as
Google Nano Banana up to `8K` vs Venice up to `4K`). Supported API routes include OpenAI, fal,
NovelAI, Kling, Higgsfield, DeepInfra, OpenRouter, Google Gemini/Vertex, Black Forest Labs, xAI,
Adobe Firefly, Hugging Face, PixAI, Venice, Uncensored.com, Civitai, Meshy, Tripo, Ideogram,
ElevenLabs, Stability AI, Replicate, Runway, Surplus Intelligence, Meta Muse, and local ComfyUI.
Manual/website-only entries are explicitly labeled and never submit API jobs.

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
