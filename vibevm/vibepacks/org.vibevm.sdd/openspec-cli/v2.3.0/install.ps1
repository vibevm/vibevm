$ErrorActionPreference = 'Stop'
$tarball = Get-ChildItem -Path (Join-Path $env:VIBE_SOURCES 'source') -Filter '*.tgz' -File -Recurse | Select-Object -First 1
if (-not $tarball) { throw 'Missing verified OpenSpec tarball' }

$node = Get-Command node.exe -ErrorAction Stop
$npm = Get-Command npm.cmd -ErrorAction Stop
& $node.Source -e 'const [maj, min] = process.versions.node.split(".").map(Number); if (maj < 22 || (maj === 22 && min < 20)) process.exit(1);'
if ($LASTEXITCODE -ne 0) { throw 'OpenSpec 2.3.0 requires Node.js >= 22.20.0' }

$lib = Join-Path $env:VIBE_OUT 'lib\openspec'
$bin = Join-Path $env:VIBE_OUT 'bin'
New-Item -ItemType Directory -Force $lib, $bin | Out-Null
[IO.File]::WriteAllText((Join-Path $lib 'package.json'), '{"name":"vibe-openspec-cli-root","private":true}')

& $npm.Source install --prefix $lib --omit=dev --no-audit --no-fund --ignore-scripts $tarball.FullName
if ($LASTEXITCODE -ne 0) { throw 'npm install failed' }

@'
@echo off
node "%~dp0..\lib\openspec\node_modules\@fission-ai\openspec\bin\openspec.js" %*
exit /b %ERRORLEVEL%
'@ | Set-Content -Encoding ASCII (Join-Path $bin 'openspec.cmd')
