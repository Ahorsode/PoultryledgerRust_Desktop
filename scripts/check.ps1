<#
.SYNOPSIS
  Checks and builds everything: the Rust workspace, the desktop UI and the web app.
  Stops at the first failure. Run after every meaningful change.

.PARAMETER WebRoot
  Path to the web app (poultry-pms). Defaults to the sibling folder ..\..\poultry-pms.

.PARAMETER SkipWeb
  Skip the web app checks (CI for this repo, or when the web checkout is absent).
#>
[CmdletBinding()]
param(
  [string]$WebRoot = (Join-Path $PSScriptRoot '..\..\poultry-pms'),
  [switch]$SkipWeb
)

# 'Continue', not 'Stop': Windows PowerShell 5.1 turns any stderr line from a native tool
# (cargo, npm, tauri) into a terminating error. Failures are detected by exit code instead.
$ErrorActionPreference = 'Continue'
$desktop = Resolve-Path (Join-Path $PSScriptRoot '..')

function Invoke-Step {
  param([string]$Name, [string]$Dir, [scriptblock]$Run)
  Write-Host "`n==> $Name" -ForegroundColor Cyan
  Push-Location $Dir
  try {
    & $Run
    if ($LASTEXITCODE -ne 0) { throw "$Name failed (exit $LASTEXITCODE)" }
  } finally {
    Pop-Location
  }
}

$started = Get-Date

# --- desktop -----------------------------------------------------------------
if (-not (Test-Path (Join-Path $desktop 'ui\node_modules'))) {
  Invoke-Step 'npm ci (ui)' $desktop { npm --prefix ui ci }
}
# Tauri's build script needs ui/dist to exist before clippy/test compile the app crate.
if (-not (Test-Path (Join-Path $desktop 'ui\dist\index.html'))) {
  Invoke-Step 'ui build (first run)' $desktop { npm --prefix ui run build }
}

Invoke-Step 'cargo fmt --check'  $desktop { cargo fmt --all --check }
Invoke-Step 'cargo clippy'       $desktop { cargo clippy --workspace --all-targets -- -D warnings }
Invoke-Step 'cargo test'         $desktop { cargo test --workspace }

# ts-rs regenerates ui/src/bindings during cargo test; the result must match what is
# in git (committed or staged). Unstaged or untracked changes mean the TS types drifted.
if (Test-Path (Join-Path $desktop '.git')) {
  Invoke-Step 'bindings up to date' $desktop {
    $changed = @(git diff --name-only -- ui/src/bindings) + @(git ls-files --others --exclude-standard -- ui/src/bindings)
    if ($changed) {
      Write-Host $changed
      throw 'ui/src/bindings changed after cargo test: stage or commit the regenerated TypeScript types'
    }
    $global:LASTEXITCODE = 0
  }
}

Invoke-Step 'ui typecheck' $desktop { npm --prefix ui run typecheck }
Invoke-Step 'ui test'      $desktop { npm --prefix ui run test }
Invoke-Step 'ui build'     $desktop { npm --prefix ui run build }

# --- web app -----------------------------------------------------------------
if ($SkipWeb) {
  Write-Host "`n(skipping web app checks)" -ForegroundColor Yellow
} elseif (-not (Test-Path (Join-Path $WebRoot 'package.json'))) {
  throw "Web app not found at $WebRoot. Pass -WebRoot <path> or -SkipWeb."
} else {
  $web = Resolve-Path $WebRoot
  Invoke-Step 'web type-check' $web { npm run type-check }
  Invoke-Step 'web lint'       $web { npm run lint }
  Invoke-Step 'web test:ci'    $web { npm run test:ci }
}

$secs = [int]((Get-Date) - $started).TotalSeconds
Write-Host "`nAll checks passed in ${secs}s." -ForegroundColor Green
