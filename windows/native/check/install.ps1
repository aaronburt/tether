param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/tools.ps1"
if (-not $env:CI) { throw 'This installs and removes apps, so it only runs on a build machine.' }
New-Item $Out -ItemType Directory -Force | Out-Null
$Out = (Resolve-Path $Out).Path
$target = (Resolve-Path "$PSScriptRoot/../target").Path

$name = 'Tether Native'
$folder = "$env:LOCALAPPDATA\Programs\$name"
$program = "$folder\tether-native.exe"
$shortcut = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\$name.lnk"
$entry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$name"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$current = "$env:LOCALAPPDATA\Tether"

function Assert($Condition, $Problem) { if (-not $Condition) { throw $Problem } }

function Install($Version) {
    $setup = Start-Process "$target/installer/tether-native-$Version-setup.exe" '/S' -Wait -PassThru
    Assert ($setup.ExitCode -eq 0) "The $Version installer ended with $($setup.ExitCode)."
    Assert ((Get-ItemProperty $entry).DisplayVersion -eq $Version) "Windows does not list $name $Version."
    Assert (Test-Path $shortcut) 'There is no Start menu shortcut.'
    Assert (-not (Test-Path "$folder.old")) 'The previous version was left behind.'
}

function Uninstall {
    Start-Process "$folder\uninstall.exe" '/S' -Wait
    $until = (Get-Date).AddSeconds(60)
    while ((Test-Path $entry) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 250 }
    foreach ($left in $folder, $shortcut, $entry) { Assert (-not (Test-Path $left)) "$left was left behind." }
}

function Get-Startup { (Get-ItemProperty $run -ErrorAction SilentlyContinue).$name }

function Get-CurrentApp {
    $files = Get-ChildItem $current -Recurse -File | Get-FileHash | ForEach-Object { "$($_.Path) $($_.Hash)" }
    $listing = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Tether' | Out-String
    ($files -join "`n") + $listing
}

$text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes("$target/release/tether-native.exe"))
Assert ($text -notmatch 'vcruntime140') 'The app needs the Visual C++ runtime, which a PC may not have.'

Start-Process "$target/released-setup.exe" '/S' -Wait
$beside = Start-Process "$current\tether-desktop.exe" -PassThru
[void](Wait-Window $beside)
$before = Get-CurrentApp

$stage = Start-Stage "$target/debug/tether-native-stage.exe" $Out
try {
    Send-Cue 'certificate' | Set-Content "$target/stage-certificate.pem"
    $env:SSL_CERT_FILE = "$target/stage-certificate.pem"

    Install '0.0'
    Assert (-not (Get-Startup)) 'The installer turned on Start with Windows.'
    $old = Start-Process $program -PassThru
    $window = Wait-Window $old
    Start-Sleep -Seconds 3
    Write-Part $window 'setup-key' (Send-Cue 'setup-key')
    Press-Part $window 'setup-submit'
    [void](Find-Part $window '=Waiting for phone' 20)
    Save-Window $window "$Out/installed.png"
    Set-Content "$folder\left-over.txt" 'from the version before'
    if (-not (Test-Path $run)) { New-Item $run | Out-Null }
    Set-ItemProperty $run $name '"C:\an older copy\tether-native.exe" --minimized'

    $old.EnableRaisingEvents = $true
    $handle = $old.Handle
    Install $Version
    Assert ($old.WaitForExit(1000)) 'The old version kept running.'
    Assert ($old.ExitCode -eq 0) "The old version did not close by itself: $($old.ExitCode)."
    Assert (-not (Test-Path "$folder\left-over.txt")) 'A file of the old version is still there.'
    Assert ((Get-Startup) -eq "`"$program`" --minimized") "Windows starts $(Get-Startup)."
    $built = (Get-Item $program).VersionInfo.ProductVersion
    Assert ($built -eq $Version) "The installed program says it is $built."

    $new = Start-Process $program -PassThru
    $window = Wait-Window $new
    [void](Find-Part $window '=Waiting for phone' 20)
    Press-Part $window 'nav-settings'
    Save-Window $window "$Out/upgraded.png"

    Uninstall
    Assert ($new.WaitForExit(1000)) 'The app kept running after it was removed.'
    Assert (-not (Get-Startup)) 'Windows would still start the removed app.'

    Install $Version
    $again = Start-Process $program -PassThru
    [void](Find-Part (Wait-Window $again) '=Waiting for phone' 20)
    Stop-Process -Id $again.Id -Force

    Assert (-not $beside.HasExited) 'The current app stopped.'
    Assert ((Get-CurrentApp) -eq $before) 'The current app was changed.'
    'Installed, upgraded with its pairing kept, removed and installed again beside the current app.'
}
catch {
    Save-Screen "$Out/failed.png"
    Save-Crashes "$Out/crashes.txt"
    throw
}
finally {
    Remove-Item Env:SSL_CERT_FILE -ErrorAction SilentlyContinue
    Get-Process tether-native, tether-desktop -ErrorAction SilentlyContinue | Stop-Process -Force
    Stop-Process -Id $stage.Id -Force -ErrorAction SilentlyContinue
}
