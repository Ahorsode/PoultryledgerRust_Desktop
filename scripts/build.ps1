<#
.SYNOPSIS
  Builds the Windows installers (NSIS .exe and MSI) with the Tauri CLI.
  Output: target\release\bundle\{nsis,msi}\
#>
[CmdletBinding()]
param(
  # Extra arguments passed to `tauri build`, e.g. -TauriArgs '--bundles','nsis'
  [string[]]$TauriArgs = @()
)

# 'Continue', not 'Stop': Windows PowerShell 5.1 turns any stderr line from a native tool
# (cargo, npm, tauri) into a terminating error. Failures are detected by exit code instead.
$ErrorActionPreference = 'Continue'
$desktop = Resolve-Path (Join-Path $PSScriptRoot '..')

if (-not (Test-Path (Join-Path $desktop 'ui\node_modules'))) {
  npm --prefix (Join-Path $desktop 'ui') ci
  if ($LASTEXITCODE -ne 0) { throw 'npm ci failed' }
}

$tauri = Join-Path $desktop 'ui\node_modules\.bin\tauri.cmd'
Push-Location (Join-Path $desktop 'app')
try {
  & $tauri build @TauriArgs
  if ($LASTEXITCODE -ne 0) { throw "tauri build failed (exit $LASTEXITCODE)" }
} finally {
  Pop-Location
}

$bundle = Join-Path $desktop 'target\release\bundle'
Write-Host "`nInstallers:" -ForegroundColor Green
Get-ChildItem $bundle -Recurse -Include *.exe, *.msi | ForEach-Object { Write-Host "  $($_.FullName)" }
