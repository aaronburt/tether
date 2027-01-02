param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/tools.ps1"
if (-not $env:CI) { throw 'This installs and removes apps, so it only runs on a build machine.' }
New-Item $Out -ItemType Directory -Force | Out-Null
$Out = (Resolve-Path $Out).Path
$target = (Resolve-Path "$PSScriptRoot/../target").Path

$name = 'Tether'
$kept = 'Tether Native'
$folder = "$env:LOCALAPPDATA\Programs\$kept"
$program = "$folder\tether-native.exe"
$installer = "$target/installer/tether-native-$Version-setup.exe"
$menu = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"
$shortcut = "$menu\Tether\Tether.lnk"
$formerShortcut = "$menu\Tether Native.lnk"
$currentShortcut = "$menu\Tether.lnk"
$sendTo = "$env:APPDATA\Microsoft\Windows\SendTo\Tether.lnk"
$entry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$kept"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$current = "$env:LOCALAPPDATA\Tether"

function Assert($Condition, $Problem) { if (-not $Condition) { throw $Problem } }

function Install {
    $setup = Start-Process $installer '/S' -Wait -PassThru
    Assert ($setup.ExitCode -eq 0) "The $Version installer ended with $($setup.ExitCode)."
    Assert-Installed
}

function Update-FromTheAppsFolder {
    $setup = Start-Process $installer '/P', '/R', '/UPDATE' -WorkingDirectory $folder -PassThru
    $handle = $setup.Handle
    Assert ($setup.WaitForExit(120000)) 'The update did not finish.'
    Assert ($setup.ExitCode -eq 0) "The update ended with $($setup.ExitCode)."
    Assert-Installed
}

function Assert-Installed {
    Assert ((Get-ItemProperty $entry).DisplayVersion -eq $Version) "Windows does not list $name $Version."
    Assert ((Get-ItemProperty $entry).DisplayName -eq $name) "Windows lists $((Get-ItemProperty $entry).DisplayName)."
    Assert ((Get-Target $shortcut) -eq $program) 'The Start menu shortcut does not open it.'
    Assert ((Get-Target $sendTo) -eq $program) 'Send to in File Explorer does not offer it.'
    Assert ((New-Object -ComObject WScript.Shell).CreateShortcut($sendTo).Arguments -eq '--send') 'Send to opens it without sending the files.'
    Assert (-not (Test-Path $formerShortcut)) 'The shortcut with its former name was left behind.'
    Assert (-not (Test-Path "$folder.old")) 'The previous version was left behind.'
}

function Uninstall {
    Start-Process "$folder\uninstall.exe" '/S' -Wait
    $until = (Get-Date).AddSeconds(60)
    while ((Test-Path $entry) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 250 }
    foreach ($left in $folder, (Split-Path $shortcut), $sendTo, $entry) { Assert (-not (Test-Path $left)) "$left was left behind." }
}

function Get-Startup { (Get-ItemProperty $run -ErrorAction SilentlyContinue).$kept }

function Get-Target($Path) { if (Test-Path $Path) { [IO.Path]::GetFullPath((New-Object -ComObject WScript.Shell).CreateShortcut($Path).TargetPath) } }

function Get-CurrentApp {
    $files = Get-ChildItem $current -Recurse -File | Get-FileHash | ForEach-Object { "$($_.Path) $($_.Hash)" }
    $listing = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Tether' | Out-String
    ($files -join "`n") + $listing + (Get-Target $currentShortcut)
}

function Assert-Untouched($Process, $After) {
    Assert (-not $Process.HasExited) "The native app stopped after $After."
    Assert ((Get-Target $shortcut) -eq $program) "The native app lost its shortcut after $After."
    Assert ((Get-ItemProperty $entry).DisplayVersion -eq $Version) "Windows no longer lists the native app after $After."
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

    $setup = Start-Process "$target/tether-native-released-setup.exe" '/S' -Wait -PassThru
    Assert ($setup.ExitCode -eq 0) "The released installer ended with $($setup.ExitCode)."
    Assert (Test-Path $formerShortcut) 'The released version is not the one called Tether Native.'
    Assert (-not (Get-Startup)) 'The installer turned on Start with Windows.'
    $old = Start-Process $program -WorkingDirectory $folder -PassThru
    $window = Wait-Window $old
    Start-Sleep -Seconds 3
    Write-Part $window 'setup-key' (Send-Cue 'setup-key')
    Press-Part $window 'setup-submit'
    [void](Find-Part $window '=Waiting for phone' 20)
    Save-Window $window "$Out/installed.png"
    Set-Content "$folder\left-over.txt" 'from the version before'
    if (-not (Test-Path $run)) { New-Item $run | Out-Null }
    Set-ItemProperty $run $kept '"C:\an older copy\tether-native.exe" --minimized'

    $old.EnableRaisingEvents = $true
    $handle = $old.Handle
    $bystander = Start-Process ping '-n', '600', '127.0.0.1' -WorkingDirectory $folder -WindowStyle Hidden -PassThru
    Update-FromTheAppsFolder
    Stop-Process -Id $bystander.Id -Force
    Assert ($old.WaitForExit(1000)) 'The old version kept running.'
    Assert ($old.ExitCode -eq 0) "The old version did not close by itself: $($old.ExitCode)."
    Assert (-not (Test-Path "$folder\left-over.txt")) 'A file of the old version is still there.'
    Assert ((Get-Startup) -eq "`"$program`" --minimized") "Windows starts $(Get-Startup)."
    $built = (Get-Item $program).VersionInfo.ProductVersion
    Assert ($built -eq $Version) "The installed program says it is $built."

    $new = Get-Process tether-native -ErrorAction SilentlyContinue | Select-Object -First 1
    Assert $new 'The updated app did not start again.'
    $window = Wait-Window $new
    [void](Find-Part $window '=Waiting for phone' 20)
    $title = [Windows.Automation.AutomationElement]::FromHandle($window).Current.Name
    Assert ($title -eq $name) "The window is called $title."
    Press-Part $window 'nav-settings'
    Save-Window $window "$Out/upgraded.png"

    $files = (Get-ChildItem $folder -Recurse -File | Get-FileHash | ForEach-Object { "$($_.Path) $($_.Hash)" }) -join "`n"
    $locked = [IO.File]::Open((Get-ChildItem "$folder\fonts\*.txt" | Select-Object -First 1).FullName, 'Open', 'Read', 'None')
    $stopped = Start-Process $installer '/S', '/R' -PassThru
    $handle = $stopped.Handle
    Assert ($stopped.WaitForExit(120000)) 'The stopped installer did not end.'
    $locked.Dispose()
    Assert ($stopped.ExitCode -eq 1) "An installer that cannot replace a file ended with $($stopped.ExitCode)."
    $after = (Get-ChildItem $folder -Recurse -File | Get-FileHash | ForEach-Object { "$($_.Path) $($_.Hash)" }) -join "`n"
    Assert ($after -eq $files) 'A stopped install changed the app.'
    Assert (-not (Test-Path "$folder.old")) 'A stopped install left files behind.'
    $new = Get-Process tether-native -ErrorAction SilentlyContinue | Select-Object -First 1
    Assert $new 'The app did not start again after a stopped install.'
    [void](Find-Part (Wait-Window $new) '=Waiting for phone' 20)

    Uninstall
    Assert ($new.WaitForExit(1000)) 'The app kept running after it was removed.'
    Assert (-not (Get-Startup)) 'Windows would still start the removed app.'

    Install
    $again = Start-Process $program -PassThru
    [void](Find-Part (Wait-Window $again) '=Waiting for phone' 20)

    Assert (-not $beside.HasExited) 'The current app stopped.'
    Assert ((Get-CurrentApp) -eq $before) 'The current app was changed.'

    Stop-Process -Id $beside.Id -Force
    Start-Process "$current\uninstall.exe" '/S' -Wait
    $until = (Get-Date).AddSeconds(60)
    while ((Test-Path $currentShortcut) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 250 }
    Assert (-not (Test-Path $currentShortcut)) 'The current app was not removed.'
    Assert-Untouched $again 'removing the current app'
    Start-Process "$target/released-setup.exe" '/S' -Wait
    Assert ((Get-Target $currentShortcut) -like "$current\*") 'The current app was not installed again.'
    Assert-Untouched $again 'installing the current app'
    Stop-Process -Id $again.Id -Force

    New-Shortcut $sendTo "$env:SystemRoot\notepad.exe" ''
    Start-Process "$folder\uninstall.exe" '/S' -Wait
    $until = (Get-Date).AddSeconds(60)
    while ((Test-Path $entry) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 250 }
    Assert (-not (Test-Path $entry)) 'The app was not removed.'
    Assert ((Get-Target $sendTo) -like '*\notepad.exe') 'Removing the app took a Send to entry of another program.'
    Remove-Item $sendTo
    'Upgraded Tether Native with its pairing kept, gave up on a locked file without a change, removed it and installed it again, and neither app touched the other.'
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
