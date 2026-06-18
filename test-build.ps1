param(
    [int]$Duration = 15,
    [int]$Port = 8765
)

$ErrorActionPreference = "Stop"

function Log {
    param([string]$Msg)
    Write-Host ("[{0}] {1}" -f (Get-Date).ToString("HH:mm:ss"), $Msg) -ForegroundColor Cyan
}

$ServerAddr = "127.0.0.1:$Port"
$RootDir = $PWD.Path

Log "=== Building ==="
cargo build
if ($LASTEXITCODE -ne 0) { throw "Build failed" }

Log "Starting server on port $Port..."
$serverJob = Start-Job -Name "server" -ScriptBlock {
    param($p, $dir) Set-Location $dir; cargo run --bin server -- $p 2>&1
} -ArgumentList $Port, $RootDir

Start-Sleep -Seconds 2

$serverOutput = $serverJob | Receive-Job
foreach ($line in $serverOutput) { Write-Host "  [server] $line" -ForegroundColor Green }

Log "Starting Player1..."
$c1Job = Start-Job -Name "Player1" -ScriptBlock {
    param($addr, $dur, $dir) Set-Location $dir; cargo run --example test-client -- $addr Player1 $dur 2>&1
} -ArgumentList $ServerAddr, $Duration, $RootDir

Start-Sleep -Seconds 1

Log "Starting Player2..."
$c2Job = Start-Job -Name "Player2" -ScriptBlock {
    param($addr, $dur, $dir) Set-Location $dir; cargo run --example test-client -- $addr Player2 $dur 2>&1
} -ArgumentList $ServerAddr, $Duration, $RootDir

Log "=== Test running for ${Duration}s ==="

$jobs = @($serverJob, $c1Job, $c2Job)
$done = @{}
$startTime = Get-Date

while ($done.Count -lt 3 -and ((Get-Date) - $startTime).TotalSeconds -lt ($Duration + 10)) {
    foreach ($job in $jobs) {
        if (-not $done.ContainsKey($job.Id)) {
            $output = $job | Receive-Job
            $color = "White"
            if ($job.Name -eq "server") { $color = "Green" }
            elseif ($job.Name -eq "Player1") { $color = "Yellow" }
            else { $color = "Magenta" }
            foreach ($line in $output) {
                $clean = $line -replace '\x1b\[[0-9;]*[mK]', ''
                if ($clean.Trim().Length -gt 0) {
                    Write-Host ("  [{0}] {1}" -f $job.Name, $clean) -ForegroundColor $color
                }
            }
            if ($job.State -ne "Running") {
                $done[$job.Id] = $true
                Log ("$($job.Name) finished")
            }
        }
    }
    Start-Sleep -Milliseconds 100
}

Log "=== Cleaning up ==="
foreach ($job in $jobs) {
    if ($job.State -eq "Running") { $job | Stop-Job }
    $job | Remove-Job -Force
}

Log "=== Test complete ==="
