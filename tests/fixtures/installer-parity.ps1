#Requires -Version 7.0
# Point Overtone at a disposable source export. No production dependency is added.
param(
    [Parameter(Mandatory)][string]$Overtone,
    [Parameter(Mandatory)][string]$Import
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$source = (Resolve-Path -LiteralPath $Overtone).Path
$signed = (Resolve-Path -LiteralPath $Import).Path
$trial = (New-Item -ItemType Directory -Path "$root/target/installer-parity/$([guid]::NewGuid())").FullName
$stage = $root.Replace('\','/')
$other = $source.Replace('\','/')
@"
[workspace]

[package]
name = "stagehand-installer-parity"
edition = "2024"
version = "0.0.0"
publish = false

[lib]
path = "$stage/tests/fixtures/installer_parity.rs"

[dev-dependencies]
stagehand-index = { path = "$stage/crates/index", features = ["test-support"] }
overtone-release = { path = "$other/runtime/overtone/src/app/overtone-release" }
ring = "0.17"
hex = "0.4"
"@ | Set-Content "$trial/Cargo.toml" -Encoding utf8
Copy-Item -LiteralPath "$source/Cargo.lock" -Destination "$trial/Cargo.lock"
$start = [Diagnostics.ProcessStartInfo]::new('cargo')
$start.WorkingDirectory = $source
$start.UseShellExecute = $false
$start.CreateNoWindow = $true
$start.RedirectStandardOutput = $true
$start.RedirectStandardError = $true
$start.Environment['CARGO_TARGET_DIR'] = "$root/target/installer-parity/build"
$start.Environment['PARITY_IMPORT'] = $signed
foreach ($key in 'TMP','TEMP','TMPDIR') {
    $start.Environment[$key] = $trial
}
foreach ($arg in 'test','--offline','--manifest-path',"$trial/Cargo.toml",'--lib','--','--nocapture') {
    $start.ArgumentList.Add($arg)
}
$process = [Diagnostics.Process]::Start($start)
$diagnostics = $process.StandardError.ReadToEndAsync()
$output = $process.StandardOutput.ReadToEnd()
$process.WaitForExit()
Write-Output $diagnostics.GetAwaiter().GetResult()
Write-Output $output
if ($process.ExitCode) { throw 'Installer reader parity failed' }
