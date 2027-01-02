$ErrorActionPreference = "Stop"
$folder = "$env:LOCALAPPDATA\Programs\Tether Calls Trial"
$program = "tether-calls-trial.exe"
$certificate = "$PSScriptRoot\tether-calls-trial.cer"

if ([Environment]::OSVersion.Version.Build -lt 22000) {
    throw "This trial needs Windows 11."
}

New-Item $folder -ItemType Directory -Force | Out-Null
Copy-Item "$PSScriptRoot\$program", $certificate, "$PSScriptRoot\uninstall.ps1", "$PSScriptRoot\Uninstall.cmd" $folder

$thumbprint = (Get-PfxCertificate $certificate).Thumbprint
if (-not (Test-Path "Cert:\LocalMachine\TrustedPeople\$thumbprint")) {
    Write-Host "Windows now asks for permission to trust this trial's certificate."
    $trust = Start-Process certutil.exe "-addstore TrustedPeople `"$folder\tether-calls-trial.cer`"" -Verb RunAs -Wait -PassThru
    if ($trust.ExitCode -ne 0) { throw "The certificate was not trusted ($($trust.ExitCode))." }
}

Add-AppxPackage -Path "$PSScriptRoot\tether-calls-trial.msix" -ExternalLocation $folder -ForceApplicationShutdown
Write-Host "Installed. Open Tether Calls Trial from the Start menu."
