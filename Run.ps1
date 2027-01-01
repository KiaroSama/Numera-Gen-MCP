#requires -Version 7.3
[CmdletBinding(PositionalBinding = $false)]
param(
    [Parameter(ValueFromRemainingArguments = $true)]
    [AllowEmptyString()]
    [string[]]$ForwardArgs
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandArgumentPassing = 'Standard'
$utf8 = [System.Text.UTF8Encoding]::new($false)
$OutputEncoding = $utf8
[Console]::OutputEncoding = $utf8
[Console]::InputEncoding = $utf8
$previousRoot = $env:NUMERA_PROJECT_ROOT
$exitCode = 1
$knownSubcommands = @(
    'bridge', 'http', 'call', 'readiness', 'diagnose', 'menu', 'register',
    'setup', 'protect-secret', 'identity', 'bounded', 'cloudflare-relay',
    'usage', 'gif', 'gflow', '--version', 'version', '--logo', '--help', 'help'
)
try {
    if (-not $env:NUMERA_PROJECT_ROOT) { $env:NUMERA_PROJECT_ROOT = $PSScriptRoot }
    $binName = if ($IsWindows) { 'Numera-Gen.exe' } else { 'Numera-Gen' }
    $nativeBinary = Join-Path $PSScriptRoot (Join-Path 'bin' $binName)
    if (-not (Test-Path -LiteralPath $nativeBinary -PathType Leaf)) {
        throw "Native binary not found at $nativeBinary. Build or extract $binName into bin/."
    }
    $invokeArgs = @()
    if (-not $ForwardArgs -or $ForwardArgs.Count -eq 0) {
        try { $Host.UI.RawUI.WindowTitle = 'Numera Gen Studio' } catch { }
        $invokeArgs = @('studio', '--open')
    } elseif ($ForwardArgs[0] -eq 'studio') {
        $rest = if ($ForwardArgs.Count -gt 1) { @($ForwardArgs[1..($ForwardArgs.Count - 1)]) } else { @() }
        if ($rest -contains '--no-open' -or $rest -contains '--no-browser' -or $rest -contains '--open') {
            $invokeArgs = @('studio') + $rest
        } else {
            $invokeArgs = @('studio', '--open') + $rest
        }
    } elseif ($knownSubcommands -contains $ForwardArgs[0]) {
        $invokeArgs = @($ForwardArgs)
    } else {
        try { $Host.UI.RawUI.WindowTitle = 'Numera Gen Studio' } catch { }
        if ($ForwardArgs -contains '--no-open' -or $ForwardArgs -contains '--no-browser' -or $ForwardArgs -contains '--open') {
            $invokeArgs = @('studio') + @($ForwardArgs)
        } else {
            $invokeArgs = @('studio', '--open') + @($ForwardArgs)
        }
    }
    & $nativeBinary @invokeArgs
    $exitCode = $LASTEXITCODE
} catch {
    [Console]::Error.WriteLine("Numera Gen launcher failed: $($_.Exception.Message)")
    $exitCode = 1
} finally {
    $env:NUMERA_PROJECT_ROOT = $previousRoot
}
exit $exitCode
