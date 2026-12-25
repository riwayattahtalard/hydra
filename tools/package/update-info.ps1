# Dev-OS fork: marelle-windows.yml, the file Marelle reads to find its
# updates (crates/hydra-update/src/ours.rs), for the zip of a release. It
# goes on the GitHub release beside the zip, under the tag neo-v<version>.
#   powershell -File tools/package/update-info.ps1 -Zip <zip> [-Version <version>]
param([Parameter(Mandatory)][string]$Zip, [string]$Version = "")
$ErrorActionPreference = "Stop"
$repo = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
if (-not $Version) { $Version = (Get-Content (Join-Path $repo "VERSION") -Raw).Trim() }
$file = Get-Item -LiteralPath $Zip
if ($file.Name -notlike "*-$Version-*") { throw "$($file.Name) isn't version $Version" }
$stream = [IO.File]::OpenRead($file.FullName)
$sha = [Security.Cryptography.SHA512]::Create()
try { $hash = [Convert]::ToBase64String($sha.ComputeHash($stream)) } finally { $stream.Dispose(); $sha.Dispose() }
$url = "https://github.com/riwayattahtalard/marelle/releases/download/neo-v$Version/$($file.Name)"
$lines = "version: $Version", "files:", "  - url: $url", "    sha512: $hash", "    size: $($file.Length)", "releaseDate: '$([DateTime]::UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ"))'"
$out = Join-Path $file.DirectoryName "marelle-windows.yml"
[IO.File]::WriteAllText($out, ($lines -join "`n") + "`n", [Text.UTF8Encoding]::new($false))
Get-Item $out
