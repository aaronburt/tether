param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/tools.ps1"
New-Item $Out -ItemType Directory -Force | Out-Null
$Out = (Resolve-Path $Out).Path
$target = (Resolve-Path "$PSScriptRoot/../target").Path
$failures = @()

$stage = Start-Stage "$target/debug/tether-native-stage.exe" $Out
try {
    foreach ($look in 'dark', 'light') {
        Set-Dark ($look -eq 'dark')
        $process = Start-Native $target $Out "tour-$look"
        try {
            $window = Wait-Window $process
            Start-Sleep -Seconds 5
            $steps = [ordered]@{
                'notifications' = @()
                'collapsed' = @('collapse')
                'calls' = @('collapse', 'nav-calls')
                'links-and-text' = @('nav-shared')
                'photos' = @('nav-photos')
                'find-phone' = @('nav-find')
                'screen-idle' = @('nav-screen')
                'screen' = @('screen-toggle')
                'settings' = @('nav-settings')
                'unpair' = @('unpair')
            }
            foreach ($name in $steps.Keys) {
                try {
                    foreach ($part in $steps[$name]) { Press-Part $window $part }
                    if ($name -in 'photos', 'find-phone', 'screen') { Start-Sleep -Seconds 4 }
                    Save-Window $window "$Out/$name-$look.png"
                }
                catch {
                    $failures += "$name-${look}: $_"
                    Save-Screen "$Out/$name-$look-failed.png"
                }
            }
        }
        catch {
            $failures += "${look}: $_"
            Save-Screen "$Out/$look-failed.png"
            Save-Crashes "$Out/$look-crashes.txt"
        }
        finally {
            Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
            Start-Sleep -Seconds 1
        }
    }
}
finally {
    Stop-Process -Id $stage.Id -Force -ErrorAction SilentlyContinue
}
if ($failures) { throw ($failures -join "`n") }
