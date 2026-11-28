$ErrorActionPreference = 'Stop'
$source = Get-ChildItem -Path (Join-Path $env:VIBE_SOURCES 'source') -Filter uv.lock -File -Recurse | Where-Object { Test-Path (Join-Path $_.DirectoryName 'pyproject.toml') } | Select-Object -First 1
$uv = Get-ChildItem -Path (Join-Path $env:VIBE_SOURCES 'uv') -Filter uv.exe -File -Recurse | Select-Object -First 1
if (-not $source -or -not $uv) { throw 'Missing source or uv' }
$python = (Get-Command py.exe -ErrorAction Stop).Source
& $python -3.14 -c 'import sys; assert sys.implementation.name == "cpython" and sys.version_info[:2] == (3,14)'
if ($LASTEXITCODE -ne 0) { throw 'Hermes requires system CPython 3.14' }
$pythonPath = & $python -3.14 -c 'import sys; print(sys.executable)'
$project = Join-Path $env:VIBE_OUT 'lib\hermes'
New-Item -ItemType Directory -Force $project, (Join-Path $env:VIBE_OUT 'bin') | Out-Null
Copy-Item -Path (Join-Path $source.DirectoryName '*') -Destination $project -Recurse -Force
[IO.File]::WriteAllText((Join-Path $project 'install-stamp.json'), '{"commit":"8fc0374447313e276f6b9a2764bfc750190c966a","baseVersion":"0.23.4","displayVersion":"0.23.4","source":"commit-build","updateMechanism":"external"}')
$env:UV_NO_CONFIG = '1'; $env:UV_PYTHON_DOWNLOADS = 'never'
& $uv.FullName sync --project $project --frozen --no-dev --no-install-project --python $pythonPath
if ($LASTEXITCODE -ne 0) { throw 'uv sync failed' }
@'
@echo off
set "PYTHONPATH=%~dp0..\lib\hermes;%PYTHONPATH%"
"%~dp0..\lib\hermes\.venv\Scripts\python.exe" -m hermes_cli.main %*
exit /b %ERRORLEVEL%
'@ | Set-Content -Encoding ASCII (Join-Path $env:VIBE_OUT 'bin\hermes.cmd')
