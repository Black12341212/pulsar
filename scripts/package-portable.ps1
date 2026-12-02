param(
    [string]$Root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path,
    [string]$Output = "",
    [string]$Model = "llm\models\qwen3-4b-instruct-2507-q4_k_m.gguf",
    [switch]$SkipModel,
    [switch]$Force
)

$ErrorActionPreference = "Stop"

if (-not $Output) {
    $Output = Join-Path $Root "release\Pulsar"
}
$Output = [System.IO.Path]::GetFullPath($Output)

$exe = Join-Path $Root "target\release\pulsar.exe"
if (-not (Test-Path $exe)) {
    throw "Release executable not found: $exe. Run 'pnpm tauri build' first."
}

$engineDir = Join-Path $Root "engine"
if (-not (Test-Path (Join-Path $engineDir "llama-server.exe"))) {
    throw "Engine not found: $engineDir\llama-server.exe"
}

$modelPath = Join-Path $Root $Model
if (-not $SkipModel -and -not (Test-Path $modelPath)) {
    throw "Model not found: $modelPath. Use -SkipModel for a slim portable package."
}

if (Test-Path $Output) {
    if (-not $Force) {
        throw "Output already exists: $Output. Use -Force to replace it."
    }
    Remove-Item -LiteralPath $Output -Recurse -Force
}

$engineOut = Join-Path $Output "engine"
$modelsOut = Join-Path $Output "llm\models"
$dataOut = Join-Path $Output "data"
$licensesOut = Join-Path $Output "licenses"

New-Item -ItemType Directory -Force -Path $engineOut, $modelsOut, $dataOut, $licensesOut | Out-Null

Copy-Item -LiteralPath $exe -Destination (Join-Path $Output "Pulsar.exe")
Copy-Item -LiteralPath (Join-Path $Root "Icon.png") -Destination (Join-Path $Output "Icon.png")

Get-ChildItem -LiteralPath $engineDir -File | Where-Object {
    $_.Extension -in @(".exe", ".dll")
} | ForEach-Object {
    Copy-Item -LiteralPath $_.FullName -Destination $engineOut
}

if ($SkipModel) {
    $modelReadme = @"
Pulsar model folder.

The model is not included in the portable package because GitHub release
assets are limited to 2 GiB per file. Download the verified model with:

  powershell -ExecutionPolicy Bypass -File scripts\fetch-model.ps1

Model: Qwen3-4B-Instruct-2507 Q4_K_M (Unsloth)
URL:   https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF
SHA256: 3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597
Target: llm\models\qwen3-4b-instruct-2507-q4_k_m.gguf
"@
    Set-Content -LiteralPath (Join-Path $modelsOut "README.txt") -Value $modelReadme -Encoding ASCII
} else {
    Copy-Item -LiteralPath $modelPath -Destination $modelsOut
}

foreach ($optional in @("scout", "loras")) {
    $source = Join-Path $Root "llm\$optional"
    if (-not (Test-Path $source)) {
        continue
    }
    $optionalModels = @(Get-ChildItem -LiteralPath $source -Filter "*.gguf" -File -ErrorAction SilentlyContinue)
    if ($optionalModels.Count -gt 0) {
        Copy-Item -LiteralPath $source -Destination (Join-Path $Output "llm\$optional") -Recurse
    }
}

foreach ($doc in @("README.md", "README.en.md", "THIRD-PARTY.md", "LICENSE")) {
    $source = Join-Path $Root $doc
    if (Test-Path $source) {
        Copy-Item -LiteralPath $source -Destination $Output
    }
}

$licenseSources = @(
    @{ Source = "engine-src\llama.cpp-master\LICENSE"; Name = "llama.cpp-LICENSE.txt" },
    @{ Source = "engine-src\SPIRV-Headers-main\LICENSE"; Name = "SPIRV-Headers-LICENSE.txt" }
)
foreach ($entry in $licenseSources) {
    $source = Join-Path $Root $entry.Source
    if (Test-Path $source) {
        Copy-Item -LiteralPath $source -Destination (Join-Path $licensesOut $entry.Name)
    }
}
$repoLicenses = Join-Path $Root "licenses"
if (Test-Path $repoLicenses) {
    Get-ChildItem -LiteralPath $repoLicenses -File | ForEach-Object {
        Copy-Item -LiteralPath $_.FullName -Destination $licensesOut
    }
}

$scriptsOut = Join-Path $Output "scripts"
New-Item -ItemType Directory -Force -Path $scriptsOut | Out-Null
foreach ($scriptName in @("fetch-model.ps1", "verify-release.ps1")) {
    $scriptSource = Join-Path $Root (Join-Path "scripts" $scriptName)
    if (Test-Path $scriptSource) {
        Copy-Item -LiteralPath $scriptSource -Destination $scriptsOut
    }
}

$dataReadme = @"
Папка данных Pulsar.

Здесь хранятся настройки, история сессий, локальный индекс прочитанных
страниц, кэш поиска, журналы и профиль WebView2.

Чтобы сбросить приложение, закройте Pulsar и удалите эту папку целиком.
Чтобы перенести историю, копируйте всю папку Pulsar вместе с data.
"@
Set-Content -LiteralPath (Join-Path $dataOut "README.txt") -Value $dataReadme -Encoding UTF8

$files = Get-ChildItem -LiteralPath $Output -Recurse -File
$bytes = ($files | Measure-Object -Property Length -Sum).Sum
$sizeGb = [math]::Round($bytes / 1GB, 2)

Write-Host ""
Write-Host "Portable package ready: $Output"
Write-Host ("Files: {0}  Size: {1} GB" -f $files.Count, $sizeGb)
Write-Host "Run: $(Join-Path $Output 'Pulsar.exe')"
