#requires -Version 5.1
<#
.SYNOPSIS
  Signal Finder installer for Windows (per-user, no admin required for the app itself).

.DESCRIPTION
  Copies SignalFinder.exe to a per-user install folder, creates Desktop / Start Menu
  shortcuts, optionally adds a Private-profile firewall rule for phone/tablet access
  (requires Administrator) and launches the app.

  Run from an extracted release zip (uses the SignalFinder.exe next to this script)
  or standalone (downloads the latest GitHub release).

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\install.ps1
  powershell -ExecutionPolicy Bypass -File .\install.ps1 -StartWithWindows
  powershell -ExecutionPolicy Bypass -File .\install.ps1 -SourcePath .\SignalFinder.exe -Port 8766
#>
[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\SignalFinder"),
    [string]$SourcePath = "",
    [int]$Port = 8765,
    [switch]$NoFirewall,
    [switch]$NoLaunch,
    [switch]$StartWithWindows
)

$ErrorActionPreference = "Stop"
$repo = "kiasilver/signal-finder"
$tmp = Join-Path $env:TEMP ("SignalFinder-install-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $tmp | Out-Null

function New-AppShortcut {
    param([string]$LnkPath, [string]$Target, [string]$WorkDir, [string]$Arguments = "")
    $shell = New-Object -ComObject WScript.Shell
    $sc = $shell.CreateShortcut($LnkPath)
    $sc.TargetPath = $Target
    $sc.WorkingDirectory = $WorkDir
    $sc.Description = "Signal Finder - Huawei modem signal radar"
    if ($Arguments) { $sc.Arguments = $Arguments }
    $sc.Save()
}

try {
    Write-Host "== Signal Finder installer ==" -ForegroundColor Cyan

    if (-not $SourcePath) {
        $local = Join-Path $PSScriptRoot "SignalFinder.exe"
        if (Test-Path -LiteralPath $local) { $SourcePath = $local }
    }

    $exeSrc = $null
    if ($SourcePath) {
        if (-not (Test-Path -LiteralPath $SourcePath)) { throw "Source file not found: $SourcePath" }
        if ([IO.Path]::GetExtension($SourcePath).ToLowerInvariant() -eq ".zip") {
            Expand-Archive -LiteralPath $SourcePath -DestinationPath $tmp -Force
            $found = Get-ChildItem -Path $tmp -Recurse -Filter "SignalFinder.exe" | Select-Object -First 1
            if (-not $found) { $found = Get-ChildItem -Path $tmp -Recurse -Filter "signal-finder.exe" | Select-Object -First 1 }
            if (-not $found) { throw "SignalFinder.exe was not found inside the zip file." }
            $exeSrc = $found.FullName
        } else {
            $exeSrc = (Resolve-Path -LiteralPath $SourcePath).Path
        }
    } else {
        $url = "https://github.com/$repo/releases/latest/download/SignalFinder.exe"
        $dl = Join-Path $tmp "SignalFinder.exe"
        Write-Host "Downloading latest release: $url"
        try { [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12 } catch { }
        Invoke-WebRequest -Uri $url -OutFile $dl -UseBasicParsing
        $exeSrc = $dl
    }

    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    $exeDst = Join-Path $InstallDir "SignalFinder.exe"

    # Stop only instances running from this install folder (never unrelated processes).
    try {
        Get-Process -Name "SignalFinder", "signal-finder" -ErrorAction SilentlyContinue | ForEach-Object {
            try {
                if ($_.Path -and $_.Path.StartsWith($InstallDir, [StringComparison]::OrdinalIgnoreCase)) {
                    Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
                    Write-Host "Stopped running instance (PID $($_.Id))."
                }
            } catch { }
        }
    } catch { }

    Copy-Item -LiteralPath $exeSrc -Destination $exeDst -Force
    Write-Host "Installed to: $exeDst" -ForegroundColor Green

    $portArgs = ""
    if ($Port -ne 8765) { $portArgs = "--port $Port" }

    $desktop = [Environment]::GetFolderPath("Desktop")
    $programs = [Environment]::GetFolderPath("Programs")
    New-AppShortcut -LnkPath (Join-Path $desktop "Signal Finder.lnk") -Target $exeDst -WorkDir $InstallDir -Arguments $portArgs
    New-AppShortcut -LnkPath (Join-Path $programs "Signal Finder.lnk") -Target $exeDst -WorkDir $InstallDir -Arguments $portArgs
    Write-Host "Shortcuts created on Desktop and Start Menu."

    if ($StartWithWindows) {
        $startup = [Environment]::GetFolderPath("Startup")
        $autoArgs = "--no-open"
        if ($Port -ne 8765) { $autoArgs += " --port $Port" }
        New-AppShortcut -LnkPath (Join-Path $startup "Signal Finder.lnk") -Target $exeDst -WorkDir $InstallDir -Arguments $autoArgs
        Write-Host "Signal Finder will start automatically when you sign in."
    }

    if (-not $NoFirewall) {
        try {
            $ruleName = "Signal Finder (LAN TCP $Port)"
            $existing = Get-NetFirewallRule -DisplayName $ruleName -ErrorAction SilentlyContinue
            if (-not $existing) {
                New-NetFirewallRule -DisplayName $ruleName -Direction Inbound -Action Allow -Protocol TCP -LocalPort $Port -Profile Private -Description "Allow phones/tablets on the modem Wi-Fi to open Signal Finder" -ErrorAction Stop | Out-Null
                Write-Host "Firewall rule added for TCP port $Port (Private networks only)." -ForegroundColor Green
            } else {
                Write-Host "Firewall rule already exists."
            }
        } catch {
            Write-Warning "Could not add the firewall rule automatically. For phone/tablet access, run PowerShell as Administrator (or allow Signal Finder in Windows Firewall when prompted, Private networks)."
        }
    }

    if (-not $NoLaunch) {
        $launchArgs = $portArgs
        Start-Process -FilePath $exeDst -ArgumentList $launchArgs -WorkingDirectory $InstallDir
        Write-Host ""
        Write-Host "Signal Finder is starting. Browser URL: http://127.0.0.1:$Port" -ForegroundColor Cyan
        Write-Host "Connect this PC to the modem's Wi-Fi / LAN and follow the setup wizard."
    } else {
        Write-Host ""
        Write-Host "Installation complete. Launch 'Signal Finder' from the Desktop or Start Menu."
    }
} catch {
    Write-Host ""
    Write-Host "Installation failed: $($_.Exception.Message)" -ForegroundColor Red
    exit 1
} finally {
    if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue }
}
