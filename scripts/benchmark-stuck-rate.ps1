param(
    [int]$SecondsPerRun = 10,
    [int]$TotalRuns = 10
)

$ErrorActionPreference = "Stop"

function Get-ExitLabel($code) {
    switch ($code) {
        0   { "OK" }
        101 { "STUCK" }
        102 { "DEVICE_LOST" }
        default { "ERR($code)" }
    }
}

function Invoke-BenchBatch($label, $extraArgs) {
    Write-Host ""
    Write-Host "=== $label ===" -ForegroundColor Cyan
    $results = @()

    for ($i = 1; $i -le $TotalRuns; $i++) {
        Write-Host "  Run $i ..." -NoNewline
        $argList = @("--auto-exit-after-seconds", $SecondsPerRun) + $extraArgs
        $proc = Start-Process -FilePath ".\target\release\engine-core.exe" -ArgumentList $argList -Wait -NoNewWindow -PassThru
        $results += $proc.ExitCode
        $label = Get-ExitLabel $proc.ExitCode
        Write-Host " $label (code $($proc.ExitCode))"
    }

    $ok   = ($results | Where-Object { $_ -eq 0 }).Count
    $stuck = ($results | Where-Object { $_ -eq 101 }).Count
    $lost  = ($results | Where-Object { $_ -eq 102 }).Count
    $other = $TotalRuns - $ok - $stuck - $lost

    Write-Host "  ---" -ForegroundColor DarkGray
    Write-Host "  OK: $ok  STUCK: $stuck  DEVICE_LOST: $lost  OTHER: $other" -ForegroundColor Yellow
    return @{ Ok = $ok; Stuck = $stuck; Lost = $lost; Other = $other }
}

# Ensure binary exists
if (-not (Test-Path ".\target\release\engine-core.exe")) {
    Write-Host "Building engine-core (release)..." -ForegroundColor Cyan
    cargo build --release --bin engine-core
    if ($LASTEXITCODE -ne 0) {
        Write-Host "BUILD FAILED" -ForegroundColor Red
        exit 1
    }
}

Write-Host "Benchmark: $TotalRuns runs x $SecondsPerRun seconds each" -ForegroundColor Cyan
Write-Host "Exit codes: 0=OK  101=STUCK  102=DEVICE_LOST" -ForegroundColor DarkGray

$windowed = Invoke-BenchBatch "Windowed ($TotalRuns runs)" @()
$fullscreen = Invoke-BenchBatch "Fullscreen ($TotalRuns runs)" @("--full-screen")

Write-Host ""
Write-Host "===== SUMMARY =====" -ForegroundColor Green
Write-Host "Windowed:   OK=$($windowed.Ok)  STUCK=$($windowed.Stuck)  DEVICE_LOST=$($windowed.Lost)"
Write-Host "Fullscreen: OK=$($fullscreen.Ok)  STUCK=$($fullscreen.Stuck)  DEVICE_LOST=$($fullscreen.Lost)"
