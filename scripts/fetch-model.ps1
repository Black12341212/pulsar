param(
    [string]$Dest = "",
    [string]$Url = "https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF/resolve/main/Qwen3-4B-Instruct-2507-Q4_K_M.gguf?download=true",
    [string]$Sha256 = "3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597"
)

$ErrorActionPreference = "Stop"

if (-not $Dest) {
    $root = Split-Path -Parent $PSScriptRoot
    $Dest = Join-Path $root "llm\models\qwen3-4b-instruct-2507-q4_k_m.gguf"
}

$Dest = [System.IO.Path]::GetFullPath($Dest)
$dir = Split-Path -Parent $Dest
New-Item -ItemType Directory -Force -Path $dir | Out-Null

$expected = $Sha256.ToLowerInvariant()

if (Test-Path -LiteralPath $Dest) {
    $existing = (Get-FileHash -LiteralPath $Dest -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($existing -eq $expected) {
        Write-Host "Model already present and verified: $Dest"
        exit 0
    }
    Write-Host "Existing file has a different hash; downloading a fresh copy."
    Remove-Item -LiteralPath $Dest -Force
}

Write-Host "Downloading Qwen3-4B-Instruct-2507 Q4_K_M (~2.33 GiB)..."
& curl.exe -L --fail --retry 3 --retry-delay 5 -o $Dest $Url
if ($LASTEXITCODE -ne 0) {
    throw "curl failed with exit code $LASTEXITCODE"
}

$actual = (Get-FileHash -LiteralPath $Dest -Algorithm SHA256).Hash.ToLowerInvariant()
if ($actual -ne $expected) {
    throw "SHA256 mismatch. Expected $expected, got $actual"
}

Write-Host "Model verified: $Dest"
Write-Host "SHA256: $actual"
