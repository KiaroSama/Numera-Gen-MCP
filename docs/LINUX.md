# Linux setup

Signed native Linux archives (`x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`) ship the
single binary `bin/Numera-Gen` plus the POSIX launcher `run.sh`. Download the matching archive and
`.sha256` sidecar from [Releases](https://github.com/KiaroSama/Numera-Gen-MCP/releases/tag/v2.5.0),
verify the checksum, and extract into a writable folder.

No Node, Python, or Rust installation is required to run `bin/Numera-Gen` (only the optional
ComfyUI custom node uses Python).

## Launching Studio

```sh
# Default port 22500 (prints link and opens default browser via xdg-open)
./run.sh

# Custom port
./run.sh --port 21500

# Headless / SSH
./run.sh --no-browser
# Alias: ./run.sh --no-open
```

## Configuration (`config/router.json`)

Managed settings live at `<installation-root>/config/router.json`. Credentials are stored under
`config/credentials/` with owner-only permissions:

```sh
chmod 600 config/router.json config/credentials/*
```

Cloudflare Relay auth secrets use `secretFile` (or `secretEnv`). The Cloudflare API token used during
`cloudflare-relay deploy` is never stored on disk.

## Registering MCP hosts

Point your MCP host to the absolute path of `bin/Numera-Gen` with `args: ["bridge"]` and
`NUMERA_CONFIG` set to `<installation-root>/config/router.json`.

Claude Code:

```sh
claude mcp add --transport stdio --scope user Numera-Gen-mcp \
  -e NUMERA_CONFIG="$PWD/config/router.json" -- "$PWD/bin/Numera-Gen" bridge
```

Codex:

```sh
codex mcp add Numera-Gen-mcp -- "$PWD/bin/Numera-Gen" bridge
```

Check local startup without making any provider calls:

```sh
./bin/Numera-Gen readiness --config "$PWD/config/router.json"
```

Managed temporary and cache files live inside `<installation-root>/.runtime/temp` and
`.runtime/cache`. Optional loopback HTTP transport runs via `./bin/Numera-Gen http` on
`127.0.0.1:1969/mcp` with a local Bearer token. See [HTTP.md](HTTP.md),
[CONFIGURATION.md](CONFIGURATION.md), and [STUDIO.md](STUDIO.md).
