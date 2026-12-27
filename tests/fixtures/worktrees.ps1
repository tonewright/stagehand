#requires -Version 7.0
# Run with pwsh -NoProfile -File tests/fixtures/worktrees.ps1 after cargo build.
# No registry, installed images or live processes participate in this test.
$ErrorActionPreference = 'Stop'
if (!$IsWindows -or $MyInvocation.InvocationName -eq '.') { throw 'Use a fresh Windows process.' }
$target = (Get-Item -LiteralPath "$PSScriptRoot/../../target").FullName
$lab = Join-Path $target ('worktrees-' + [guid]::NewGuid().ToString('N'))
$source = Join-Path $lab 'main checkout'
$child = Join-Path $lab 'pooled checkout'
$scanner = "$PSScriptRoot/../../tools/Inspect-WuwaWriters.ps1"
$null = New-Item -ItemType Directory -Path $lab
foreach ($key in 'LOCALAPPDATA','APPDATA','USERPROFILE','HOME','TEMP','TMP','OVERTONE_HOME') {
    [Environment]::SetEnvironmentVariable($key,$lab,'Process')
}
$env:CARGO_TARGET_DIR = $null
$env:GIT_CONFIG_NOSYSTEM = '1'
$env:GIT_CONFIG_GLOBAL = Join-Path $lab 'empty.gitconfig'
foreach ($key in 'GIT_DIR','GIT_WORK_TREE','GIT_COMMON_DIR','GIT_INDEX_FILE','GIT_OBJECT_DIRECTORY') {
    Remove-Item -LiteralPath "Env:$key" -ErrorAction SilentlyContinue
}
function Get-Process { if ($active) { $active } }
function Get-Command { param([switch]$All,$Name,$CommandType,$ErrorAction) }
function Test-Path {
    param($LiteralPath)
    if ($LiteralPath -match '^HK') { return $false }
    Microsoft.PowerShell.Management\Test-Path -LiteralPath $LiteralPath
}
git init -q $source
if ($LASTEXITCODE) { throw 'Scratch repository creation failed.' }
git -C $source -c user.email=fixture@localhost -c user.name=Fixture commit -q --allow-empty -m fixture
if ($LASTEXITCODE) { throw 'Scratch commit failed.' }
$before = & $scanner -Checkout $source
if ($before.worktrees.Count -ne 1 -or $before.qualification.candidates.Count) { throw 'Unexpected first scan.' }
git -C $source worktree add -q -d $child
if ($LASTEXITCODE) { throw 'Scratch worktree creation failed.' }
$cache = Join-Path $child 'target/ready/timbre@previous'
$null = New-Item -ItemType Directory -Path $cache
$image = Join-Path $cache 'timbre.exe'
'inert' | Set-Content -LiteralPath $image
'inert' | Set-Content -LiteralPath "$image.old-1"
$active = [pscustomobject]@{ ProcessName='timbre'; Id=1; Path=$image }
$after = & $scanner -Checkout $source
$refresh = & $scanner -Checkout $source -Helper $before.inventory.helper -SourcesOnly
if (($refresh | ConvertTo-Json -Compress) -cne ($after.inventory | ConvertTo-Json -Compress) -or
    $refresh.development.Count -ne 2 -or $refresh.running.Count -ne 1) { throw 'Refresh missed a change.' }
$rows = $after.qualification.candidates
if ($after.worktrees.Count -ne 2 -or $after.qualification.eligible -or $rows.Count -ne 2 -or
    'active_writer' -notin $rows.verdict -or 'replacement' -notin $rows.verdict -or
    @($rows | Where-Object output -ne 'ready').Count) { throw 'Incomplete worktree inventory.' }
'Worktree, active writer and pending replacement detected.'
