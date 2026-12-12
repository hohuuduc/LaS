param(
    [switch]$Fetch,
    [string]$PortableRoot = (Join-Path (Split-Path $PSScriptRoot -Parent) 'dist\LaS-Portable')
)
$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
$local = Join-Path $project '.local'
$assets = Join-Path $local 'assets'
$temp = Join-Path $local 'temp'
$portable = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($PortableRoot)
$env:CARGO_HOME = Join-Path $local 'cargo'
$env:RUSTUP_HOME = Join-Path $local 'rustup'
$env:CARGO_TARGET_DIR = Join-Path $project 'target'
$env:TEMP = $temp
$env:TMP = $temp
foreach ($dir in @($assets, $temp, $portable, (Join-Path $portable 'runtime'), (Join-Path $portable 'models'), (Join-Path $portable 'licenses'))) { [void](New-Item -ItemType Directory -Force -Path $dir) }
$files = @(
    @{ Name='nemo-speech-0.3.1-windows-x86_64-cuda.zip'; Url='https://github.com/NVIDIA/NeMo-Speech.cpp/releases/download/v0.3.1/nemo-speech-0.3.1-windows-x86_64-cuda.zip'; Hash='bb10ec6dc4bbc0b385a3a8c104ec85e64453a66b55ed1b7634fb978ea3844279' },
    @{ Name='nemotron-3.5-asr-streaming-0.6b.q8_0.gguf'; Url='https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b/resolve/ea30d66/nemotron-3.5-asr-streaming-0.6b.q8_0.gguf'; Hash='3fc991d3badad7277c11030a7519832cddaf2057aafed6d4b25147e953a070b1' },
    @{ Name='Nemotron-3-Diarization.q8_0.gguf'; Url='https://huggingface.co/nvidia/Nemotron-3-Diarization/resolve/52a4326/Nemotron-3-Diarization.q8_0.gguf'; Hash='08456d9e22cd9a323c0364d98375f3746d6e68507ebb705cd46438c534c7a3a1' }
)
$documents = @(
    @{ Name='LICENSE.OpenMDW-1.1'; Url='https://raw.githubusercontent.com/OpenMDW/OpenMDW/refs/heads/main/1.1/LICENSE.OpenMDW-1.1'; Hash='2ab44b68365473c112f5092211a38f231cb23e50de68b75a13369adbd76a74df' },
    @{ Name='ASR-MODEL-CARD.md'; Url='https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b/raw/ea30d66/README.md'; Hash='a3344caadf796c084c6b90a9fa5978068fd45e3a019790bebe50489bb3c0f7b7' },
    @{ Name='DIAR-MODEL-CARD.md'; Url='https://huggingface.co/nvidia/Nemotron-3-Diarization/raw/52a4326/README.md'; Hash='111370508eeeb0f397b13cef6c0d5c6cfa55a0f7089c8df7dd54dd2e8e597e86' }
)
foreach ($item in @($files) + @($documents)) {
    $path = Join-Path $assets $item.Name
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        if (-not $Fetch) { throw "Missing $path. Supply the asset or run with -Fetch." }
        $download = Join-Path $temp ([guid]::NewGuid().ToString('N') + '.download')
        try {
            curl.exe --fail --location --silent --show-error --retry 2 --output $download $item.Url
            if ($LASTEXITCODE -ne 0) { throw "Download failed for $($item.Name)." }
            if ((Get-FileHash -LiteralPath $download -Algorithm SHA256).Hash -ine $item.Hash) {
                throw "Downloaded file did not match SHA-256 for $($item.Name)."
            }
            Move-Item -LiteralPath $download -Destination $path
        } finally {
            if (Test-Path -LiteralPath $download) { Remove-Item -LiteralPath $download -Force }
        }
    }
    if ($item.Hash -and (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ine $item.Hash) { throw "SHA-256 mismatch for $path. Replace the asset with the verified official file." }
}
$cargo = Join-Path $env:CARGO_HOME 'bin\cargo.exe'
if (-not (Test-Path -LiteralPath $cargo -PathType Leaf)) {
    if (-not $Fetch) { throw "Rust toolchain not found at $cargo. Run with -Fetch to set it up inside the project." }
    $installer = Join-Path $local 'rustup-init.exe'
    curl.exe --fail --location --silent --show-error --retry 2 --output $installer 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe'
    if ($LASTEXITCODE -ne 0) { throw 'Could not download rustup.' }
    & $installer -y --no-modify-path --profile minimal --default-host x86_64-pc-windows-msvc --default-toolchain 1.100.1
    if ($LASTEXITCODE -ne 0) { throw 'Could not install the project-local Rust toolchain.' }
}
Push-Location $project
try {
    if ($Fetch) { & $cargo fetch --locked; if ($LASTEXITCODE -ne 0) { throw 'cargo fetch failed.' } }
    $metadataText = (& $cargo metadata --format-version 1 --locked --offline --filter-platform x86_64-pc-windows-msvc) -join "`n"
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed.' }
    $metadata = $metadataText | ConvertFrom-Json
    & $cargo build --release --locked --offline
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed.' }
} finally { Pop-Location }
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead((Join-Path $assets $files[0].Name))
try {
    $prefix = 'nemo-speech-0.3.1-windows-x86_64-cuda/'
    $copiedDll = 0; $copiedLicense = 0
    foreach ($entry in $zip.Entries) {
        $name = $entry.FullName.Replace('\', '/')
        $relative = $null; $destinationRoot = $null
        if ($name.StartsWith($prefix + 'bin/', [StringComparison]::Ordinal) -and $name.EndsWith('.dll', [StringComparison]::OrdinalIgnoreCase)) {
            $relative = $name.Substring(($prefix + 'bin/').Length)
            if ($relative.Contains('/')) { continue }
            $destinationRoot = Join-Path $portable 'runtime'; $copiedDll++
        } elseif ($name.StartsWith($prefix + 'share/licenses/nemo-speech/', [StringComparison]::Ordinal) -and -not $name.EndsWith('/')) {
            $relative = $name.Substring(($prefix + 'share/licenses/nemo-speech/').Length)
            $destinationRoot = Join-Path $portable 'licenses\nemo-speech'; $copiedLicense++
        } else { continue }
        $parts = $relative.Split('/')
        if ($parts | Where-Object { $_ -eq '..' -or $_ -eq '.' -or $_ -eq '' -or $_.Contains(':') }) { throw "Unsafe ZIP entry: $name" }
        $destination = Join-Path $destinationRoot ($parts -join [IO.Path]::DirectorySeparatorChar)
        [void](New-Item -ItemType Directory -Force -Path (Split-Path $destination -Parent))
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $destination, $true)
    }
    if (-not $copiedDll -or -not $copiedLicense) { throw 'Runtime archive did not contain the expected DLLs and licenses.' }
} finally { $zip.Dispose() }
foreach ($item in $files | Select-Object -Skip 1) { Copy-Item -LiteralPath (Join-Path $assets $item.Name) -Destination (Join-Path $portable 'models') -Force }
foreach ($item in $documents) { Copy-Item -LiteralPath (Join-Path $assets $item.Name) -Destination (Join-Path $portable 'licenses') -Force }
$resolved = $metadata.resolve.nodes.id
foreach ($dependency in $metadata.packages) {
    if ($null -eq $dependency.source -or $dependency.id -notin $resolved) { continue }
    $crate = Split-Path $dependency.manifest_path -Parent
    $notices = Get-ChildItem -LiteralPath $crate -File | Where-Object Name -Match '^(LICENSE|COPYING|NOTICE)'
    if ($notices) {
        $dir = Join-Path $portable "licenses\rust-dependencies\$($dependency.name)-$($dependency.version)"
        [void](New-Item -ItemType Directory -Force -Path $dir)
        $notices | Copy-Item -Destination $dir -Force
    }
}
Copy-Item -LiteralPath (Join-Path $project 'README.md') -Destination (Join-Path $portable 'README.md') -Force
$brand = Join-Path $portable 'assets'
[void](New-Item -ItemType Directory -Force -Path $brand)
Copy-Item -LiteralPath (Join-Path $project 'assets\las-logo.png') -Destination $brand -Force
Copy-Item -LiteralPath (Join-Path $project 'target\release\LaS.exe') -Destination (Join-Path $portable 'LaS.exe') -Force
Write-Host "Portable folder built: $portable"
$docs = Join-Path $portable 'docs'
[void](New-Item -ItemType Directory -Force -Path $docs)
foreach ($name in @('API.md', 'testing.md')) {
    Copy-Item -LiteralPath (Join-Path $project "docs\$name") -Destination $docs -Force
}
