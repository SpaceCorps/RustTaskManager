# Installs both kinds of packages on this computer, starts the app from each,
# and removes them again. For the release build, not for your own computer.
#
#   try.ps1 -Setup <setup.exe> -Layout <unpacked MSIX>
param(
    [Parameter(Mandatory)] [string] $Setup,
    [Parameter(Mandatory)] [string] $Layout
)
$ErrorActionPreference = "Stop"

function Test-App([string] $Name) {
    Start-Sleep 12
    $app = Get-Process rust-task-manager -ErrorAction SilentlyContinue
    if (-not $app) { throw "$Name does not start" }
    "$Name starts from $($app.Path)"
    $app | Stop-Process
    $app | Wait-Process
}

if ((Start-Process $Setup /S -Wait -PassThru).ExitCode -ne 0) { throw "The setup failed" }
$folder = "$env:LOCALAPPDATA\Programs\RustTaskManager"
& "$env:LOCALAPPDATA\Microsoft\WindowsApps\rtm.exe" status
if ($LASTEXITCODE -ne 0) { throw "rtm failed" }
Start-Process "$folder\rust-task-manager.exe"
Test-App "The app from the setup"
Start-Process "$folder\uninstall.exe" /S -Wait
Start-Sleep 5
if (Test-Path "$folder\rust-task-manager.exe") { throw "The uninstaller left the app behind" }

# Without a signature, Windows only takes an unpacked package, and only as a
# computer for developers.
$key = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock"
New-Item -Force $key | Out-Null
Set-ItemProperty $key AllowDevelopmentWithoutDevLicense 1 -Type DWord
Add-AppxPackage -Register "$Layout\AppxManifest.xml"
$package = Get-AppxPackage | Where-Object InstallLocation -eq (Resolve-Path $Layout).Path
Start-Process "shell:AppsFolder\$($package.PackageFamilyName)!App"
Test-App "The app from the Store package"
Remove-AppxPackage $package
