$ErrorActionPreference = 'Stop'
$wheels = @(Get-ChildItem (Join-Path $env:VIBE_SOURCES 'wheel') -Filter 'hermes_agent-*.whl' -File)
if ($wheels.Count -ne 1) { throw 'Expected one verified Hermes wheel' }
$uv = (Get-ChildItem (Join-Path $env:VIBE_SOURCES 'uv') -Filter uv.exe -File -Recurse | Select-Object -First 1).FullName
if (-not $uv) { throw 'Missing uv' }
$python = & py.exe -3.14 -c 'import sys; print(sys.executable)'
if ($LASTEXITCODE -ne 0) { throw 'Hermes requires system CPython 3.14' }
$project = Join-Path $env:VIBE_OUT 'lib\hermes'
$venv = Join-Path $project '.venv'
$bin = Join-Path $env:VIBE_OUT 'bin'
New-Item -ItemType Directory -Force $project, $bin | Out-Null
$env:UV_NO_CONFIG = '1'; $env:UV_PYTHON_DOWNLOADS = 'never'
& $uv venv --relocatable --python $python $venv
if ($LASTEXITCODE -ne 0) { throw 'Could not create Hermes environment' }
$runtime = Join-Path $venv 'Scripts\python.exe'
& $uv pip install --python $runtime $wheels[0].FullName
if ($LASTEXITCODE -ne 0) { throw 'Could not install Hermes wheel' }
$version = & $runtime -I -c 'import importlib.metadata as m; print(m.version("hermes-agent"))'
if ($LASTEXITCODE -ne 0) { throw 'Installed Hermes metadata unavailable' }
@{baseVersion=$version;displayVersion=$version;source='pypi-wheel';updateMechanism='external'} | ConvertTo-Json | Set-Content -Encoding UTF8 (Join-Path $project 'install-stamp.json')
@'
@echo off
"%~dp0..\lib\hermes\.venv\Scripts\python.exe" -m hermes_cli.main %*
exit /b %ERRORLEVEL%
'@ | Set-Content -Encoding ASCII (Join-Path $bin 'hermes.cmd')
