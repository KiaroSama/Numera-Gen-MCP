# Codex setup

Numera Gen `2.2.0` connects to Codex via the single native binary `bin/Numera-Gen.exe` (Windows) or
`bin/Numera-Gen` (Linux) using `args: ["bridge"]` and `NUMERA_CONFIG` pointing to your absolute
`config/router.json`.

Back up `~/.codex/config.toml` before editing and keep provider API keys inside
`config/credentials/` (Windows DPAPI or Linux `0600` files), never inside `config.toml`.

## Example `~/.codex/config.toml` entry

```toml
[mcp_servers.Numera-Gen-mcp]
command = "C:/tools/Numera Gen MCP/bin/Numera-Gen.exe"
args = ["bridge"]
env = { NUMERA_CONFIG = "C:/tools/Numera Gen MCP/config/router.json" }
```

To keep the entry registered on demand without auto-starting on every Codex session, preserve:

```toml
enabled = false
startup_readiness = "catalog"
```

## Local readiness check

```pwsh
.\bin\Numera-Gen.exe readiness --config "C:\tools\Numera Gen MCP\config\router.json"
```

Verify `local_ready: true`, `credentials_ready: true`, and `tool_count: 20` before using the server.
See [CONFIGURATION.md](CONFIGURATION.md) and [STUDIO.md](STUDIO.md).
