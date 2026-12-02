param(
    [string]$Version = "0.2.0",
    [string]$Stage = "",
    [string]$OutDir = ""
)

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
if (-not $Stage) {
    $Stage = Join-Path $root "release\stage\Pulsar"
}
if (-not $OutDir) {
    $OutDir = Join-Path $root "release"
}

$Stage = [System.IO.Path]::GetFullPath($Stage)
$OutDir = [System.IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$package = Get-Content -LiteralPath (Join-Path $root "package.json") -Raw | ConvertFrom-Json
$tauri = Get-Content -LiteralPath (Join-Path $root "src-tauri\tauri.conf.json") -Raw | ConvertFrom-Json
if ($package.version -ne $Version) {
    throw "package.json version is $($package.version), expected $Version"
}
if ($tauri.version -ne $Version) {
    throw "tauri.conf.json version is $($tauri.version), expected $Version"
}

$exe = Join-Path $root "target\release\pulsar.exe"
if (-not (Test-Path -LiteralPath $exe)) {
    throw "Release executable not found: $exe. Run 'pnpm tauri build' first."
}

& powershell.exe -NoProfile -ExecutionPolicy Bypass `
    -File (Join-Path $PSScriptRoot "package-portable.ps1") `
    -SkipModel -Output $Stage -Force

$portable = Join-Path $OutDir "Pulsar-$Version-win64-portable.zip"
if (Test-Path -LiteralPath $portable) {
    Remove-Item -LiteralPath $portable -Force
}
Compress-Archive -Path $Stage -DestinationPath $portable -Force

$source = Join-Path $OutDir "Pulsar-$Version-source.zip"
if (Test-Path -LiteralPath $source) {
    Remove-Item -LiteralPath $source -Force
}
& git -C $root archive --format=zip "--prefix=Pulsar-$Version/" "--output=$source" "v$Version"
if ($LASTEXITCODE -ne 0) {
    throw "git archive failed. Create tag v$Version first."
}

$engineAssets = @(
    @{ Source = "llama.cpp.tar.gz"; Name = "llama.cpp-0.9.0-dev-source.tar.gz" },
    @{ Source = "spirv-headers.tar.gz"; Name = "SPIRV-Headers-source.tar.gz" }
)
foreach ($asset in $engineAssets) {
    $from = Join-Path $root (Join-Path "engine-src" $asset.Source)
    if (Test-Path -LiteralPath $from) {
        Copy-Item -LiteralPath $from -Destination (Join-Path $OutDir $asset.Name) -Force
    }
}

$assets = @($portable, $source)
foreach ($asset in $engineAssets) {
    $path = Join-Path $OutDir $asset.Name
    if (Test-Path -LiteralPath $path) {
        $assets += $path
    }
}

$sums = foreach ($asset in $assets) {
    $hash = (Get-FileHash -LiteralPath $asset -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $(Split-Path -Leaf $asset)"
}
Set-Content -LiteralPath (Join-Path $OutDir "SHA256SUMS.txt") -Value $sums -Encoding ASCII

Write-Host ""
Write-Host "Release assets:"
$assets | ForEach-Object {
    $item = Get-Item -LiteralPath $_
    Write-Host ("  {0}  ({1:N1} MB)" -f $item.Name, ($item.Length / 1MB))
}
Write-Host "  SHA256SUMS.txt"
