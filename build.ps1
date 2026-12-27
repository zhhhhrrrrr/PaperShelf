param(
    [switch]$DebugBuild
)
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
$parent = Split-Path $PSScriptRoot
$res = Join-Path $parent 'PaperShelf-Resources'
if (Test-Path (Join-Path $res 'rust/cargo')) {
    $env:CARGO_HOME = Join-Path $res 'rust/cargo'
    $env:RUSTUP_HOME = Join-Path $res 'rust/rustup'
    $env:CARGO_TARGET_DIR = Join-Path $res 'rust/target'
    $env:TEMP = $env:TMP = Join-Path $res 'tmp'
    $env:Path = (Join-Path $env:CARGO_HOME 'bin') + ';' + $env:Path
}
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $PSScriptRoot 'target' }
if ($DebugBuild) {
    cargo build --locked -j1
    $srcExe = Join-Path $targetDir 'debug/papershelf-native.exe'
} else {
    cargo build --release --locked -j2
    $srcExe = Join-Path $targetDir 'release/papershelf-native.exe'
}
if ($LASTEXITCODE) { throw 'Build failed' }
Copy-Item -LiteralPath $srcExe -Destination 'PaperShelf-Native.exe' -Force
$legacyPdfium = Join-Path $parent 'PaperShelf-App/.venv/Lib/site-packages/pypdfium2_raw/pdfium.dll'
if (-not (Test-Path 'pdfium.dll') -and (Test-Path $legacyPdfium)) {
    Copy-Item -LiteralPath $legacyPdfium -Destination 'pdfium.dll' -Force
}
