# Signs Windows programs with Azure Artifact Signing and checks the signatures.
#
#   sign.ps1 -Install          download signtool and the signing library (CI), and
#                              put these settings in the environment of the job
#   sign.ps1 FILE [FILE...]    sign these files
#
# In a workflow, use the action next to this file.
#
# Needs SIGN_ENDPOINT, SIGN_ACCOUNT, SIGN_PROFILE, SIGN_PUBLISHER, SIGNTOOL and
# SIGN_DLIB, and an Azure CLI that is signed in with the role "Artifact Signing
# Certificate Profile Signer".
param(
    [switch] $Install,
    [Parameter(ValueFromRemainingArguments)] [string[]] $Files
)
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

if ($Install) {
    $root = Join-Path $env:RUNNER_TEMP "signing"
    $packages = @{
        "microsoft.windows.sdk.buildtools" = "10.0.28000.3231"
        "microsoft.artifactsigning.client" = "1.0.151"
    }
    foreach ($name in $packages.Keys) {
        $zip = "$root\$name.zip"
        New-Item -ItemType Directory -Force "$root\$name" | Out-Null
        Invoke-WebRequest "https://www.nuget.org/api/v2/package/$name/$($packages[$name])" -OutFile $zip
        Expand-Archive $zip "$root\$name" -Force
    }
    # The signing library is x64 only and needs the x64 .NET 10 runtime, also on Arm.
    Invoke-WebRequest "https://dot.net/v1/dotnet-install.ps1" -OutFile "$root\dotnet-install.ps1"
    & "$root\dotnet-install.ps1" -Runtime dotnet -Channel 10.0 -Architecture x64 -InstallDir "$root\dotnet"
    $signtool = Get-ChildItem "$root\microsoft.windows.sdk.buildtools\bin\*\x64\signtool.exe" | Select-Object -First 1
    if (-not $signtool) { throw "signtool.exe is not in the package" }
    @(
        "SIGNTOOL=$($signtool.FullName)"
        "SIGN_DLIB=$root\microsoft.artifactsigning.client\bin\x64\Azure.CodeSigning.Dlib.dll"
        "DOTNET_ROOT_X64=$root\dotnet"
        "SIGN_SCRIPT=$PSCommandPath"
        "SIGN_ENDPOINT=$env:SIGN_ENDPOINT"
        "SIGN_ACCOUNT=$env:SIGN_ACCOUNT"
        "SIGN_PROFILE=$env:SIGN_PROFILE"
        "SIGN_PUBLISHER=$env:SIGN_PUBLISHER"
    ) | Add-Content $env:GITHUB_ENV
    return
}

foreach ($name in "SIGN_ENDPOINT", "SIGN_ACCOUNT", "SIGN_PROFILE", "SIGN_PUBLISHER", "SIGNTOOL", "SIGN_DLIB") {
    if (-not [Environment]::GetEnvironmentVariable($name)) { throw "$name is not set" }
}
if (-not $Files) { throw "No files to sign" }

$metadata = New-TemporaryFile
try {
    @{
        Endpoint               = $env:SIGN_ENDPOINT
        CodeSigningAccountName = $env:SIGN_ACCOUNT
        CertificateProfileName = $env:SIGN_PROFILE
        # Only the Azure CLI's sign-in may be used.
        ExcludeCredentials     = @(
            "EnvironmentCredential", "WorkloadIdentityCredential", "ManagedIdentityCredential",
            "SharedTokenCacheCredential", "VisualStudioCredential", "VisualStudioCodeCredential",
            "AzurePowerShellCredential", "AzureDeveloperCliCredential", "InteractiveBrowserCredential")
    } | ConvertTo-Json | Set-Content $metadata

    foreach ($path in (Resolve-Path $Files).Path) {
        for ($try = 1; ; $try++) {
            & $env:SIGNTOOL sign /fd SHA256 /tr http://timestamp.acs.microsoft.com /td SHA256 `
                /dlib $env:SIGN_DLIB /dmdf $metadata.FullName $path
            if ($LASTEXITCODE -eq 0) { break }
            if ($try -ge 3) { throw "Could not sign $path" }
            Start-Sleep (10 * $try)
        }
        $signature = Get-AuthenticodeSignature $path
        if ($signature.Status -ne "Valid" -or
            $signature.SignerCertificate.Subject -notlike "CN=$($env:SIGN_PUBLISHER),*" -or
            -not $signature.TimeStamperCertificate) {
            throw "Bad signature on ${path}: $($signature.Status) $($signature.SignerCertificate.Subject)"
        }
        "Signed $path"
    }
}
finally {
    Remove-Item $metadata -ErrorAction SilentlyContinue
}
