# Loopback HTTP transport and local menu

Alongside stdio `bridge`, **Numera Gen `2.2.0`** includes an optional foreground loopback
Streamable HTTP MCP endpoint served directly by `bin/Numera-Gen.exe` (Windows) or `bin/Numera-Gen`
(Linux).

## Starting the HTTP server

```pwsh
# Using the launcher or binary directly
numeragen http
.\bin\Numera-Gen.exe http
```

- Default endpoint: `http://127.0.0.1:1969/mcp` (loopback only; never exposed on `0.0.0.0`).
- Authentication: requires a private local Bearer token stored under `config/http-token`.
- Stop with `Ctrl+C`.

## Local Studio vs HTTP MCP

- **`numeragen` / `Numera-Gen studio`:** English browser workspace on default port **`22500`**
  (`--port N` overrides; `--open` launches the default browser).
- **`numeragen http` / `Numera-Gen http`:** Streamable HTTP MCP transport on port **`1969`** for
  HTTP-capable MCP clients.
- **`Numera-Gen menu`:** interactive console menu for inspecting or updating local HTTP settings.

Both stdio `bridge` and HTTP `/mcp` serve the exact same **20 tools** with identical validation,
receipt persistence, and secret redaction. See [STUDIO.md](STUDIO.md) and
[CONFIGURATION.md](CONFIGURATION.md).
