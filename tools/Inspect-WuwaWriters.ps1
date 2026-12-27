#requires -Version 7.0
<#
.SYNOPSIS
Collect a Windows inventory and ask Stagehand for a read-only qualification.
.DESCRIPTION
Runs only the Stagehand diagnostic. No candidate executable is launched.
Use -DevelopmentTarget for each Cargo target root, -Directory for other
writer folders and -Required for specific additional executables. This
snapshot cannot authorize execution.
#>
[CmdletBinding()]
param(
    [string] $Helper = (Join-Path $env:LOCALAPPDATA 'Overtone/bin/overtone-handoff.exe'),
    [string[]] $Directory = @(),
    [string[]] $Required = @(),
    [string[]] $DevelopmentTarget = @()
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'Windows is required.' }
$stagehand = (Get-Item -LiteralPath (Join-Path $PSScriptRoot '../target/debug/stagehand.exe')).FullName
$names = @(
    'overtone.exe', 'overtone-elevated.exe', 'overtone-sound.exe', 'overtone-handoff.exe',
    'timbre.exe', 'timbre-uninstall.exe', 'timbre-simulate.exe', 'overtone-mcp.exe', 'timbre-mcp.exe',
    'spike_d3d12.exe'
)
$files = @($Required)
foreach ($name in $names) {
    $files += @(Get-Command -All -Name $name -CommandType Application -ErrorAction SilentlyContinue |
        Select-Object -ExpandProperty Source)
}
foreach ($process in Get-Process) {
    if (($process.ProcessName + '.exe') -notin $names -and
        $process.ProcessName -notmatch '^(overtone|timbre|spike_d3d12).*\.exe\.old-') { continue }
    if (-not $process.Path) { throw "Cannot identify active product process $($process.Id)." }
    $files += $process.Path
}

# setup.nsh resolves the product's actual InstallLocation from the
# uninstall key, including installations outside the default directory.
foreach ($hive in 'HKCU:', 'HKLM:') {
    foreach ($software in 'Software', 'Software/WOW6432Node') {
        $uninstall = "$hive/$software/Microsoft/Windows/CurrentVersion/Uninstall"
        foreach ($product in 'Timbre', 'Overtone') {
            $key = "$uninstall/$product"
            if (-not (Test-Path -LiteralPath $key)) { continue }
            $location = (Get-ItemProperty -LiteralPath $key -Name InstallLocation).InstallLocation
            if (-not $location) { throw "Missing install location for $product." }
            $files += Join-Path $location.Trim('"') ($product.ToLowerInvariant() + '.exe')
        }
    }
}

# Include the normal Cargo profile folders and the copies forte can
# start from ready. The Rust scanner also inspects each examples folder.
# Build caches and test harnesses under deps are not published programs.
foreach ($target in $DevelopmentTarget) {
    $root = Get-Item -LiteralPath $target -Force
    if (-not $root.PSIsContainer -or $root.Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw "Expected a plain development target directory at $target."
    }
    $folders = @($root.FullName)
    foreach ($child in Get-ChildItem -LiteralPath $root.FullName -Directory -Force) {
        if ($child.Name -notin 'ready','x86_64-pc-windows-msvc') { continue }
        if ($child.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw "Unexpected redirected development directory at $($child.FullName)."
        }
        if ($child.Name -eq 'ready') {
            $Directory += @(Get-ChildItem -LiteralPath $child.FullName -Directory -Force |
                Where-Object Name -Match '^(overtone|timbre|spike_d3d12).*@' | Select-Object -ExpandProperty FullName)
        } else {
            $folders += $child.FullName
        }
    }
    $Directory += @(Get-ChildItem -LiteralPath $folders -Directory -Force |
        Where-Object Name -In 'debug','fast','measure','release','release-next' | Select-Object -ExpandProperty FullName)
}

$inventory = [ordered]@{
    helper = [IO.Path]::GetFullPath($Helper, $PWD.ProviderPath)
    directories = @($Directory | ForEach-Object { (Get-Item -LiteralPath $_).FullName } | Sort-Object -Unique)
    required = @($files | ForEach-Object { [IO.Path]::GetFullPath($_, $PWD.ProviderPath) } | Sort-Object -Unique)
}
$request = @{version=1; command='qualify'; inventory=$inventory}
$reply = $request | ConvertTo-Json -Compress -Depth 6 | & $stagehand | ConvertFrom-Json
if ($LASTEXITCODE -ne 0 -or $reply.version -ne 1 -or $null -eq $reply.result) {
    throw "Stagehand could not verify the inventory. $($reply.message)"
}
[pscustomobject]@{ inventory=$inventory; qualification=$reply.result }
