param(
    [Parameter(Mandatory)][string]$Out,
    [Parameter(Mandatory)][string]$Served,
    [Parameter(Mandatory)][string]$First,
    [Parameter(Mandatory)][string]$Driver
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/tools.ps1"
if (-not $env:CI) { throw 'This replaces the installed app and its pairing, so it only runs on a build machine.' }
New-Item $Out -ItemType Directory -Force | Out-Null
$Out = (Resolve-Path $Out).Path
$Served = (Resolve-Path $Served).Path
$target = (Resolve-Path "$PSScriptRoot/../target").Path
$folder = "$env:LOCALAPPDATA\Tether"
$program = "$folder\tether-desktop.exe"
$settings = "$env:APPDATA\dev.tether.desktop"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$entries = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'

function Assert($Condition, $Problem) { if (-not $Condition) { throw $Problem } }

function Set-Offer($Version) { Copy-Item "$Served/$Version.json" "$Served/latest.json" -Force }

function Use-CurrentApp($Action, $Picture) {
    node $Driver $Action "$Out/$Picture.png"
    Assert ($LASTEXITCODE -eq 0) "The current app failed at $Picture."
}

function Wait-Version($Version) {
    $until = (Get-Date).AddSeconds(180)
    do {
        Start-Sleep -Seconds 1
        $installed = if (Test-Path $program) { (Get-Item $program).VersionInfo.ProductVersion }
        $process = Get-Process tether-desktop -ErrorAction SilentlyContinue | Select-Object -First 1
    } while (-not ("$installed" -like "$Version*" -and $process) -and (Get-Date) -lt $until)
    Assert ("$installed" -like "$Version*") "The installed version is $installed instead of $Version."
    Assert $process "Version $Version did not start."
    $process
}

function Assert-Kept {
    $listed = @(Get-ItemProperty $entries | Where-Object DisplayName -eq 'Tether')
    Assert ($listed.Count -eq 1) "Windows lists Tether $($listed.Count) times."
    Assert ((Get-ItemProperty $run).Tether -like "*$program*--minimized*") "Windows starts $((Get-ItemProperty $run).Tether)."
    Assert ((Get-Content "$settings\preferences.json" -Raw | ConvertFrom-Json).muted) 'The settings were lost.'
    Assert (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Tether.lnk") 'There is no Start menu shortcut.'
}

$setup = Start-Process $First '/S' -Wait -PassThru
Assert ($setup.ExitCode -eq 0) "The current app's installer ended with $($setup.ExitCode)."
New-Item $settings -ItemType Directory -Force | Out-Null
'{"muted":true}' | Set-Content "$settings\preferences.json" -NoNewline
if (-not (Test-Path $run)) { New-Item $run | Out-Null }
Set-ItemProperty $run 'Tether' "$program --minimized"

$stage = Start-Stage "$target/debug/tether-native-stage.exe" $Out '--replace-installed-pairing'
$server = Start-Process python '-m', 'http.server', '8765', '--bind', '127.0.0.1', '--directory', "`"$Served`"" -PassThru -NoNewWindow `
    -RedirectStandardOutput "$Out/server.txt" -RedirectStandardError "$Out/server-errors.txt"
try {
    Set-Offer '0.2'
    Start-Process $program
    Use-CurrentApp 'update' '1-current-app'

    $native = Wait-Version '0.2'
    $window = Wait-Window $native
    [void](Find-Part $window ('=Connected {0} Encrypted' -f [char]0xB7) 60)
    Assert-Kept
    Assert (Test-Path "$folder\Microsoft.WindowsAppRuntime.dll") 'The native app is not the one installed.'
    Save-Window $window "$Out/2-native-app.png"
    Press-Part $window 'nav-settings'
    $muted = (Find-Part $window 'mute-popups').GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Current.ToggleState
    Assert ($muted -eq 'On') 'The native app lost the setting that mutes pop-ups.'
    Save-Window $window "$Out/3-native-settings.png"

    Set-Offer '0.3'
    Show-Part $window 'check-updates'
    Press-Part $window 'check-updates'
    [void](Find-Part $window 'update-install' 60)
    Press-Part $window 'update-install'

    [void](Wait-Version '0.3')
    Use-CurrentApp 'look' '4-back-to-the-current-app'
    Assert ($native.WaitForExit(1000)) 'The native app kept running.'
    Assert-Kept
    'Updated the current app to the native one and back, with its pairing, settings and startup kept.'
}
catch {
    Save-Screen "$Out/failed.png"
    Save-Crashes "$Out/crashes.txt"
    throw
}
finally {
    Get-Process tether-desktop -ErrorAction SilentlyContinue | Stop-Process -Force
    foreach ($process in $stage, $server) { Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue }
}
