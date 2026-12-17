# Builds the editor: the WebAssembly generator (ui/pkg), the standalone app
# (spacegen.exe, with the UI built in) and, with -Package, the Foundry VTT
# module (dist/space-system-generator + .zip).
#
#   scripts/build-ui.ps1                      # wasm + bindings + spacegen.exe
#   scripts/build-ui.ps1 -Package             # ... and the Foundry module zip
#   scripts/build-ui.ps1 -Package -FoundryData "C:\Users\me\AppData\Local\FoundryVTT\Data"
#                                             # ... and install it there (modules/space-system-generator)
#
# Needs: rustup target add wasm32-unknown-unknown
#        cargo install wasm-bindgen-cli --version <the wasm-bindgen version in wasm/Cargo.toml>

param(
    [switch]$Package,
    [string]$FoundryData = ''
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Invoke-Step([string]$label, [scriptblock]$block) {
    Write-Host "==> $label" -ForegroundColor Cyan
    & $block
    if ($LASTEXITCODE -ne 0) { throw "$label failed (exit $LASTEXITCODE)" }
}

Invoke-Step 'WebAssembly build' { cargo build -p spacegen-wasm --release --target wasm32-unknown-unknown }
Invoke-Step 'JavaScript bindings' {
    wasm-bindgen target/wasm32-unknown-unknown/release/spacegen_wasm.wasm --target web --no-typescript --out-dir ui/pkg --out-name spacegen
}
# After the bindings: the executable embeds ui/ (pkg included).
Invoke-Step 'Standalone app' { cargo build --release -p space-system-generator }

$wasm = Get-Item ui/pkg/spacegen_bg.wasm
Write-Host ("    ui/pkg/spacegen_bg.wasm  {0:N0} KB" -f ($wasm.Length / 1KB))
Write-Host "    target/release/spacegen.exe  (run it, or 'spacegen ui', to open the editor)"

if ($Package -or $FoundryData) {
    $dist = Join-Path $root 'dist'
    $module = Join-Path $dist 'space-system-generator'
    if (Test-Path $module) { Remove-Item -Recurse -Force $module }
    New-Item -ItemType Directory -Force $module | Out-Null
    foreach ($item in 'module.json', 'index.html', 'src', 'pkg', 'styles') {
        Copy-Item -Recurse (Join-Path 'ui' $item) $module
    }
    Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $module 'pkg/.gitignore')
    $zip = Join-Path $dist 'space-system-generator.zip'
    if (Test-Path $zip) { Remove-Item -Force $zip }
    Compress-Archive -Path (Join-Path $module '*') -DestinationPath $zip
    Copy-Item target/release/spacegen.exe $dist -Force
    Write-Host "==> Packaged $zip and dist/spacegen.exe" -ForegroundColor Green

    if ($FoundryData) {
        $modules = Join-Path $FoundryData 'modules'
        if (-not (Test-Path $modules)) { throw "no 'modules' folder in $FoundryData (expected Foundry's Data folder)" }
        $target = Join-Path $modules 'space-system-generator'
        if (Test-Path $target) { Remove-Item -Recurse -Force $target }
        Copy-Item -Recurse $module $target
        Write-Host "==> Installed into $target (enable 'Star System Generator' in your world's modules)" -ForegroundColor Green
    }
}
