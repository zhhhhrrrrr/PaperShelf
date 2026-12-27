param(
    [string]$Version = '1.0.0'
)

$ErrorActionPreference = 'Stop'
$repoDir = $PSScriptRoot
$distDir = Join-Path $repoDir 'dist'

Write-Host "=== Packaging PaperShelf v$Version ===" -ForegroundColor Cyan
if (-not (Test-Path -LiteralPath $distDir)) {
    New-Item -ItemType Directory -Path $distDir | Out-Null
}

# 1. Portable Windows x64 Release zip (for GitHub Releases)
$exeSrc = Join-Path $repoDir 'PaperShelf-Native.exe'
$dllSrc = Join-Path $repoDir 'pdfium.dll'
if (-not (Test-Path -LiteralPath $exeSrc)) { throw "Missing PaperShelf-Native.exe in $repoDir" }
if (-not (Test-Path -LiteralPath $dllSrc)) { throw "Missing pdfium.dll in $repoDir" }

$portableStage = Join-Path $env:TEMP "papershelf_portable_v$Version"
if (Test-Path -LiteralPath $portableStage) { Remove-Item -LiteralPath $portableStage -Recurse -Force }
$appFolder = Join-Path $portableStage 'PaperShelf'
New-Item -ItemType Directory -Path $appFolder | Out-Null

Copy-Item -LiteralPath $exeSrc -Destination (Join-Path $appFolder 'PaperShelf.exe')
Copy-Item -LiteralPath $dllSrc -Destination (Join-Path $appFolder 'pdfium.dll')
@('README.md', 'LICENSE', 'THIRD_PARTY_LICENSES.md', 'LICENSE-GPUI-INPUT') | ForEach-Object {
    $f = Join-Path $repoDir $_
    if (Test-Path -LiteralPath $f) { Copy-Item -LiteralPath $f -Destination (Join-Path $appFolder $_) }
}
# Include offline ECDICT dictionary (if present) so portable release has offline lookup out-of-the-box
$parentDir = Split-Path -Parent $repoDir
$dictSrc = Join-Path $parentDir 'PaperShelf-Resources\dictionaries'
if (Test-Path -LiteralPath $dictSrc) {
    $dictDst = Join-Path $appFolder 'PaperShelf-Resources\dictionaries'
    New-Item -ItemType Directory -Path $dictDst -Force | Out-Null
    Copy-Item -Path (Join-Path $dictSrc '*') -Destination $dictDst -Recurse -Force
}

$portableZip = Join-Path $distDir "PaperShelf-v$Version-windows-x64.zip"
if (Test-Path -LiteralPath $portableZip) { Remove-Item -LiteralPath $portableZip -Force }
Compress-Archive -Path $appFolder -DestinationPath $portableZip -CompressionLevel Optimal
Remove-Item -LiteralPath $portableStage -Recurse -Force
$pMB = [math]::Round(((Get-Item -LiteralPath $portableZip).Length / 1MB), 2)
Write-Host "[1/2] Release zip : $portableZip ($pMB MB)" -ForegroundColor Green

# 2. Clean GitHub source zip (excludes binaries, caches, personal scripts & handoff notes)
$srcStage = Join-Path $env:TEMP "papershelf_src_v$Version"
if (Test-Path -LiteralPath $srcStage) { Remove-Item -LiteralPath $srcStage -Recurse -Force }
New-Item -ItemType Directory -Path $srcStage | Out-Null

$handoffName = "$([char]0x5F00)$([char]0x53D1)$([char]0x4EA4)$([char]0x63A5).md"
robocopy $repoDir $srcStage /E `
    /XD "target" "dist" "Microsoft" "__pycache__" ".git" `
    /XF "*.exe" "*.dll" "*.pdb" "*.zip" "*.log" "*.db" "*.db-*" $handoffName "rebuild-and-package.ps1" "apply_cleanup_and_icon.ps1" "check_topics_readonly.py" `
    /NFL /NDL /NJH /NJS /NC /NS /NP | Out-Null

$srcZip = Join-Path $distDir "PaperShelf-v$Version-source.zip"
if (Test-Path -LiteralPath $srcZip) { Remove-Item -LiteralPath $srcZip -Force }
Compress-Archive -Path "$srcStage\*" -DestinationPath $srcZip -CompressionLevel Optimal
Remove-Item -LiteralPath $srcStage -Recurse -Force
$sKB = [math]::Round(((Get-Item -LiteralPath $srcZip).Length / 1KB), 1)
Write-Host "[2/2] Source zip  : $srcZip ($sKB KB)" -ForegroundColor Green
Write-Host ""
Write-Host "Done! Upload source (or git push PaperShelf-Native/) to GitHub repo, and attach the windows-x64.zip to GitHub Releases." -ForegroundColor Cyan
