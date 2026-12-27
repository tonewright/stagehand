#requires -Version 7.0
<#
.SYNOPSIS
Collect a Windows inventory and ask Stagehand for a read-only qualification.
.DESCRIPTION
Runs the Stagehand diagnostic and optionally Git. No candidate executable is launched.
Use -Checkout for Overtone Git worktrees, -DevelopmentTarget for additional
Cargo targets or private build caches, -Directory for other
writer folders and -Required for specific additional executables. This
snapshot cannot authorize execution. With -SourcesOnly supply the previously
selected -Helper to refresh inputs while the executor holds publication locks.
#>
[CmdletBinding()]
param(
    [string] $Helper = (Join-Path $env:LOCALAPPDATA 'Overtone/bin/overtone-handoff.exe'),
    [string[]] $Directory = @(),
    [string[]] $Required = @(),
    [string[]] $Checkout = @(),
    [string[]] $DevelopmentTarget = @(),
    [switch] $SourcesOnly
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'Windows is required.' }
if ($SourcesOnly -and !$PSBoundParameters.ContainsKey('Helper')) {
    throw 'Specify the selected helper for a source refresh.'
}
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
function Read-Running {
    foreach ($process in Get-Process) {
        if (($process.ProcessName.Replace('_','-') + '.exe') -notin $names -and
            ($process.ProcessName + '.exe') -notin $names -and
            $process.ProcessName -notmatch '^(overtone|timbre|spike_d3d12).*\.exe\.old-') { continue }
        $image = $process.Path
        if (!$image) { throw "Cannot identify active product process $($process.Id)." }
        [pscustomobject]@{ id=$process.Id; path=$image }
    }
}
$running = @(Read-Running)

function Read-Qualification($inventory) {
    $stagehand = (Get-Item -LiteralPath (Join-Path $PSScriptRoot '../target/debug/stagehand.exe')).FullName
    $request = @{version=1; command='qualify'; inventory=$inventory}
    $reply = $request | ConvertTo-Json -Compress -Depth 6 | & $stagehand | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0 -or $reply.version -ne 1 -or $null -eq $reply.result) {
        throw "Stagehand could not verify the inventory. $($reply.message)"
    }
    $reply.result
}

# Discover only through the verifier's enrolled homes. Never select by
# timestamp, PATH order or a checkout's assertion of its own authority.
if (!$PSBoundParameters.ContainsKey('Helper') -and !(Test-Path -LiteralPath $Helper)) {
    $probe = Read-Qualification @{helper=$Helper; directories=@(); required=@()}
    $choices = @($probe.candidates | Where-Object {
        $_.role -eq 'helper' -and $_.verdict -eq 'qualified' -and $_.proof.kind -eq 'dev'
    })
    if ($choices.Count -gt 1) { throw 'Several verified helpers. Select one publication with -Helper.' }
    if ($choices.Count -eq 1) { $Helper = $choices[0].path }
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

# Git owns the worktree list. Read it again on each review, including
# pooled checkouts without a target yet. Do not invoke Cargo or forte.
function Read-Worktrees {
    foreach ($repo in $Checkout) {
        $base = (Get-Item -LiteralPath $repo).FullName
        $listing = git --no-optional-locks -C $base -c core.quotePath=false worktree list --porcelain
        if ($LASTEXITCODE -ne 0 -or !$listing) { throw "Cannot enumerate $base." }
        foreach ($row in $listing) {
            if (!$row.StartsWith('worktree ')) { continue }
            $path = $row.Substring(9)
            if (![IO.Path]::IsPathFullyQualified($path)) { throw "Ambiguous checkout in $base." }
            (Get-Item -LiteralPath $path -Force).FullName
        }
    }
}
$trees = @(Read-Worktrees | Sort-Object -Unique)
$targets = @($DevelopmentTarget | ForEach-Object { (Get-Item -LiteralPath $_ -Force).FullName })
foreach ($tree in $trees) {
    $targets += Join-Path $tree 'target'
    if ($env:CARGO_TARGET_DIR) {
        $targets += [IO.Path]::GetFullPath($env:CARGO_TARGET_DIR, $tree)
    }
}
$inventory = [ordered]@{
    helper = [IO.Path]::GetFullPath($Helper, $PWD.ProviderPath)
    development = @($targets | Sort-Object -Unique)
    running = @($running | ForEach-Object { $_.path } | Sort-Object -Unique)
    directories = @($Directory | ForEach-Object { (Get-Item -LiteralPath $_).FullName } | Sort-Object -Unique)
    required = @($files | ForEach-Object { [IO.Path]::GetFullPath($_, $PWD.ProviderPath) } | Sort-Object -Unique)
}
$qualification = if (!$SourcesOnly) { Read-Qualification $inventory }
$changed = @()
if (Compare-Object $trees @(Read-Worktrees | Sort-Object -Unique)) { $changed += 'worktrees' }
if (Compare-Object $running @(Read-Running) -Property id,path) { $changed += 'processes' }
if ($changed.Count -and ($SourcesOnly -or $qualification.eligible)) { throw 'Sources changed. Repeat inspection.' }
if ($SourcesOnly) { return $inventory }
[pscustomobject]@{
    inventory=$inventory; qualification=$qualification; worktrees=$trees
    processes=$running; changed=$changed
}
