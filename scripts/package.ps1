param(
    [string] $Target = 'x86_64-pc-windows-msvc',
    [ValidateSet('x64', 'arm64')] [string] $Arch = 'x64',
    [string] $OutDir = 'dist',
    [switch] $StageOnly,
    [string] $Payload = '',
    [ValidateSet('release', 'dev')] [string] $Profile = 'release'
)
$ErrorActionPreference = 'Stop'

if ($StageOnly -and $Payload) {
    throw 'Cannot combine -StageOnly with -Payload.'
}

$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$cargoToml = Get-Content -LiteralPath (Join-Path $root 'Cargo.toml') -Raw
if ($cargoToml -notmatch '(?m)^\s*version\s*=\s*"([^"]+)"') {
    throw 'Could not parse workspace version from Cargo.toml.'
}
$version = $Matches[1]

$targetBase = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
$profileDir = if ($Profile -eq 'release') { 'release' } else { 'debug' }
$binDir = Join-Path $targetBase "$Target\$profileDir"
$stem = "veyance-$version-windows-$Arch"

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutDir = (Resolve-Path -LiteralPath $OutDir).Path

function Invoke-Cargo([string[]] $CargoArgs) {
    & cargo @CargoArgs
    if ($LASTEXITCODE -ne 0) {
        throw "cargo $($CargoArgs -join ' ') failed with exit code $LASTEXITCODE"
    }
}

$artifacts = @()

if ($Payload) {
    $embed = (Resolve-Path -LiteralPath $Payload).Path
} else {
    Invoke-Cargo @('build', '--profile', $Profile, '--target', $Target, '--bin', 'veyance')

    $stage = Join-Path $OutDir "stage-$Arch"
    Remove-Item -Recurse -Force -LiteralPath $stage -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force -Path $stage | Out-Null

    Copy-Item -LiteralPath (Join-Path $binDir 'veyance.exe') -Destination (Join-Path $stage 'veyance.exe') -Force
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination (Join-Path $stage 'LICENSE') -Force
    Copy-Item -LiteralPath (Join-Path $root 'README.md') -Destination (Join-Path $stage 'README.md') -Force

    if ($StageOnly) {
        $exePath = Join-Path $stage 'veyance.exe'
        $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $exePath).Hash.ToLowerInvariant()
        '{0}  {1}  {2:N0} bytes' -f $hash, 'veyance.exe', (Get-Item -LiteralPath $exePath).Length
        Write-Host "staged: $stage"
        return
    }

    $zipPath = Join-Path $OutDir "$stem-portable.zip"
    Remove-Item -Force -LiteralPath $zipPath -ErrorAction SilentlyContinue
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zipPath -CompressionLevel Optimal

    $tarZstPath = Join-Path $OutDir "$stem.tar.zst"
    Remove-Item -Force -LiteralPath $tarZstPath -ErrorAction SilentlyContinue
    $entries = @(Get-ChildItem -LiteralPath $stage | Sort-Object Name | ForEach-Object Name)
    $zstLevel = if ($Profile -eq 'release') { 19 } else { 3 }
    $tarExe = Join-Path $env:SystemRoot 'System32\tar.exe'
    & $tarExe --format paxr --zstd --options "zstd:compression-level=$zstLevel,zstd:threads=0" -cf $tarZstPath -C $stage -- @entries
    if ($LASTEXITCODE -ne 0) {
        throw "tar.exe failed to create $tarZstPath (exit code $LASTEXITCODE)"
    }

    $embed = $tarZstPath
    $artifacts += $zipPath
    $artifacts += $tarZstPath
}

$prevPayload = $env:VEYANCE_SETUP_PAYLOAD
$env:VEYANCE_SETUP_PAYLOAD = $embed
try {
    Invoke-Cargo @('build', '--profile', $Profile, '--target', $Target, '-p', 'veyance-installer', '--bin', 'veyance-setup')
} finally {
    if ($null -eq $prevPayload) {
        Remove-Item Env:VEYANCE_SETUP_PAYLOAD -ErrorAction SilentlyContinue
    } else {
        $env:VEYANCE_SETUP_PAYLOAD = $prevPayload
    }
}

$setupPath = Join-Path $OutDir "$stem-setup.exe"
Copy-Item -LiteralPath (Join-Path $binDir 'veyance-setup.exe') -Destination $setupPath -Force
$artifacts += $setupPath

$checksumLines = @()
foreach ($file in $artifacts) {
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash.ToLowerInvariant()
    $leaf = Split-Path -Leaf $file
    $size = (Get-Item -LiteralPath $file).Length
    $checksumLines += "$hash  $leaf"
    '{0}  {1}  {2:N0} bytes' -f $hash, $leaf, $size
}

$sumsPath = Join-Path $OutDir "SHA256SUMS-$Arch.txt"
Set-Content -LiteralPath $sumsPath -Value $checksumLines -Encoding ascii
Write-Host "checksums: $sumsPath"
