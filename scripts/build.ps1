# Tests, then builds target\release\SETTPixel.exe for local use.
# A running exe locks the file, so it is moved aside to SETTPixel.old.exe
# before building. For signed installers/updates use release.ps1 instead.
param([switch]$SkipTests)

Set-Location (Split-Path $PSScriptRoot -Parent)

if (-not $SkipTests) {
    & cargo test --quiet
    if ($LASTEXITCODE -ne 0) {
        Write-Host "Tests failed; release not built." -ForegroundColor Red
        exit 1
    }
}

$exe = Join-Path (Get-Location) 'target\release\SETTPixel.exe'
$old = Join-Path (Get-Location) 'target\release\SETTPixel.old.exe'
$running = Get-Process SETTPixel -ErrorAction SilentlyContinue
if (Test-Path $exe) {
    if (Test-Path $old) {
        Remove-Item $old -Force -ErrorAction SilentlyContinue
    }
    try {
        Move-Item $exe $old -Force
    } catch {
        Write-Host "Could not move $exe aside: $_" -ForegroundColor Red
        exit 1
    }
}

& cargo build --release
if ($LASTEXITCODE -ne 0) {
    Write-Host "Release build failed." -ForegroundColor Red
    exit 1
}

$f = Get-Item $exe
Write-Host ("Built {0}  {1:N2} MB  {2:yyyy-MM-dd HH:mm:ss}" -f $f.Name, ($f.Length / 1MB), $f.LastWriteTime)
if ($running) {
    Write-Host ("SETTPixel was running (PID {0}); close it and open the new exe." -f (($running.Id) -join ',')) -ForegroundColor Yellow
}
