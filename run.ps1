# Starts Vectoria; rebuilds it only when the code is newer than the program.
# Keep this file ASCII-only: Windows PowerShell 5.1 misreads UTF-8 without a BOM.
Set-Location $PSScriptRoot

# The build folder can be moved (.cargo\config.toml, CARGO_TARGET_DIR).
$target = $env:CARGO_TARGET_DIR
if (-not $target -and (Test-Path .cargo\config.toml)) {
    $line = Select-String 'target-dir\s*=\s*"(.+)"' .cargo\config.toml | Select-Object -First 1
    if ($line) { $target = $line.Matches[0].Groups[1].Value }
}
if (-not $target) { $target = Join-Path $PSScriptRoot 'target' }

$code = @(Get-ChildItem src -Recurse -File) + @(Get-Item Cargo.toml, Cargo.lock -ErrorAction SilentlyContinue)
$changed = ($code | Measure-Object LastWriteTime -Maximum).Maximum
$exe = 'release', 'debug' | ForEach-Object { Join-Path $target "$_\vectoria.exe" } |
    Where-Object { (Test-Path $_) -and (Get-Item $_).LastWriteTime -gt $changed } |
    Select-Object -First 1

if (-not $exe) {
    Write-Host 'The code has changed - building Vectoria (1-5 minutes). Do not close this window.'
    cargo build -j 2
    if ($LASTEXITCODE -ne 0) { exit 1 }
    $exe = Join-Path $target 'debug\vectoria.exe'
}

New-Item -ItemType Directory -Force logs | Out-Null
Start-Process $exe -WorkingDirectory $PSScriptRoot -WindowStyle Hidden -RedirectStandardError logs\last_run.log
exit 0
