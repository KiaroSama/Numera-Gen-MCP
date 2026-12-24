# Windows and WSL setup

Signed native Windows archives (`x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc`) ship the
single binary `bin/Numera-Gen.exe` plus `Install-NumeraGenCommand.ps1` and `Run.ps1`. Download the
matching archive and `.sha256` sidecar from
[Releases](https://github.com/KiaroSama/Numera-Gen-MCP/releases/tag/v2.4.0), verify the checksum,
and extract into a writable folder.

## Installing the `numeragen` command (PowerShell 7+)

Run once from the extracted folder to add `function numeragen` to your PowerShell 7 profile:

```pwsh
pwsh -NoProfile -File .\Install-NumeraGenCommand.ps1
```

Open a new PowerShell 7 terminal:

```pwsh
# Starts Studio on default port 22500, prints the local URL, and opens your browser
numeragen

# Starts Studio on a custom port
numeragen --port 21500

# Runs any CLI subcommand directly
numeragen readiness --config "G:\path\to\Numera Gen MCP\config\router.json"
numeragen cloudflare-relay check --connection default --config "G:\path\to\Numera Gen MCP\config\router.json"
```

You can also invoke `.\Run.ps1` directly without touching your PowerShell profile.

## Secrets and paths

- Windows stores credentials and Cloudflare Relay secrets as CurrentUser DPAPI hex files under
  `config/credentials/` (`secretDpapiFile`). DPAPI files are tied to the same Windows user and
  cannot be decrypted on Linux.
- Managed temporary and cache directories live at `<installation-root>\.runtime\temp` and
  `\.runtime\cache`.
- Windows supports declared absolute local and UNC input paths and rejects device paths and
  alternate data streams.

## WSL

WSL runs as a separate Linux environment. Use the native Windows binary (`bin/Numera-Gen.exe`) for
Windows desktop hosts, or extract the native Linux archive (`bin/Numera-Gen`) inside WSL with Linux
paths and `0600` private secret files. Do not mix Windows DPAPI files or runtime temp directories
across OS boundaries.
