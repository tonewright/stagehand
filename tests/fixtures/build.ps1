# Run from the Stagehand root with the Windows x64 Rust toolchain.
$ErrorActionPreference = 'Stop'
$root = Join-Path $PWD 'target/handoff-pe'
if (Test-Path -LiteralPath $root) { throw 'Use a fresh target/handoff-pe directory.' }
$paths = @(
    'game/Backline-Example.exe',
    'adapter/FixtureStarter.exe',
    'adapter/relay.exe',
    'wuwa/Wuthering Waves.exe',
    'wuwa/relay.exe',
    'wuwa/Client/Binaries/Win64/Client-Win64-Shipping.exe'
)
New-Item -ItemType Directory -Path $root | Out-Null
$binary = Join-Path $root 'fixture.exe'
rustc --edition 2024 tests/fixtures/client.rs -o $binary
if ($LASTEXITCODE -ne 0) { throw 'Failed to build fixture' }
foreach ($path in $paths) {
    $file = Join-Path $root $path
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $file) | Out-Null
    Copy-Item -LiteralPath $binary -Destination $file
}
