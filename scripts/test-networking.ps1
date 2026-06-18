# Test Networking Script — PowerShell
# Starts a server and two test clients in separate windows.
# Make sure to run `cargo build` first if you've made changes.

param(
    [int]$Port = 8765,
    [int]$Duration = 15,
    [switch]$BuildFirst
)

if ($BuildFirst) {
    Write-Host "Building workspace..." -ForegroundColor Cyan
    cargo build
    if ($LASTEXITCODE -ne 0) {
        Write-Host "Build failed. Aborting." -ForegroundColor Red
        exit 1
    }
}

$ServerAddr = "127.0.0.1:$Port"

Write-Host "Starting server on port $Port..." -ForegroundColor Cyan
$serverProcess = Start-Process -WindowStyle Normal -FilePath "pwsh" `
    -ArgumentList "-NoExit", "-c", "cd '$PWD'; cargo run --bin server -- $Port" `
    -PassThru

Start-Sleep -Seconds 2

Write-Host "Starting client 1 (Player1)..." -ForegroundColor Cyan
$client1Process = Start-Process -WindowStyle Normal -FilePath "pwsh" `
    -ArgumentList "-NoExit", "-c", "cd '$PWD'; cargo run --example test-client -- $ServerAddr Player1 $Duration" `
    -PassThru

Start-Sleep -Seconds 1

Write-Host "Starting client 2 (Player2)..." -ForegroundColor Cyan
$client2Process = Start-Process -WindowStyle Normal -FilePath "pwsh" `
    -ArgumentList "-NoExit", "-c", "cd '$PWD'; cargo run --example test-client -- $ServerAddr Player2 $Duration" `
    -PassThru

Write-Host ""
Write-Host "=== Test running for $Duration seconds ===" -ForegroundColor Green
Write-Host "Check the three new windows for output." -ForegroundColor Green
Write-Host ""
Write-Host "Press ENTER in this window to stop and clean up all processes." -ForegroundColor Yellow
Read-Host

Write-Host "Stopping all processes..." -ForegroundColor Cyan
$serverProcess.Kill()
$client1Process.Kill()
$client2Process.Kill()
Write-Host "Done." -ForegroundColor Cyan

# Manual alternative (no scripts/ps1 needed):
# Terminal 1: cargo run --bin server
# Terminal 2: cargo run --example test-client -- 127.0.0.1:8765 Player1
# Terminal 3: cargo run --example test-client -- 127.0.0.1:8765 Player2
