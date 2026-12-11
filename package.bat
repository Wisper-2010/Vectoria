@echo off
rem ===== Vectoria release package =====
rem ASCII-only (cmd.exe misreads UTF-8 .bat files).
rem Builds the optimised exe and zips it into dist\ with README, LICENSE and lessons.
rem settings.cfg is NOT included: it may hold a personal API key.

cd /d "%~dp0"
cargo build --release -j 2
if errorlevel 1 (
    echo ===== BUILD FAILED =====
    exit /b 1
)

powershell -NoProfile -ExecutionPolicy Bypass -Command "$ErrorActionPreference='Stop'; $m = cargo metadata --format-version 1 --no-deps | ConvertFrom-Json; $v = $m.packages[0].version; $n = 'Vectoria-' + $v + '-windows-x64'; $d = Join-Path 'dist' $n; if (Test-Path $d) { Remove-Item $d -Recurse -Force }; New-Item -ItemType Directory -Force (Join-Path $d 'lessons') | Out-Null; Copy-Item (Join-Path $m.target_directory 'release\vectoria.exe') $d; Copy-Item README.md, LICENSE $d; Copy-Item lessons\* (Join-Path $d 'lessons') -Recurse; Compress-Archive -Path $d -DestinationPath ($d + '.zip') -Force; Write-Host ('Done: ' + $d + '.zip')"
if errorlevel 1 exit /b 1