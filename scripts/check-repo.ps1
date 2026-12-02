$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$git = Get-Command git -ErrorAction Stop

$files = & git -C $root ls-files
if ($LASTEXITCODE -ne 0) {
    throw "git ls-files failed"
}

$forbidden = '^(data|engine|engine-src|release|target|node_modules|dist|llm/models|training/(data|runs|\.venv))/'
$maxBytes = 20MB
$failed = 0

foreach ($relative in $files) {
    $normalized = $relative -replace '\\', '/'

    if ($normalized -match $forbidden) {
        Write-Host "Forbidden path in git: $relative" -ForegroundColor Red
        $failed++
        continue
    }

    $path = Join-Path $root $relative
    if (-not (Test-Path -LiteralPath $path)) {
        continue
    }

    $item = Get-Item -LiteralPath $path
    if ($item.Length -gt $maxBytes) {
        Write-Host ("File too large ({0:N1} MB): {1}" -f ($item.Length / 1MB), $relative) -ForegroundColor Red
        $failed++
    }
}

$textExtensions = @(
    ".rs", ".ts", ".tsx", ".js", ".jsx", ".json", ".toml", ".yaml", ".yml",
    ".md", ".ps1", ".py", ".html", ".css", ".txt", ".gitignore", ".gitattributes"
)
$secretPatterns = @(
    '-----BEGIN [A-Z ]*PRIVATE KEY-----',
    'ghp_[A-Za-z0-9]{20,}',
    'github_pat_[A-Za-z0-9_]{20,}',
    'hf_[A-Za-z0-9]{20,}',
    'sk-[A-Za-z0-9]{20,}'
)

foreach ($relative in $files) {
    $extension = [System.IO.Path]::GetExtension($relative).ToLowerInvariant()
    if ($textExtensions -notcontains $extension -and $relative -notmatch '(^|/)(\.gitignore|\.gitattributes)$') {
        continue
    }

    $path = Join-Path $root $relative
    if (-not (Test-Path -LiteralPath $path)) {
        continue
    }

    $content = Get-Content -LiteralPath $path -Raw -ErrorAction SilentlyContinue
    if ($null -eq $content) {
        continue
    }

    foreach ($pattern in $secretPatterns) {
        if ($content -match $pattern) {
            Write-Host "Possible secret in: $relative" -ForegroundColor Red
            $failed++
            break
        }
    }
}

if ($failed -gt 0) {
    throw "$failed repository check(s) failed."
}

Write-Host "Repository check passed: $($files.Count) tracked files."
