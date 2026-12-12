param(
    [switch]$Fetch,
    [string]$PortableRoot = (Join-Path (Split-Path $PSScriptRoot -Parent) 'dist\LaS-Portable')
)

$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
$desktop = Join-Path $project 'desktop'
$portable = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($PortableRoot)
$electron = Join-Path $desktop 'node_modules\electron'
$manifest = Get-Content -LiteralPath (Join-Path $desktop 'package.json') -Raw -Encoding UTF8 | ConvertFrom-Json

if ($Fetch) {
    $npm = (Get-Command npm.cmd -ErrorAction Stop).Source
    $oldNpmCache = $env:npm_config_cache
    $oldElectronCache = $env:electron_config_cache
    $oldElectronPlatform = $env:ELECTRON_INSTALL_PLATFORM
    $oldElectronArch = $env:ELECTRON_INSTALL_ARCH
    $env:npm_config_cache = Join-Path $project '.local\npm-cache'
    $env:electron_config_cache = Join-Path $project '.local\electron-cache'
    $env:ELECTRON_INSTALL_PLATFORM = 'win32'
    $env:ELECTRON_INSTALL_ARCH = 'x64'
    Push-Location -LiteralPath $desktop
    try {
        & $npm ci --no-audit --no-fund
        if ($LASTEXITCODE -ne 0) { throw 'npm ci failed.' }
        & node (Join-Path $electron 'install.js')
        if ($LASTEXITCODE -ne 0) { throw 'Electron runtime download failed.' }
    } finally {
        Pop-Location
        $env:npm_config_cache = $oldNpmCache
        $env:electron_config_cache = $oldElectronCache
        $env:ELECTRON_INSTALL_PLATFORM = $oldElectronPlatform
        $env:ELECTRON_INSTALL_ARCH = $oldElectronArch
    }
}

$electronDist = Join-Path $electron 'dist'
$electronExe = Join-Path $electronDist 'electron.exe'
$versionFile = Join-Path $electronDist 'version'
if (-not (Test-Path -LiteralPath $electronExe -PathType Leaf) -or -not (Test-Path -LiteralPath $versionFile -PathType Leaf)) {
    throw 'Electron runtime is missing. Run scripts\Build-Desktop.ps1 -Fetch.'
}
$runtimeVersion = (Get-Content -LiteralPath $versionFile -Raw).Trim() -replace '^v'
if ($runtimeVersion -ne $manifest.devDependencies.electron) {
    throw "Electron runtime $runtimeVersion differs from the pinned version. Run scripts\Build-Desktop.ps1 -Fetch."
}

& (Join-Path $PSScriptRoot 'Build-Portable.ps1') -Fetch:$Fetch -PortableRoot $portable

foreach ($entry in Get-ChildItem -LiteralPath $electronDist -Force) {
    if ($entry.Name -in 'electron.exe', 'electron_wer.dll') { continue }
    Copy-Item -LiteralPath $entry.FullName -Destination $portable -Recurse -Force
}
$application = Join-Path $portable 'resources\app'
[void](New-Item -ItemType Directory -Force -Path $application)
foreach ($filename in @('package.json', 'main.cjs')) {
    Copy-Item -LiteralPath (Join-Path $desktop $filename) -Destination $application -Force
}
$crashReporter = Join-Path $electronDist 'electron_wer.dll'
if (Test-Path -LiteralPath $crashReporter -PathType Leaf) {
    Copy-Item -LiteralPath $crashReporter -Destination (Join-Path $portable 'LaS Desktop_wer.dll') -Force
}
$launcher = Join-Path $portable 'LaS Desktop.exe'
$icon = Join-Path $portable 'assets\las.ico'
Copy-Item -LiteralPath (Join-Path $project 'assets\las.ico') -Destination $icon -Force
$stagedLauncher = Join-Path $portable ('.launcher-' + [guid]::NewGuid().ToString('N') + '.tmp')
try {
    Copy-Item -LiteralPath $electronExe -Destination $stagedLauncher
    & (Join-Path $PSScriptRoot 'Set-LauncherIcon.ps1') -Executable $stagedLauncher -Icon $icon
    Move-Item -LiteralPath $stagedLauncher -Destination $launcher -Force
} finally {
    if (Test-Path -LiteralPath $stagedLauncher) { Remove-Item -LiteralPath $stagedLauncher -Force }
}
Write-Host "Electron launcher built: $launcher"
