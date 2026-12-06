$ErrorActionPreference = 'Stop'
$sourceFile = Get-ChildItem -Path (Join-Path $env:VIBE_SOURCES 'source') -Filter pyproject.toml -File -Recurse | Select-Object -First 1
$uv = Get-ChildItem -Path (Join-Path $env:VIBE_SOURCES 'uv') -Filter uv.exe -File -Recurse | Select-Object -First 1
if (-not $sourceFile -or -not $uv) { throw 'Missing Spec Kit source or uv binary' }

$pythonPath = $null
foreach ($cmd in @('python.exe', 'python3.exe')) {
    $found = Get-Command $cmd -ErrorAction SilentlyContinue
    if ($found) {
        & $found.Source -c 'import sys; raise SystemExit(0 if sys.version_info >= (3, 11) else 1)'
        if ($LASTEXITCODE -eq 0) {
            $pythonPath = (& $found.Source -c 'import sys; print(sys.executable)').Trim()
            break
        }
    }
}
if (-not $pythonPath) { throw 'Spec Kit 1.4.8 requires Python 3.11 or newer on PATH' }

$lib = Join-Path $env:VIBE_OUT 'lib\specify-cli'
$bin = Join-Path $env:VIBE_OUT 'bin'
New-Item -ItemType Directory -Force $lib, $bin | Out-Null

$env:UV_NO_CONFIG = '1'
$env:UV_PYTHON_DOWNLOADS = 'never'
& $uv.FullName venv --python $pythonPath (Join-Path $lib '.venv')
if ($LASTEXITCODE -ne 0) { throw 'uv venv failed' }
& $uv.FullName pip install --python (Join-Path $lib '.venv\Scripts\python.exe') --no-cache $sourceFile.DirectoryName
if ($LASTEXITCODE -ne 0) { throw 'uv pip install failed' }

@'
import sys
from specify_cli import main

if __name__ == "__main__":
    sys.argv[0] = "specify"
    sys.exit(main())
'@ | Set-Content -Encoding UTF8 (Join-Path $lib 'entry.py')

@'
@echo off
"%~dp0..\lib\specify-cli\.venv\Scripts\python.exe" "%~dp0..\lib\specify-cli\entry.py" %*
exit /b %ERRORLEVEL%
'@ | Set-Content -Encoding ASCII (Join-Path $bin 'specify.cmd')
