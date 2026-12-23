#requires -Version 7.3
[CmdletBinding()]
param(
    # Tests and portable shells can select one explicit profile. The default is
    # the current user's PowerShell 7 profile, never a system-wide PATH change.
    [string]$ProfilePath = $PROFILE.CurrentUserCurrentHost
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandArgumentPassing = 'Standard'
$utf8 = [System.Text.UTF8Encoding]::new($false, $true)
$cliName = if ($IsWindows) { 'Numera-Gen.exe' } else { 'Numera-Gen' }
$cliBinary = Join-Path $PSScriptRoot (Join-Path 'bin' $cliName)
$launcher = Join-Path $PSScriptRoot 'Run.ps1'
if (-not (Test-Path -LiteralPath $launcher -PathType Leaf)) { throw 'Run.ps1 was not found beside this installer.' }
if (-not (Test-Path -LiteralPath $cliBinary -PathType Leaf)) {
    [Console]::Error.WriteLine("Note: $cliBinary is not present yet; place $cliName in bin/ before running numeragen.")
}
$pwshPath = (Get-Process -Id $PID).Path
$begin = '# BEGIN numeragen command'
$end = '# END numeragen command'
$escapedLauncher = $launcher.Replace("'", "''")
$escapedPwsh = $pwshPath.Replace("'", "''")
$block = @"
$begin
function numeragen {
    `$PSNativeCommandArgumentPassing = 'Standard'
    & '$escapedPwsh' -NoLogo -NoProfile -File '$escapedLauncher' @args
    `$global:LASTEXITCODE = `$LASTEXITCODE
}
$end
"@

$directory = Split-Path -Parent $ProfilePath
if (-not $directory) { throw 'ProfilePath must include a parent directory.' }
[System.IO.Directory]::CreateDirectory($directory) | Out-Null
$encoding = $utf8
$content = ''
if (Test-Path -LiteralPath $ProfilePath -PathType Leaf) {
    $reader = [System.IO.StreamReader]::new($ProfilePath, $utf8, $true)
    try {
        $content = $reader.ReadToEnd()
        $encoding = $reader.CurrentEncoding
    } finally { $reader.Dispose() }
}
$newline = if ($content.Contains("`r`n")) { "`r`n" } elseif ($content.Contains("`n")) { "`n" } else { [Environment]::NewLine }
$block = ($block -replace "`r?`n", $newline).TrimEnd("`r", "`n")
$pattern = [regex]::Escape($begin) + '(?s).*?' + [regex]::Escape($end)
if ([regex]::IsMatch($content, $pattern)) {
    $replaceBlock = { param($match) $block }.GetNewClosure()
    $replacement = [System.Text.RegularExpressions.MatchEvaluator]$replaceBlock
    $content = [regex]::Replace($content, $pattern, $replacement)
} elseif ([string]::IsNullOrWhiteSpace($content)) {
    $content = $content + $block + $newline
} else {
    if (-not $content.EndsWith("`n")) { $content += $newline }
    $content += $newline + $block + $newline
}
$tempPath = Join-Path $directory ('.numeragen-profile-' + [Guid]::NewGuid().ToString('N') + '.tmp')
try {
    [System.IO.File]::WriteAllText($tempPath, $content, $encoding)
    [System.IO.File]::Move($tempPath, $ProfilePath, $true)
} finally {
    if (Test-Path -LiteralPath $tempPath) { Remove-Item -LiteralPath $tempPath -Force }
}
[Console]::Error.WriteLine("Registered numeragen command (bin/$cliName, default Studio port 22500) in $ProfilePath. Open a new PowerShell 7 terminal.")
