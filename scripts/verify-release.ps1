param(
    [string]$Dir = ""
)

$ErrorActionPreference = "Stop"

if (-not $Dir) {
    $Dir = Split-Path -Parent $PSScriptRoot
}
$Dir = [System.IO.Path]::GetFullPath($Dir)

$sumFile = Join-Path $Dir "SHA256SUMS.txt"
if (-not (Test-Path -LiteralPath $sumFile)) {
    throw "Checksum file not found: $sumFile"
}

$failed = 0
$checked = 0

foreach ($line in Get-Content -LiteralPath $sumFile) {
    if ($line -notmatch '^\s*([0-9a-fA-F]{64})\s+\*?(.+?)\s*$') {
        continue
    }

    $expected = $matches[1].ToLowerInvariant()
    $name = $matches[2].Trim()
    $path = Join-Path $Dir $name

    if (-not (Test-Path -LiteralPath $path)) {
        Write-Warning "Missing file: $name"
        $failed++
        continue
    }

    $actual = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
    $checked++
    if ($actual -ne $expected) {
        Write-Host "MISMATCH: $name" -ForegroundColor Red
        $failed++
    } else {
        Write-Host "OK: $name"
    }
}

if ($checked -eq 0) {
    throw "No checksums were checked."
}
if ($failed -gt 0) {
    throw "$failed checksum(s) failed."
}

Write-Host "All $checked checksum(s) verified."
