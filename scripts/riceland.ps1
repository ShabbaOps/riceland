param(
    [ValidateSet("start", "stop", "settings", "restore-taskbar", "install-startup", "remove-startup")]
    [string]$Action = "start"
)

$Root = Split-Path -Parent $PSScriptRoot
$DockExe = Join-Path $Root "target\release\riceland.exe"
$SettingsExe = Join-Path $Root "target\release\riceland-settings.exe"
$StartupDir = [Environment]::GetFolderPath("Startup")
$ShortcutPath = Join-Path $StartupDir "Riceland.lnk"

switch ($Action) {
    "start" {
        if (-not (Test-Path $DockExe)) {
            Write-Error "riceland.exe not found at $DockExe. Run 'cargo build --release --workspace' first."
            exit 1
        }
        Start-Process $DockExe
        Write-Host "Riceland dock started."
    }
    "stop" {
        Get-Process riceland -ErrorAction SilentlyContinue | Stop-Process -Force
        if (Test-Path $DockExe) {
            & $DockExe --restore-taskbar
        }
        Write-Host "Riceland stopped and native Windows taskbar restored."
    }
    "settings" {
        if (-not (Test-Path $SettingsExe)) {
            Write-Error "riceland-settings.exe not found at $SettingsExe."
            exit 1
        }
        Start-Process $SettingsExe
    }
    "restore-taskbar" {
        if (Test-Path $DockExe) {
            & $DockExe --restore-taskbar
            Write-Host "Native Windows taskbars restored."
        }
    }
    "install-startup" {
        $shell = New-Object -ComObject WScript.Shell
        $sc = $shell.CreateShortcut($ShortcutPath)
        $sc.TargetPath = $DockExe
        $sc.WorkingDirectory = Split-Path -Parent $DockExe
        $sc.IconLocation = (Join-Path $Root "assets\riceland.ico")
        $sc.Description = "Riceland Windows Dock"
        $sc.Save()
        Write-Host "Added Riceland to Windows Startup: $ShortcutPath"
    }
    "remove-startup" {
        if (Test-Path $ShortcutPath) {
            Remove-Item $ShortcutPath -Force
            Write-Host "Removed Riceland from Windows Startup."
        }
    }
}
