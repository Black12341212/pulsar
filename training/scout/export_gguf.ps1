param(
    [string]$ModelDir = "runs\scout-smoke",
    [string]$OutFile = "",
    [ValidateSet("f32", "f16", "bf16", "q8_0")]
    [string]$OutType = "f16",
    [string]$Python = ""
)

$ErrorActionPreference = "Stop"

$Root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$Training = Join-Path $Root "training"
if (-not $Python) {
    $Python = Join-Path $Training ".venv\Scripts\python.exe"
}
if (-not (Test-Path $Python)) {
    throw "Python venv not found: $Python"
}

function Resolve-UserPath([string]$Path) {
    if ([System.IO.Path]::IsPathRooted($Path)) {
        return [System.IO.Path]::GetFullPath($Path)
    }
    return [System.IO.Path]::GetFullPath((Join-Path (Get-Location) $Path))
}

$ModelPath = Resolve-UserPath $ModelDir
if (-not (Test-Path $ModelPath)) {
    throw "Model directory not found: $ModelPath"
}
if (-not $OutFile) {
    $OutFile = Join-Path $ModelPath "scout-$OutType.gguf"
}
$OutPath = Resolve-UserPath $OutFile
$OutParent = Split-Path -Parent $OutPath
if (-not (Test-Path $OutParent)) {
    New-Item -ItemType Directory -Force -Path $OutParent | Out-Null
}

$Converter = Join-Path $Root "engine-src\llama.cpp-master\convert_hf_to_gguf.py"
if (-not (Test-Path $Converter)) {
    throw "Converter not found: $Converter"
}

$env:PYTHONUTF8 = "1"
& $Python $Converter $ModelPath --outfile $OutPath --outtype $OutType
if ($LASTEXITCODE -ne 0) {
    throw "convert_hf_to_gguf.py failed with exit code $LASTEXITCODE"
}

$file = Get-Item -LiteralPath $OutPath
Write-Host ""
Write-Host ("GGUF ready: {0} ({1:N1} MB)" -f $file.FullName, ($file.Length / 1MB))
