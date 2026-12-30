$ErrorActionPreference = "Stop"
$trial = "$PSScriptRoot\target\trial"
$folder = "$env:LOCALAPPDATA\Programs\Tether Calls Trial"

function Get-Report([string]$Program) {
    $lines = & $Program check
    if ($LASTEXITCODE -ne 0) { throw "check failed: $lines" }
    $lines | Out-Host
    $lines
}

function Assert-Line([string[]]$Lines, [string]$Pattern) {
    if (-not ($Lines -match $Pattern)) { throw "Expected a line like $Pattern" }
}

Write-Host "::group::Without the package"
$before = Get-Report "$trial\tether-calls-trial.exe"
Assert-Line $before "^identity=none$"
Write-Host "::endgroup::"

Write-Host "::group::Certificate trusted for this account only"
$store = "Cert:\CurrentUser\TrustedPeople"
$own = Import-Certificate "$trial\tether-calls-trial.cer" -CertStoreLocation $store
try {
    Add-AppxPackage -Path "$trial\tether-calls-trial.msix" -ExternalLocation $trial
    Write-Host "Windows accepted it without an administrator"
    Get-AppxPackage "Tether.CallsTrial" | Remove-AppxPackage
}
catch { Write-Host "Windows refused it: $_" }
Remove-Item "$store\$($own.Thumbprint)"
Write-Host "::endgroup::"

Write-Host "::group::Installed"
& "$trial\install.ps1"
$installed = Get-Report "$folder\tether-calls-trial.exe"
Assert-Line $installed "^identity=Tether\.CallsTrial_"
Assert-Line $installed "^phoneLineTransportManagement=allowed$"
Get-StartApps | Where-Object Name -Like "Tether Calls*" | Out-Host
Write-Host "::endgroup::"

Write-Host "::group::Removed"
& "$folder\uninstall.ps1"
if (Get-AppxPackage "Tether.CallsTrial") { throw "The package is still installed" }
if (Test-Path $folder) { throw "The folder is still there" }
if (Get-ChildItem Cert:\LocalMachine\TrustedPeople | Where-Object Subject -EQ "CN=Tether Calls Trial") { throw "The certificate is still trusted" }
Write-Host "::endgroup::"
