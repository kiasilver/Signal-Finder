#requires -Version 5.1
<#
.SYNOPSIS
  Builds a Windows release bundle locally: dist\SignalFinder.exe and
  dist\SignalFinder-windows-x64.zip (exe + installer scripts + docs).
#>
[CmdletBinding()]
param([switch]$SkipTests)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    if (-not $SkipTests) {
        Write-Host "Running tests..." -ForegroundColor Cyan
        cargo test --locked
        if ($LASTEXITCODE -ne 0) { throw "Tests failed." }
    }
    Write-Host "Building release binary..." -ForegroundColor Cyan
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed." }

    $dist = Join-Path $root "dist"
    $stage = Join-Path $dist "SignalFinder-windows-x64"
    if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $stage | Out-Null

    Copy-Item -LiteralPath (Join-Path $root "target\release\signal-finder.exe") -Destination (Join-Path $stage "SignalFinder.exe") -Force
    Copy-Item -LiteralPath (Join-Path $root "target\release\signal-finder.exe") -Destination (Join-Path $dist "SignalFinder.exe") -Force
    foreach ($f in @("README.md", "LICENSE", "THIRD_PARTY_NOTICES.md", "CHANGELOG.md")) {
        Copy-Item -LiteralPath (Join-Path $root $f) -Destination (Join-Path $stage $f) -Force
    }
    Copy-Item -LiteralPath (Join-Path $root "licenses") -Destination (Join-Path $stage "licenses") -Recurse -Force
    foreach ($s in @("install.ps1", "install.bat", "uninstall.ps1")) {
        $content = Get-Content -LiteralPath (Join-Path $root "scripts\$s") -Raw
        Set-Content -LiteralPath (Join-Path $stage $s) -Value $content -Encoding UTF8
    }

    $zip = Join-Path $dist "SignalFinder-windows-x64.zip"
    if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
    Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip -CompressionLevel Optimal

    Write-Host ""
    Write-Host "Release artifacts:" -ForegroundColor Green
    Get-ChildItem -LiteralPath $dist | Select-Object Name, Length | Format-Table -AutoSize
} finally {
    Pop-Location
}
