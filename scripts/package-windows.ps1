# Builds the Windows NSIS per-user installer and a portable zip.
# Usage: pwsh -File scripts/package-windows.ps1 [-OutDir dist-windows]
param(
    [string]$OutDir = 'dist-windows'
)

$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$cockpit = Join-Path $repoRoot 'apps/cockpit'
$tauriDir = Join-Path $cockpit 'src-tauri'
$targetRelease = Join-Path $repoRoot 'target/release'

if (-not [System.IO.Path]::IsPathRooted($OutDir)) {
    $OutDir = Join-Path $repoRoot $OutDir
}

$conf = Get-Content -LiteralPath (Join-Path $tauriDir 'tauri.conf.json') -Raw | ConvertFrom-Json
$version = $conf.version
if (-not $version) { throw 'No version in tauri.conf.json' }

Push-Location -LiteralPath $cockpit
try {
    pnpm install --frozen-lockfile
    if ($LASTEXITCODE -ne 0) { throw "pnpm install failed with exit code $LASTEXITCODE" }

    pnpm tauri build --features custom-protocol
    if ($LASTEXITCODE -ne 0) { throw "pnpm tauri build failed with exit code $LASTEXITCODE" }
}
finally {
    Pop-Location
}

Write-Host "Release executables in ${targetRelease}:"
Get-ChildItem -LiteralPath $targetRelease -Filter '*.exe' | ForEach-Object { Write-Host "  $($_.Name) ($($_.Length) bytes)" }

$nsisDir = Join-Path $targetRelease 'bundle/nsis'
$setup = Get-ChildItem -LiteralPath $nsisDir -Filter '*-setup.exe' -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -like "*${version}*" } | Select-Object -First 1
if (-not $setup) { throw "NSIS setup exe for version $version not found in $nsisDir" }

$exe = Join-Path $targetRelease 'tony-the-cat.exe'
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "Built executable not found: $exe" }

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$setupOut = Join-Path $OutDir "TonyTheCat_${version}_x64-setup.exe"
Copy-Item -LiteralPath $setup.FullName -Destination $setupOut -Force

$zipOut = Join-Path $OutDir "TonyTheCat_${version}_x64_portable.zip"
if (Test-Path -LiteralPath $zipOut) { Remove-Item -LiteralPath $zipOut -Force }
Compress-Archive -LiteralPath $exe -DestinationPath $zipOut

foreach ($artifact in @($setupOut, $zipOut)) {
    if (-not (Test-Path -LiteralPath $artifact -PathType Leaf)) { throw "Missing artifact: $artifact" }
    Write-Host "Created $artifact ($((Get-Item -LiteralPath $artifact).Length) bytes)"
}
