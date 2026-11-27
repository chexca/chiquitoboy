# ============================================================================
# build_chiquitovania.ps1 — Pipeline completo de compilacion y empaquetado
# ChiquitoVania (.cqt) + FFI ChiquitoBoy -> ChPU ASM -> HEX -> .chb
# ============================================================================
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

# Localizar el compilador ChiquitoRL (variable de entorno, PATH o repo hermano)
$ChiquitoBin = $null
if ($env:CHIQUITO_BIN -and (Test-Path $env:CHIQUITO_BIN)) {
    $ChiquitoBin = $env:CHIQUITO_BIN
} elseif (Get-Command chiquito -ErrorAction SilentlyContinue) {
    $ChiquitoBin = (Get-Command chiquito).Source
} else {
    $SiblingBin = Join-Path (Split-Path -Parent $RepoRoot) "chiquitorl\target\release\chiquito.exe"
    if (Test-Path $SiblingBin) {
        $ChiquitoBin = $SiblingBin
    }
}

$ChasmDir = Join-Path $RepoRoot "hardware\chpu\chasm"
$ChasmBin = Join-Path $ChasmDir "target\release\chasm.exe"
$ChbPackBin = Join-Path $RepoRoot "target\release\chb-pack.exe"

$GameDir = Join-Path $RepoRoot "games\chiquitovania"
$UpstreamSrcDir = Join-Path $GameDir "src"
$AssetsDir = Join-Path $GameDir "assets"
$PaletteJson = Join-Path $GameDir "tools\palette.json"
$FfiBridge = Join-Path $GameDir "ffi_chiquitoboy.cqt"

$BuildDir = Join-Path $RepoRoot "build"
$BuildSrcDir = Join-Path $BuildDir "src"
$CartDir = Join-Path $RepoRoot "cartridges"
$OutChasm = Join-Path $BuildDir "chiquitovania.chasm"
$OutHex = Join-Path $BuildDir "chiquitovania.hex"
$OutChb = Join-Path $CartDir "chiquitovania.chb"

if (-not $ChiquitoBin) {
    throw "No se encontro el compilador 'chiquito'. Instala ChiquitoRL en PATH o define `$env:CHIQUITO_BIN."
}
if (-not (Test-Path $UpstreamSrcDir)) {
    throw "No se encontro el directorio fuente de ChiquitoVania en '$UpstreamSrcDir'"
}
if (-not (Test-Path $FfiBridge)) {
    throw "No se encontro el puente FFI en '$FfiBridge'"
}

if (-not (Test-Path $ChasmBin)) {
    Write-Host "[0/6] Compilando ensamblador chasm (release)..." -ForegroundColor Yellow
    cargo build --release --manifest-path (Join-Path $ChasmDir "Cargo.toml")
    if ($LASTEXITCODE -ne 0) { throw "Error compilando chasm" }
}
if (-not (Test-Path $ChbPackBin)) {
    Write-Host "[0/6] Compilando chb-pack (release)..." -ForegroundColor Yellow
    cargo build --release --bin chb-pack
    if ($LASTEXITCODE -ne 0) { throw "Error compilando chb-pack" }
}

New-Item -ItemType Directory -Force -Path $BuildDir | Out-Null
New-Item -ItemType Directory -Force -Path $BuildSrcDir | Out-Null
New-Item -ItemType Directory -Force -Path $CartDir | Out-Null

Write-Host "[1/6] Copiando fuentes .cqt a build/src/..." -ForegroundColor Cyan
Copy-Item -Path (Join-Path $UpstreamSrcDir "*.cqt") -Destination $BuildSrcDir -Force

Write-Host "[2/6] Sustituyendo build/src/ffi.cqt por puente MMIO ChiquitoBoy..." -ForegroundColor Cyan
Copy-Item -Path $FfiBridge -Destination (Join-Path $BuildSrcDir "ffi.cqt") -Force

Write-Host "[3/6] Compilando build/src/main.cqt -> ChPU ASM..." -ForegroundColor Cyan
$MainCqt = Join-Path $BuildSrcDir "main.cqt"
& $ChiquitoBin build $MainCqt --target chpu -o $OutChasm
if ($LASTEXITCODE -ne 0) { throw "Error compilando $MainCqt" }

Write-Host "[4/6] Ensamblando ChPU ASM -> HEX..." -ForegroundColor Cyan
& $ChasmBin $OutChasm -o $OutHex
if ($LASTEXITCODE -ne 0) { throw "Error ensamblando $OutChasm" }

Write-Host "[5/6] Generando build/palette.json sin _comment (UTF-8 sin BOM)..." -ForegroundColor Cyan
$BuildPalette = Join-Path $BuildDir "palette.json"
$CleanLines = Get-Content $PaletteJson -Encoding UTF8 | Where-Object { $_ -notmatch '^\s*"_comment"\s*:' }
[System.IO.File]::WriteAllLines($BuildPalette, [string[]]$CleanLines, (New-Object System.Text.UTF8Encoding $false))

Write-Host "[6/6] Empaquetando cartucho .chb (6 hojas completas 0..5)..." -ForegroundColor Cyan
& $ChbPackBin `
    --code $OutHex `
    --out $OutChb `
    --title "ChiquitoVania" `
    --palette $BuildPalette `
    --sheet "$AssetsDir\chiquito.png:192:36" `
    --sheet "$AssetsDir\enemies.png:144:24" `
    --sheet "$AssetsDir\bracula.png:384:72" `
    --sheet "$AssetsDir\tiles.png:192:16" `
    --sheet "$AssetsDir\bg_moon.png:64:64" `
    --sheet "$AssetsDir\mereterica.png:200:48"
if ($LASTEXITCODE -ne 0) { throw "Error empaquetando $OutChb" }

$Info = Get-Item $OutChb
Write-Host ""
Write-Host "Cartucho listo: $($Info.FullName) ($($Info.Length) bytes)" -ForegroundColor Green
