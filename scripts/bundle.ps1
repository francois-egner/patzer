# Builds a release binary for Windows and puts it with its fonts into dist\Patzer.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

# Contain the C runtime, so nobody has to install the Visual C++ package,
# and keep the names of this PC's folders out of the published binary.
$env:RUSTFLAGS = "$env:RUSTFLAGS -C target-feature=+crt-static --remap-path-prefix=$env:USERPROFILE=C:\build --remap-path-prefix=$PWD=C:\src".Trim()
cargo build --release --locked --target-dir target\bundle
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$app = 'dist\Patzer'
if (Test-Path $app) { Remove-Item -Recurse -Force $app }
New-Item -ItemType Directory -Force "$app\fonts" | Out-Null
Copy-Item target\bundle\release\patzer.exe "$app\Patzer.exe"
# Pixel arcade fonts (Silkscreen, Departure Mono) with their licences.
Copy-Item assets\fonts\*.ttf, assets\fonts\*.otf, assets\fonts\*.txt "$app\fonts"
Write-Host "Built: $app\Patzer.exe"
