param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/tools.ps1"
New-Item $Out -ItemType Directory -Force | Out-Null
$Out = (Resolve-Path $Out).Path
$target = (Resolve-Path "$PSScriptRoot/../target").Path
if (-not $env:CI) { throw 'This replaces the pairing of the installed app, so it only runs on a build machine.' }

Start-Process "$target/released-setup.exe" '/S' -Wait
$released = Get-ChildItem "$env:LOCALAPPDATA/Tether", "$env:ProgramFiles/Tether" -Filter '*.exe' -ErrorAction SilentlyContinue |
    Where-Object Name -NotLike 'uninstall*' | Select-Object -First 1
if (-not $released) { throw 'The released app was not installed.' }

$stage = Start-Process "$target/debug/tether-native-stage.exe" '--replace-installed-pairing' -PassThru -NoNewWindow `
    -RedirectStandardOutput "$Out/stage.txt" -RedirectStandardError "$Out/stage-errors.txt"
$until = (Get-Date).AddSeconds(30)
while ((Get-Content "$Out/stage.txt" -ErrorAction SilentlyContinue) -notcontains 'ready') {
    if ($stage.HasExited -or (Get-Date) -gt $until) { throw "The stage did not start. $(Get-Content "$Out/stage-errors.txt")" }
    Start-Sleep -Milliseconds 200
}

$apps = @(
    @{ Name = 'released'; Path = $released.FullName; Arguments = @() }
    @{ Name = 'native'; Path = "$target/release/tether-native.exe"; Arguments = @('--profile', 'stage') }
)
$results = @()
try {
    foreach ($dark in $true, $false) {
        Set-Dark $dark
        $look = if ($dark) { 'dark' } else { 'light' }
        foreach ($app in $apps) {
            $start = @{ FilePath = $app.Path; PassThru = $true }
            if ($app.Arguments) { $start.ArgumentList = $app.Arguments }
            $process = Start-Process @start
            try {
                $window = Wait-Window $process
                Start-Sleep -Seconds 10
                Save-Window $window "$Out/$($app.Name)-$look.png"
                if ($dark) {
                    $results += Measure-App $app.Name 'window open' $process
                    [void][Desktop]::PostMessage($window, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
                    Start-Sleep -Seconds 8
                    if ($process.HasExited) { throw "$($app.Name) stopped when its window closed" }
                    $results += Measure-App $app.Name 'in the tray' $process
                }
            }
            catch {
                Save-Screen "$Out/$($app.Name)-$look-failed.png"
                throw
            }
            finally {
                Get-Family $process.Id | ForEach-Object { Stop-Process -Id $_ -Force -ErrorAction SilentlyContinue }
                Start-Sleep -Seconds 1
            }
        }
    }
}
finally {
    Stop-Process -Id $stage.Id -Force -ErrorAction SilentlyContinue
    $results | Format-Table | Out-String | Tee-Object "$Out/memory.txt"
    $results | ConvertTo-Json | Set-Content "$Out/memory.json"
}
