# Smoke one built vibe bootstrap: init a scratch project, install the wal flow
# from a local registry, and require the tree to list it.
# usage: smoke-bootstrap.ps1 <bootstrap-path> <registry-dir>
param(
    [Parameter(Mandatory = $true, Position = 0)][string]$Bootstrap,
    [Parameter(Mandatory = $true, Position = 1)][string]$Registry
)
$ErrorActionPreference = 'Stop'

if (-not (Test-Path -LiteralPath $Bootstrap -PathType Leaf)) {
    [Console]::Error.WriteLine("smoke-bootstrap: bootstrap not found: $Bootstrap")
    exit 2
}
$vibe = (Resolve-Path -LiteralPath $Bootstrap).Path
$work = Join-Path ([IO.Path]::GetTempPath()) ('vibevm-smoke-' + [Guid]::NewGuid().ToString('N'))
$project = Join-Path $work 'project'
$settings = Join-Path $work 'settings'
New-Item -ItemType Directory -Path $project -Force | Out-Null
New-Item -ItemType Directory -Path $settings -Force | Out-Null
$env:VIBE_SETTINGS = $settings
$code = 0
try {
    & $vibe init --path $project --no-registry --no-progress
    if ($LASTEXITCODE -ne 0) { throw "init failed (exit $LASTEXITCODE)" }
    & $vibe install flow:org.vibevm.world/wal --path $project --registry $Registry --assume-yes --no-progress
    if ($LASTEXITCODE -ne 0) { throw "install failed (exit $LASTEXITCODE)" }
    $tree = & $vibe tree --path $project --plain
    if ($LASTEXITCODE -ne 0) { throw "tree failed (exit $LASTEXITCODE)" }
    $listed = @($tree | Where-Object { $_.Contains('org.vibevm.world/wal') })
    if ($listed.Count -eq 0) { throw 'tree does not list org.vibevm.world/wal' }
    $listed | ForEach-Object { Write-Output $_ }
    Write-Output 'smoke-bootstrap: ok'
} catch {
    [Console]::Error.WriteLine("smoke-bootstrap: $($_.Exception.Message)")
    $code = 1
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
exit $code
