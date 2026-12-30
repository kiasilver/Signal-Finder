#requires -Version 5.1
<#
.SYNOPSIS
  Uninstalls Signal Finder (per-user install, shortcuts, firewall rule, optional data).

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\uninstall.ps1
  powershell -ExecutionPolicy Bypass -File .\uninstall.ps1 -RemoveConfig
#>
[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\SignalFinder"),
    [switch]$RemoveConfig
)

$ErrorActionPreference = "Continue"
Write-Host "== Signal Finder uninstaller ==" -ForegroundColor Cyan

# Stop only processes running from the install folder.
try {
    Get-Process -Name "SignalFinder", "signal-finder" -ErrorAction SilentlyContinue | ForEach-Object {
        try {
            if ($_.Path -and $_.Path.StartsWith($InstallDir, [StringComparison]::OrdinalIgnoreCase)) {
                Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
                Write-Host "Stopped process PID $($_.Id)."
            }
        } catch { }
    }
} catch { }

$targets = @(
    (Join-Path ([Environment]::GetFolderPath("Desktop")) "Signal Finder.lnk"),
    (Join-Path ([Environment]::GetFolderPath("Programs")) "Signal Finder.lnk"),
    (Join-Path ([Environment]::GetFolderPath("Startup")) "Signal Finder.lnk")
)
foreach ($t in $targets) {
    if (Test-Path -LiteralPath $t) {
        Remove-Item -LiteralPath $t -Force -ErrorAction SilentlyContinue
        Write-Host "Removed shortcut: $t"
    }
}

try {
    Get-NetFirewallRule -DisplayName "Signal Finder*" -ErrorAction SilentlyContinue | ForEach-Object {
        $name = $_.DisplayName
        Remove-NetFirewallRule -DisplayName $name -ErrorAction SilentlyContinue
        Write-Host "Removed firewall rule: $name (run as Administrator if this fails)"
    }
} catch { }

if (Test-Path -LiteralPath $InstallDir) {
    Start-Sleep -Milliseconds 400
    Remove-Item -LiteralPath $InstallDir -Recurse -Force -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $InstallDir) {
        Write-Warning "Could not fully remove $InstallDir. Close Signal Finder and run this script again."
    } else {
        Write-Host "Removed program files: $InstallDir" -ForegroundColor Green
    }
}

if ($RemoveConfig) {
    $configDirs = @(
        (Join-Path $env:APPDATA "SignalFinder"),
        (Join-Path $env:LOCALAPPDATA "SignalFinder")
    )
    foreach ($d in $configDirs) {
        if (Test-Path -LiteralPath $d) {
            Remove-Item -LiteralPath $d -Recurse -Force -ErrorAction SilentlyContinue
            Write-Host "Removed settings: $d"
        }
    }
} else {
    Write-Host "Settings kept in: $(Join-Path $env:APPDATA 'SignalFinder') (use -RemoveConfig to delete them)."
}

Write-Host "Uninstall finished." -ForegroundColor Green
