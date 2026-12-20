# Builds the generator for the browser into module/wasm: spacegen.js,
# spacegen_bg.wasm (with SIMD, see rust/.cargo/config.toml) and
# spacegen_nosimd.wasm (the same without, for browsers without SIMD: Safari
# before 16.4). Foundry picks the new build up on the next page reload, since
# modules/swffg-galaxy is a junction to module/.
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
    # Without SIMD, in a target folder of its own (other flags).
    $plainDir = Join-Path $targetDir 'nosimd'
    $plainStaging = Join-Path $targetDir 'pkg-staging-nosimd'
    $savedFlags = $env:RUSTFLAGS
    $env:RUSTFLAGS = '-C target-feature=-simd128'
    try {
        Invoke-Step 'WebAssembly build without SIMD' { cargo build -p spacegen-wasm --release --target wasm32-unknown-unknown --target-dir $plainDir }
    } finally {
        $env:RUSTFLAGS = $savedFlags
    }
    Invoke-Step 'JavaScript bindings without SIMD' {
        wasm-bindgen (Join-Path $plainDir 'wasm32-unknown-unknown/release/spacegen_wasm.wasm') --target web --no-typescript --out-dir $plainStaging --out-name spacegen
    }
    # Both load through the same spacegen.js.
    if ((Get-FileHash (Join-Path $staging 'spacegen.js')).Hash -ne (Get-FileHash (Join-Path $plainStaging 'spacegen.js')).Hash) {
        throw 'the builds with and without SIMD have different JavaScript bindings'
    }
    Copy-Item (Join-Path $plainStaging 'spacegen_bg.wasm') (Join-Path $staging 'spacegen_nosimd.wasm') -Force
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
foreach ($name in 'spacegen_bg.wasm', 'spacegen_nosimd.wasm') {
    $wasm = Get-Item (Join-Path $out $name)
    Write-Host ("    module/wasm/{0}  {1:N0} KB" -f $name, ($wasm.Length / 1KB))
}
