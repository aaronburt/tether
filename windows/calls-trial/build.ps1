$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

function Invoke-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program failed with $LASTEXITCODE" }
}

function Find-SdkTool([string]$Name) {
    $found = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\$Name" |
        Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
    if (-not $found) { throw "$Name is not installed" }
    $found.FullName
}

$subject = "CN=Tether Calls Trial"
$out = "target\trial"
if (Test-Path $out) { Remove-Item $out -Recurse }
New-Item $out -ItemType Directory | Out-Null

Invoke-Checked cargo @("build", "--locked", "--release")
Invoke-Checked (Find-SdkTool "makeappx.exe") @("pack", "/o", "/nv", "/d", "package", "/p", "$out\tether-calls-trial.msix")

$certificate = New-SelfSignedCertificate -Type Custom -Subject $subject -KeyUsage DigitalSignature `
    -KeyExportPolicy NonExportable -CertStoreLocation "Cert:\CurrentUser\My" -NotAfter (Get-Date).AddDays(60) `
    -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
try {
    Invoke-Checked (Find-SdkTool "signtool.exe") @("sign", "/fd", "SHA256", "/sha1", $certificate.Thumbprint, "$out\tether-calls-trial.msix")
    Export-Certificate -Cert $certificate -FilePath "$out\tether-calls-trial.cer" | Out-Null
}
finally {
    Remove-Item "Cert:\CurrentUser\My\$($certificate.Thumbprint)" -DeleteKey
}

Copy-Item "target\release\tether-calls-trial.exe", "install\*" $out
