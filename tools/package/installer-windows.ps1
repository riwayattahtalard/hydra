# Dev-OS fork: the Windows installer (Hydra-Neo-<version>-setup.exe) from
# the newest package package-windows.ps1 made, with Inno Setup 6 (ISCC.exe).
#   powershell -File tools/package/installer-windows.ps1 [-PackageDir <dir>]
param([string]$PackageDir = "")
$ErrorActionPreference = "Stop"
$repo = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$out = Join-Path $repo "target\package"
if (-not $PackageDir) {
  $PackageDir = Get-ChildItem $out -Directory -Filter "Hydra-Neo-*-windows-x64" |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
}
$source = Join-Path $PackageDir "Hydra"
if (-not (Test-Path (Join-Path $source "Hydra Neo.exe"))) { throw "no Hydra Neo.exe in $source" }
$iscc = @(
  "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
  "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup 6 not found (winget install JRSoftware.InnoSetup)" }
$version = (Get-Content (Join-Path $repo "VERSION") -Raw).Trim()
& $iscc "/DSourceDir=$source" "/DAppVersion=$version" "/DOutputDir=$out" (Join-Path $repo "packaging\windows\hydra-neo.iss")
if ($LASTEXITCODE -ne 0) { throw "ISCC failed ($LASTEXITCODE)" }
Get-Item (Join-Path $out "Hydra-Neo-$version-setup.exe")
