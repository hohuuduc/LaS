param(
    [string]$PortableRoot = (Join-Path (Split-Path $PSScriptRoot -Parent) 'dist\LaS-Portable'),
    [Parameter(Mandatory = $true)][string]$Fixture,
    [ValidateRange(1, 65535)][int]$Port = 8765,
    [switch]$ExpectTwoSpeakers,
    [switch]$SummaryOnly,
    [ValidateRange(1, 86400)][int]$TimeoutSeconds = 300
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $PortableRoot).Path
$fixturePath = (Resolve-Path -LiteralPath $Fixture).Path
$exe = Join-Path $root 'LaS.exe'
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "LaS.exe not found: $exe" }
if (-not (Test-Path -LiteralPath $fixturePath -PathType Leaf) -or [IO.Path]::GetExtension($fixturePath) -ine '.wav') { throw 'Fixture must be an existing WAV file.' }
# SoundPlayer supports uncompressed PCM WAV; reject formats that it cannot reliably play.
$stream = [IO.File]::OpenRead($fixturePath)
try {
    $reader = [IO.BinaryReader]::new($stream)
    if ([Text.Encoding]::ASCII.GetString($reader.ReadBytes(4)) -ne 'RIFF') { throw 'Fixture is not a RIFF WAV.' }
    [void]$reader.ReadUInt32()
    if ([Text.Encoding]::ASCII.GetString($reader.ReadBytes(4)) -ne 'WAVE') { throw 'Fixture is not a WAVE file.' }
    $validFormat = $false
    while ($stream.Position + 8 -le $stream.Length) {
        $chunk = [Text.Encoding]::ASCII.GetString($reader.ReadBytes(4)); $size = $reader.ReadUInt32(); $next = $stream.Position + $size + ($size % 2)
        if ($next -gt $stream.Length + 1) { throw 'Invalid WAV chunk size.' }
        if ($chunk -eq 'fmt ' -and $size -ge 16) {
            $format = $reader.ReadUInt16(); [void]$reader.ReadUInt16(); [void]$reader.ReadUInt32(); [void]$reader.ReadUInt32(); [void]$reader.ReadUInt16(); $bits = $reader.ReadUInt16()
            $validFormat = ($format -eq 1 -and $bits -eq 16); break
        }
        $stream.Position = $next
    }
    if (-not $validFormat) { throw 'Fixture must use 16-bit PCM audio.' }
} finally { $stream.Dispose() }
$data = Join-Path $root 'data'
[void](New-Item -ItemType Directory -Force -Path $data)
if ((Get-Item -LiteralPath $data -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
    throw "Use a data directory inside the portable folder: $data"
}
$run = Join-Path $data ('smoke-' + [guid]::NewGuid().ToString('N'))
[void](New-Item -ItemType Directory -Path $run)
$base = "http://127.0.0.1:$Port"
$server = $null; $sse = $null; $sessionId = $null; $stopped = $false
try {
    # Refuse an already occupied endpoint so the script never talks to another server.
    $listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, $Port)
    try { $listener.Start() } catch { throw "Port $Port is already in use." } finally { $listener.Stop() }
    $server = Start-Process -FilePath $exe -ArgumentList @('--port', "$Port") -WorkingDirectory $root -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $run 'server.stdout.log') -RedirectStandardError (Join-Path $run 'server.stderr.log')
    $deadline = [DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
    $ready = $false
    while ([DateTime]::UtcNow -lt $deadline) {
        if ($server.HasExited) { throw "LaS exited with code $($server.ExitCode); inspect logs in $run" }
        try { $health = Invoke-WebRequest -UseBasicParsing -Uri "$base/healthz" -TimeoutSec 2; if ($health.StatusCode -eq 200) { $ready = $true; break } } catch { }
        Start-Sleep -Milliseconds 500
    }
    if (-not $ready) { throw "Server did not become ready within $TimeoutSeconds seconds; inspect logs in $run" }
    $session = Invoke-RestMethod -Method Post -Uri "$base/v1/sessions" -ContentType 'application/json' -Body '{}'
    $sessionId = [string]$session.id
    if ($sessionId -notmatch '^[A-Za-z0-9_-]+$') { throw 'Server returned a missing or invalid session id.' }
    $eventsPath = Join-Path $run 'events.txt'
    $sse = Start-Process -FilePath 'curl.exe' -ArgumentList @('-sS', '-N', '--max-time', "$TimeoutSeconds", "$base/v1/sessions/$sessionId/events") -WindowStyle Hidden -PassThru -RedirectStandardOutput $eventsPath -RedirectStandardError (Join-Path $run 'events.stderr.log')
    Start-Sleep -Milliseconds 500
    if ($sse.HasExited) { throw "SSE connection ended early; inspect logs in $run" }
    Write-Host "Playing $fixturePath through the default Windows audio device..."
    $player = [Media.SoundPlayer]::new($fixturePath)
    try { $player.Load(); $player.PlaySync() } finally { $player.Dispose() }
    # Give streaming transcription a chance to emit its partial before stopping.
    Start-Sleep -Seconds 2
    $beforeStop = if (Test-Path -LiteralPath $eventsPath) { Get-Content -LiteralPath $eventsPath -Raw } else { '' }
    $sawPartial = $beforeStop -match '(?m)^event:\s*partial\s*$'
    if (-not $sawPartial) { throw "No partial event was observed before Stop; inspect logs in $run" }
    $finalizing = [Diagnostics.Stopwatch]::StartNew()
    [void](Invoke-RestMethod -Method Post -Uri "$base/v1/sessions/$sessionId/stop" -ContentType 'application/json' -Body '{}')
    $stopped = $true
    $deadline = [DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
    $result = $null
    while ([DateTime]::UtcNow -lt $deadline) {
        try {
            $response = Invoke-WebRequest -UseBasicParsing -Uri "$base/v1/sessions/$sessionId/result" -TimeoutSec 10
            if ($response.StatusCode -eq 200) { $result = $response.Content; break }
            if ($response.StatusCode -ne 202) { throw "Unexpected result status $($response.StatusCode)" }
        } catch {
            if ($_.Exception.Response -and [int]$_.Exception.Response.StatusCode -eq 202) { } else { throw }
        }
        Start-Sleep -Milliseconds 100
    }
    if ([string]::IsNullOrWhiteSpace($result)) { throw "No final result within $TimeoutSeconds seconds." }
    $finalizing.Stop()
    $resultPath = Join-Path $run 'result.json'
    [IO.File]::WriteAllText($resultPath, $result, [Text.UTF8Encoding]::new($false))
    $transcript = $result | ConvertFrom-Json
    if (-not $transcript.segments -or [string]::IsNullOrWhiteSpace([string]$transcript.formatted_text)) { throw "Result has no transcript text; saved at $resultPath" }
    if ($null -eq $transcript.duration_ms -or [double]$transcript.duration_ms -lt 0) { throw 'Invalid result duration.' }
    foreach ($segment in $transcript.segments) {
        if ($null -eq $segment.start_ms -or $null -eq $segment.end_ms -or [double]$segment.start_ms -lt 0 -or [double]$segment.end_ms -lt [double]$segment.start_ms -or [double]$segment.end_ms -gt [double]$transcript.duration_ms) { throw 'Result contains invalid segment timestamps.' }
    }
    if ($ExpectTwoSpeakers) {
        $seen = @{}
        $previous = $null
        $aba = $false
        foreach ($segment in $transcript.segments) {
            $label = $segment.speaker_id
            if (-not $label -or $label -eq $previous) { continue }
            if ($seen.ContainsKey($label)) { $aba = $true; break }
            $seen[$label] = $true
            $previous = $label
        }
        if (-not $aba) { throw 'Expected speaker labels in A–B–A order were not found.' }
    }
    if (-not $sse.WaitForExit(5000)) { throw 'SSE did not close after finalization.' }
    $events = Get-Content -LiteralPath $eventsPath -Raw -Encoding UTF8
    if ($sse.ExitCode -ne 0 -or $events -notmatch '(?m)^event:\s*final\s*$') {
        throw "SSE did not deliver a final event; inspect $eventsPath"
    }
    if (-not $SummaryOnly) {
        Write-Host "SSE events:`n$events"
        Write-Host "Transcript:`n$($transcript.formatted_text)"
    }
    Write-Host "Verified partial before Stop and final over SSE. Audio $($transcript.duration_ms) ms, Stop to result $($finalizing.ElapsedMilliseconds) ms."
    Write-Host "Result and logs saved under $run"
} finally {
    if ($sessionId -and -not $stopped -and $server -and -not $server.HasExited) { try { [void](Invoke-RestMethod -Method Post -Uri "$base/v1/sessions/$sessionId/stop" -ContentType 'application/json' -Body '{}' -TimeoutSec 3) } catch { } }
    if ($sse -and -not $sse.HasExited) { Stop-Process -Id $sse.Id -ErrorAction SilentlyContinue }
    if ($server -and -not $server.HasExited) { Stop-Process -Id $server.Id -ErrorAction SilentlyContinue }
}
