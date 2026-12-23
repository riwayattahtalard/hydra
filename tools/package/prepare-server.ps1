# Dev-OS fork: puts the user's own server (server/) and the Node that runs it
# in a package, so Marelle can run it on this PC (hydra-core's
# local_server.rs): <Dest>\src, package.json, node_modules\ws, node.exe and
# their licenses. Node is the official build, checked against its hash and
# kept in .cache/ for the next time. About 88 MB, 35 in the zip.
#
#   powershell -File tools/package/prepare-server.ps1 -Dest <folder>
param([Parameter(Mandatory)][string]$Dest)
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$version = "v22.24.0"
$sha256 = "4263b6f719b291ceec663d4416100e745429f3981e76eb97d362409e635e3366"

$repo = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$server = Join-Path $repo "server"
$name = "node-$version-win-x64"
$cache = Join-Path $repo ".cache\node"
$archive = Join-Path $cache "$name.zip"
New-Item -ItemType Directory -Force $cache | Out-Null

function Test-Archive { (Test-Path $archive) -and (Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash -eq $sha256 }
if (-not (Test-Archive)) {
  Invoke-WebRequest -UseBasicParsing -Uri "https://nodejs.org/dist/$version/$name.zip" -OutFile $archive
  if (-not (Test-Archive)) { Remove-Item -Force $archive; throw "$name.zip: hash mismatch" }
}
$unpacked = Join-Path $cache $name
if (-not (Test-Path (Join-Path $unpacked "node.exe"))) {
  # Windows' own tar: far faster than Expand-Archive on npm's many files
  & "$env:SystemRoot\System32\tar.exe" -xf $archive -C $cache
  if ($LASTEXITCODE -ne 0) { throw "$name.zip could not be unpacked" }
}
$node = Join-Path $unpacked "node.exe"

New-Item -ItemType Directory -Force $Dest | Out-Null
Copy-Item -Recurse (Join-Path $server "src") $Dest
foreach ($file in "package.json", "package-lock.json") { Copy-Item (Join-Path $server $file) $Dest }
Push-Location $Dest
try {
  # What it runs with (ws), from the lock file
  & $node (Join-Path $unpacked "node_modules\npm\bin\npm-cli.js") ci --omit=dev --ignore-scripts --no-audit --no-fund --loglevel=error
  if ($LASTEXITCODE -ne 0) { throw "npm ci failed ($LASTEXITCODE)" }
} finally {
  Pop-Location
}
Copy-Item $node $Dest
Copy-Item (Join-Path $unpacked "LICENSE") (Join-Path $Dest "LICENSE-node.txt")
"Marelle's server with Node {0}: {1:N0} MB" -f $version, ((Get-ChildItem -Recurse -File $Dest | Measure-Object Length -Sum).Sum / 1MB)
