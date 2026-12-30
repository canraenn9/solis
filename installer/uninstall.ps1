<#
.SYNOPSIS
    Uninstalls Solis from the current user's Windows environment.
#>
$ErrorActionPreference = "SilentlyContinue"

$InstallDir = Join-Path $env:LOCALAPPDATA "Programs\Solis"
$StartMenuShortcut = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Solis.lnk"
$UninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Solis"
$RunKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$ApprovedKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"

Write-Host "Stopping Solis..."
Get-Process -Name "solis" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

# Remove scheduled logon task if present
$TaskName = "Solis $env:USERNAME".Trim()
schtasks.exe /Delete /TN "$TaskName" /F 2>$null | Out-Null

# Remove startup registry entries
Remove-ItemProperty -Path $RunKey -Name "Solis" -ErrorAction SilentlyContinue
Remove-ItemProperty -Path $ApprovedKey -Name "Solis" -ErrorAction SilentlyContinue

# Remove Start Menu shortcut
if (Test-Path $StartMenuShortcut) {
    Remove-Item -Path $StartMenuShortcut -Force -ErrorAction SilentlyContinue
}

# Remove Uninstall registry key
if (Test-Path $UninstallKey) {
    Remove-Item -Path $UninstallKey -Recurse -Force -ErrorAction SilentlyContinue
}

# Remove install directory (schedule self-removal if running from inside it)
if (Test-Path $InstallDir) {
    $Self = $MyInvocation.MyCommand.Path
    if ($Self -and $Self.StartsWith($InstallDir, [System.StringComparison]::OrdinalIgnoreCase)) {
        Start-Process -FilePath "cmd.exe" -ArgumentList "/c timeout /t 2 /nobreak >nul & rmdir /s /q `"$InstallDir`"" -WindowStyle Hidden
    } else {
        Remove-Item -Path $InstallDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

Write-Host "Solis has been uninstalled."
