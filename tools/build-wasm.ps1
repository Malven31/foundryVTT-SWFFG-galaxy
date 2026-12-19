# Builds the generator for the browser into module/wasm (spacegen.js and
# spacegen_bg.wasm). Foundry picks the new build up on the next page reload,
# since modules/swffg-galaxy is a junction to module/.
#
#   tools/build-wasm.ps1
#
# Needs: rustup target add wasm32-unknown-unknown
#        cargo install wasm-bindgen-cli --version <the wasm-bindgen version in rust/wasm/Cargo.toml>

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$rust = Join-Path $repo 'rust'
$out = Join-Path $repo 'module/wasm'

function Invoke-Step([string]$label, [scriptblock]$block) {
    Write-Host "==> $label" -ForegroundColor Cyan
    & $block
    if ($LASTEXITCODE -ne 0) { throw "$label failed (exit $LASTEXITCODE)" }
}

Push-Location $rust
try {
    $targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $rust 'target' }
    Invoke-Step 'WebAssembly build' { cargo build -p spacegen-wasm --release --target wasm32-unknown-unknown }
    $staging = Join-Path $targetDir 'pkg-staging'
    Invoke-Step 'JavaScript bindings' {
        wasm-bindgen (Join-Path $targetDir 'wasm32-unknown-unknown/release/spacegen_wasm.wasm') --target web --no-typescript --out-dir $staging --out-name spacegen
    }
} finally {
    Pop-Location
}

# Only changed files are copied, so an unchanged build doesn't touch the module.
New-Item -ItemType Directory -Force $out | Out-Null
foreach ($file in Get-ChildItem -File $staging) {
    $dest = Join-Path $out $file.Name
    if (-not (Test-Path $dest) -or (Get-FileHash $dest).Hash -ne (Get-FileHash $file.FullName).Hash) {
        Copy-Item $file.FullName $dest -Force
        Write-Host "    updated module/wasm/$($file.Name)"
    }
}
$wasm = Get-Item (Join-Path $out 'spacegen_bg.wasm')
Write-Host ("    module/wasm/spacegen_bg.wasm  {0:N0} KB" -f ($wasm.Length / 1KB))
