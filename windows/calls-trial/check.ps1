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

Write-Host "::group::Installed"
& "$trial\install.ps1"
$installed = Get-Report "$folder\tether-calls-trial.exe"
Assert-Line $installed "^identity=Tether\.CallsTrial_"
if (-not (Get-StartApps | Where-Object Name -EQ "Tether Calls Trial")) { throw "It is not in the Start menu" }
Write-Host "::endgroup::"

Write-Host "::group::Removed"
& "$folder\uninstall.ps1"
if (Get-AppxPackage "Tether.CallsTrial") { throw "The package is still installed" }
if (Test-Path $folder) { throw "The folder is still there" }
if (Get-ChildItem Cert:\LocalMachine\TrustedPeople | Where-Object Subject -EQ "CN=Tether Calls Trial") { throw "The certificate is still trusted" }
Write-Host "::endgroup::"
