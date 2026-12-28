param(
    [string] $OutDir = 'dist'
)
$ErrorActionPreference = 'Stop'

$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$extDir = Join-Path $root 'extensions\browser'
$cargoToml = Get-Content -LiteralPath (Join-Path $root 'Cargo.toml') -Raw
if ($cargoToml -notmatch '(?m)^\s*version\s*=\s*"([^"]+)"') {
    throw 'Could not parse workspace version from Cargo.toml.'
}
$version = $Matches[1]

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutDir = (Resolve-Path -LiteralPath $OutDir).Path

function Pack-Browser([string] $Browser, [string] $ManifestFile, [string] $Extension) {
    $stage = Join-Path $OutDir "stage-ext-$Browser"
    Remove-Item -Recurse -Force -LiteralPath $stage -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force -Path $stage | Out-Null

    Copy-Item -LiteralPath (Join-Path $extDir $ManifestFile) -Destination (Join-Path $stage 'manifest.json') -Force
    Copy-Item -LiteralPath (Join-Path $extDir 'src') -Destination (Join-Path $stage 'src') -Recurse -Force
    Copy-Item -LiteralPath (Join-Path $extDir 'icons') -Destination (Join-Path $stage 'icons') -Recurse -Force

    $outFile = Join-Path $OutDir "veyance-extension-$version-$Browser.$Extension"
    Remove-Item -Force -LiteralPath $outFile -ErrorAction SilentlyContinue
    $zipTmp = Join-Path $OutDir "veyance-extension-$version-$Browser.zip"
    if ($Extension -ne 'zip') {
        Remove-Item -Force -LiteralPath $zipTmp -ErrorAction SilentlyContinue
        Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zipTmp -CompressionLevel Optimal
        Move-Item -LiteralPath $zipTmp -Destination $outFile -Force
    } else {
        Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $outFile -CompressionLevel Optimal
    }

    Remove-Item -Recurse -Force -LiteralPath $stage -ErrorAction SilentlyContinue
    return $outFile
}

$chrome = Pack-Browser 'chrome' 'manifest.json' 'zip'
$firefox = Pack-Browser 'firefox' 'manifest.firefox.json' 'xpi'

$checksumLines = @()
foreach ($file in @($chrome, $firefox)) {
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash.ToLowerInvariant()
    $leaf = Split-Path -Leaf $file
    $size = (Get-Item -LiteralPath $file).Length
    $checksumLines += "$hash  $leaf"
    '{0}  {1}  {2:N0} bytes' -f $hash, $leaf, $size
}

$sumsPath = Join-Path $OutDir 'SHA256SUMS-extension.txt'
Set-Content -LiteralPath $sumsPath -Value $checksumLines -Encoding ascii
Write-Host "checksums: $sumsPath"
