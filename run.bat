@echo off
rem ===== Vectoria launcher =====
rem This file must stay ASCII-only: cmd.exe misreads UTF-8 .bat files.
rem
rem Code unchanged since the last build - the game starts right away.
rem Otherwise it is rebuilt first; on a build error this window stays open.
rem The game runs without a console, its log is logs\last_run.log

cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0run.ps1"
if errorlevel 1 (
    echo.
    echo ===== BUILD FAILED - see the errors above =====
    pause
    exit /b 1
)
