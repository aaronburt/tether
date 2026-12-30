param([Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$Served)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/tools.ps1"
if (-not $env:CI) { throw 'This installs an app that trusts a throwaway key, so it only runs on a build machine.' }
New-Item $Out -ItemType Directory -Force | Out-Null
$Out = (Resolve-Path $Out).Path
$Served = (Resolve-Path $Served).Path
$target = (Resolve-Path "$PSScriptRoot/../target").Path
$program = "$env:LOCALAPPDATA\Programs\Tether Native\tether-native.exe"

function Assert($Condition, $Problem) { if (-not $Condition) { throw $Problem } }
function Get-Installed { (Get-Item $program).VersionInfo.ProductVersion }

function Set-Offer($Version, $Installer) {
    $feed = Get-Content "$Served/genuine.json" -Raw | ConvertFrom-Json
    $feed.version = $Version
    $feed.platforms.'windows-x86_64-nsis'.url = "http://127.0.0.1:8765/$Installer"
    $feed | ConvertTo-Json -Depth 5 | Set-Content "$Served/latest.json"
}

function Assert-Refused($Window, $Process, $Reason, $Picture) {
    Press-Part $Window 'update-install'
    $until = (Get-Date).AddSeconds(60)
    do {
        Start-Sleep -Milliseconds 500
        $problem = try { (Find-Part $Window 'problem' 1).Current.Name } catch { '' }
    } while ($problem -notmatch $Reason -and (Get-Date) -lt $until)
    Save-Window $Window "$Out/$Picture.png"
    Assert ($problem -match "^The update was not installed: .*$Reason") "Unexpected message: $problem"
    Assert ((Get-Installed) -eq '0.1') 'A refused update changed the app.'
    Assert (-not $Process.HasExited) 'The app stopped after refusing an update.'
}

$genuine = [IO.File]::ReadAllBytes("$Served/genuine.exe")
[IO.File]::WriteAllBytes("$Served/altered.exe", $genuine + [byte[]](0))
Set-Offer '0.2.0' 'altered.exe'
$server = Start-Process python '-m', 'http.server', '8765', '--bind', '127.0.0.1', '--directory', "`"$Served`"" -PassThru -NoNewWindow `
    -RedirectStandardOutput "$Out/server.txt" -RedirectStandardError "$Out/server-errors.txt"
try {
    $setup = Start-Process "$target/installer/tether-native-0.1-setup.exe" '/S' -Wait -PassThru
    Assert ($setup.ExitCode -eq 0) "The installer ended with $($setup.ExitCode)."
    $old = Start-Process $program -PassThru
    $window = Wait-Window $old
    [void](Find-Part $window 'update-install' 60)

    Assert-Refused $window $old 'its signature does not match' 'altered'
    Set-Offer '0.3.0' 'genuine.exe'
    Assert-Refused $window $old 'it was signed as another version' 'replayed'

    Set-Offer '0.2.0' 'genuine.exe'
    Press-Part $window 'update-install'
    $until = (Get-Date).AddSeconds(120)
    do {
        Start-Sleep -Seconds 1
        $new = Get-Process tether-native -ErrorAction SilentlyContinue | Where-Object Id -ne $old.Id | Select-Object -First 1
    } while (-not $new -and (Get-Date) -lt $until)
    Assert $new 'The updated app did not start.'
    Assert ($old.WaitForExit(1000)) 'The old version kept running.'
    Assert ((Get-Installed) -eq '0.2') "The installed version is $(Get-Installed)."
    $window = Wait-Window $new
    Press-Part $window 'nav-settings'
    Show-Part $window 'check-updates'
    Press-Part $window 'check-updates'
    Start-Sleep -Seconds 2
    Assert ((Find-Part $window 'update-status').Current.Name -eq "You're up to date.") 'The updated app is offered an update.'
    Save-Window $window "$Out/updated.png"
    'Refused an altered and a replayed update, then updated from 0.1 to 0.2 and started again.'
}
catch {
    Save-Screen "$Out/failed.png"
    Save-Crashes "$Out/crashes.txt"
    throw
}
finally {
    Get-Process tether-native -ErrorAction SilentlyContinue | Stop-Process -Force
    Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue
}
