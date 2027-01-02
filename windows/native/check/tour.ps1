param(
    [Parameter(Mandatory)][string]$Out,
    [string]$App = "$PSScriptRoot/../target/release/tether-native.exe",
    [ValidateSet('dark', 'light', 'wide-and-setup')][string[]]$Sections = @('dark', 'light', 'wide-and-setup')
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/tools.ps1"
New-Item $Out -ItemType Directory -Force | Out-Null
$Out = (Resolve-Path $Out).Path
$target = (Resolve-Path "$PSScriptRoot/../target").Path
$App = (Resolve-Path $App).Path
$failures = @()
$results = @()

function Move-List($Window, $Id, $Percent) {
    $walker = [Windows.Automation.TreeWalker]::RawViewWalker
    $part = Find-Part $Window $Id
    $scrolling = $null
    while ($part -and -not $part.TryGetCurrentPattern([Windows.Automation.ScrollPattern]::Pattern, [ref]$scrolling)) {
        $part = $walker.GetParent($part)
    }
    if (-not $scrolling) { throw "$Id does not scroll" }
    $scrolling.SetScrollPercent([Windows.Automation.ScrollPattern]::NoScroll, $Percent)
    Start-Sleep -Milliseconds 300
}

function Assert-Loads-What-Shows($Window, $Id, $Kind, $All) {
    foreach ($percent in 100, 0, 50, 100, 100) { Move-List $Window $Id $percent }
    $loaded = (Find-Part $Window $Id).FindAll([Windows.Automation.TreeScope]::Descendants,
        [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty, $Kind)).Count
    if ($loaded -eq 0 -or $loaded -ge $All) { throw "$Id has $loaded parts loaded at its end, of $All in the whole list" }
}

Set-DisplayResolution -Width 1920 -Height 1080 -Force
Start-Sleep -Seconds 3
$stage = Start-Stage "$target/debug/tether-native-stage.exe" $Out
try {
    foreach ($look in @('dark', 'light') | Where-Object { $_ -in $Sections }) {
        Set-Dark ($look -eq 'dark')
        $process = Start-Native $App $Out "tour-$look"
        try {
            $window = Wait-Window $process
            Start-Sleep -Seconds 5
            $act = {
                param($name)
                switch ($name) {
                    'search' {
                        [void][Desktop]::SetForegroundWindow($window)
                        Send-Keys '^f'
                        Send-Keys 'zebra'
                        [void](Find-Part $window '=No matching notifications')
                    }
                    'collapsed' {
                        Write-Part $window 'search' ''
                        [void](Find-Part $window '=Clear all')
                    }
                    'call' { Send-Cue 'call' }
                    'reply' {
                        Send-Cue 'call-ends'
                        Send-Cue 'notify'
                        Press-Part $window '=Reply'
                        Write-Part $window '=Reply to Priya' 'On my way'
                    }
                    'reply-sent' { Press-Part $window '=Send' }
                    'code-copied' {
                        [void](Find-Part $window '=Copied 482913')
                        if ((Get-Clipboard) -ne '482913') { throw 'The code is not on the clipboard.' }
                        Move-Slider $window '=Phone volume' 5
                        if ((Send-Cue 'volume') -ne 5) { throw 'The phone was not sent its volume.' }
                    }
                    'files' {
                        Send-Cue 'file'
                        [void](Find-Part $window '=Show in folder' 20)
                        $saved = Get-ChildItem (Get-Downloads) -Filter 'Garden plan*.pdf' | Sort-Object LastWriteTime | Select-Object -Last 1
                        if ($saved.Length -ne 3400000) { throw 'The file from the phone is not in Downloads.' }
                        $mark = Get-Content $saved.FullName -Stream Zone.Identifier
                        if ($mark -notcontains 'ZoneId=3') { throw 'The file from the phone is not marked as received.' }
                    }
                    'sound-alone' {
                        Send-Cue 'sound'
                        [void](Find-Part $window '=Phone sound plays here')
                        Move-Slider $window '=Volume on this PC' 60
                        if ((Send-Cue 'volume') -ne 5) { throw 'The PC changed the volume of a quiet phone.' }
                    }
                    'links-and-text' { Send-Cue 'sound-ends' }
                    'sound-alone-muted' { [void](Find-Part $window '=Phone sound is muted') }
                    'calls-end' {
                        Assert-Loads-What-Shows $window 'calls' ([Windows.Automation.ControlType]::Text) 200
                        [void](Find-Part $window '=+1 555 0149')
                    }
                    'photos-end' { Assert-Loads-What-Shows $window 'photo-grid' ([Windows.Automation.ControlType]::Button) 48 }
                    'typing' {
                        Send-Keys '^aHello thx{BACKSPACE}ere{ENTER}'
                        Assert-Typed "Hello there`n"
                        Click-Part $window 'screen-home'
                        Send-Keys 'more {TAB}'
                        Assert-Typed "Hello there`nmore <Tab>"
                        Set-Clipboard "pasted`r`ntext"
                        Click-Part $window 'screen-stage'
                        Send-Keys '^a'
                        Send-Keys '^v'
                        Assert-Typed "pasted`ntext"
                        [void](Find-Part $window '=Typing on')
                    }
                    'clipboard' {
                        Show-Part $window 'clipboard'
                        Switch-On $window 'clipboard'
                        [void](Find-Part $window '=On, both ways.')
                        Set-Clipboard "Copied on this PC`r`n$look"
                        Assert-Copied "Copied on this PC`n$look"
                        Set-PrivateClipboard 'A password'
                        Start-Sleep -Seconds 1
                        Assert-Copied "Copied on this PC`n$look"
                        Send-Cue 'copy'
                        $pasted = Get-Clipboard -Raw
                        if ($pasted -cne "Copied on the phone`r`non two lines") { throw "This PC's clipboard holds '$pasted'." }
                        Assert-Copied "Copied on this PC`n$look"
                    }
                    'small' {
                        [void][Desktop]::SetWindowPos($window, [IntPtr]::Zero, 0, 0, 780, 540, 0x0006)
                        Start-Sleep -Seconds 1
                    }
                    'startup' { Show-Part $window 'autostart' }
                    'licence' {
                        [void](Find-Part $window '=Hide the licence of Snow')
                        Show-Part $window '=Licence of thiserror'
                        $terms = (Find-Part $window 'licence').Current.Name
                        if ($terms -notmatch 'Jake McGinty') { throw 'The licence of Snow is not shown.' }
                    }
                }
            }
            $steps = [ordered]@{
                'notifications' = @()
                'code-copied' = @('=Copy 482913')
                'search' = @()
                'collapsed' = @('PART_PaneToggleButton')
                'call' = @('PART_PaneToggleButton')
                'reply' = @()
                'reply-sent' = @()
                'privacy' = @('privacy')
                'calls' = @('privacy', 'nav-calls')
                'calls-end' = @()
                'sound-alone' = @()
                'sound-alone-muted' = @('=Mute phone sound')
                'links-and-text' = @('=Unmute phone sound', 'nav-shared')
                'files' = @()
                'photos' = @('nav-photos')
                'photos-end' = @()
                'find-phone' = @('nav-find')
                'screen-idle' = @('nav-screen')
                'screen' = @('screen-toggle')
                'typing' = @()
                'muted' = @('=Mute phone sound')
                'full-screen' = @('=Unmute phone sound', '=Full screen')
                'screen-stopped' = @('=Exit full screen', 'screen-toggle')
                'settings' = @('nav-settings')
                'clipboard' = @()
                'startup' = @()
                'credits' = @('open-credits')
                'licence' = @('=Licence of Snow')
                'unpair' = @('credits-back', 'unpair')
                'small' = @('CloseButton', 'nav-home')
                'small-sidebar' = @('PART_PaneToggleButton')
            }
            foreach ($name in $steps.Keys) {
                try {
                    foreach ($part in $steps[$name]) { Press-Part $window $part }
                    & $act $name | Out-Null
                    if ($name -in 'photos', 'find-phone', 'screen', 'screen-stopped') { Start-Sleep -Seconds 4 }
                    if ($name -eq 'find-phone' -and -not (Get-ChildItem "$env:LOCALAPPDATA/dev.tether.native.stage/tiles" -ErrorAction SilentlyContinue)) {
                        $failures += "find-phone-${look}: the map downloaded no tiles"
                    }
                    if ($name -eq 'full-screen') {
                        Start-Sleep -Seconds 2
                        Save-Screen "$Out/$name-$look.png"
                        $middle = [int]([Desktop]::GetSystemMetrics(0) / 2)
                        $last = [Desktop]::GetSystemMetrics(1) - 10
                        if ([Desktop]::OwnerAt($middle, $last) -ne $process.Id) {
                            $failures += "full-screen-${look}: something covers the bottom of the screen"
                        }
                    }
                    else { Save-Window $window "$Out/$name-$look.png" }
                }
                catch {
                    $failures += "$name-${look}: $_"
                    Save-Screen "$Out/$name-$look-failed.png"
                }
            }
            $results += Measure-App 'native' "every screen seen, $look" $process
            [void][Desktop]::PostMessage($window, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
            Start-Sleep -Seconds 5
            $results += Measure-App 'native' "then in the tray, $look" $process
            $second = Start-Native $App $Out "again-$look"
            $window = Wait-Window $process
            if (-not $second.WaitForExit(10000)) { throw 'A second copy kept running.' }
            Start-Sleep -Seconds 2
            Save-Window $window "$Out/opened-again-$look.png"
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

    if ('wide-and-setup' -in $Sections) {
        Set-Dark $false
        $process = Start-Native $App $Out 'wide'
        try {
            $window = Wait-Window $process
            Start-Sleep -Seconds 5
            [void][Desktop]::SetForegroundWindow($window)
            [void][Desktop]::ShowWindow($window, 3)
            Start-Sleep -Seconds 2
            Save-Screen "$Out/wide-notifications.png"
            Press-Part $window 'nav-calls'
            Save-Screen "$Out/wide-calls.png"
            Press-Part $window 'nav-shared'
            Write-Part $window 'share-text' 'A note for the phone'
            Press-Part $window 'share-send'
            Start-Sleep -Seconds 1
            Save-Screen "$Out/wide-links-and-text.png"
            'A file for the phone' | Set-Content "$Out/For the phone.txt"
            Press-Part $window 'share-files'
            [void](Wait-FileDialog)
            Start-Sleep -Seconds 3
            Save-Screen "$Out/wide-choose-files.png"
            Choose-File "$Out\For the phone.txt"
            [void](Find-Part $window '=Saved on your phone' 20)
            Save-Screen "$Out/wide-file-sent.png"
            Press-Part $window 'nav-settings'
            Save-Screen "$Out/wide-settings.png"
            $sheet = 280 + 1 + 24 + 1000
            $right = (Get-Box $window 'unpair').Right
            if ($right -gt $sheet -or $right -lt $sheet - 40) { $failures += "wide: settings end at $right, not near $sheet" }
            Press-Part $window 'nav-screen'
            Press-Part $window 'screen-toggle'
            Start-Sleep -Seconds 4
            Press-Part $window '=Full screen'
            Start-Sleep -Seconds 2
            Save-Screen "$Out/wide-full-screen.png"
            if ([Desktop]::OwnerAt(960, 1070) -ne $process.Id) { $failures += 'wide: something covers the bottom of the full screen' }
            Press-Part $window '=Exit full screen'
            Start-Sleep -Seconds 1
            Save-Screen "$Out/wide-after-full-screen.png"
            Press-Part $window 'screen-toggle'
        }
        catch {
            $failures += "wide: $_"
            Save-Screen "$Out/wide-failed.png"
        }
        finally {
            Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
            Start-Sleep -Seconds 1
        }

        $process = $null
        try {
            $folder = New-Item "$env:TEMP\tether send to" -ItemType Directory -Force
            $named = foreach ($name in 'Holiday & plans, 100% (1).txt', "Caf$([char]0xE9).txt", 'while it runs.txt') {
                Set-Content "$folder\$name" 'A file for the phone'
                "$folder\$name"
            }
            $many = foreach ($number in 1..100) {
                $name = 'A photo from the long summer holiday by the sea, number {0:d3}.txt' -f $number
                Set-Content "$folder\$name" $number
                "$folder\$name"
            }
            $shortcut = "$folder\Tether.lnk"
            New-Shortcut $shortcut (Resolve-Path $App).Path '--profile stage --send'

            Send-Files $shortcut $named[0, 1]
            $until = (Get-Date).AddSeconds(20)
            while (-not ($process = Get-Process tether-native -ErrorAction SilentlyContinue) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 250 }
            if (-not $process) { throw 'Send to did not start the app.' }
            $window = Wait-Window $process
            foreach ($file in $named[0, 1]) { [void](Find-Part $window "=$(Split-Path $file -Leaf)" 20) }
            Wait-Parts $window 'Saved on your phone' 2
            Save-Window $window "$Out/send-to-starts-the-app.png"

            Press-Part $window 'nav-calls'
            Send-Files $shortcut $named[2]
            [void](Find-Part $window '=while it runs.txt' 20)
            Wait-Parts $window 'Saved on your phone' 3
            Save-Window $window "$Out/send-to-while-it-runs.png"

            Press-Part $window 'nav-calls'
            Send-Files $shortcut $many
            foreach ($file in $many[0, 99]) { [void](Find-Part $window "=$(Split-Path $file -Leaf)" 20) }
            Save-Window $window "$Out/send-to-many.png"
            if (@(Get-Process tether-native).Count -ne 1) { throw 'Send to left a second copy running.' }
        }
        catch {
            $failures += "send to: $_"
            Save-Screen "$Out/send-to-failed.png"
            Save-Crashes "$Out/send-to-crashes.txt"
        }
        finally {
            if ($process) { Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue }
            Start-Sleep -Seconds 1
        }

        $rule = 'Tether stage direct connection (testing)'
        $process = Start-Native $App $Out 'direct'
        try {
            $window = Wait-Window $process
            [void](Find-Part $window '=Connected' 20)
            Press-Part $window 'nav-settings'
            Show-Part $window 'direct'
            Save-Window $window "$Out/direct-off.png"
            Press-Part $window 'direct'
            [void](Find-Part $window '=Connect without a relay?')
            Save-Window $window "$Out/direct-warning.png"
            Press-Part $window 'CloseButton'
            if (Get-NetFirewallRule -DisplayName $rule -ErrorAction SilentlyContinue) { throw 'Cancelling changed the firewall.' }
            Press-Part $window 'direct'
            Press-Part $window 'PrimaryButton'
            [void](Find-Part $window 'qr' 40)
            [void](Find-Part $window '=Only works at home' 10)
            Save-Window $window "$Out/direct-pairing.png"
            $port = Get-OpenPort $process
            $let = Get-NetFirewallRule -DisplayName $rule | Get-NetFirewallPortFilter
            if ($let.Protocol -ne 'TCP' -or $let.LocalPort -ne $port) { throw "The firewall lets in $($let.Protocol) $($let.LocalPort), not TCP $port." }

            [void](Send-Cue 'direct-phone')
            [void](Find-Part $window '=Connected' 20)
            [void](Find-Part $window '=Clear all' 20)
            Save-Window $window "$Out/direct-connected.png"
            Press-Part $window 'nav-settings'
            Show-Part $window 'direct'
            Save-Window $window "$Out/direct-settings.png"

            Stop-Process -Id $process.Id -Force
            Start-Sleep -Seconds 2
            $process = Start-Native $App $Out 'direct-again'
            $window = Wait-Window $process
            [void](Find-Part $window '=Connected' 20)
            if ((Get-OpenPort $process) -ne $port) { throw 'The port changed when Tether started again.' }

            Press-Part $window 'nav-settings'
            Show-Part $window 'direct'
            Press-Part $window '=Turn off connecting without a relay'
            [void](Find-Part $window '=Connected to your relay' 20)
            [void](Find-Part $window '=Connected' 20)
            if (Get-NetTCPConnection -State Listen -OwningProcess $process.Id -ErrorAction SilentlyContinue) { throw 'Tether still listens after it was turned off.' }
            Save-Window $window "$Out/direct-off-again.png"
        }
        catch {
            $failures += "direct: $_"
            Save-Screen "$Out/direct-failed.png"
            Save-Crashes "$Out/direct-crashes.txt"
        }
        finally {
            Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
            Remove-NetFirewallRule -DisplayName $rule -ErrorAction SilentlyContinue
            Start-Sleep -Seconds 1
        }

        $process = Start-Native $App $Out 'untrusted' 'fresh'
        try {
            $window = Wait-Window $process
            Start-Sleep -Seconds 3
            Save-Window $window "$Out/setup.png"
            Write-Part $window 'setup-key' (Send-Cue 'setup-key')
            Press-Part $window 'setup-submit'
            [void](Find-Part $window 'problem' 20)
            Save-Window $window "$Out/setup-with-an-untrusted-relay.png"
        }
        catch {
            $failures += "untrusted: $_"
            Save-Screen "$Out/untrusted-failed.png"
        }
        finally {
            Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
            Start-Sleep -Seconds 1
        }

        Send-Cue 'certificate' | Set-Content "$target/stage-certificate.pem"
        $env:SSL_CERT_FILE = "$target/stage-certificate.pem"
        $process = Start-Native $App $Out 'pairing' 'fresh'
        try {
            $window = Wait-Window $process
            Start-Sleep -Seconds 3
            Write-Part $window 'setup-key' (Send-Cue 'setup-key')
            Press-Part $window 'setup-submit'
            [void](Find-Part $window 'qr' 15)
            [void](Find-Part $window '=Waiting for phone' 15)
            Start-Sleep -Seconds 2
            Save-Window $window "$Out/pairing.png"
            Press-Part $window 'nav-settings'
            Press-Part $window 'unpair'
            Press-Part $window 'PrimaryButton'
            [void](Find-Part $window 'setup-key' 15)
            Save-Window $window "$Out/setup-after-unpairing.png"
        }
        catch {
            $failures += "pairing: $_"
            Save-Screen "$Out/pairing-failed.png"
            Save-Crashes "$Out/pairing-crashes.txt"
        }
        finally {
            Remove-Item Env:SSL_CERT_FILE
            Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
        }
    }
}
finally {
    Stop-Process -Id $stage.Id -Force -ErrorAction SilentlyContinue
    $results | Format-Table | Out-String | Tee-Object "$Out/memory.txt"
}
if ($failures) { throw ($failures -join "`n") }
