$ErrorActionPreference = "Stop"
$folder = "$env:LOCALAPPDATA\Programs\Tether Calls Trial"
$program = "$folder\tether-calls-trial.exe"

Set-Location $env:TEMP
Get-Process "tether-calls-trial" -ErrorAction SilentlyContinue | Stop-Process -Force
if (Test-Path $program) {
    & $program release
    if ($LASTEXITCODE -ne 0) { Write-Host "The phone's calls could not be given back. Remove the phone in Bluetooth settings and pair it again." }
}
Get-AppxPackage "Tether.CallsTrial" | Remove-AppxPackage

if (Test-Path "$folder\tether-calls-trial.cer") {
    $thumbprint = (Get-PfxCertificate "$folder\tether-calls-trial.cer").Thumbprint
    if (Test-Path "Cert:\LocalMachine\TrustedPeople\$thumbprint") {
        Write-Host "Windows now asks for permission to stop trusting this trial's certificate."
        $forget = Start-Process certutil.exe "-delstore TrustedPeople $thumbprint" -Verb RunAs -Wait -PassThru
        if ($forget.ExitCode -ne 0) { throw "The certificate is still trusted ($($forget.ExitCode))." }
    }
}
if (Test-Path $folder) { Remove-Item $folder -Recurse -Force }
Write-Host "Tether Calls Trial is gone."
