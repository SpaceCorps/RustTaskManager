# Packs the programs as an MSIX for the Microsoft Store.
#
#   pack.ps1 -Arch x64 -Bin <folder with the .exe files> -Out <file.msix>
#
# The package is not signed, because the Store signs it. The three names come
# from Partner Center, under Product management > Product identity.
param(
    [Parameter(Mandatory)] [ValidateSet("x64", "arm64")] [string] $Arch,
    [Parameter(Mandatory)] [string] $Bin,
    [Parameter(Mandatory)] [string] $Out,
    [string] $Identity = $env:STORE_IDENTITY,
    [string] $Publisher = $env:STORE_PUBLISHER,
    [string] $Company = $env:STORE_COMPANY,
    # Keeps the unpacked files here, to try the package without a signature.
    [string] $Layout = (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid()))
)
$ErrorActionPreference = "Stop"

# Good enough to try the package. The Store only takes the real ones.
if (-not $Identity) { $Identity = "SpaceCorps.RustTaskManager" }
if (-not $Publisher) { $Publisher = "CN=SpaceCorps" }
if (-not $Company) { $Company = "SpaceCorps Technology" }

$root = Resolve-Path "$PSScriptRoot/../../.."
$version = (Select-String -Path "$root/Cargo.toml" -Pattern '^version = "(.*)"').Matches[0].Groups[1].Value
$kits = "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64"
$tools = Get-ChildItem $kits -Directory | Where-Object { Test-Path "$_\makepri.exe" } |
    Sort-Object { [version] $_.Parent.Name } | Select-Object -Last 1
if (-not $tools) { throw "The Windows SDK is missing" }

function Invoke-Tool([string] $Name, [string[]] $Arguments) {
    & "$tools\$Name" @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Name failed with code $LASTEXITCODE" }
}

New-Item -ItemType Directory -Force $Layout, (Split-Path $Out) | Out-Null
Copy-Item "$Bin/rust-task-manager.exe", "$Bin/rtm.exe", "$root/LICENSE" $Layout
Copy-Item -Recurse "$PSScriptRoot/Assets" $Layout
$escape = { param($text) [Security.SecurityElement]::Escape($text) }
$manifest = (Get-Content -Raw "$PSScriptRoot/AppxManifest.xml").
    Replace("IDENTITY", (& $escape $Identity)).
    Replace("PUBLISHER", (& $escape $Publisher)).
    Replace("COMPANY", (& $escape $Company)).
    Replace("VERSION", $version).
    Replace("ARCHITECTURE", $Arch)
Set-Content -Encoding utf8 "$Layout/AppxManifest.xml" $manifest

# An index of the images, so that Windows finds the right size.
$config = Join-Path ([IO.Path]::GetTempPath()) "$([guid]::NewGuid()).xml"
Invoke-Tool makepri.exe @("createconfig", "/cf", $config, "/dq", "en-US", "/o")
Invoke-Tool makepri.exe @("new", "/pr", $Layout, "/cf", $config, "/of", "$Layout\resources.pri", "/o")
Invoke-Tool makeappx.exe @("pack", "/d", $Layout, "/p", $Out, "/o")
