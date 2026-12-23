# Claude Desktop and Claude Code

Numera Gen `2.1.0` ships a single signed native binary per platform: `bin/Numera-Gen.exe` on Windows
and `bin/Numera-Gen` on Linux (x64 and ARM64). No Node, Python, or Rust runtime is required to run
the server.

Register only the `Numera-Gen-mcp` entry pointing to `bin/Numera-Gen.exe` (or `bin/Numera-Gen`)
with `args: ["bridge"]` and `NUMERA_CONFIG` pointing to your absolute `config/router.json`. Back up
your host config before editing and never paste API keys into host configuration files.

## Claude Desktop (`claude_desktop_config.json`)

```json
{
  "mcpServers": {
    "Numera-Gen-mcp": {
      "command": "C:/tools/Numera Gen MCP/bin/Numera-Gen.exe",
      "args": ["bridge"],
      "env": {
        "NUMERA_CONFIG": "C:/tools/Numera Gen MCP/config/router.json"
      }
    }
  }
}
```

## Claude Code

```pwsh
claude mcp add --transport stdio --scope user Numera-Gen-mcp `
  -e "NUMERA_CONFIG=C:/tools/Numera Gen MCP/config/router.json" `
  -- "C:/tools/Numera Gen MCP/bin/Numera-Gen.exe" bridge
```

On Linux, substitute `$PWD/bin/Numera-Gen` and `$PWD/config/router.json`.

## Verification after restart

After restarting Claude, call `health_check`, `list_connections`, `list_models`, and
`get_model_capabilities` before approving any generation request. All **20 tools** are exposed over
stdio (`bridge`) and match Studio (`numeragen`) and CLI (`Numera-Gen call TOOL`).

See [CONFIGURATION.md](CONFIGURATION.md), [STUDIO.md](STUDIO.md), and
[WINDOWS-WSL.md](WINDOWS-WSL.md).
