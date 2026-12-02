param(
    [Parameter(Mandatory = $true)]
    [string]$Model,
    [int]$Port = 8100,
    [string]$Question = "Как настроить Vulkan?",
    [int]$Threads = 4
)

$ErrorActionPreference = "Stop"

$Root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$Engine = Join-Path $Root "engine\llama-server.exe"
if (-not (Test-Path $Engine)) {
    throw "Engine not found: $Engine"
}
function Resolve-UserPath([string]$Path) {
    if ([System.IO.Path]::IsPathRooted($Path)) {
        return [System.IO.Path]::GetFullPath($Path)
    }
    return [System.IO.Path]::GetFullPath((Join-Path (Get-Location) $Path))
}
$ModelPath = Resolve-UserPath $Model
if (-not (Test-Path $ModelPath)) {
    throw "Model not found: $ModelPath"
}

$log = Join-Path $Root "data\logs\scout-smoke.log"
$proc = Start-Process -FilePath $Engine -PassThru -WindowStyle Hidden -ArgumentList @(
    "-m", "`"$ModelPath`"",
    "--host", "127.0.0.1",
    "--port", "$Port",
    "-c", "512",
    "-ngl", "0",
    "-t", "$Threads",
    "--no-webui",
    "--jinja"
) -RedirectStandardOutput $log -RedirectStandardError "$log.err"

try {
    $deadline = (Get-Date).AddSeconds(90)
    $ready = $false
    while ((Get-Date) -lt $deadline) {
        try {
            $health = Invoke-RestMethod -Uri "http://127.0.0.1:$Port/health" -TimeoutSec 2
            if ($health.status -eq "ok") {
                $ready = $true
                break
            }
        } catch {
        }
        Start-Sleep -Milliseconds 500
    }
    if (-not $ready) {
        throw "Scout engine did not become healthy. See $log and $log.err"
    }

    $prompt = "### Задача`n$Question`n### План`n"
    $body = @{
        prompt = $prompt
        n_predict = 96
        temperature = 0
        stop = @("</s>")
    } | ConvertTo-Json -Depth 4
    $bytes = [System.Text.Encoding]::UTF8.GetBytes($body)
    $response = Invoke-RestMethod -Uri "http://127.0.0.1:$Port/completion" `
        -Method Post -ContentType "application/json; charset=utf-8" -Body $bytes -TimeoutSec 120

    $outFile = Join-Path $Root "data\logs\scout-smoke-output.txt"
    [System.IO.File]::WriteAllText($outFile, $response.content, (New-Object System.Text.UTF8Encoding($false)))

    Write-Host "--- PROMPT ---"
    Write-Host $prompt
    Write-Host "--- GENERATED ---"
    Write-Host $response.content
    Write-Host "--- SAVED ---"
    Write-Host $outFile
} finally {
    if ($proc -and -not $proc.HasExited) {
        Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
        Wait-Process -Id $proc.Id -Timeout 5 -ErrorAction SilentlyContinue
    }
}
